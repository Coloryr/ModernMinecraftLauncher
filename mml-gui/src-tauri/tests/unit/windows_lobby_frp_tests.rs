//! frpc 配置解析：按 TOML / INI 两种写法推外网地址

use super::*;

/// TOML 的 TCP 隧道：服务器地址配远程端口
#[test]
fn toml_tcp_uses_server_and_port() {
    let config = r#"
serverAddr = "frp.example.com"
serverPort = 7000

[[proxies]]
name = "mc"
type = "tcp"
localIP = "127.0.0.1"
localPort = 25565
remotePort = 12345
"#;
    assert_eq!(address_of(config), "frp.example.com:12345");
}

/// TOML 的 HTTP 隧道：有域名就只给域名
#[test]
fn toml_http_uses_custom_domain() {
    let config = r#"
serverAddr = "frp.example.com"
[[proxies]]
name = "web"
type = "http"
localPort = 8080
customDomains = ["mc.example.com", "alt.example.com"]
"#;
    assert_eq!(address_of(config), "mc.example.com");
}

/// INI 写法同样认，键名是下划线
#[test]
fn ini_tcp_uses_server_addr() {
    let config = r#"
[common]
server_addr = 1.2.3.4
server_port = 7000

[mc]
type = tcp
local_port = 25565
remote_port = 25565
"#;
    assert_eq!(address_of(config), "1.2.3.4:25565");
}

/// 注释与缺字段：推不出来时给空串，别拼出半个地址
#[test]
fn comments_and_missing_fields_are_ignored() {
    let config = r#"
# serverAddr = "frp.example.com"
[[proxies]]
type = "tcp"
remotePort = 12345
"#;
    assert_eq!(address_of(config), "");
}
