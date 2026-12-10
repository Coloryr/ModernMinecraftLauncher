use mml_auth::{AuthType, LoginObj};

use super::*;

/// 自定义账户要带出类型与主页给的类型名，且内置动作不可用
#[test]
fn custom_account_exposes_type_and_label() {
    let mut login = LoginObj::new(
        "Steve".to_string(),
        "00000000000000000000000000000001".to_string(),
        "access".to_string(),
        "client".to_string(),
    );
    login.auth_type = AuthType::Custom;
    login.text1 = Some("https://auth.example.com/api/yggdrasil".to_string());
    login.text2 = Some("XX 服登录".to_string());

    let dto = AccountStoreDto::from_login(&login);
    assert_eq!(dto.auth_type, "custom");
    assert_eq!(dto.custom_type.as_deref(), Some("XX 服登录"));
    assert_eq!(
        dto.server.as_deref(),
        Some("https://auth.example.com/api/yggdrasil")
    );
    assert!(!dto.can_refresh, "自定义账户不替页面刷新令牌");
    assert!(!dto.can_relogin, "重登由页面负责");
    assert!(!dto.can_edit, "自定义账户不可在账户窗口编辑");
}
