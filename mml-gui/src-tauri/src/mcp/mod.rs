//! 内嵌在启动器进程里的本地 MCP 服务
//!
//! 设置窗口可启用 / 改端口 / 重置令牌；监听仅绑定 127.0.0.1，所有请求都要 Bearer 令牌。
//! 协议与传输在 [`mml_mcp`] crate，工具实现在 [`tools`]。

mod tools;

use std::sync::{
    LazyLock, Mutex,
    atomic::{AtomicBool, Ordering},
};

use std::sync::Arc;

use mml_mcp::{ServerOptions, ToolHandler};
use tauri::AppHandle;
use tauri::async_runtime::JoinHandle;
use tokio::net::TcpListener;

use crate::config::mcp as config;
use crate::dtos::McpStatusDto;
use crate::log_text::LogText;

/// 当前监听任务的句柄；换端口 / 关开关 / 重置令牌时先 abort 掉
static SERVER: LazyLock<Mutex<Option<JoinHandle<()>>>> = LazyLock::new(|| Mutex::new(None));
/// 是否处于监听状态
static RUNNING: AtomicBool = AtomicBool::new(false);
/// 最近一次启动失败的原因；成功启动后清空
static LAST_ERROR: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));

/// initialize 返回给 MCP 客户端的使用说明
const INSTRUCTIONS: &str = "M²L launcher local MCP server. Call mml_list_instances first to get instance UUIDs. Read tools inspect instances, mods, logs, Java runtimes and groups. mml_launch_instance starts an instance in the background with the launcher's selected account; mml_stop_instance stops a running instance. mml_enable_mod / mml_disable_mod toggle mods by the uuid returned from mml_list_mods. mml_update_instance and mml_update_instance_args change persistent instance settings; they take effect on the next launch.";

/// 启动（或重启）本地服务：先停掉旧任务，再按当前配置尝试绑定
fn restart_on_runtime(app: AppHandle) -> JoinHandle<()> {
    tauri::async_runtime::spawn(async move {
        stop();
        let cfg = config::get();
        if !cfg.enabled {
            return;
        }
        let listener = match TcpListener::bind(("127.0.0.1", cfg.port)).await {
            Ok(listener) => listener,
            Err(error) => {
                let text = error.to_string();
                *LAST_ERROR.lock().unwrap() = Some(text.clone());
                mml_log::error(LogText::McpStartFailed { port: cfg.port, error: text }.text());
                return;
            }
        };
        let handler: Arc<dyn ToolHandler> = Arc::new(tools::GuiMcpHandler::new(app.clone()));
        let options = ServerOptions {
            name: "mml-mcp".to_string(),
            version: crate::build_info::app_build_info().version,
            instructions: INSTRUCTIONS.to_string(),
        };
        let url = format!("http://127.0.0.1:{}/mcp", cfg.port);
        let token = cfg.token.clone();
        let serve_task = tauri::async_runtime::spawn(async move {
            mml_mcp::serve(listener, handler, token, options).await;
        });
        *SERVER.lock().unwrap() = Some(serve_task);
        RUNNING.store(true, Ordering::SeqCst);
        mml_log::info(LogText::McpStarted { url }.text());
    })
}

/// 停掉当前监听任务（若有），并清掉运行状态
pub fn stop() {
    if let Some(handle) = SERVER.lock().unwrap().take() {
        handle.abort();
    }
    RUNNING.store(false, Ordering::SeqCst);
    *LAST_ERROR.lock().unwrap() = None;
}

/// 启动时调用：按已加载的配置异步启动或停止服务
pub fn start(app: AppHandle) {
    let _ = restart_on_runtime(app);
}

/// 当前服务状态（给设置页展示）
pub fn status() -> McpStatusDto {
    let cfg = config::get();
    McpStatusDto {
        enabled: cfg.enabled,
        running: RUNNING.load(Ordering::SeqCst),
        port: cfg.port,
        token: cfg.token,
        url: format!("http://127.0.0.1:{}/mcp", cfg.port),
        error: LAST_ERROR.lock().unwrap().clone(),
    }
}

/// 取 MCP 服务状态
///
/// # 返回值
///
/// 服务是否启用 / 正在监听、端口、令牌、客户端地址与最近错误
#[gui_macros::ipc_group("mcp")]
#[gui_macros::command]
pub fn mcp_get_status() -> McpStatusDto {
    status()
}

/// 启用或关闭本地 MCP 服务并立即生效
///
/// - `app`: 应用句柄，重启监听任务用
/// - `enabled`: true 启用，false 关闭
#[gui_macros::ipc_group("mcp")]
#[gui_macros::command]
pub async fn mcp_set_enabled(app: AppHandle, enabled: bool) -> McpStatusDto {
    config::update(|cfg| cfg.enabled = enabled);
    drop(restart_on_runtime(app).await);
    status()
}

/// 修改监听端口并重启服务
///
/// - `app`: 应用句柄，重启监听任务用
/// - `port`: 1..=65535 的本地端口
///
/// # 返回值
///
/// 更新后的状态；端口不在范围内返回错误
#[gui_macros::ipc_group("mcp")]
#[gui_macros::command]
pub async fn mcp_set_port(app: AppHandle, port: u16) -> Result<McpStatusDto, String> {
    if port < 1024 {
        return Err("port must be between 1024 and 65535".to_string());
    }
    config::update(|cfg| cfg.port = port);
    drop(restart_on_runtime(app).await);
    Ok(status())
}

/// 重新生成访问令牌并重启服务（旧令牌立即失效）
///
/// - `app`: 应用句柄，重启监听任务用
#[gui_macros::ipc_group("mcp")]
#[gui_macros::command]
pub async fn mcp_reset_token(app: AppHandle) -> McpStatusDto {
    config::update(|cfg| cfg.token = config::new_token());
    drop(restart_on_runtime(app).await);
    status()
}
