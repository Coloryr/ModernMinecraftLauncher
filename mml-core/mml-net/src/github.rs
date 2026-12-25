//! GitHub 下载地址的直连 / 镜像选择。
//!
//! 只比较连接延迟会被“回包了但正文很慢”的镜像误导，所以并发读取首段正文，
//! 读完一小段的先胜出；其余候选仍按原顺序留作失败回退。

use std::{sync::Arc, time::Duration};
use tokio::task::JoinSet;

use crate::{get_work_client, Client};

/// GitHub 下载镜像前缀；gh-proxy 作为首选加速源，ghfast 保留为备用
const MIRRORS: [&str; 2] = ["https://gh-proxy.com/", "https://ghfast.top/"];

/// 一路测速要读到的正文字节数，单位字节
const PROBE_BYTES: u64 = 128 * 1024;

/// 测速总时限；到点没有一路读满这一小段，就按原候选顺序回退
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// 为 GitHub 下载地址生成直连和镜像候选。
///
/// - `url`: GitHub 上的发布包下载地址
///
/// # 返回值
///
/// 直连在前，随后为各镜像前缀拼接出的地址
fn candidates(url: &str) -> Vec<String> {
    let mut urls = vec![url.to_string()];
    for mirror in MIRRORS {
        urls.push(format!("{mirror}{url}"));
    }
    urls
}

/// 自动测速并返回下载地址顺序。
///
/// - `url`: GitHub 上的发布包下载地址
///
/// # 返回值
///
/// 最先读满探测量的候选排第一，其余仍按候选顺序留作回退；
/// 五秒内没有候选读满时保持直连、镜像的原顺序
pub async fn ordered_urls(url: &str) -> Vec<String> {
    let mut urls = candidates(url);
    let client = get_work_client();
    if let Some(index) = fastest(&client, &urls).await {
        let first = urls.remove(index);
        urls.insert(0, first);
    }
    urls
}

/// 同时探测各候选，返回最先读满 [`PROBE_BYTES`] 的下标。
///
/// - `client`: 当前工作 HTTP 客户端（沿用用户配置的代理）
/// - `urls`: 候选下载地址
///
/// # 返回值
///
/// 最先读到足够正文的下标；五秒内全都未读满（或都失败）时为 `None`
async fn fastest(client: &Arc<Client>, urls: &[String]) -> Option<usize> {
    let mut tasks = JoinSet::new();
    for (index, url) in urls.iter().cloned().enumerate() {
        let client = Arc::clone(client);
        tasks.spawn(async move { (index, probe(&client, &url).await) });
    }
    let winner = tokio::time::timeout(PROBE_TIMEOUT, async {
        while let Some(result) = tasks.join_next().await {
            if let Ok((index, true)) = result {
                return Some(index);
            }
        }
        None
    })
    .await
    .ok()
    .flatten();
    // 已有胜出者时不必把其它慢源等完，直接断开其探测连接。
    tasks.abort_all();
    winner
}

/// 读取候选响应开头的一小段正文，确认它真的在传文件。
///
/// - `client`: 当前工作 HTTP 客户端
/// - `url`: 候选下载地址
///
/// # 返回值
///
/// 成功状态且读完 [`PROBE_BYTES`]（文件更小时读完声明长度）返回 `true`
async fn probe(client: &Client, url: &str) -> bool {
    let Ok(mut response) = client.get(url).await else {
        return false;
    };
    if !response.status().is_success() {
        return false;
    }
    let size = response
        .content_length()
        .unwrap_or(PROBE_BYTES)
        .min(PROBE_BYTES);
    if size == 0 {
        return false;
    }
    let mut got = 0u64;
    while got < size {
        match response.chunk().await {
            Ok(Some(chunk)) if !chunk.is_empty() => got += chunk.len() as u64,
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    //! GitHub 下载镜像测速：候选顺序与最快的正文读取。

    use super::*;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// 立即回响应头、延迟一段时间再送正文，模拟「连接不慢但下载慢」的镜像。
    async fn server(body_delay: Duration) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request).await;
            let body = vec![b'x'; PROBE_BYTES as usize];
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.flush().await.unwrap();
            tokio::time::sleep(body_delay).await;
            let _ = stream.write_all(&body).await;
            let _ = stream.flush().await;
        });
        format!("http://{address}/asset")
    }

    #[test]
    fn candidates_put_gh_proxy_after_direct() {
        let url = "https://github.com/owner/repo/releases/download/v1/app.zip";
        let list = candidates(url);
        assert_eq!(list[0], url);
        assert_eq!(list[1], format!("https://gh-proxy.com/{url}"));
        assert_eq!(list[2], format!("https://ghfast.top/{url}"));
    }

    #[tokio::test]
    async fn fastest_reads_body_instead_of_only_timing_headers() {
        let fast = server(Duration::ZERO).await;
        let slow = server(Duration::from_millis(600)).await;
        let client = Arc::new(Client::new(mml_config::config_obj::ProxyState::None));
        let urls = vec![slow, fast];
        let index = tokio::time::timeout(Duration::from_secs(3), fastest(&client, &urls))
            .await
            .unwrap();
        assert_eq!(index, Some(1));
    }
}
