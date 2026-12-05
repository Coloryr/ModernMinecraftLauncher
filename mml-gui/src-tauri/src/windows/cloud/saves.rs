//! 存档同步与备份：当前存档走增量，历史版本走 zip。
//!
//! 本地存档保留原目录名，云端按 cloud_save.json 里的 uuid 归档。

use super::{
    links::{client, icon_url, is_storage, normalize, server_entry},
    ops::begin_op,
    storage as cloud_storage,
};
use crate::{
    dtos::integration_dto::{CloudBackupDto, CloudConfigDto},
    err_keys,
    windows::{instance_task, main::launch_gate, resource::parse_instance},
};
use mml_cloud::archive;
use uuid::Uuid;

/// 按存档目录名找它的云端 uuid
pub(super) fn save_uuid(uuid: &str, name: &str) -> Result<String, String> {
    let instance = parse_instance(uuid)?;
    let game = instance.read().unwrap();
    let dir = game.get_saves_path().join(name);
    if let Some(meta) = mml_cloud::saves::SaveMeta::read(&dir) {
        return Ok(meta.uuid);
    }
    let index = mml_cloud::saves::SaveIndex::read(&game.get_base_path());
    index
        .uuid_of(name)
        .map(str::to_string)
        .ok_or_else(|| "err.cloudMissing".to_string())
}

/// 取本地存档目录与下载前备份目录。
fn save_dirs(uuid: &str, name: &str) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let instance = parse_instance(uuid)?;
    let game = instance.read().unwrap();
    Ok((
        game.get_saves_path().join(name),
        game.get_backup_path().join("cloud").join(name),
    ))
}

/// 同步或删除一个云端存档，磁盘操作在阻塞线程完成。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `name`: saves 下的纯目录名
/// - `direction`: upload、download 或 delete
///
/// # 返回值
///
/// 是否有内容变化；下载覆盖前自动保留旧目录。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_transfer(
    uuid: String,
    config: CloudConfigDto,
    name: String,
    direction: String,
) -> Result<bool, String> {
    let config = normalize(config)?;
    if !matches!(direction.as_str(), "upload" | "download" | "delete") {
        return Err("err.cloudProtocol".into());
    }
    mml_cloud::archive::validate_name(&name).map_err(|error| error.key.to_string())?;
    let entry = server_entry(&config)?;
    if is_storage(&entry) {
        let task = instance_task::begin(&uuid)?;
        let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
        let sync = launch_gate::begin_sync(id)?;
        let op = begin_op();
        let cancel = op.token();
        let result = tokio::select! {
            _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
            result = async {
                match direction.as_str() {
                    "upload" => cloud_storage::save_upload(&uuid, &config, &entry, &name).await,
                    "download" => cloud_storage::save_download(&uuid, &config, &entry, &name).await,
                    _ => cloud_storage::save_delete(&uuid, &config, &entry, &name).await,
                }
            } => result,
        };
        drop((task, sync, op));
        return result;
    }
    let task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(id)?;
    let instance = parse_instance(&uuid)?;
    let (dir, base, backup_root) = {
        let game = instance.read().unwrap();
        (
            game.get_saves_path().join(&name),
            game.get_base_path(),
            game.get_backup_path(),
        )
    };
    let client = client(&config)?;
    let op = begin_op();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    tauri::async_runtime::spawn_blocking(move || {
        // 取消只打断网络等待，磁盘提交结束后才释放实例预约。
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request = async {
                match direction.as_str() {
                    "upload" => {
                        // 首次上传分配 uuid，之后一直复用它
                        let meta = mml_cloud::saves::SaveMeta::ensure(&dir, &name)
                            .map_err(|error| error.key.to_string())?;
                        let mut index = mml_cloud::saves::SaveIndex::read(&base);
                        index.bind(&meta.uuid, &name);
                        index.write(&base).map_err(|error| error.key.to_string())?;
                        // 大存档按包分批：第一包重建云端副本，其余追加增量
                        let changed = client
                            .upload_save(&config.remote_uuid, &meta.uuid, &name, &dir)
                            .await
                            .map_err(|error| error.key.to_string())?;
                        Ok(changed)
                    }
                    "download" => {
                        let meta = mml_cloud::saves::SaveMeta::read(&dir)
                            .or_else(|| {
                                let index = mml_cloud::saves::SaveIndex::read(&base);
                                index.uuid_of(&name).map(|uuid| mml_cloud::saves::SaveMeta {
                                    uuid: uuid.to_string(),
                                    name: name.clone(),
                                })
                            })
                            .ok_or_else(|| "err.cloudMissing".to_string())?;
                        // 覆盖前先在本机留一份压缩包，压缩包直接落盘，不占内存
                        if dir.is_dir() {
                            let stamp = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|item| item.as_millis() as u64)
                                .unwrap_or(0);
                            let target =
                                mml_cloud::backup::backup_path(&backup_root, &meta.uuid, stamp);
                            mml_cloud::backup::archive_save(&dir, &target)
                                .map_err(|error| error.key.to_string())?;
                        }
                        // 大存档按文件清单逐个取，只下载变化的文件
                        let changed = client
                            .download_save(&config.remote_uuid, &meta.uuid, &dir)
                            .await
                            .map_err(|error| error.key.to_string())?;
                        Ok(changed)
                    }
                    _ => {
                        let meta = mml_cloud::saves::SaveMeta::read(&dir)
                            .ok_or_else(|| "err.cloudMissing".to_string())?;
                        client
                            .delete_save(&config.remote_uuid, &meta.uuid)
                            .await
                            .map_err(|error| error.key.to_string())?;
                        Ok(true)
                    }
                }
            };
            tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result,
            }
        })
    })
    .await
    .map_err(|_| "err.cloudIo".to_string())?
}

/// 列出某个云端存档的完整备份。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `name`: 存档目录名
///
/// # 返回值
///
/// 按上传时间倒序的备份。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_list_backups(
    uuid: String,
    config: CloudConfigDto,
    name: String,
) -> Result<Vec<CloudBackupDto>, String> {
    parse_instance(&uuid)?;
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.key.to_string())?;
    let client = client(&config)?;
    let op = begin_op();
    let token = op.token();
    let request = client.world_backups(&config.remote_uuid, &name);
    tokio::select! {
        _ = token.cancelled() => Err(err_keys::CANCELLED.into()),
        result = request => result
            .map(|list| {
                list.into_iter()
                    .map(|backup| CloudBackupDto {
                        id: backup.id,
                        time: backup.time,
                        note: backup.note,
                        size: backup.size,
                        files: backup.files,
                        icon: icon_url(&backup.icon),
                    })
                    .collect()
            })
            .map_err(|error| error.key.to_string()),
    }
}

/// 把本地存档当前内容作为一份完整备份上传。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `name`: 存档目录名
/// - `note`: 用户备注，空串表示不写
///
/// # 返回值
///
/// 服务端生成的备份元数据。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_upload_backup(
    uuid: String,
    config: CloudConfigDto,
    name: String,
    note: String,
) -> Result<CloudBackupDto, String> {
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.key.to_string())?;
    let save = save_uuid(&uuid, &name)?;
    let client = client(&config)?;
    let op = begin_op();
    let cancel = op.token();
    tokio::select! {
        _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
        result = client.put_save_backup(&config.remote_uuid, &save) => result
            .map(|backup| CloudBackupDto {
                id: backup.name,
                time: String::new(),
                note,
                size: backup.size,
                files: 0,
                icon: String::new(),
            })
            .map_err(|error| error.key.to_string()),
    }
}

/// 把本地存档打包成一份历史备份直接上传。
///
/// 与 [`resource_cloud_upload_backup`] 的区别：那个是让服务端把**云端当前副本**另存一份，
/// 这个是把**本地目录**打包传上去，云端当前存档不受影响，只多一份历史备份。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `name`: 存档目录名
///
/// # 返回值
///
/// 服务端生成的备份元数据
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_upload_local_backup(
    uuid: String,
    config: CloudConfigDto,
    name: String,
) -> Result<CloudBackupDto, String> {
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.key.to_string())?;
    let entry = server_entry(&config)?;
    if is_storage(&entry) {
        // 网盘没有历史备份这套（备份按存档 uuid 归档），只走 MML 服务端
        return Err("err.cloudProtocol".into());
    }
    let (dir, base) = {
        let instance = parse_instance(&uuid)?;
        let game = instance.read().unwrap();
        (game.get_saves_path().join(&name), game.get_base_path())
    };
    if !dir.is_dir() {
        return Err("err.cloudMissing".into());
    }
    let task = instance_task::begin(&uuid)?;
    let client = client(&config)?;
    let remote = config.remote_uuid.clone();
    let op = begin_op();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    // 打包要整份读盘，放阻塞线程；取消只打断网络等待
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _op) = (task, op);
        runtime.block_on(async move {
            // 没上传过存档的本地目录先分配一个云端 uuid，之后上传存档会复用它
            let meta = mml_cloud::saves::SaveMeta::ensure(&dir, &name)
                .map_err(|error| error.key.to_string())?;
            let mut index = mml_cloud::saves::SaveIndex::read(&base);
            index.bind(&meta.uuid, &name);
            index.write(&base).map_err(|error| error.key.to_string())?;
            let manifest = archive::scan(&dir).map_err(|error| error.key.to_string())?;
            if manifest.is_empty() {
                return Err("err.cloudMissing".to_string());
            }
            // 大存档的包先落盘再流式上传，整份不进内存
            let temp = std::env::temp_dir().join(format!("mml-backup-{}.zip", Uuid::new_v4()));
            let result = async {
                archive::zip_manifest_to(&dir, &manifest, &temp)
                    .map_err(|error| error.key.to_string())?;
                tokio::select! {
                    _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                    result = client.put_save_backup_file(&remote, &meta.uuid, &temp) => result
                        .map(|backup| CloudBackupDto {
                            id: backup.name,
                            time: String::new(),
                            note: String::new(),
                            size: backup.size,
                            files: 0,
                            icon: String::new(),
                        })
                        .map_err(|error| error.key.to_string()),
                }
            }
            .await;
            let _ = std::fs::remove_file(&temp);
            result
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// 下载一份云端备份并还原到本地存档目录。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `name`: 存档目录名
/// - `id`: 备份 id
///
/// # 返回值
///
/// 还原成功时返回空结果；旧文件保留在下载前备份目录。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_download_backup(
    uuid: String,
    config: CloudConfigDto,
    name: String,
    id: String,
) -> Result<(), String> {
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.key.to_string())?;
    let task = instance_task::begin(&uuid)?;
    let sync_id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(sync_id)?;
    let (root, backups) = save_dirs(&uuid, &name)?;
    let client = client(&config)?;
    let op = begin_op();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request =
                client.download_world_backup(&config.remote_uuid, &name, &id, &root, &backups);
            tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result.map_err(|error| error.key.to_string()),
            }
        })
    })
    .await
    .map_err(|_| "err.cloudIo".to_string())?
}

/// 删除一份云端备份。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `name`: 存档目录名
/// - `id`: 备份 id
///
/// # 返回值
///
/// 删除成功时返回空结果。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_delete_backup(
    uuid: String,
    config: CloudConfigDto,
    name: String,
    id: String,
) -> Result<(), String> {
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.key.to_string())?;
    parse_instance(&uuid)?;
    let client = client(&config)?;
    let op = begin_op();
    let token = op.token();
    tokio::select! {
        _ = token.cancelled() => Err(err_keys::CANCELLED.into()),
        result = client.delete_world_backup(&config.remote_uuid, &name, &id) =>
            result.map_err(|error| error.key.to_string()),
    }
}

/// 打开云下载前保留的本地存档备份目录。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 目录可访问时打开资源管理器。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub fn resource_cloud_open_backups(uuid: String) -> Result<(), String> {
    let instance = parse_instance(&uuid)?;
    let path = instance.read().unwrap().get_backup_path().join("cloud");
    std::fs::create_dir_all(&path).map_err(|_| "err.cloudIo".to_string())?;
    mml_sys::open_helper::open_dir(&path);
    Ok(())
}
