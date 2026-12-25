//! `.minecraft` 探测：候选目录、可导入版本、"问过了"标记
//!
//! 布局识别与版本探测已下沉到内核 `mml-legacy`；这里只保留 GUI 侧的数据组装与迁移标记。

use std::path::{Path, PathBuf};

use mml_base::{get_base_dir, serialize_tools};
use mml_names::names;

use crate::dtos::{MinecraftInfoDto, MinecraftVersionDto};

/// 标记文件：运行目录下的 `minecraft_migrate.json`
///
/// # 返回值
///
/// 标记文件路径
pub(crate) fn marker_file() -> PathBuf {
    get_base_dir().join(names::MINECRAFT_MIGRATE_FILE)
}

/// 是否已经问过，标记文件存在即算问过
///
/// # 返回值
///
/// 标记文件存在即为 `true`
pub(crate) fn asked() -> bool {
    marker_file().is_file()
}

/// 记下"已问过"以及当时的选择
///
/// - `choice`: 当时的选择，取 `import` / `skip`
/// - `version`: 导入的版本 id；跳过时为空串
///
/// # 返回值
///
/// 写成功返回 `Ok(())`；写盘失败返回 `Err`，内容为错误原文
pub(crate) fn mark(choice: &str, version: &str) -> Result<(), String> {
    let obj = MigrateMarker {
        choice: choice.to_string(),
        version: version.to_string(),
        time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };
    serialize_tools::json_to_file(&obj, marker_file()).map_err(|err| err.to_string())
}

/// `.minecraft` 的"问过了"标记，见 [`mark`]
#[derive(serde::Serialize)]
struct MigrateMarker {
    /// 用户的选择，取 `import` / `skip`
    #[serde(rename = "Choice")]
    choice: String,
    /// 导入的版本 id；跳过时为空串
    #[serde(rename = "Version")]
    version: String,
    /// 记录时间，格式 `%Y-%m-%d %H:%M:%S`，仅用于排查
    #[serde(rename = "Time")]
    time: String,
}

/// 探测本机的 `.minecraft`，取第一个"目录存在且有版本"的候选
///
/// # 返回值
///
/// 命中的目录；一个都没命中返回 `None`
pub(crate) fn detect() -> Option<PathBuf> {
    mml_legacy::detect_root()
}

/// 组装探测结果
///
/// - `root`: `.minecraft` 目录
///
/// # 返回值
///
/// 见 [`MinecraftInfoDto`]
pub(crate) fn info(root: PathBuf) -> MinecraftInfoDto {
    MinecraftInfoDto {
        path: root.display().to_string(),
        versions: versions(&root),
    }
}

/// 列出版本，按版本 id 排序
///
/// - `root`: `.minecraft` 目录
///
/// # 返回值
///
/// 可导入的版本；`versions` 目录读不到时为空
pub(crate) fn versions(root: &Path) -> Vec<MinecraftVersionDto> {
    mml_legacy::list_versions(root)
        .into_iter()
        .map(|version| MinecraftVersionDto {
            id: version.id,
            known: version.known,
            loader: version.loader,
        })
        .collect()
}

/// 这个版本的游戏数据放在哪、要搬哪些条目
///
/// - `root`: `.minecraft` 目录
/// - `version`: 版本 id
///
/// # 返回值
///
/// `(游戏数据目录, 要搬的条目)`
pub(crate) fn game_data_root(root: &Path, version: &str) -> (PathBuf, Vec<PathBuf>) {
    mml_legacy::game_data_root(root, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 官方启动器布局：游戏数据在根目录
    #[test]
    fn game_data_root_uses_root_when_not_isolated() {
        let dir =
            mml_testutil::temp_path(format!("minecraft-detect-root-{}", uuid::Uuid::new_v4()));
        let version = dir.join(names::VERSION_DIR).join("1.21.4");
        std::fs::create_dir_all(&version).unwrap();
        std::fs::write(version.join("1.21.4.json"), "{}").unwrap();
        std::fs::create_dir_all(dir.join("mods")).unwrap();

        let (root, entries) = game_data_root(&dir, "1.21.4");
        assert_eq!(root, dir);
        assert_eq!(entries, vec![dir.join("mods")]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HMCL / PCL 的版本隔离：游戏数据在 versions/<id>/ 里，版本 json 与 jar 不算
    #[test]
    fn game_data_root_uses_version_dir_when_isolated() {
        let dir = mml_testutil::temp_path(format!("minecraft-detect-iso-{}", uuid::Uuid::new_v4()));
        let version = dir.join(names::VERSION_DIR).join("1.20.1");
        std::fs::create_dir_all(version.join("mods")).unwrap();
        std::fs::create_dir_all(version.join("PCL")).unwrap();
        std::fs::write(version.join("1.20.1.json"), "{}").unwrap();
        std::fs::write(version.join("1.20.1.jar"), "").unwrap();

        let (root, entries) = game_data_root(&dir, "1.20.1");
        assert_eq!(root, version);
        assert_eq!(entries, vec![version.join("mods")]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
