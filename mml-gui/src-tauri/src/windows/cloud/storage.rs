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
/// 支持两种网盘：OpenList 与 OneDrive。两者都按"整包放目录"的存储协议同步。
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
                // 网盘后端按目录名定位，没有单独的云端 uuid
                uuid: String::new(),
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
    store(entry, &config.remote_uuid)?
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
) -> Result<bool, String> {
    let dirs = dirs(uuid)?;
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let name = instance_name(uuid)?;
    // 只传选中的文件：网盘那边会把它们合并进现有 config.zip，未选中的云端文件不动
    store(entry, &config.remote_uuid)?
        .upload_config_selected(&dirs.base, &refs, &name)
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
    store(entry, &config.remote_uuid)?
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
    let save = meta.ok_or_else(|| "err.cloudMissing".to_string())?;
    let bytes = store(entry, &config.remote_uuid)?
        .pull_save_base(&save.uuid)
        .await
        .map_err(key)?;
    if dir.is_dir() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|item| item.as_millis() as u64)
            .unwrap_or(0);
        let target = mml_cloud::backup::backup_path(&dirs.backup_saves, &save.uuid, stamp);
        mml_cloud::backup::archive_save(&dir, &target).map_err(key)?;
    }
    let temp = dirs.backup_saves.join(format!("restore-{}.zip", Uuid::new_v4()));
    std::fs::create_dir_all(&dirs.backup_saves).map_err(|error| error.to_string())?;
    std::fs::write(&temp, &bytes).map_err(|error| error.to_string())?;
    mml_cloud::backup::restore_save(&temp, &dir, &dirs.backup_saves).map_err(key)?;
    let _ = std::fs::remove_file(&temp);
    Ok(true)
}

/// 删除云端存档
pub(super) async fn save_delete(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    name: &str,
) -> Result<bool, String> {
    let save = super::saves::save_uuid(uuid, name)?;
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
