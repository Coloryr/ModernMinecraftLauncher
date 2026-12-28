//! BellSoft Liberica JDK API
//!
//! 走 BellSoft Product Discovery API：`/v1/liberica/releases` 按条件返回可下载的包，
//! `/v1/liberica/versions` 给主版本候选，`/v1/liberica/operating-systems` 给系统候选。
//! 架构名带位宽，统一成和 Adoptium 一样的展示名（x64 / x32 / aarch64 / arm / ppc64 / riscv64 / sparcv9）。

use mml_names::i18_items::error_type::CoreResult;
use serde::{Deserialize, Serialize};

use crate::urls::LIBERICA;

/// 下拉框架构候选的展示顺序
pub const ARCH_NAMES: [&str; 7] = [
    "x64", "x32", "aarch64", "arm", "ppc64", "riscv64", "sparcv9",
];

/// Liberica 版本信息，对应 `/liberica/versions` 数组元素
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct LibericaVersionObj {
    /// Java 主版本号
    pub feature_version: u32,
    /// 是否长期支持版本
    #[serde(rename = "LTS")]
    pub lts: bool,
    /// 是否已经正式发布；为 false 的 EA 版本不进候选
    #[serde(rename = "GA")]
    pub ga: bool,
}

/// Liberica 单个包，对应 `/liberica/releases` 数组元素
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct LibericaReleaseObj {
    /// 包文件名
    pub filename: String,
    /// 下载直链
    pub download_url: String,
    /// 包大小，单位字节
    pub size: i64,
    /// 包 SHA-1 校验值
    pub sha1: String,
    /// 发行版版本号，如 `21.0.13.1+5`
    pub version: String,
    /// 目标操作系统，值同 `/liberica/operating-systems`
    pub os: String,
    /// 目标 CPU 架构的原始值，如 `x86` / `arm`
    pub architecture: String,
    /// 位宽，取值 32 或 64
    pub bitness: u32,
    /// 包类型，如 `jdk` / `jdk-full` / `jre`
    pub bundle_type: String,
    /// 打包格式，如 `zip` / `tar.gz` / `msi`
    pub package_type: String,
    /// 是否内置 JavaFX
    #[serde(rename = "FX")]
    pub fx: bool,
    /// 是否正式发布
    #[serde(rename = "GA")]
    pub ga: bool,
}

/// 获取可用的 Java 主版本

/// # 返回值
///
/// 已正式发布的主版本，按数值降序；网络失败时返回 Err
pub async fn get_java_versions() -> CoreResult<Vec<u32>> {
    let url = format!("{}versions", LIBERICA);
    let list: Vec<LibericaVersionObj> = crate::get_work_client().get_json(&url).await?;
    let mut majors: Vec<u32> = list
        .into_iter()
        .filter(|v| v.ga)
        .map(|v| v.feature_version)
        .collect();
    majors.sort_unstable_by(|a, b| b.cmp(a));
    majors.dedup();
    Ok(majors)
}

/// 获取系统候选

/// # 返回值
///
/// API 声明的操作系统名；网络失败时返回 Err
pub async fn get_operating_systems() -> CoreResult<Vec<String>> {
    let url = format!("{}operating-systems", LIBERICA);
    crate::get_work_client().get_json(&url).await
}

/// 按筛选条件拉 Liberica 的待下载包
///
/// - `major`: Java 主版本号，如 21
/// - `os`: API 的系统名，如 windows / macos / linux-musl
/// - `arch`: API 原始架构名，如 x86 / arm
/// - `bitness`: 位宽，32 或 64
/// - `bundle_type`: 包类型，jdk 或 jre
///
/// # 返回值
///
/// 该主版本当前最近一次发布的包（`version-modifier=latest`）；不经过本地格式过滤，
/// 调用方按 filename 挑能解包的
pub async fn get_java_list(
    major: u32,
    os: &str,
    arch: &str,
    bitness: u32,
    bundle_type: &str,
) -> CoreResult<Vec<LibericaReleaseObj>> {
    let url = format!(
        "{}releases?version-feature={major}&os={os}&arch={arch}&bitness={bitness}&bundle-type={bundle_type}&version-modifier=latest",
        LIBERICA
    );
    let list: Vec<LibericaReleaseObj> = crate::get_work_client().get_json(&url).await?;
    Ok(list)
}

/// 把 API 的架构 + 位宽换成下拉框里的统一架构名
///
/// - `arch`: API 原始架构名，如 `x86` / `arm`
/// - `bitness`: 位宽，32 或 64
///
/// # 返回值
///
/// 统一后的架构名；未知组合按 `名称-位宽` 拼出来，不参与查询
pub fn arch_name(arch: &str, bitness: u32) -> String {
    match (arch, bitness) {
        ("x86", 64) => "x64".to_string(),
        ("x86", 32) => "x32".to_string(),
        ("arm", 64) => "aarch64".to_string(),
        ("arm", 32) => "arm".to_string(),
        ("ppc", 64) => "ppc64".to_string(),
        ("riscv", 64) => "riscv64".to_string(),
        ("sparc", 64) => "sparcv9".to_string(),
        _ => format!("{arch}-{bitness}"),
    }
}

/// 把下拉框里的统一架构名换回 API 的架构与位宽
///
/// - `name`: [`arch_name`] 生成的统一架构名
///
/// # 返回值
///
/// 对应 API 的 `architecture` 与 `bitness`；不认识的返回 None
pub fn arch_query(name: &str) -> Option<(&'static str, u32)> {
    match name {
        "x64" => Some(("x86", 64)),
        "x32" => Some(("x86", 32)),
        "aarch64" => Some(("arm", 64)),
        "arm" => Some(("arm", 32)),
        "ppc64" => Some(("ppc", 64)),
        "riscv64" => Some(("riscv", 64)),
        "sparcv9" => Some(("sparc", 64)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arch_names_round_trip() {
        for name in ARCH_NAMES {
            let (arch, bitness) = arch_query(name).unwrap();
            assert_eq!(arch_name(arch, bitness), name);
        }
    }

    #[test]
    fn unknown_arch_is_not_queryable() {
        assert!(arch_query("mips").is_none());
        assert_eq!(arch_name("mips", 64), "mips-64");
    }

    #[test]
    fn parses_release_fields() {
        let text = r#"[{"bitness":64,"downloadUrl":"https://example.com/a.zip","latestInFeatureVersion":true,"LTS":true,"bundleType":"jdk","featureVersion":21,"packageType":"zip","FX":false,"GA":true,"architecture":"x86","os":"windows","size":218925978,"sha1":"c67b95d2f76c3182aa5bd359160634108548d495","version":"21.0.13.1+5","filename":"bellsoft-jdk21.0.13.1+5-windows-amd64.zip"}]"#;
        let list: Vec<LibericaReleaseObj> = serde_json::from_str(text).unwrap();
        let item = &list[0];
        assert_eq!(item.filename, "bellsoft-jdk21.0.13.1+5-windows-amd64.zip");
        assert_eq!(item.download_url, "https://example.com/a.zip");
        assert_eq!(item.size, 218925978);
        assert_eq!(item.version, "21.0.13.1+5");
        assert_eq!(item.os, "windows");
        assert_eq!(item.architecture, "x86");
        assert_eq!(item.bitness, 64);
        assert_eq!(item.bundle_type, "jdk");
        assert_eq!(item.package_type, "zip");
        assert!(item.ga);
        assert!(!item.fx);
    }
}
