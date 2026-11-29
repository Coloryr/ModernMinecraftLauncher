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
