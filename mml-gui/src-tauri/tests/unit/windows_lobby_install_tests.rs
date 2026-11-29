use super::*;
use flate2::{Compression, write::GzEncoder};
use tokio_util::sync::CancellationToken;

/// 造一个只含单文件的 tar.gz，`link` 决定那一条是不是符号链接
fn fixture(link: bool) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    let mut header = tar::Header::new_gnu();
    header.set_mode(0o755);
    header.set_size(if link { 0 } else { 7 });
    if link {
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_link_name("../outside").unwrap();
    }
    header.set_cksum();
    tar.append_data(
        &mut header,
        "terracotta-test.exe",
        if link { &b""[..] } else { &b"program"[..] },
    )
    .unwrap();
    tar.into_inner().unwrap().finish().unwrap()
}

/// 造一个含多个普通文件的 tar.gz
fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    for (name, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o755);
        header.set_size(data.len() as u64);
        header.set_cksum();
        tar.append_data(&mut header, *name, *data).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

#[test]
fn installer_rejects_links_and_cancelled_sessions_before_marking_verified() {
    let root = crate::test_support::temp_dir("terracotta-installer");
    let token = CancellationToken::new();
    assert!(
        unpack(&fixture(true), &root.join("link"), "digest", &token).is_err()
    );
    assert!(!root.join("link/verified.sha256").exists());
    token.cancel();
    assert!(
        unpack(&fixture(false), &root.join("cancelled"), "digest", &token).is_err()
    );
    assert!(!root.join("cancelled/verified.sha256").exists());
    unpack(
        &fixture(false),
        &root.join("valid"),
        "digest",
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(
        std::fs::read(root.join("valid/terracotta-test.exe")).unwrap(),
        b"program"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("valid/verified.sha256")).unwrap(),
        "digest"
    );
    assert!(find_program(&root.join("valid")).is_some());
    crate::test_support::cleanup(&[&root]);
}

/// macOS 包同时带 .pkg 安装器：认本体，不认安装器
#[test]
fn installer_picks_program_over_pkg() {
    let root = crate::test_support::temp_dir("terracotta-program");
    let bytes = archive(&[
        ("terracotta-test", b"binary"),
        ("terracotta-test.pkg", b"installer"),
    ]);
    unpack(&bytes, &root.join("macos"), "digest", &CancellationToken::new()).unwrap();
    let program = find_program(&root.join("macos")).unwrap();
    assert_eq!(program.file_name().unwrap(), "terracotta-test");
    crate::test_support::cleanup(&[&root]);
}
