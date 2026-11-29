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
