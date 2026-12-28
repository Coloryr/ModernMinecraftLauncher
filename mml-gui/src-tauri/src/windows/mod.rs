//! 窗口模块
//!
//! 各窗口自己的命令、模型与实现都在 `windows/<窗口>/`。
//! 共用的窗口注册表、几何、生命周期与壳层命令已移到 `crate::windows_manager`。

pub mod account;
pub mod add;
pub mod add_modpack;
pub mod add_resource;
pub mod block;
pub mod collect;
pub mod colormc;
pub mod config;
pub(crate) mod custom_config;
pub mod custom_home;
pub mod custom_ui;
pub mod download;
pub mod export;
pub(crate) mod gamepad;
pub mod google;
pub mod java_download;
pub mod lobby;
pub mod log;
pub mod main;
pub mod minecraft;
pub mod onedrive;
pub mod openlist;
pub mod resource;
pub(crate) mod server_instance;
pub mod settings;
pub mod stats;

pub(crate) mod cloud;

/// 集成测试用的内部实现入口，只给 `tests/` 下的用例取用
///
/// 主题包判定与整包句柄都是窗口模块的内部实现，用例却编在另一个 crate 里
/// （见 tests/theme_test.rs），只能经这里再导出。**不属于对外接口**，业务代码不要用。
#[doc(hidden)]
pub mod test_api {
    pub use crate::windows_manager::theme::{ThemeInfo, ThemeKind, detect_theme, meta_of_archive};
    pub use crate::windows_manager::web_assets::{
        MAX_ARCHIVE_BYTES, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_TOTAL_BYTES, WebArchive,
        replace_atomic,
    };
}


use crate::dtos::WindowSizeDto;

/// 取各窗口的默认宽高，无历史几何时创建窗口就用它，与 WINDOWS_INFO 同源
///
/// 命令留在 `mod.rs`：`bindings.ts` 的 `windows` 分组按组键首次出现排序，
/// 这里保留一条命令把分组锚在最前，拆文件不会让前端契约产生顺序 diff。
///
/// # 返回值
///
/// 每个已注册窗口一条，含 `kind`、默认宽与默认高；宽高单位是逻辑像素的客户区尺寸
#[gui_macros::ipc_group("windows")]
#[gui_macros::command]
pub fn window_get_window_sizes() -> Vec<WindowSizeDto> {
    crate::windows_manager::shell::open::window_sizes()
}
