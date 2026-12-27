//! 启动器基础库模块
//!
//! 各模块共享的底层设施：JSON / TOML 序列化、哈希与 Base64、压缩包、全局事件、
//! 字符串与路径工具、Minecraft 版本号解析。

pub mod archives;
pub mod events;
pub mod file_item;
pub mod hash_helper;
pub mod inner_path;
pub mod range_checker;
pub mod serialize_tools;
pub mod tools;
pub mod version_parse;

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// 程序运行根目录，进程级全局单例
static BASE_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 初始化程序运行根目录
///
/// 应在程序启动时调用一次，设置后可通过 [`get_base_dir()`] 获取。
/// - `dir`: 程序运行目录
pub fn init<P: AsRef<Path>>(dir: P) {
    BASE_DIR.get_or_init(|| dir.as_ref().to_path_buf());
}

/// 获取程序运行根目录
/// # 返回值
/// 返回 [`init`] 传入的目录；尚未调用 [`init`] 时 panic
pub fn get_base_dir() -> PathBuf {
    BASE_DIR.get().unwrap().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// init / get_base_dir 全局根目录
    ///
    /// BASE_DIR 是进程级全局单例，首次调用的参数生效，重复 init 不 panic 也不覆盖
    #[test]
    fn test_init_and_get_base_dir() {
        let dir = mml_testutil::temp_dir().join(format!(
            "mml_base_init_test_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        init(&dir);
        assert_eq!(get_base_dir(), dir);

        // 重复调用不应 panic，且保留第一次的值
        init("/mml_base_should_not_override");
        assert_eq!(get_base_dir(), dir);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
