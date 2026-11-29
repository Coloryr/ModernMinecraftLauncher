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

/// 映射时把本地端口指到选中的本地游戏，TOML 与 INI 两种写法都换
#[test]
fn map_overrides_local_port() {
    let toml = "[[proxies]]\nlocalPort = 25565\nremotePort = 12345\n";
    assert!(patch_local_port(toml, 10652).contains("localPort = 10652"));

    let ini = "[mc]\nlocal_port = 25565\nremote_port = 25565\n";
    assert!(patch_local_port(ini, 10652).contains("local_port = 10652"));

    // 其它行原样保留
    assert!(patch_local_port(toml, 10652).contains("remotePort = 12345"));
}

/// Windows 包里的 frpc 可能带架构后缀，配置文件不能当可执行文件
#[cfg(windows)]
#[test]
fn is_frpc_accepts_platform_suffix() {
    let path = std::path::Path::new;
    assert!(is_frpc(path("frpc.exe")));
    assert!(is_frpc(path("frpc_windows_amd64.exe")));
    assert!(!is_frpc(path("frpc.ini")));
    assert!(!is_frpc(path("frpc.toml")));
}

/// Unix 包里的 frpc 没有扩展名，可能带架构后缀
#[cfg(not(windows))]
#[test]
fn is_frpc_accepts_platform_suffix() {
    let path = std::path::Path::new;
    assert!(is_frpc(path("frpc")));
    assert!(is_frpc(path("frpc_linux_amd64")));
    assert!(!is_frpc(path("frpc.ini")));
}

/// 自动挑的远程端口必须落在 OpenFRP 允许的区间里
#[test]
fn openfrp_random_port_in_range() {
    for _ in 0..100 {
        let port = openfrp_random_port();
        assert!((OPENFRP_PORT_START..=OPENFRP_PORT_END).contains(&port));
    }
}

/// 节点用户组列表：普通节点把三档都列上，要求的是最低一档
#[test]
fn openfrp_vip_uses_lowest_allowed_group() {
    assert_eq!(openfrp_vip("normal;vip;svip;admin;dev"), 0);
    assert_eq!(openfrp_vip("vip;svip;admin;dev"), 1);
    assert_eq!(openfrp_vip("svip;admin;dev"), 2);
    assert_eq!(openfrp_vip(""), 0);
}

/// 无权限查看的节点：平台给的是中文提示，不当作地址
#[test]
fn openfrp_node_host_ignores_hidden_address() {
    let hidden = serde_json::json!("您无权查询此节点的地址");
    assert_eq!(openfrp_node_host("您无权查询此节点的地址", &hidden), "");
    assert_eq!(
        openfrp_node_host("kr-se-cncn-1.ofalias.net", &serde_json::json!(8120)),
        "kr-se-cncn-1.ofalias.net:8120"
    );
}

/// 节点名带渐变文字标记：去掉标签只留名字
#[test]
fn plain_name_strips_markup() {
    let name =
        r#"<span style="background: linear-gradient(90deg, #00c9a7, #007bff);">北京多线</span>"#;
    assert_eq!(plain_name(name), "北京多线");
}

/// 普通名字原样保留，实体还原成字符
#[test]
fn plain_name_keeps_plain_text() {
    assert_eq!(plain_name("常州电信"), "常州电信");
    assert_eq!(plain_name("A &amp; B"), "A & B");
    assert_eq!(plain_name("<b>香港-4</b>"), "香港-4");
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
