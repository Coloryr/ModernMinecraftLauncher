//! 添加实例窗口：窗口级命令与本窗口的模块出口
//!
//! 实例创建走 `mml_game::add_game`，含新建 / 文件夹导入 / 压缩包 / 在线网址，创建成功后
//! 发 instance-change 事件通知主窗口刷新列表。命令按职责拆在 `create` / `loader` / `model`
//! 三个子模块里，本文件只留取消、重名确认答复与实例完成通知；模型只保存跟随窗口生命周期的
//! 运行态：取消令牌与重名确认应答通道。

use mml_game::gui_hook::InstanceConflictChoice;
use tauri::{AppHandle, WebviewWindow};
use uuid::Uuid;

use crate::dtos::NameConflictAnswer;
use crate::log_text::NotifyText;
// 带命令的子模块必须 `pub(crate)`：生成的 `tauri_commands!` 从 crate 根引用它们
pub(crate) mod cloud;
pub(crate) mod create {
    //! 添加实例窗口的"新建 / 导入"：文件夹预览、压缩包探测、按文件夹 / 压缩包 / 网址导入
    //!
    //! 从 `add/mod.rs` 拆出来的。三个导入入口最后都汇到内核的安装流程，任务登记在共享的
    //! `modpack_task` 注册表里。命令带分组标记，值填原始组名 add，把组键钉回 `add`，
    //! 见 AGENTS.md §4。

    pub(crate) mod import;
    pub(crate) mod prepare;
}
pub(crate) mod loader;
pub(crate) mod model;

// 按原路径再导出：窗口生命周期用 `add::AddWindowModel` 与对话框清理，下载整合包窗口用 `add::instance_gui`
pub(crate) use self::model::{AddWindowModel, instance_gui, reject_conflicts_of};

use self::model::model;

/// 用户对重名确认对话框的答复，用于唤醒等待中的创建流程
///
/// - `window`: 调用方窗口，答复只接受发起这次确认的那个窗口
/// - `id`: 对话框事件 id，对应后端登记的应答通道
/// - `answer`: 用户选择：覆盖、重命名或取消
#[gui_macros::command]
pub fn add_answer_name_conflict(window: WebviewWindow, id: u32, answer: NameConflictAnswer) {
    let choice = match answer {
        NameConflictAnswer::Overwrite => InstanceConflictChoice::Overwrite,
        NameConflictAnswer::Rename => InstanceConflictChoice::Rename,
        NameConflictAnswer::Cancel => InstanceConflictChoice::Cancel,
    };
    model::answer_conflict(window.label(), id, choice);
}

/// 取消进行中的安装任务
///
/// - `window`: 调用方窗口，用于取本窗口模型
///
/// # 返回值
///
/// 确实取消了返回 `true`；没有进行中的任务或模型缺失返回 `false`
#[gui_macros::command]
pub fn add_cancel(window: WebviewWindow) -> bool {
    let Ok(store) = model(&window) else {
        return false;
    };
    match store.lock().unwrap().take_cancel() {
        Some(token) => {
            token.cancel();
            true
        }
        None => false,
    }
}


/// 新实例建好后，若启动器不在前台就发一条系统通知
///
/// - `app`: 应用句柄
/// - `uuid`: 新实例 uuid，用来取实例显示名
pub(crate) fn notify_instance_added(app: &AppHandle, uuid: &str) {
    let name = Uuid::parse_str(uuid)
        .ok()
        .and_then(|uuid| mml_game::get_instance(&uuid))
        .and_then(|game| game.read().ok().map(|game| game.name.clone()))
        .unwrap_or_else(|| uuid.to_string());

    crate::notify::notify_if_unfocused(app, NotifyText::InstanceAdded { name });
}
