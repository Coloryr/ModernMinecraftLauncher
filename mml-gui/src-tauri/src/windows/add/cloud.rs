//! 添加实例窗口：从云同步服务器下载实例
//!
//! 先拉实例配置快照（含 game.json、config、mods、resourcepacks），再按 game.json 重建
//! 本地实例；新实例的 uuid 重新生成，并写回它自己的 gui_setting.json 云绑定。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use mml_base::serialize_tools;
use mml_cloud::{
    Manifest,
    client::{Client, RemoteInstance, Settings},
};
use mml_game::launcher::instance_setting_obj::InstanceSettingObj;
use tauri::{AppHandle, WebviewWindow};
use uuid::Uuid;

use crate::{
    config::cloud::{self, CloudServer},
    dtos::integration_dto::CloudRemoteInstanceDto,
    gui_setting::{self, GameCloudSettingObj},
    windows::{add::instance_gui, cloud::storage},
    windows_manager::parse_group_id,
};

use super::create::prepare::prepare;

/// 临时下载目录，离开作用域时删掉。
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 用服务器配置建云同步客户端。
fn client_of(server: &CloudServer) -> Result<Client, String> {
    Client::new(Settings {
        server: server.server.clone(),
        server_key: server.server_key.clone(),
        client_key: server.client_key.clone(),
    })
    .map_err(|error| error.key.to_string())
}

/// 扫描本机实例的云绑定：云端 UUID → 本地 uuid / 名字。
fn local_bindings(server: Uuid) -> HashMap<String, (String, String)> {
    let mut bindings = HashMap::new();
    for instance in mml_game::get_instances() {
        let game = instance.read().unwrap();
        let settings = gui_setting::load(&game);
        if settings.cloud.server == Some(server)
            && let Some(remote) = settings.cloud.remote_uuid
        {
            bindings.insert(remote.to_string(), (game.uuid.to_string(), game.name.clone()));
        }
    }
    bindings
}

/// 把下载的实例文件复制进新实例，并把云绑定写进新实例的 gui_setting.json。
fn finish_instance(instance: &mml_game::GameInstance, remote: Uuid, server: Uuid, source: &Path) -> Result<(), String> {
    let base = instance.read().unwrap().get_base_path();
    mml_cloud::archive::copy_tree(source, &base).map_err(|error| error.key.to_string())?;
    let game = instance.read().unwrap();
    // 复制进来的 game.json 还是云端旧 uuid，重写回新实例自己的
    game.save();
    let mut settings = gui_setting::load(&game);
    settings.cloud = GameCloudSettingObj {
        server: Some(server),
        remote_uuid: Some(remote),
    };
    gui_setting::save(&game, &settings);
    Ok(())
}

/// 列出某台云服务器上的实例，并标出本机已绑定的那些。
///
/// - `server_id`: 云服务器 id
///
/// # 返回值
///
/// 云端实例列表；已绑定的 `downloaded` 为 true。
#[gui_macros::ipc_group("add")]
#[gui_macros::command]
pub async fn add_cloud_instances(server_id: String) -> Result<Vec<CloudRemoteInstanceDto>, String> {
    let id = Uuid::parse_str(&server_id).map_err(|_| "err.uuid".to_string())?;
    let entry = cloud::get()
        .entry(id)
        .cloned()
        .ok_or_else(|| "err.cloudNoServer".to_string())?;
    if matches!(
        entry.kind,
        cloud::Kind::Openlist | cloud::Kind::Onedrive | cloud::Kind::Google
    ) {
        return storage::list_instances(&entry).await;
    }
    let server = entry.mml().ok_or_else(|| "err.cloudNoServer".to_string())?;
    let client = client_of(&server)?;
    let list: Vec<RemoteInstance> = client
        .instances()
        .await
        .map_err(|error| error.key.to_string())?;
    let bindings = local_bindings(server.id);
    Ok(list
        .into_iter()
        .map(|item| {
            let local = bindings.get(&item.uuid);
            CloudRemoteInstanceDto {
                uuid: item.uuid,
                name: item.name,
                downloaded: local.is_some(),
                local_uuid: local.map(|value| value.0.clone()).unwrap_or_default(),
                local_name: local.map(|value| value.1.clone()).unwrap_or_default(),
            }
        })
        .collect())
}

/// 从云同步服务器下载一个实例。
///
/// - `window`: 调用方窗口，用于重名确认
/// - `app`: 应用句柄，用于广播实例变更
/// - `server_id`: 云服务器 id
/// - `remote_uuid`: 云端实例 UUID
/// - `name`: 新实例名
/// - `group`: 分组 uuid；空 / 非法 = 默认分组
///
/// # 返回值
///
/// 新实例 uuid；已绑定、云端没有配置或下载失败返回错误键。
#[gui_macros::ipc_group("add")]
#[gui_macros::command]
pub async fn add_cloud_instance(
    window: WebviewWindow,
    app: AppHandle,
    server_id: String,
    remote_uuid: String,
    name: String,
    group: Option<String>,
) -> Result<String, String> {
    let name = name.trim().to_string();
    mml_game::check_name(&name).map_err(|error| error.to_string())?;
    let remote = Uuid::parse_str(&remote_uuid).map_err(|_| "err.uuid".to_string())?;
    let id = Uuid::parse_str(&server_id).map_err(|_| "err.uuid".to_string())?;
    let entry = cloud::get()
        .entry(id)
        .cloned()
        .ok_or_else(|| "err.cloudNoServer".to_string())?;
    let bound = if matches!(
        entry.kind,
        cloud::Kind::Openlist | cloud::Kind::Onedrive | cloud::Kind::Google
    ) {
        storage::is_downloaded(&entry, &remote.to_string())
    } else {
        local_bindings(entry.id).contains_key(&remote.to_string())
    };
    if bound {
        return Err("err.cloudDownloaded".to_string());
    }

    let _prepared = prepare(&window)?;
    let temp = TempDir(std::env::temp_dir().join("mml-cloud-add").join(Uuid::new_v4().to_string()));
    let source = temp.0.join("instance");
    let backups = temp.0.join("backups");
    std::fs::create_dir_all(&source).map_err(|error| error.to_string())?;
    if matches!(
        entry.kind,
        cloud::Kind::Openlist | cloud::Kind::Onedrive | cloud::Kind::Google
    ) {
        storage::download_instance(&entry, &remote.to_string(), &source, &backups).await?;
    } else {
        let server = entry.mml().ok_or_else(|| "err.cloudNoServer".to_string())?;
        let client = client_of(&server)?;
        client
            .download_config(&remote.to_string(), &source, &backups, &Manifest::new())
            .await
            .map_err(|error| error.key.to_string())?;
    }

    let mut obj: InstanceSettingObj =
        serialize_tools::json_from_file(&source.join("game.json"))
            .map_err(|_| "err.cloudMissing".to_string())?;
    obj.uuid = Uuid::new_v4();
    obj.name = name;
    let group = parse_group_id(group);
    let gui = instance_gui(&window, "add");
    let created = tauri::async_runtime::spawn_blocking(move || {
        tauri::async_runtime::block_on(obj.create_instance_in_group(gui, group))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;

    if let Err(error) = finish_instance(&created, remote, entry.id, &source) {
        let uuid = created.read().unwrap().uuid;
        let _ = mml_game::delete_instance(&uuid);
        return Err(error);
    }
    let uuid = created.read().unwrap().uuid.to_string();
    crate::windows::main::emit_instance_change(&app, "add");
    crate::windows::add::notify_instance_added(&app, &uuid);
    crate::windows::main::prepare::start(&app, &uuid);
    Ok(uuid)
}
