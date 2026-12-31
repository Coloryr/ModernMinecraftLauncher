//! 主窗口：遗留实例与启动参数的窗口模型、窗口间事件、IPC 命令
//!
//! `MainWindowModel` 只是内存兜底，实例 / 分组 / 运行态以 mml-game 为准；分组表由
//! `mml_game::game_group` 的 `group_save.json` 持有，本模块只转发。

pub(crate) mod args;
mod catalog;
pub(crate) mod custom_json;
pub(crate) mod deleting;
// 带命令的子模块必须 `pub(crate)`：生成的 `tauri_commands!` 从 crate 根引用它们
pub(crate) mod instance;
pub(crate) mod launch;
pub(crate) mod launch_gate;
pub(crate) mod prepare;
pub(crate) mod proxy;
pub(crate) mod query {
    //! 主窗口的查询类命令：实例 / 分组 / 参数 / Java / 内存 / 版本 / 新闻 / MOTD
    //!
    //! 命令带分组标记并填原始组名 `main`，把组键钉回 `main`；否则组键会变成
    //! `query`，前端 `commands.main.*` 全断，见 AGENTS.md §4。

    pub(crate) mod instance;
    pub(crate) mod runtime;
}

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::dtos::main_dto::LoadState;
use crate::dtos::{ErrorEvent, InstanceArgsDto, InstanceChangeEvent, InstanceInfoDto};
use crate::err_keys;
use crate::{listens, windows_manager};

// block 窗口也用它，故按原路径再导出，供 `use super::main::core_instance` 取到
pub(crate) use self::args::core_instance;

/// 核心加载完成事件：ok 为加载成功，error 为失败信息，前端据此显示错误页
///
/// - `app`: 应用句柄，事件的发送方
/// - `data`: 加载失败原因；`None` 表示加载成功
#[gui_macros::emit]
pub fn emit_load_done(app: &AppHandle, data: Option<String>) {
    let _ = app.emit(
        listens::LOAD_DONE,
        LoadState {
            ok: data.is_none(),
            error: data,
        },
    );
}

/// 核心加载的阶段进度：前端显示在启动页的下方
///
/// - `app`: 应用句柄，事件的发送方
/// - `stage`: 阶段 id：net / auth / java / instances / textures
#[gui_macros::emit]
pub fn emit_load_progress(app: &AppHandle, stage: String) {
    let _ = app.emit(listens::LOAD_PROGRESS, stage);
}

/// 新实例转来的启动参数已经记下：让已打开的主界面再取一次
///
/// 只在窗口已经开着时有用 —— 窗口是关着的话前端重新初始化时会自己取，见 `start_arg`。
///
/// - `app`: 应用句柄，事件的发送方
#[gui_macros::emit]
pub fn emit_start_arg(app: &AppHandle) {
    let _ = app.emit(listens::START_ARG, ());
}

/// 主窗口数据存储：实例 / 启动参数 / 运行状态 / 日志
pub struct MainWindowModel {
    /// 实例列表，遗留数据的兜底存储；核心实例以 mml-game 为准
    pub instances: Vec<InstanceInfoDto>,
    /// 遗留实例的启动参数，键为实例 uuid
    pub args: HashMap<String, InstanceArgsDto>,
    /// 运行中的实例 uuid，遗留字段；运行态以 `mml_game` 为准，这里不再写入
    pub running: HashSet<String>,
}

impl MainWindowModel {
    /// 创建空模型，实例 / 参数 / 运行态都为空
    ///
    /// # 返回值
    ///
    /// 尚未载入任何实例的模型
    pub fn new() -> Self {
        Self {
            instances: Vec::new(),
            args: HashMap::new(),
            running: HashSet::new(),
        }
    }
}

impl Default for MainWindowModel {
    /// `Default` 实现：创建空模型，等价于 `new`
    fn default() -> Self {
        Self::new()
    }
}

// ================= IPC 命令 =================

/// 取主窗口模型，跟随主窗口生命周期，开窗创建、关窗销毁，见 `windows`
///
/// 模型缺失返回 `err.modelMissing`，由调用方降级，不 panic。日志窗口也要读运行列表，故先按调用窗口取，拿不到再退到 kind 为 `main` 的那一份。
///
/// - `window`: 调用方窗口
///
/// # 返回值
///
/// 取不到模型时返回 `err.modelMissing`
pub(super) fn model(window: &WebviewWindow) -> Result<Arc<Mutex<MainWindowModel>>, String> {
    windows_manager::window_model(window)
        .or_else(|| windows_manager::model_for_kind::<Mutex<MainWindowModel>>("main"))
        .ok_or_else(|| err_keys::MODEL_MISSING.to_string())
}

/// 实例数据变更事件
///
/// - `app`: 应用句柄，事件的发送方
/// - `type`: 变更种类，取值 `add` / `edit` / `remove` / `group`
#[gui_macros::emit]
pub fn emit_instance_change(app: &AppHandle, r#type: &str) {
    let _ = app.emit(
        listens::INSTANCE_CHANGE,
        InstanceChangeEvent {
            r#type: r#type.into(),
        },
    );
}

/// Java 列表变更事件，由 mml_jvms 回调触发：添加 / 删除 / 配置加载完成
///
/// - `app`: 应用句柄，事件的发送方
#[gui_macros::emit]
pub fn emit_java_change(app: &AppHandle) {
    let _ = app.emit(listens::JAVA_CHANGE, ());
}

/// 启动失败事件：启动链报错时发，前端据此显示"启动失败"与原因
///
/// - `app`: 应用句柄，事件的发送方
/// - `event`: 失败详情，含错误文案与实例 uuid；启动前的错误没有 uuid
#[gui_macros::emit]
pub(super) fn emit_launch_error(app: &AppHandle, event: ErrorEvent) {
    if let Some(uuid) = &event.uuid {
        launch::clear_launch_state(uuid);
    }
    let _ = app.emit(listens::LAUNCH_ERROR, event);
}
