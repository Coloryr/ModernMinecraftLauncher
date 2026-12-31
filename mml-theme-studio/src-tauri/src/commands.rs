//! Tauri 命令：只做参数转发、任务开始 / 结束与错误本地化
//!
//! 命令名 = 函数名；前端只通过这些命令拿数据，不在窗口之间共享状态。

use crate::{
    files::{SaveInput, SourceFile},
    messages::StudioError,
    project::{CreateProjectInput, Project},
    studio::{Studio, StudioState},
};
use std::sync::Arc;
use tauri::State;

/// 命令失败时把文案写进输出面板并回给前端
async fn finish<T>(studio: &Studio, result: Result<T, StudioError>) -> Result<T, String> {
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            let text = error.text(studio.locale().await);
            studio.log_raw(&format!("{text}\n"));
            Err(text)
        }
    }
}

/// 启动状态：项目、语言、配色、最近项目、外部环境
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 成功返回编辑器当前完整状态；本命令不会失败
#[tauri::command]
pub async fn studio_state(studio: State<'_, Arc<Studio>>) -> Result<StudioState, String> {
    Ok(studio.inner().state().await)
}

/// 选择目录，返回空表示用户取消
///
/// - `studio`: 编辑器共享状态
/// - `input`: 选择类型，`source` / `parent` / `project`
///
/// # 返回值
///
/// 成功返回所选目录路径，用户取消时为 `None`；失败返回本地化错误文案
#[tauri::command]
pub async fn studio_pick(
    studio: State<'_, Arc<Studio>>,
    input: String,
) -> Result<Option<String>, String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.pick(input).await).await
}

/// 新建项目
///
/// - `studio`: 编辑器共享状态
/// - `input`: 新建项目请求
///
/// # 返回值
///
/// 成功返回新建并选中的项目；忙碌、创建或保存配置失败时返回本地化错误文案
#[tauri::command]
pub async fn studio_create(
    studio: State<'_, Arc<Studio>>,
    input: CreateProjectInput,
) -> Result<Project, String> {
    let studio = studio.inner().clone();
    let cancel = finish(&studio, studio.begin_task().await).await?;
    let result = studio.create(input, &cancel).await;
    studio.end_task().await;
    finish(&studio, result).await
}

/// 打开项目
///
/// - `studio`: 编辑器共享状态
/// - `input`: 项目根目录
///
/// # 返回值
///
/// 成功返回打开并选中的项目；忙碌或项目不合法时返回本地化错误文案
#[tauri::command]
pub async fn studio_open(studio: State<'_, Arc<Studio>>, input: String) -> Result<Project, String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.open(&input).await).await
}

/// 项目文件树
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 成功返回按路径排序的文件列表；没有项目或读取失败时返回本地化错误文案
#[tauri::command]
pub async fn studio_files(studio: State<'_, Arc<Studio>>) -> Result<Vec<String>, String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.files().await).await
}

/// 读取文件
///
/// - `studio`: 编辑器共享状态
/// - `input`: 相对项目根目录的文件路径
///
/// # 返回值
///
/// 成功返回文件文本与 hash；没有项目、路径非法或不是可编辑文本文件时返回本地化错误文案
#[tauri::command]
pub async fn studio_read(
    studio: State<'_, Arc<Studio>>,
    input: String,
) -> Result<SourceFile, String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.read(&input).await).await
}

/// 保存文件
///
/// - `studio`: 编辑器共享状态
/// - `input`: 保存请求
///
/// # 返回值
///
/// 成功返回写回后的文件文本与 hash；没有项目、校验失败或文件被外部修改时返回本地化错误文案
#[tauri::command]
pub async fn studio_save(
    studio: State<'_, Arc<Studio>>,
    input: SaveInput,
) -> Result<SourceFile, String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.save(input).await).await
}

/// 读取项目 SDK 的控件与变量清单
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 成功返回控件与变量清单；HTML 模板返回空清单，没有项目、超时或缺少开发契约时返回本地化错误文案
#[tauri::command]
pub async fn studio_catalog(studio: State<'_, Arc<Studio>>) -> Result<serde_json::Value, String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.catalog().await).await
}

/// 安装依赖
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 成功返回 `Ok(())`；忙碌、没有项目、环境缺失或安装失败时返回本地化错误文案
#[tauri::command]
pub async fn studio_install(studio: State<'_, Arc<Studio>>) -> Result<(), String> {
    let studio = studio.inner().clone();
    let cancel = finish(&studio, studio.begin_task().await).await?;
    let result = studio.install(&cancel).await;
    studio.end_task().await;
    finish(&studio, result).await
}

/// 构建 ZIP
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 成功返回本次新生成的 ZIP 与更新清单路径列表；忙碌、没有项目、构建失败或没有产出 ZIP 时返回本地化错误文案
#[tauri::command]
pub async fn studio_build(studio: State<'_, Arc<Studio>>) -> Result<Vec<String>, String> {
    let studio = studio.inner().clone();
    let cancel = finish(&studio, studio.begin_task().await).await?;
    let result = studio.build(&cancel).await;
    studio.end_task().await;
    finish(&studio, result).await
}

/// 启动预览
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 成功返回预览访问地址；忙碌、没有项目、启动失败或任务被取消时返回本地化错误文案
#[tauri::command]
pub async fn studio_preview(studio: State<'_, Arc<Studio>>) -> Result<String, String> {
    let studio = studio.inner().clone();
    let cancel = finish(&studio, studio.begin_task().await).await?;
    let result = studio.start_preview(&cancel).await;
    studio.end_task().await;
    finish(&studio, result).await
}

/// 停止预览
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 停止后返回 `Ok(())`；本命令不会失败
#[tauri::command]
pub async fn studio_stop(studio: State<'_, Arc<Studio>>) -> Result<(), String> {
    let studio = studio.inner().clone();
    studio.stop_preview().await;
    Ok(())
}

/// 取消当前任务
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 等待当前任务收尾后返回 `Ok(())`；本命令不会失败
#[tauri::command]
pub async fn studio_cancel(studio: State<'_, Arc<Studio>>) -> Result<(), String> {
    studio.inner().cancel().await;
    Ok(())
}

/// 切换界面语言
///
/// - `studio`: 编辑器共享状态
/// - `input`: 界面语言，`zh-CN` 或 `en-US`
///
/// # 返回值
///
/// 成功返回 `Ok(())`；取值非法或写入配置失败时返回本地化错误文案
#[tauri::command]
pub async fn studio_locale(studio: State<'_, Arc<Studio>>, input: String) -> Result<(), String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.set_locale(&input).await).await?;
    Ok(())
}

/// 切换界面配色，返回实际生效的值
///
/// - `studio`: 编辑器共享状态
/// - `input`: 界面配色，`Dark` 或 `Light`
///
/// # 返回值
///
/// 成功返回实际生效的配色；取值非法或写入配置失败时返回本地化错误文案
#[tauri::command]
pub async fn studio_theme(studio: State<'_, Arc<Studio>>, input: String) -> Result<String, String> {
    let studio = studio.inner().clone();
    let theme = finish(&studio, studio.set_theme(&input).await).await?;
    Ok(theme.as_str().to_string())
}

/// 同步未保存状态，关闭窗口时用来决定要不要确认
///
/// - `studio`: 编辑器共享状态
/// - `input`: 是否有未保存修改
///
/// # 返回值
///
/// 同步后返回 `Ok(())`；本命令不会失败
#[tauri::command]
pub async fn studio_dirty(studio: State<'_, Arc<Studio>>, input: bool) -> Result<(), String> {
    studio.inner().set_dirty(input);
    Ok(())
}

/// 激活自绘标题栏并显示窗口；失败时退回原生 frame 再显示
///
/// - `window`: 要激活自绘标题栏的窗口
///
/// # 返回值
///
/// 成功返回 `custom`
///
/// 激活、设置交通灯或显示窗口失败时返回错误原因
#[tauri::command]
pub async fn studio_activate_decoration(
    window: tauri::WebviewWindow,
) -> Result<&'static str, String> {
    use tauri_plugin_decoration::WebviewWindowExt;

    if let Err(error) = window.activate_decoration().await {
        let _ = window.restore_decoration().await;
        let _ = window.show();
        return Err(format!("decoration: {error}"));
    }
    // 原生红黄绿的位置要在激活之后、显示之前定好
    #[cfg(target_os = "macos")]
    if let Err(error) = window.set_traffic_lights_inset(12.0, 16.0).await {
        let _ = window.restore_decoration().await;
        let _ = window.show();
        return Err(format!("traffic lights: {error}"));
    }
    window.show().map_err(|error| error.to_string())?;
    Ok("custom")
}

/// 在外部编辑器里打开项目；顺序是 VS Code、Cursor、文件管理器
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 成功返回实际使用的编辑器名，退回文件管理器时为 `folder`；没有项目或启动失败时返回本地化错误文案
#[tauri::command]
pub async fn studio_open_editor(studio: State<'_, Arc<Studio>>) -> Result<String, String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.open_editor().await).await
}

/// 在文件管理器里打开项目目录
///
/// - `studio`: 编辑器共享状态
///
/// # 返回值
///
/// 成功返回空串；没有项目时返回本地化错误文案，打开目录失败不报错
#[tauri::command]
pub async fn studio_reveal(studio: State<'_, Arc<Studio>>) -> Result<String, String> {
    let studio = studio.inner().clone();
    finish(&studio, studio.reveal().await).await
}
