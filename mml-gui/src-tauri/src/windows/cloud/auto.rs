//! 配置自动上传：新建云端实例、退出游戏或改实例设置后，把本地配置差异推上云端。
//!
//! 只推配置与模组清单（含 game.json 与 gui_setting.json），存档仍由用户在界面里选方向。
//! 触发点只登记 uuid，由一条常驻线程合并成一批再推，连点设置时不会反复扫盘。

use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
    thread,
    time::Duration,
};

use tauri::AppHandle;
use uuid::Uuid;

use crate::{err_keys, log_text::LogText, windows::cloud::links};

/// 等着推的实例
static PENDING: LazyLock<Mutex<HashSet<Uuid>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// 两次推送之间的合并窗口，秒
const DEBOUNCE: Duration = Duration::from_secs(5);

/// 登记一次自动上传
///
/// - `uuid`: 本地实例 UUID；没绑定云服务器时推送阶段会直接跳过
pub(crate) fn request(uuid: &str) {
    if let Ok(id) = Uuid::parse_str(uuid) {
        PENDING.lock().unwrap().insert(id);
    }
}

/// 退出游戏后打开云同步窗口
///
/// 只在实例绑了云服务器、且云端确实处于启用状态时打开：窗口自己会按绑定选回
/// 上次同步用的服务器，用户回来就能接着传存档。
///
/// - `app`: 应用句柄，建窗用
/// - `uuid`: 刚退出的实例 UUID
pub(crate) fn open_after_exit(app: &AppHandle, uuid: &Uuid) {
    let app = app.clone();
    let id = *uuid;
    // 问服务端要一次状态，别占着退出的轮询线程
    let _ = thread::Builder::new()
        .name("Mml Cloud Window".to_string())
        .spawn(move || {
            if !enabled(&id) {
                return;
            }
            let Some(window) = crate::windows_manager::registry::uuid_for_kind("cloud") else {
                return;
            };
            let path = format!("index.html?window=cloud&uuid={id}");
            if let Err(error) =
                crate::windows_manager::lifecycle::open_window_from_uuid(&app, &window, &path, None)
            {
                mml_log::warn(
                    LogText::CloudWindowOpenFailed {
                        uuid: id.to_string(),
                        error,
                    }
                    .text(),
                );
            }
        });
}

/// 云端这个实例是不是真的在同步
///
/// 没绑定服务器、读不出连接参数、连不上服务器或已暂停都算没生效。
fn enabled(uuid: &Uuid) -> bool {
    let text = uuid.to_string();
    if !matches!(links::resource_cloud_bound_server(text.clone()), Ok(Some(_))) {
        return false;
    }
    let Ok(config) = links::resource_cloud_get_config(text, None) else {
        return false;
    };
    let Ok(client) = links::client(&config) else {
        return false;
    };
    tauri::async_runtime::block_on(async move {
        matches!(
            tokio::time::timeout(
                Duration::from_secs(5),
                client.snapshot(&config.remote_uuid)
            )
            .await,
            Ok(Ok(snapshot)) if snapshot.enabled
        )
    })
}

/// 起一条常驻线程，按窗口把登记的实例推上去
pub(crate) fn start() {
    thread::Builder::new()
        .name("Mml Cloud Auto Sync".to_string())
        .spawn(|| {
            loop {
                thread::sleep(DEBOUNCE);
                let ids: Vec<Uuid> = {
                    let mut pending = PENDING.lock().unwrap();
                    pending.drain().collect()
                };
                for id in ids {
                    tauri::async_runtime::block_on(push(&id.to_string()));
                }
            }
        })
        .ok();
}

/// 推一个实例：失败只记日志，不打扰用户
async fn push(uuid: &str) {
    match push_inner(uuid).await {
        Ok(()) => {}
        // 窗口关闭打断、云端实例暂停或已删除都不算失败
        Err(error)
            if matches!(
                error.as_str(),
                "err.cloudNotEnabled"
                    | "err.cloudMissing"
                    | "err.instanceBusy"
                    | "err.instanceRunning"
            ) || error == err_keys::CANCELLED => {}
        Err(error) => mml_log::warn(
            LogText::CloudAutoSyncFailed {
                uuid: uuid.to_string(),
                error,
            }
            .text(),
        ),
    }
}

/// 推一个实例的配置差异
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 没绑定服务器、实例不在、正在运行时按成功处理
async fn push_inner(uuid: &str) -> Result<(), String> {
    if links::resource_cloud_bound_server(uuid.to_string())?.is_none() {
        return Ok(());
    }
    // 运行中的实例不推：配置文件正被游戏改写，推上去可能是半截内容
    let running = crate::windows::main::launch::main_get_running();
    if running.iter().any(|item| item == uuid) {
        return Ok(());
    }
    let config = links::resource_cloud_get_config(uuid.to_string(), None)?;
    // 网盘（OpenList / OneDrive）是逐文件 PUT，一个实例几千个文件要跑几十分钟：
    // 后台自动推会把实例一直占着，用户这时点下载 / 上传只会看到「实例正在处理任务」。
    // 这类后端只在手动点上传时传，不跟着自动同步。
    if let Ok(entry) = links::server_entry(&config)
        && links::is_storage(&entry)
    {
        return Ok(());
    }
    // 只推用户勾选过的文件：没有清单说明还没选过，别自作主张整份传上去
    let Some(checked) = super::config_sync::resource_cloud_checked(uuid.to_string())? else {
        return Ok(());
    };
    let selected: std::collections::HashSet<&str> =
        checked.iter().map(String::as_str).collect();
    let paths: Vec<String> = super::config_sync::collect_config_list(uuid)?
        .into_iter()
        .filter(|file| !file.dir && selected.contains(file.path.as_str()))
        .map(|file| file.path)
        .collect();
    if paths.is_empty() {
        return Ok(());
    }
    super::config_sync::upload_config_inner(None, uuid.to_string(), config, paths).await?;
    Ok(())
}
