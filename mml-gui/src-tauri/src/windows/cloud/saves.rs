//! 存档同步与备份：当前存档走增量，历史版本走 zip。
//!
//! 本地存档保留原目录名，云端按 cloud_save.json 里的 uuid 归档。

use super::{
    links::{client, is_storage, normalize, server_entry},
    ops::begin_op,
    storage as cloud_storage,
};
use crate::{
    config::cloud,
    dtos::integration_dto::{CloudBackupDto, CloudConfigDto},
    err_keys,
    windows::{main::launch_gate, resource::parse_instance},
    windows_manager::instance_task,
};
use mml_cloud::archive;
use uuid::Uuid;

/// 解析备份命令用的存档 uuid：界面给的提示 → 本机身份 → 云端列表按名字
///
/// - `client`: 云同步客户端
/// - `remote`: 云端实例 uuid
/// - `uuid`: 本地实例 uuid
/// - `name`: 存档目录名
/// - `hint`: 界面带来的云端存档 uuid，可能为空
///
/// # 返回值
///
/// 云端存档 uuid；找不到时返回 `err.cloudMissing`
async fn resolve_save_hint(
    client: &mml_cloud::client::Client,
    remote: &str,
    uuid: &str,
    name: &str,
    hint: &str,
) -> Result<String, String> {
    let hint = hint.trim();
    if !hint.is_empty() {
        return Ok(hint.to_string());
    }
    if let Ok(save) = save_uuid(uuid, name) {
        return Ok(save);
    }
    let worlds = client
        .worlds(remote)
        .await
        .map_err(|error| error.text())?;
    worlds
        .into_iter()
        .find(|world| world.name == name && !world.uuid.is_empty())
        .map(|world| world.uuid)
        .ok_or_else(|| "err.cloudMissing".to_string())
}

/// 解析网盘上这份存档的 uuid：界面给的点名 → 本机身份 → 云端列表按名字
///
/// - `uuid`: 本地实例 uuid
/// - `name`: 存档目录名
/// - `hint`: 界面带来的云端存档 uuid，可能为空
/// - `entry`: 云服务器条目
/// - `remote`: 云端实例 uuid
///
/// # 返回值
///
/// 云端存档 uuid；找不到时返回 `err.cloudMissing`
async fn resolve_storage_save(
    uuid: &str,
    name: &str,
    hint: &str,
    entry: &cloud::Server,
    remote: &str,
) -> Result<String, String> {
    let hint = hint.trim();
    if !hint.is_empty() {
        return Ok(hint.to_string());
    }
    if let Ok(save) = save_uuid(uuid, name) {
        return Ok(save);
    }
    cloud_storage::find_save(entry, remote, name).await
}

/// 解析一份存档的云端 uuid
///
/// 顺序：界面带过来的 uuid → 本机存档身份（目录里的 cloud_save.json 与实例索引）
/// → 云端列表按名字匹配（本机没下载过的存档只能走这条）。
///
/// - `client`: 云同步客户端
/// - `remote`: 云端实例 uuid
/// - `name`: 存档目录名
/// - `known`: 界面上的云端 uuid，可能为空
/// - `dir`: 本地存档目录
/// - `base`: 实例根目录
///
/// # 返回值
///
/// 云端存档 uuid；三处都找不到时返回 `err.cloudMissing`
async fn resolve_save(
    client: &mml_cloud::client::Client,
    remote: &str,
    name: &str,
    known: &str,
    dir: &std::path::Path,
    base: &std::path::Path,
) -> Result<String, String> {
    if !known.is_empty() {
        return Ok(known.to_string());
    }
    if let Some(meta) = mml_cloud::saves::SaveMeta::read(dir) {
        return Ok(meta.uuid);
    }
    if let Some(uuid) = mml_cloud::saves::SaveIndex::read(base).uuid_of(name) {
        return Ok(uuid.to_string());
    }
    let worlds = client
        .worlds(remote)
        .await
        .map_err(|error| error.text())?;
    worlds
        .into_iter()
        .find(|world| world.name == name && !world.uuid.is_empty())
        .map(|world| world.uuid)
        .ok_or_else(|| "err.cloudMissing".to_string())
}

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
    save: String,
) -> Result<bool, String> {
    let config = normalize(config)?;
    if !matches!(direction.as_str(), "upload" | "download" | "delete") {
        return Err("err.cloudProtocol".into());
    }
    // 界面给的云端存档 uuid：本机没绑定过这份存档时只能靠它定位
    let known = save.trim().to_string();
    mml_cloud::archive::validate_name(&name).map_err(|error| error.text())?;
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
                    "download" => {
                        cloud_storage::save_download(&uuid, &config, &entry, &name, &known).await
                    }
                    _ => cloud_storage::save_delete(&uuid, &config, &entry, &name, &known).await,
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
    let (dir, base) = {
        let game = instance.read().unwrap();
        (game.get_saves_path().join(&name), game.get_base_path())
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
                        // 首次上传分配 uuid，之后一直复用它；界面带来了云端那份的 uuid 就沿用
                        let mut meta = mml_cloud::saves::SaveMeta::ensure(&dir, &name)
                            .map_err(|error| error.text())?;
                        if !known.is_empty() && meta.uuid != known {
                            meta.uuid = known.clone();
                            meta.write(&dir).map_err(|error| error.text())?;
                        }
                        let mut index = mml_cloud::saves::SaveIndex::read(&base);
                        index.bind(&meta.uuid, &name);
                        index.write(&base).map_err(|error| error.text())?;
                        // 大存档按包分批：第一包重建云端副本，其余追加增量
                        let changed = client
                            .upload_save(&config.remote_uuid, &meta.uuid, &name, &dir)
                            .await
                            .map_err(|error| error.text())?;
                        Ok(changed)
                    }
                    "download" => {
                        // 本机没下载过这份存档时，云端 uuid 只能问服务器
                        let save = resolve_save(&client, &config.remote_uuid, &name, &known, &dir, &base)
                            .await?;
                        // 大存档按文件清单逐个取，只下载变化的文件
                        let changed = client
                            .download_save(&config.remote_uuid, &save, &dir)
                            .await
                            .map_err(|error| error.text())?;
                        Ok(changed)
                    }
                    _ => {
                        // 删云端不需要本地目录：uuid 找不到时问服务器
                        let save = resolve_save(&client, &config.remote_uuid, &name, &known, &dir, &base)
                            .await?;
                        client
                            .delete_save(&config.remote_uuid, &save)
                            .await
                            .map_err(|error| error.text())?;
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
    save: String,
) -> Result<Vec<CloudBackupDto>, String> {
    parse_instance(&uuid)?;
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.text())?;
    let entry = server_entry(&config)?;
    if is_storage(&entry) {
        let save = resolve_storage_save(&uuid, &name, &save, &entry, &config.remote_uuid).await?;
        let op = begin_op();
        let token = op.token();
        let request = cloud_storage::list_backups(&entry, &config.remote_uuid, &save);
        return tokio::select! {
            _ = token.cancelled() => Err(err_keys::CANCELLED.into()),
            result = request => result.map(|list| list.into_iter().map(backup_dto).collect()),
        };
    }
    let client = client(&config)?;
    let save = resolve_save_hint(&client, &config.remote_uuid, &uuid, &name, &save).await?;
    let op = begin_op();
    let token = op.token();
    let request = client.save_backups(&config.remote_uuid, &save);
    tokio::select! {
        _ = token.cancelled() => Err(err_keys::CANCELLED.into()),
        result = request => result
            .map(|list| {
                list.into_iter()
                    .map(|backup| CloudBackupDto {
                        id: backup.name,
                        time: backup.time,
                        note: backup.note,
                        size: backup.size,
                        files: 0,
                        icon: String::new(),
                    })
                    .collect()
            })
            .map_err(|error| error.text()),
    }
}

/// 网盘的备份条目转成界面用的结构
fn backup_dto(backup: mml_cloud::storage::RemoteBackup) -> CloudBackupDto {
    CloudBackupDto {
        id: backup.name,
        time: backup.time,
        note: backup.note,
        size: backup.size,
        files: 0,
        icon: String::new(),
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
    archive::validate_name(&name).map_err(|error| error.text())?;
    let entry = server_entry(&config)?;
    let op = begin_op();
    let cancel = op.token();
    if is_storage(&entry) {
        // 网盘没有"服务端另存"：把云端当前那份读出来再写一份到备份目录。
        // 本机可能从没下载过这份存档，uuid 只能按名字去云端列表找
        let save = match save_uuid(&uuid, &name) {
            Ok(save) => save,
            Err(_) => cloud_storage::find_save(&entry, &config.remote_uuid, &name).await?,
        };
        return tokio::select! {
            _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
            result = cloud_storage::upload_backup_copy(&entry, &config.remote_uuid, &save, &note) =>
                result.map(backup_dto),
        };
    }
    let save = save_uuid(&uuid, &name)?;
    let client = client(&config)?;
    tokio::select! {
        _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
        result = client.put_save_backup(&config.remote_uuid, &save, &name, &note) => result
            .map(|backup| CloudBackupDto {
                id: backup.name,
                time: backup.time,
                note,
                size: backup.size,
                files: 0,
                icon: String::new(),
            })
            .map_err(|error| error.text()),
    }
}

/// 把本地存档打包成一份历史备份直接上传。
///
/// 云端还没有这份存档时先按本地目录分配存档 UUID 并把记录建出来，
/// 所以「上传备份」不需要先上传存档本身。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `name`: 存档目录名
/// - `note`: 备份备注，空串表示不写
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
    note: String,
) -> Result<CloudBackupDto, String> {
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.text())?;
    let entry = server_entry(&config)?;
    let storage = is_storage(&entry);
    let (dir, base) = {
        let instance = parse_instance(&uuid)?;
        let game = instance.read().unwrap();
        (game.get_saves_path().join(&name), game.get_base_path())
    };
    if !dir.is_dir() {
        return Err("err.cloudMissing".into());
    }
    // 运行中不许打包：游戏还在往 region 里写，打出来的备份可能是半截的
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    if mml_game::is_running(&id) {
        return Err(err_keys::INSTANCE_RUNNING.to_string());
    }
    let task = instance_task::begin(&uuid)?;
    let client = if storage { None } else { Some(client(&config)?) };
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
                .map_err(|error| error.text())?;
            let mut index = mml_cloud::saves::SaveIndex::read(&base);
            index.bind(&meta.uuid, &name);
            index.write(&base).map_err(|error| error.text())?;
            let manifest = archive::scan(&dir).map_err(|error| error.text())?;
            if manifest.is_empty() {
                return Err("err.cloudMissing".to_string());
            }
            // 大存档的包先落盘再流式上传，整份不进内存
            let temp = std::env::temp_dir().join(format!("mml-backup-{}.zip", Uuid::new_v4()));
            let result = async {
                archive::zip_manifest_to(&dir, &manifest, &temp)
                    .map_err(|error| error.text())?;
                let Some(client) = &client else {
                    // 网盘：没有服务端另存，本地这份打好的包直接传上去
                    let bytes = std::fs::read(&temp).map_err(|error| error.to_string())?;
                    return tokio::select! {
                        _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                        result = cloud_storage::upload_backup_file(
                            &entry, &remote, &meta.uuid, bytes, &note,
                        ) => result.map(backup_dto),
                    };
                };
                tokio::select! {
                    _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                    result = client.put_save_backup_file(&remote, &meta.uuid, &name, &temp, &note) => result
                        .map(|backup| CloudBackupDto {
                            id: backup.name,
                            time: backup.time,
                            note: note.clone(),
                            size: backup.size,
                            files: 0,
                            icon: String::new(),
                        })
                        .map_err(|error| error.text()),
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
    save: String,
) -> Result<(), String> {
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.text())?;
    let task = instance_task::begin(&uuid)?;
    let sync_id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(sync_id)?;
    let entry = server_entry(&config)?;
    let client = if is_storage(&entry) {
        None
    } else {
        Some(client(&config)?)
    };
    let save = match &client {
        Some(client) => {
            resolve_save_hint(client, &config.remote_uuid, &uuid, &name, &save).await?
        }
        None => resolve_storage_save(&uuid, &name, &save, &entry, &config.remote_uuid).await?,
    };
    let (root, backups) = save_dirs(&uuid, &name)?;
    let op = begin_op();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let temp = std::env::temp_dir().join(format!("mml-backup-{}.zip", Uuid::new_v4()));
            let request = async {
                // 覆盖前先在本机留一份压缩包
                if root.is_dir() {
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|item| item.as_millis() as u64)
                        .unwrap_or(0);
                    let target = mml_cloud::backup::backup_path(&backups, &save, stamp);
                    mml_cloud::backup::archive_save(&root, &target)
                        .map_err(|error| error.text())?;
                }
                // 备份包可能有几个 GB：流式落盘再按文件还原
                if let Some(client) = &client {
                    client
                        .pull_save_backup_to(&config.remote_uuid, &save, &id, &temp)
                        .await
                        .map_err(|error| error.text())?;
                } else {
                    let bytes =
                        cloud_storage::pull_backup(&entry, &config.remote_uuid, &save, &id).await?;
                    std::fs::write(&temp, bytes).map_err(|error| error.to_string())?;
                }
                mml_cloud::backup::restore_save(&temp, &root, &backups)
                    .map_err(|error| error.text())
            };
            let result = tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result,
            };
            let _ = std::fs::remove_file(&temp);
            result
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
    save: String,
) -> Result<(), String> {
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.text())?;
    let entry = server_entry(&config)?;
    let op = begin_op();
    let token = op.token();
    if is_storage(&entry) {
        let save = resolve_storage_save(&uuid, &name, &save, &entry, &config.remote_uuid).await?;
        return tokio::select! {
            _ = token.cancelled() => Err(err_keys::CANCELLED.into()),
            result = cloud_storage::delete_backup(&entry, &config.remote_uuid, &save, &id) => result,
        };
    }
    let client = client(&config)?;
    let save = resolve_save_hint(&client, &config.remote_uuid, &uuid, &name, &save).await?;
    tokio::select! {
        _ = token.cancelled() => Err(err_keys::CANCELLED.into()),
        result = client.delete_save_backup(&config.remote_uuid, &save, &id) =>
            result.map_err(|error| error.text()),
    }
}

