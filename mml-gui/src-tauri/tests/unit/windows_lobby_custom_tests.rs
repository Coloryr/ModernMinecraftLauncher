//! 自定义 FRP 条目：配置生成与表单校验

use super::*;

/// 一组可用的条目
fn entry() -> Entry {
    Entry {
        id: "id".to_string(),
        name: "家宽".to_string(),
        server: "frp.example.com".to_string(),
        server_port: 7000,
        token: String::new(),
        remote_port: 25566,
    }
}

/// 没令牌时不写 auth 行，本地地址固定回环
#[test]
fn config_without_token() {
    let config = config_of(&entry(), None);
    assert!(config.contains("serverAddr = \"frp.example.com\""));
    assert!(config.contains("serverPort = 7000"));
    assert!(config.contains("localPort = 25565"));
    assert!(config.contains("remotePort = 25566"));
    assert!(!config.contains("auth.token"));
}

/// 令牌要写进 auth.token，引号与反斜杠转义
#[test]
fn config_escapes_token() {
    let mut item = entry();
    item.token = "a\"b\\c".to_string();
    let config = config_of(&item, None);
    assert!(config.contains("auth.token = \"a\\\"b\\\\c\""));
}

/// 本地端口可以按游戏端口覆盖
#[test]
fn config_overrides_local_port() {
    assert!(config_of(&entry(), Some(10652)).contains("localPort = 10652"));
}

/// 地址为空、端口为 0 的表单拒绝
#[test]
fn validate_rejects_empty_form() {
    let mut form = LobbyCustomFrpDto::default();
    assert!(validate(&form).is_err());

    form.server = "frp.example.com".to_string();
    form.server_port = 7000;
    form.remote_port = 25566;
    let entry = validate(&form).expect("完整表单应通过");
    // 名称留空时用地址
    assert_eq!(entry.name, "frp.example.com");

    form.remote_port = 0;
    assert!(validate(&form).is_err());
}
