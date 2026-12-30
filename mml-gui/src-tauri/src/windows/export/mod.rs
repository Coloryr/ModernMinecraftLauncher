//! 实例导出窗口：本地实例归档与通用整合包导出。
//!
//! 通用格式调用内核导出，本地格式保留实例配置与全部文件。
//! `export_run` 后台跑导出，进度经 `export-progress` 事件上报前端。

pub(crate) mod archive;
pub(crate) mod info;
pub(crate) mod list;
pub(crate) mod run;
mod selection;
pub(crate) mod server_pack;

pub use self::list::emit_export_focus;

/// 是否是启动器下载 / 导入到 `java/` 目录的运行时；服务器包只能内置这种 Java
///
/// - `path`: Java 可执行文件路径
///
/// # 返回值
///
/// 位于启动器 `java/` 目录内时为 `true`
pub(crate) fn is_downloaded_java(path: &std::path::Path) -> bool {
    path.starts_with(mml_jvms::get_java_dir())
}
