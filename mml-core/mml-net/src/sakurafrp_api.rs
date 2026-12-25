//! SakuraFrp 樱花内网穿透 API
//!
//! 提供通道列表查询、节点列表、隧道创建，以及 frpc 配置生成与客户端下载信息。

use mml_base::file_item::{FileHash, FileItemObj, LaterRun};
use mml_names::i18_items::error_type::{CoreResult, ErrorData, ErrorType};
use mml_sys::Os;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::{FormField, urls};

/// 单个通道，对应 `tunnels` 接口返回的一项
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpChannelObj {
    /// 通道 ID，对应响应键 `id`
    pub id: i32,
    /// 通道名称，对应响应键 `name`
    pub name: String,
    /// 通道协议类型，对应响应键 `type`，如 tcp / udp / http
    #[serde(rename = "type")]
    pub c_type: String,
    /// 远程访问地址，对应响应键 `remote`，形如 `frp.example.com:12345`
    pub remote: String,
}

/// 用户信息，对应 `user/info` 接口
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpUserInfoObj {
    /// UID
    pub id: i32,
    /// 用户名
    pub name: String,
    /// 访问密钥
    pub token: String,
    /// 隧道数上限
    pub tunnels: i32,
    /// 用户组信息
    pub group: SakuraFrpGroupObj,
    /// 冻结信息；正常账户平台不给这个键
    pub ban: Option<SakuraFrpBanObj>,
}

/// 用户组信息，对应 `group`
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpGroupObj {
    /// 用户组名称
    pub name: String,
    /// 用户组等级，VIP 节点按它判断能不能用
    pub level: i32,
    /// 用户组到期时间，Unix 时间戳
    pub expires: i64,
}

/// 冻结状态，对应 `ban`
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpBanObj {
    /// 标题
    pub title: String,
    /// 冻结原因
    pub reason: String,
    /// 解冻时间标题
    pub expires_text: String,
    /// 解冻时间，Unix 时间戳
    pub expires: i64,
}

/// 节点标记：允许创建隧道，节点满载时平台会把这个位关掉
pub const NODE_FLAG_CREATABLE: i32 = 1 << 2;
/// 节点标记：允许 HTTP / HTTPS 隧道，取低两位
pub const NODE_FLAG_HTTP: i32 = 0b11;
/// 节点标记：允许穿透公开游戏服务器，只有「多线」节点带这个位
pub const NODE_FLAG_PUBLIC_GAME: i32 = 1 << 11;

/// 一个节点，对应 `nodes` 接口返回的一项
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpNodeObj {
    /// 节点名称
    pub name: String,
    /// 节点地址，frpc 连的就是它
    pub host: String,
    /// 节点说明
    pub description: String,
    /// 节点 VIP 等级
    pub vip: i32,
    /// 节点标记位，见 `NODE_FLAG_*`
    pub flag: i32,
}

/// 带上节点 ID 的节点项：`nodes` 接口把 ID 放在键上，这里拼回结构体
#[derive(Debug, Default)]
pub struct SakuraFrpNodeItem {
    /// 节点 ID，创建隧道时作为 node 传回
    pub id: i32,
    /// 节点信息
    pub node: SakuraFrpNodeObj,
}

/// 创建隧道的参数，字段与 `tunnels` 接口一致
pub struct SakuraFrpCreateTunnelArg<'a> {
    /// 隧道名
    pub name: &'a str,
    /// 隧道协议：tcp / udp / http / https / etcp / eudp
    pub c_type: &'a str,
    /// 节点 ID
    pub node: i32,
    /// 本地地址，通常是 127.0.0.1
    pub local_ip: &'a str,
    /// 本地端口
    pub local_port: i32,
    /// 绑定域名，HTTP / HTTPS 必填，其余传空串
    pub remote: &'a str,
    /// 备注，可为空
    pub note: &'a str,
}

/// 创建隧道成功后的返回
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpTunnelCreatedObj {
    /// 新隧道的 ID
    pub id: i32,
    /// 新隧道的名称
    pub name: String,
    /// 远程地址：TCP 是平台分配的端口，HTTP 是绑定域名
    pub remote: String,
}

/// 删除隧道的结果，对应 `tunnel/delete` 的响应
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpDeleteObj {
    /// 删除成功的隧道 ID
    pub deleted: Vec<i32>,
    /// 已删除但未能踢下线的隧道 ID
    pub failed: Vec<i32>,
}

/// 通道配置查询请求体，对应 `tunnel/config` 接口
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpGetChannelObj {
    /// 查询的通道 ID，对应请求键 `query`
    pub query: i32,
}

/// frpc 客户端下载信息，对应 `system/clients` 接口
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpDownloadObj {
    /// frpc 各架构下载项，对应响应键 `frpc`
    pub frpc: SakuraFrpDownloadItemObj,
}

/// frpc 各架构下载信息
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct SakuraFrpDownloadItemObj {
    /// 各平台架构的下载项，对应响应键 `archs`
    pub archs: ArchsObj,
    /// frpc 版本号，对应响应键 `ver`
    pub ver: String,
}

/// 各平台架构的下载项集合，键名即平台与架构
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct ArchsObj {
    /// Windows amd64 的 frpc 下载项
    pub windows_amd64: ArchItemObj,
    /// Windows arm64 的 frpc 下载项
    pub windows_arm64: ArchItemObj,
    /// Linux amd64 的 frpc 下载项
    pub linux_amd64: ArchItemObj,
    /// Linux arm64 的 frpc 下载项
    pub linux_arm64: ArchItemObj,
    /// macOS amd64 的 frpc 下载项
    pub darwin_amd64: ArchItemObj,
    /// macOS arm64 的 frpc 下载项
    pub darwin_arm64: ArchItemObj,
}

/// 单个架构的下载项
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct ArchItemObj {
    /// 架构标题，用于拼下载任务名
    pub title: String,
    /// frpc 压缩包下载 URL
    pub url: String,
    /// 文件哈希，SHA1 十六进制
    pub hash: String,
}

/// 获取通道列表
///
/// - `key`: 账户密钥
///
/// # 返回值
///
/// 返回账户下所有通道
pub async fn get_channel(key: &str) -> CoreResult<Vec<SakuraFrpChannelObj>> {
    let client = crate::get_work_client();
    let url = format!("{}tunnels?token={key}", urls::SAKURA_FRP);

    client.get_json(&url).await
}

/// 获取用户信息
///
/// - `key`: 账户密钥
///
/// # 返回值
///
/// 用户名、用户组等级与隧道数上限；冻结账户带 `ban`
pub async fn get_user_info(key: &str) -> CoreResult<SakuraFrpUserInfoObj> {
    let client = crate::get_work_client();
    let url = format!("{}user/info?token={key}", urls::SAKURA_FRP);

    client.get_json(&url).await
}

/// 获取节点列表
///
/// - `key`: 账户密钥
///
/// # 返回值
///
/// 按节点 ID 升序排列的节点；接口把 ID 放在键上，解析不出来的项会被跳过
pub async fn get_nodes(key: &str) -> CoreResult<Vec<SakuraFrpNodeItem>> {
    let client = crate::get_work_client();
    let url = format!("{}nodes?token={key}", urls::SAKURA_FRP);
    let map: HashMap<String, SakuraFrpNodeObj> = client.get_json(&url).await?;
    let mut list: Vec<SakuraFrpNodeItem> = map
        .into_iter()
        .filter_map(|(id, node)| {
            Some(SakuraFrpNodeItem {
                id: id.parse().ok()?,
                node,
            })
        })
        .collect();
    list.sort_by_key(|item| item.id);
    Ok(list)
}

/// 创建隧道
///
/// - `key`: 账户密钥
/// - `arg`: 隧道参数，见 [`SakuraFrpCreateTunnelArg`]
///
/// # 返回值
///
/// 新隧道的 ID、名称与远程地址；平台拒绝时返回带平台说明的错误
pub async fn create_tunnel(
    key: &str,
    arg: &SakuraFrpCreateTunnelArg<'_>,
) -> CoreResult<SakuraFrpTunnelCreatedObj> {
    let client = crate::get_work_client();
    let url = format!("{}tunnels?token={key}", urls::SAKURA_FRP);
    let node = arg.node.to_string();
    let port = arg.local_port.to_string();
    let mut fields = vec![
        FormField {
            key: "name",
            value: arg.name,
        },
        FormField {
            key: "type",
            value: arg.c_type,
        },
        FormField {
            key: "node",
            value: &node,
        },
        FormField {
            key: "local_ip",
            value: arg.local_ip,
        },
        FormField {
            key: "local_port",
            value: &port,
        },
    ];
    if !arg.remote.is_empty() {
        fields.push(FormField {
            key: "remote",
            value: arg.remote,
        });
    }
    if !arg.note.is_empty() {
        fields.push(FormField {
            key: "note",
            value: arg.note,
        });
    }
    let (status, text) = client.post_form_get_status_text(&url, &fields).await?;
    if (200..300).contains(&status) {
        return serde_json::from_str(&text).map_err(|error| {
            let err = crate::serialize_err_context::<SakuraFrpTunnelCreatedObj>(
                ErrorType::SerializerError(ErrorData::from_error(error)),
                &url,
            );
            crate::log_request_error(&err);
            err
        });
    }
    let err = crate::http_error(platform_error_text(&text), url, Some(status));
    crate::log_request_error(&err);
    Err(err)
}

/// 删除隧道
///
/// - `key`: 账户密钥
/// - `ids`: 要删除的隧道 ID，最多 10 条
///
/// # 返回值
///
/// 删除结果；平台拒绝时返回带平台说明的错误
pub async fn delete_tunnels(key: &str, ids: &[i32]) -> CoreResult<SakuraFrpDeleteObj> {
    let client = crate::get_work_client();
    let url = format!("{}tunnel/delete?token={key}", urls::SAKURA_FRP);
    let joined = ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let fields = [FormField {
        key: "ids",
        value: &joined,
    }];
    let (status, text) = client.post_form_get_status_text(&url, &fields).await?;
    if (200..300).contains(&status) {
        return serde_json::from_str(&text).map_err(|error| {
            let err = crate::serialize_err_context::<SakuraFrpDeleteObj>(
                ErrorType::SerializerError(ErrorData::from_error(error)),
                &url,
            );
            crate::log_request_error(&err);
            err
        });
    }
    let err = crate::http_error(platform_error_text(&text), url, Some(status));
    crate::log_request_error(&err);
    Err(err)
}

/// 从平台的错误响应里取一句人话
///
/// SakuraFrp 失败时返回 `{"code":401,"msg":"访问密钥无效"}`，`msg` 就是给用户看的那句；
/// 解析不出来时退回原始响应文本。
///
/// - `text`: 响应体文本
///
/// # 返回值
///
/// 提取出的错误说明
fn platform_error_text(text: &str) -> String {
    #[derive(Deserialize)]
    struct PlatformError {
        /// 人类友好的错误信息
        msg: String,
    }

    match serde_json::from_str::<PlatformError>(text) {
        Ok(error) => error.msg,
        Err(_) => text.trim().to_string(),
    }
}

/// 获取通道配置
///
/// - `key`: 账户密钥
/// - `id`: 通道 ID
/// - `version`: frpc 版本号
///
/// # 返回值
///
/// 返回该通道的 frpc 配置文本
pub async fn get_channel_config(key: &str, id: i32, version: &str) -> CoreResult<String> {
    let client = crate::get_work_client();
    let url = format!(
        "{}tunnel/config?token={key}&frpc={version}",
        urls::SAKURA_FRP
    );

    client
        .post_json_get_text(&url, &SakuraFrpGetChannelObj { query: id })
        .await
}

/// 获取下载列表
///
/// # 返回值
///
/// 返回 frpc 各架构的下载信息
pub async fn get_download() -> CoreResult<SakuraFrpDownloadObj> {
    let client = crate::get_work_client();
    let url = format!("{}system/clients", urls::SAKURA_FRP);

    client.get_json(&url).await
}

/// 创建 frpc 下载任务
///
/// # 返回值
///
/// 返回与当前系统架构匹配的 frpc 下载任务；不支持的系统返回 `InvalidOperation`
pub async fn build_download_item() -> CoreResult<FileItemObj> {
    let obj = get_download().await?;

    let sys = mml_sys::get_system_info();
    let obj = if sys.os == Os::Windows {
        if sys.is_arm {
            obj.frpc.archs.windows_arm64
        } else {
            obj.frpc.archs.windows_amd64
        }
    } else if sys.os == Os::Linux {
        if sys.is_arm {
            obj.frpc.archs.linux_arm64
        } else {
            obj.frpc.archs.linux_amd64
        }
    } else if sys.os == Os::MacOS {
        if sys.is_arm {
            obj.frpc.archs.darwin_arm64
        } else {
            obj.frpc.archs.darwin_amd64
        }
    } else {
        return Err(ErrorType::InvalidOperation);
    };

    Ok(FileItemObj {
        name: format!("SakuraFrp {}", obj.title),
        file: Default::default(),
        url: obj.url,
        // 平台的 hash 是 32 位十六进制，即 MD5
        hash: FileHash::Md5(obj.hash),
        later: LaterRun::None,
    })
}

#[cfg(test)]
mod tests {
    use super::platform_error_text;

    /// 平台把原因写在 msg 里，取出来当错误文案
    #[test]
    fn platform_error_text_reads_msg() {
        assert_eq!(
            platform_error_text(r#"{"code":401,"msg":"访问密钥无效"}"#),
            "访问密钥无效"
        );
    }

    /// 不是 JSON 时退回原始文本，别把整段响应丢掉
    #[test]
    fn platform_error_text_falls_back_to_body() {
        assert_eq!(platform_error_text("  bad gateway  "), "bad gateway");
    }

    /// 标记位按接口文档取值；公开游戏那一位是 2048
    #[test]
    fn node_flags_match_docs() {
        assert_eq!(super::NODE_FLAG_CREATABLE, 4);
        assert_eq!(super::NODE_FLAG_HTTP, 3);
        assert_eq!(super::NODE_FLAG_PUBLIC_GAME, 2048);
    }
}
