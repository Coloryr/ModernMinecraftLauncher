//! 错误转换
//!
//! 把 `reqwest` 的错误文本与状态码转成内核错误。

use mml_names::i18_items::error_type::{ErrorData, ErrorType, HttpErrorData};

use super::log_request_error;

/// 把 reqwest 错误连同底层原因串成一行
///
/// `Display` 常常只有一层（构建阶段失败就只有 `builder error`），真正的错因挂在 `source`
/// 链上：只记顶层等于没记，排查时分不出是地址、协议、代理还是 TLS。
///
/// - `error`: reqwest 抛出的错误
///
/// # 返回值
///
/// `顶层：原因：原因…` 形式的一行文本
pub(super) fn err_text(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(err) = source {
        text.push_str("：");
        text.push_str(&err.to_string());
        source = err.source();
    }
    text
}

/// 将 reqwest 错误映射为项目统一的 ErrorType，并记一条日志
pub(super) fn map_err(error: reqwest::Error) -> ErrorType {
    let err = ErrorType::HttpError(HttpErrorData {
        error: err_text(&error),
        url: match error.url() {
            Some(url) => redact_url(url.as_str()),
            None => Default::default(),
        },
        status: None,
    });
    log_request_error(&err);
    err
}

/// 响应状态异常转 HttpError
pub(crate) fn http_error(error: String, url: String, status: Option<u16>) -> ErrorType {
    ErrorType::HttpError(HttpErrorData {
        error,
        url: redact_url(&url),
        status,
    })
}

/// 把 URL 里的访问密钥打码
///
/// SakuraFrp 这类平台的密钥走 `token=` 查询参数，而 URL 会原样进错误文案与 `logs.log`；
/// 打码之后用户把日志贴出去排查，不会连自己的密钥一起发出去。
///
/// - `url`: 原始请求地址
///
/// # 返回值
///
/// 带 `token=***` 的地址；没有该参数时原样返回
fn redact_url(url: &str) -> String {
    let Some(start) = url.find("token=").map(|pos| pos + "token=".len()) else {
        return url.to_string();
    };
    let end = url[start..]
        .find('&')
        .map_or(url.len(), |offset| start + offset);
    format!("{}***{}", &url[..start], &url[end..])
}

/// 出错原因转 SerializerError
pub(crate) fn serializer_err(err: impl std::fmt::Display) -> ErrorType {
    ErrorType::SerializerError(ErrorData::from_error(err))
}

#[cfg(test)]
mod tests {
    use super::redact_url;

    /// URL 里的访问密钥要打码，别的部分原样保留
    #[test]
    fn redact_url_masks_token() {
        assert_eq!(
            redact_url("https://api.natfrp.com/v4/tunnels?token=secret"),
            "https://api.natfrp.com/v4/tunnels?token=***"
        );
        // 后面还有别的参数时只吃掉 token 的值
        assert_eq!(
            redact_url("https://api.natfrp.com/v4/tunnel/config?token=secret&frpc=0.51.0"),
            "https://api.natfrp.com/v4/tunnel/config?token=***&frpc=0.51.0"
        );
        // 没有 token 参数的地址不动
        assert_eq!(
            redact_url("https://api.natfrp.com/v4/nodes"),
            "https://api.natfrp.com/v4/nodes"
        );
    }
}
