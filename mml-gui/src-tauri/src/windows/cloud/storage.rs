//! 存储型云同步的界面适配：解析本地实例目录、调用 [`mml_cloud::storage`]、转成 DTO。
//!
//! 协议本身（网盘目录、整包 zip、差异应用）在 mml-cloud；这里只做实例路径与类型转换。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use uuid::Uuid;

use crate::{
    config::cloud,
    dtos::integration_dto::{
        CloudConfigDto, CloudInstanceDto, CloudRemoteInstanceDto, CloudStatusDto, CloudWorldDto,
    },
    gui_setting,
};
use mml_cloud::storage::SyncStore;

use crate::windows::resource::parse_instance;

fn key(error: mml_cloud::Error) -> String {
    error.text()
}

/// 按服务器条目构建一份网盘实例目录
///
/// 支持三种网盘：OpenList、OneDrive 与 Google Drive。都按"整包放目录"的存储协议同步。
fn store(entry: &cloud::Server, remote: &str) -> Result<SyncStore, String> {
    match entry.kind {
        cloud::Kind::Openlist => {
            let server = entry.openlist().ok_or_else(|| "err.cloudNoServer".to_string())?;
            let client = mml_cloud::openlist::Client::new(server).map_err(key)?;
            Ok(SyncStore::openlist(client, remote))
        }
        cloud::Kind::Onedrive => {
            let account = entry.onedrive().ok_or_else(|| "err.cloudNoServer".to_string())?;
            let client = mml_cloud::onedrive::Client::new(account).map_err(key)?;
            Ok(SyncStore::onedrive(client, remote))
        }
        cloud::Kind::Google => {
            let account = entry.google().ok_or_else(|| "err.cloudNoServer".to_string())?;
            let client = mml_cloud::google::Client::new(account).map_err(key)?;
            Ok(SyncStore::google(client, remote))
        }
        cloud::Kind::Mml => Err("err.cloudNoServer".to_string()),
    }
}

/// 删除整份网盘实例目录
pub(super) async fn delete_instance(
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<(), String> {
    store(entry, &config.remote_uuid)?
        .delete_instance()
        .await
        .map_err(key)
}

/// 上传文件清单
pub(super) async fn put_files(
    _uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    files: &mml_cloud::files::CloudFiles,
) -> Result<(), String> {
    store(entry, &config.remote_uuid)?
        .put_files(files)
        .await
        .map_err(key)
}

/// 读取文件清单
pub(super) async fn read_files(
    _uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<Option<mml_cloud::files::CloudFiles>, String> {
    store(entry, &config.remote_uuid)?
        .read_files()
        .await
        .map_err(key)
}

/// 上传在线信息
pub(super) async fn put_modinfo(
    _uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    bytes: Vec<u8>,
) -> Result<(), String> {
    store(entry, &config.remote_uuid)?
        .put_modinfo(bytes)
        .await
        .map_err(key)
}

/// 读取在线信息
pub(super) async fn read_modinfo(
    _uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<Option<Vec<u8>>, String> {
    store(entry, &config.remote_uuid)?
        .read_modinfo()
        .await
        .map_err(key)
}

/// 上传一个没有在线来源的文件
pub(super) async fn put_stored_file(
    _uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    relative: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    store(entry, &config.remote_uuid)?
        .put_stored_file(relative, bytes)
        .await
        .map_err(key)
}

/// 读取一个已上传的文件
pub(super) async fn read_stored_file(
    _uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    relative: &str,
) -> Result<Option<Vec<u8>>, String> {
    store(entry, &config.remote_uuid)?
        .read_stored_file(relative)
        .await
        .map_err(key)
}

/// 与实例相关的本地目录
struct Dirs {
    /// 实例根目录
    base: PathBuf,
    /// 存档目录
    saves: PathBuf,
    /// 配置下载前的备份目录
    backup_instance: PathBuf,
    /// 存档下载前的备份父目录
    backup_saves: PathBuf,
}

fn dirs(uuid: &str) -> Result<Dirs, String> {
    let instance = parse_instance(uuid)?;
    let game = instance.read().unwrap();
    Ok(Dirs {
        base: game.get_base_path(),
        saves: game.get_saves_path(),
        backup_instance: game.get_backup_path().join("cloud").join("instance"),
        backup_saves: game.get_backup_path().join("cloud"),
    })
}

fn instance_name(uuid: &str) -> Result<String, String> {
    let instance = parse_instance(uuid)?;
    Ok(instance.read().unwrap().name.clone())
}

/// 一个云端实例在本机的绑定
struct LocalBinding {
    /// 本地实例 uuid
    uuid: String,
    /// 本地实例名
    name: String,
}

/// 扫描本机实例的云绑定：云端 UUID → 本地实例
///
/// - `server`: 云服务器 id，只看绑定到这台服务器的实例
///
/// # 返回值
///
/// 云端 UUID 到本地实例的映射；没有绑定的实例不在表里
fn local_bindings(server: Uuid) -> HashMap<String, LocalBinding> {
    let mut bindings = HashMap::new();
    for instance in mml_game::get_instances() {
        let game = instance.read().unwrap();
        let settings = gui_setting::load(&game);
        if settings.cloud.server == Some(server)
            && let Some(remote) = settings.cloud.remote_uuid
        {
            bindings.insert(
                remote.to_string(),
                LocalBinding {
                    uuid: game.uuid.to_string(),
                    name: game.name.clone(),
                },
            );
        }
    }
    bindings
}

/// 云端实例是否已经绑定到本机
///
/// - `entry`: 云服务器条目
/// - `remote`: 云端实例 UUID
///
/// # 返回值
///
/// 本机已有实例绑定到它时返回 true
pub(crate) fn is_downloaded(entry: &cloud::Server, remote: &str) -> bool {
    local_bindings(entry.id).contains_key(remote)
}

/// 读取网盘上这个实例的同步状态
pub(super) async fn status(
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<CloudStatusDto, String> {
    let status = store(entry, &config.remote_uuid)?.status().await.map_err(key)?;
    Ok(CloudStatusDto {
        enabled: status.enabled,
        used: status.used,
        quota: status.quota,
        // 由调用方按实例的运行状态回填，网盘这边拿不到
        running: false,
        instance: match &status.config {
            Some(item) => CloudInstanceDto {
                exists: true,
                time: item.time.clone(),
                size: item.size,
                files: item.files,
            },
            None => CloudInstanceDto {
                exists: false,
                time: String::new(),
                size: 0,
                files: 0,
            },
        },
        worlds: status
            .worlds
            .into_iter()
            .map(|world| CloudWorldDto {
                // 网盘上存档目录名就是云端 uuid
                uuid: world.uuid,
                name: world.name,
                time: world.time,
                files: 0,
                size: world.size,
                backups: 0,
                icon: String::new(),
            })
            .collect(),
    })
}

/// 这个实例是不是按整包上传
///
/// 网盘逐文件太慢时用；选项存在实例根目录的 `cloud_files.json`，重开窗口也还在。
pub(super) fn packed(uuid: &str) -> bool {
    let Ok(instance) = parse_instance(uuid) else {
        return false;
    };
    let base = instance.read().unwrap().get_base_path();
    mml_cloud::selection::FileSelection::read(&base).is_some_and(|item| item.packed)
}

/// 上传实例配置整包
pub(super) async fn upload_config(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<bool, String> {
    let dirs = dirs(uuid)?;
    let paths = mml_cloud::storage::config_paths();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let name = instance_name(uuid)?;
    let store = store(entry, &config.remote_uuid)?;
    if packed(uuid) {
        let changed = store
            .upload_config_packed(&dirs.base, &refs, &name, &|_, _, _| {})
            .await
            .map_err(key)?;
        // 模组与资源包已经在整包里，逐文件模式的清单留着只会让「模组」页显示过期条目
        store.remove_files().await.map_err(key)?;
        return Ok(changed);
    }
    store
        .upload_config(&dirs.base, &refs, &name)
        .await
        .map_err(key)
}

/// 只上传选中的配置路径，未选中的保持云端版本
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `entry`: 云服务器条目
/// - `paths`: 选中的相对路径，来自配置文件列表
///
/// # 返回值
///
/// true 表示有内容变化
pub(super) async fn upload_config_selected(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    paths: &[String],
    progress: &(dyn Fn(u32, u32, &str) + Sync),
) -> Result<bool, String> {
    let dirs = dirs(uuid)?;
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let name = instance_name(uuid)?;
    let store = store(entry, &config.remote_uuid)?;
    if packed(uuid) {
        let changed = store
            .upload_config_packed(&dirs.base, &refs, &name, progress)
            .await
            .map_err(key)?;
        store.remove_files().await.map_err(key)?;
        return Ok(changed);
    }
    // 只传选中的文件：网盘那边会把它们合并进现有配置，未选中的云端文件不动
    store
        .upload_config_selected_with(&dirs.base, &refs, &name, progress)
        .await
        .map_err(key)
}

/// 下载并应用实例配置整包
pub(super) async fn download_config(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<bool, String> {
    let dirs = dirs(uuid)?;
    let (name, dir) = {
        let instance = parse_instance(uuid)?;
        let game = instance.read().unwrap();
        (game.name.clone(), game.dir.clone())
    };
    let changed = store(entry, &config.remote_uuid)?
        .download_config(&dirs.base, &dirs.backup_instance)
        .await
        .map_err(key)?;
    if changed {
        // game.json 也会同步；身份沿用云端会让重启后的分组、选中项与实例锁全部对不上
        mml_cloud::archive::restore_instance_identity(&dirs.base, uuid, &name, &dir)
            .map_err(key)?;
    }
    Ok(changed)
}

/// 把云端实例的配置整包下载到一个空目录
///
/// 添加实例时本机还没有实例目录，不能复用 [`download_config`]。
///
/// - `entry`: 云服务器条目
/// - `remote`: 云端实例 UUID
/// - `root`: 下载目标目录
/// - `backup`: 被覆盖文件的备份父目录
pub(crate) async fn download_instance(
    entry: &cloud::Server,
    remote: &str,
    root: &Path,
    backup: &Path,
) -> Result<(), String> {
    store(entry, remote)?
        .download_config(root, backup)
        .await
        .map_err(key)?;
    Ok(())
}

/// 网盘上按存档名找云端 uuid
///
/// - `entry`: 云服务器条目
/// - `remote`: 云端实例 UUID
/// - `name`: 存档目录名
///
/// # 返回值
///
/// 云端存档 uuid；云端没有这份存档时返回 `err.cloudMissing`
pub(super) async fn find_save(
    entry: &cloud::Server,
    remote: &str,
    name: &str,
) -> Result<String, String> {
    let list = store(entry, remote)?.list_saves().await.map_err(key)?;
    list.into_iter()
        .find(|save| save.name == name)
        .map(|save| save.uuid)
        .ok_or_else(|| "err.cloudMissing".to_string())
}

/// 列出一份存档的历史备份
pub(super) async fn list_backups(
    entry: &cloud::Server,
    remote: &str,
    save: &str,
) -> Result<Vec<mml_cloud::storage::RemoteBackup>, String> {
    store(entry, remote)?
        .list_save_backups(save)
        .await
        .map_err(key)
}

/// 把云端当前版本另存成一份历史备份
pub(super) async fn upload_backup_copy(
    entry: &cloud::Server,
    remote: &str,
    save: &str,
    note: &str,
) -> Result<mml_cloud::storage::RemoteBackup, String> {
    store(entry, remote)?
        .put_save_backup_copy(save, note)
        .await
        .map_err(key)
}

/// 上传一份打好的备份包
pub(super) async fn upload_backup_file(
    entry: &cloud::Server,
    remote: &str,
    save: &str,
    bytes: Vec<u8>,
    note: &str,
) -> Result<mml_cloud::storage::RemoteBackup, String> {
    store(entry, remote)?
        .put_save_backup(save, bytes, note)
        .await
        .map_err(key)
}

/// 取回一份历史备份
pub(super) async fn pull_backup(
    entry: &cloud::Server,
    remote: &str,
    save: &str,
    name: &str,
) -> Result<Vec<u8>, String> {
    store(entry, remote)?
        .pull_save_backup(save, name)
        .await
        .map_err(key)
}

/// 删除一份历史备份
pub(super) async fn delete_backup(
    entry: &cloud::Server,
    remote: &str,
    save: &str,
    name: &str,
) -> Result<(), String> {
    store(entry, remote)?
        .delete_save_backup(save, name)
        .await
        .map_err(key)
}

/// 上传一个存档：首次分配 uuid，整包上传
pub(super) async fn save_upload(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    name: &str,
) -> Result<bool, String> {
    let dirs = dirs(uuid)?;
    let dir = dirs.saves.join(name);
    let meta = mml_cloud::saves::SaveMeta::ensure(&dir, name).map_err(key)?;
    let mut index = mml_cloud::saves::SaveIndex::read(&dirs.base);
    index.bind(&meta.uuid, name);
    index.write(&dirs.base).map_err(key)?;
    let manifest = mml_cloud::archive::scan(&dir).map_err(key)?;
    let bytes = mml_cloud::archive::zip_manifest(&dir, &manifest).map_err(key)?;
    let store = store(entry, &config.remote_uuid)?;
    // 内容一样就不用传，界面提示「无需同步」
    if store.base_matches(&meta.uuid, &bytes).await.map_err(key)? {
        return Ok(false);
    }
    store
        .put_save_base(&meta.uuid, name, bytes)
        .await
        .map_err(key)?;
    Ok(true)
}

/// 下载一个存档：覆盖前在本机留一份压缩包
pub(super) async fn save_download(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    name: &str,
    known: &str,
) -> Result<bool, String> {
    let dirs = dirs(uuid)?;
    let dir = dirs.saves.join(name);
    let meta = mml_cloud::saves::SaveMeta::read(&dir).or_else(|| {
        let index = mml_cloud::saves::SaveIndex::read(&dirs.base);
        index.uuid_of(name).map(|item| mml_cloud::saves::SaveMeta {
            uuid: item.to_string(),
            name: name.to_string(),
        })
    });
    // 本机没传过这份存档时只能靠界面带来的云端 uuid
    let save = match meta {
        Some(meta) => meta,
        None if !known.is_empty() => mml_cloud::saves::SaveMeta {
            uuid: known.to_string(),
            name: name.to_string(),
        },
        None => return Err("err.cloudMissing".into()),
    };
    let bytes = store(entry, &config.remote_uuid)?
        .pull_save_base(&save.uuid)
        .await
        .map_err(key)?;
    let temp = dirs.backup_saves.join(format!("restore-{}.zip", Uuid::new_v4()));
    std::fs::create_dir_all(&dirs.backup_saves).map_err(|error| error.to_string())?;
    std::fs::write(&temp, &bytes).map_err(|error| error.to_string())?;
    mml_cloud::backup::restore_save(&temp, &dir, &dirs.backup_saves).map_err(key)?;
    let _ = std::fs::remove_file(&temp);
    // 记下这份存档的云端身份：下次上传复用它，不会在云端多出一份
    if mml_cloud::saves::SaveMeta::read(&dir).is_none() {
        save.write(&dir).map_err(key)?;
    }
    let mut index = mml_cloud::saves::SaveIndex::read(&dirs.base);
    index.bind(&save.uuid, name);
    index.write(&dirs.base).map_err(key)?;
    Ok(true)
}

/// 删除云端存档
pub(super) async fn save_delete(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    name: &str,
    known: &str,
) -> Result<bool, String> {
    // 本机没传过这份存档时只能靠界面带来的云端 uuid
    let save = if known.is_empty() {
        super::saves::save_uuid(uuid, name)?
    } else {
        known.to_string()
    };
    store(entry, &config.remote_uuid)?
        .delete_save(&save)
        .await
        .map_err(key)?;
    Ok(true)
}
/// 网盘上是否已经有这份实例的目录
pub(super) async fn exists(entry: &cloud::Server, remote: &str) -> Result<bool, String> {
    store(entry, remote)?.exists().await.map_err(key)
}

/// 在网盘上建立这份实例的目录
pub(super) async fn create_instance(
    uuid: &str,
    entry: &cloud::Server,
    remote: &str,
) -> Result<(), String> {
    let name = instance_name(uuid)?;
    store(entry, remote)?.create(&name).await.map_err(key)
}

/// 列出网盘上已有的实例目录
pub(crate) async fn list_instances(
    entry: &cloud::Server,
) -> Result<Vec<CloudRemoteInstanceDto>, String> {
    let store = store(entry, "")?;
    let list = store.list_instances().await.map_err(key)?;
    let bindings = local_bindings(entry.id);
    Ok(list
        .into_iter()
        .map(|item| {
            let local = bindings.get(&item.uuid);
            CloudRemoteInstanceDto {
                uuid: item.uuid,
                name: item.name,
                downloaded: local.is_some(),
                local_uuid: local.map(|value| value.uuid.clone()).unwrap_or_default(),
                local_name: local.map(|value| value.name.clone()).unwrap_or_default(),
            }
        })
        .collect())
}
