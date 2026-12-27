//! 内部数据存储路径模块
//!
//! 按平台定内部数据目录：Windows `%LOCALAPPDATA%\mml\`，Linux / macOS `~/.local/share/mml/`，
//! 首次访问时自动创建。macOS 的运行目录是 `~/.mml`，与内部数据分开，免得账户文件写进运行目录。

use std::{env, fs, path::PathBuf, sync::LazyLock};

/// 内部数据存储路径，惰性初始化并自动创建目录
static INNER: LazyLock<PathBuf> = LazyLock::new(|| {
    let local_app_data = env::var("LOCALAPPDATA")
        .or_else(|_| env::var("HOME").map(|h| format!("{}/.local/share", h)))
        .expect("");
    let inner_path = PathBuf::from(local_app_data).join("mml");

    if !inner_path.exists() {
        fs::create_dir_all(&inner_path).expect("");
    }

    inner_path
});

/// 获取内部数据存储路径
/// # 返回值
/// 返回进程内缓存的同一路径，首次调用时创建目录
pub fn get_inner_path() -> PathBuf {
    INNER.clone()
}
