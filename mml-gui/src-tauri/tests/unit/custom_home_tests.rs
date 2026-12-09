use super::*;

/// 只收 http / https 直链：空串、其它协议与解析不了的地址各自报对应错误键
#[test]
fn validates_remote_urls() {
    assert_eq!(
        remote_url(" https://example.com/home.json ").expect("https 直链"),
        "https://example.com/home.json"
    );
    assert_eq!(
        remote_url("http://example.com/home.json").expect("http 直链"),
        "http://example.com/home.json"
    );
    assert_eq!(
        remote_url("").expect_err("空地址"),
        err_keys::CUSTOM_HOME_URL_EMPTY
    );
    assert_eq!(
        remote_url("   ").expect_err("空白地址"),
        err_keys::CUSTOM_HOME_URL_EMPTY
    );
    assert_eq!(
        remote_url("file:///C:/home.json").expect_err("本地文件协议"),
        err_keys::CUSTOM_HOME_URL_INVALID
    );
    assert_eq!(
        remote_url("ftp://example.com/home.json").expect_err("其它协议"),
        err_keys::CUSTOM_HOME_URL_INVALID
    );
    assert_eq!(
        remote_url("not a url").expect_err("解析不了"),
        err_keys::CUSTOM_HOME_URL_INVALID
    );
}

/// SHA1 只认 40 位十六进制，大小写统一成小写
#[test]
fn normalizes_sha1() {
    let lower = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(normalize_sha1(lower).expect("合法 SHA1"), lower);
    assert_eq!(
        normalize_sha1(&lower.to_ascii_uppercase()).expect("大写也收"),
        lower
    );
    assert!(normalize_sha1("").is_err());
    assert!(normalize_sha1("0123456789abcdef").is_err());
    assert!(normalize_sha1(&"g".repeat(40)).is_err());
}

/// 清单同时认小写与 PascalCase；说明既可以是字符串也可以是数组
#[test]
fn parses_manifest_aliases_and_notes() {
    let lower = "0123456789abcdef0123456789abcdef01234567";
    let mut manifest: UpdateManifest = serde_json::from_str(&format!(
        r##"{{
            "Version": "1.2.0",
            "Url": " https://example.com/home.zip ",
            "Sha1": "{}",
            "Notes": "第一行\n\n第二行",
            "Size": 1024
        }}"##,
        lower.to_ascii_uppercase()
    ))
    .expect("PascalCase 清单");
    assert_eq!(manifest.version, "1.2.0");
    assert_eq!(manifest.notes(), vec!["第一行", "第二行"]);
    assert_eq!(manifest.size, 1024);
    manifest.validate().expect("字段合法");
    assert_eq!(manifest.url, "https://example.com/home.zip");
    assert_eq!(manifest.sha1, lower);

    let array: UpdateManifest = serde_json::from_str(&format!(
        r##"{{
            "url": "https://example.com/home.zip",
            "sha1": "{lower}",
            "notes": ["甲", " ", "乙"]
        }}"##
    ))
    .expect("小写清单");
    assert_eq!(array.notes(), vec!["甲", "乙"]);
}

/// 清单缺 url / sha1，或 URL 不是 http(s) 时都要拒绝
#[test]
fn rejects_invalid_manifests() {
    assert!(
        serde_json::from_str::<UpdateManifest>(
            r#"{"sha1":"0123456789abcdef0123456789abcdef01234567"}"#
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<UpdateManifest>(r#"{"url":"https://example.com/home.zip"}"#)
            .is_err()
    );

    let mut manifest: UpdateManifest = serde_json::from_str(
        r#"{"url":"file:///C:/home.zip","sha1":"0123456789abcdef0123456789abcdef01234567"}"#,
    )
    .expect("先能解析");
    assert_eq!(
        manifest.validate().expect_err("本地文件协议"),
        err_keys::CUSTOM_HOME_MANIFEST
    );
}
