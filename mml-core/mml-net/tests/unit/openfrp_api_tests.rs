use super::{download_url, resolve_arch_url};

/// 下载源与版本目录带不带斜杠都要拼出单斜杠
#[test]
fn download_url_joins_slashes() {
    assert_eq!(
        download_url(
            "https://staticassets.naids.com/client",
            "/OF_0.61.1_xxx/",
            "OF_0.61.1_xxx",
            "frpc_windows_amd64.zip"
        ),
        "https://staticassets.naids.com/client/OF_0.61.1_xxx/frpc_windows_amd64.zip"
    );
    assert_eq!(
        download_url(
            "https://r.zyghit.cn/download/client/",
            "OF_0.61.1_xxx",
            "OF_0.61.1_xxx",
            "frpc_linux_amd64.tar.gz"
        ),
        "https://r.zyghit.cn/download/client/OF_0.61.1_xxx/frpc_linux_amd64.tar.gz"
    );
    // latest 为空时退回 latest_full
    assert_eq!(
        download_url("https://x/client", "", "OF_1", "frpc_darwin_arm64.tar.gz"),
        "https://x/client/OF_1/frpc_darwin_arm64.tar.gz"
    );
}

/// 新接口的 file 可能只是文件名，要拼上 source；完整 URL 直接用
#[test]
fn resolve_arch_url_handles_relative_file() {
    assert_eq!(
        resolve_arch_url(
            "frpc_windows_amd64.zip",
            Some("https://staticassets.naids.com/client"),
            "/OF_0.72.0_xxx/",
            "OF_0.72.0_xxx"
        ),
        "https://staticassets.naids.com/client/OF_0.72.0_xxx/frpc_windows_amd64.zip"
    );
    assert_eq!(
        resolve_arch_url(
            "https://cdn.example.com/frpc.zip",
            Some("https://staticassets.naids.com/client"),
            "OF_1",
            "OF_1"
        ),
        "https://cdn.example.com/frpc.zip"
    );
    // 没有下载源前缀就拼不出来
    assert_eq!(resolve_arch_url("frpc.zip", None, "OF_1", "OF_1"), "");
}

