//! 每个客户端单独存储；差异更新在副本验证并检查配额后提交。

use crate::Config;
use axum::http::HeaderMap;
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use mml_cloud::{Error, Manifest, Result, World, archive, revision, sha1};
use mml_names::i18_items::error_type::{ErrorType, FileSystemErrorData};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Once,
};
use uuid::Uuid;

/// HTTP 响应内容。
pub(super) enum Reply {
    /// ColorMC JSON 返回值。
    Json(Value),
    /// 成功下载时的 ZIP。
    Zip(Vec<u8>),
    /// 原样返回的字节；模组 / 资源包单文件用。
    Bytes(Vec<u8>),
}

/// 一个存档的持久化元数据。
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct SaveInfo {
    /// 存档显示名
    name: String,
    /// 覆盖过多少次，1 表示只有当前这份
    revision: u32,
    /// 最近更新时间，UTC
    time: String,
}

/// 一个实例的持久化元数据。
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Instance {
    /// 是否开放同步。
    enabled: bool,
    /// 显示名。
    name: String,
    /// 最近配置上传时间。
    time: String,
}

/// 实例配置快照的元数据。
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct ConfigMeta {
    /// 最近上传时间，UTC。
    time: String,
    /// 文件清单，供差异同步与修订号使用。
    files: Manifest,
}

/// 一份存档备份的元数据。
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct BackupMeta {
    /// 上传时间，UTC。
    time: String,
    /// 用户备注。
    note: String,
    /// 文件清单。
    files: Manifest,
}

/// 已绑定私有数据目录的存储。
pub(super) struct Store {
    /// 数据根目录。
    root: PathBuf,
    /// 阻止两个进程同时写同一数据目录。
    _lock: File,
    /// 各账号目录已用字节：每个请求都扫一遍全盘太慢，按写入增量维护
    usage: std::collections::HashMap<String, u64>,
}

/// 旧副本仍待恢复时保留事务目录。
struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        if self.0.join("transaction.json").exists() && self.0.join("old").exists() {
            return;
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 替换提交前写入的恢复标记。
#[derive(Serialize, Deserialize)]
struct Transaction {
    /// 相对数据根目录的目标路径。
    target: String,
}

fn remove(path: &Path) -> Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)?;
    } else if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn header(headers: &HeaderMap, key: &str) -> Result<String> {
    Ok(headers
        .get(key)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| Error::new("err.cloudProtocol"))?
        .to_string())
}

/// 读取百分号编码的文本请求头，缺省值按空串处理。
fn text(headers: &HeaderMap, key: &str) -> Result<String> {
    let Some(value) = headers.get(key).and_then(|v| v.to_str().ok()) else {
        return Ok(String::new());
    };
    let encoded = format!("{key}={value}");
    Ok(url::form_urlencoded::parse(encoded.as_bytes())
        .next()
        .map(|v| v.1.to_string())
        .unwrap_or_default())
}

fn name(headers: &HeaderMap) -> Result<String> {
    let decoded = text(headers, "name")?;
    archive::validate_name(&decoded)?;
    Ok(decoded)
}

/// 读取存档图标：存档根目录的 icon.png，超过 1 MiB 就不带。
fn icon(files: &Path) -> Result<String> {
    let path = files.join("icon.png");
    if path.metadata().is_ok_and(|meta| meta.len() <= 1024 * 1024) {
        return Ok(STANDARD.encode(fs::read(path)?));
    }
    Ok(String::new())
}

fn load<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T> {
    if !path.try_exists()? && path.with_extension("json.old").exists() {
        fs::rename(path.with_extension("json.old"), path)?;
    }
    if !path.try_exists()? {
        return Ok(T::default());
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    let staging = path.with_extension("json.new");
    fs::write(&staging, bytes)?;
    let backup = path.with_extension("json.old");
    if backup.exists() {
        fs::remove_file(&backup)?;
    }
    if path.exists() {
        fs::rename(path, &backup)?;
    }
    if let Err(err) = fs::rename(&staging, path) {
        if backup.exists() {
            fs::rename(&backup, path)?;
        }
        return Err(err.into());
    }
    if backup.exists() {
        fs::remove_file(backup)?;
    }
    Ok(())
}

impl Store {
    pub(super) fn new(root: &Path) -> Result<Self> {
        fs::create_dir_all(root)?;
        archive::disk_usage(root)?;
        let lock = File::options()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(root.join(".lock"))?;
        lock.try_lock().map_err(|_| Error::new("err.cloudBusy"))?;
        fs::create_dir_all(root.join("accounts"))?;
        fs::create_dir_all(root.join("staging"))?;
        let store = Self {
            root: root.to_path_buf(),
            _lock: lock,
            usage: std::collections::HashMap::new(),
        };
        store.recover()?;
        store.migrate_configs();
        Ok(store)
    }

    /// 把旧版单文件 config.zip 迁成可做差异更新的目录。
    ///
    /// 迁移失败时保留原压缩包，下一次启动再试，不影响其它实例。
    fn migrate_configs(&self) {
        let Ok(accounts) = fs::read_dir(self.root.join("accounts")) else {
            return;
        };
        for account in accounts.flatten() {
            if !account.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let Ok(instances) = fs::read_dir(account.path()) else {
                continue;
            };
            for instance in instances.flatten() {
                if !instance.file_type().is_ok_and(|kind| kind.is_dir())
                    || Uuid::parse_str(&instance.file_name().to_string_lossy()).is_err()
                {
                    continue;
                }
                let zip = instance.path().join("config.zip");
                if !zip.is_file() {
                    continue;
                }
                let dir = instance.path().join("config");
                let files = dir.join("files");
                let migrated = (|| -> Result<()> {
                    fs::create_dir_all(&files)?;
                    let bytes = fs::read(&zip)?;
                    archive::apply(&files, &bytes, &instance.path().join("migrate-backup"))?;
                    let meta = ConfigMeta {
                        time: Utc::now().to_rfc3339(),
                        files: archive::scan(&files)?,
                    };
                    fs::write(dir.join("config.json"), serde_json::to_vec(&meta)?)?;
                    Ok(())
                })();
                if migrated.is_ok() {
                    let _ = fs::remove_file(zip);
                }
            }
        }
    }

    fn recover(&self) -> Result<()> {
        for entry in fs::read_dir(self.root.join("staging"))? {
            let path = entry?.path();
            // 已隔离的坏事务不再重试，避免每次启动都失败一次
            if path.extension().and_then(|ext| ext.to_str()) == Some("broken") {
                continue;
            }
            let error = match self.recover_staging(&path) {
                Ok(()) => continue,
                Err(error) => error,
            };
            // 单个坏事务不能拖垮整个服务：改名隔离并保留旧副本，继续恢复其它目录
            let broken = path.with_extension("broken");
            let kept = match fs::rename(&path, &broken) {
                Ok(()) => broken,
                Err(_) => path,
            };
            Self::log_recovery(&self.root, &kept, &error);
        }
        Self::recover_metadata(&self.root.join("accounts"))?;
        Ok(())
    }

    /// 恢复一个事务目录：先把旧副本放回目标，再清理目录。
    fn recover_staging(&self, path: &Path) -> Result<()> {
        if path.join("transaction.json").exists() {
            let transaction: Transaction =
                serde_json::from_slice(&fs::read(path.join("transaction.json"))?)?;
            let relative = Self::transaction_path(&transaction.target)?;
            let target = self.root.join(relative);
            let old = path.join("old");
            if !target.exists() && old.exists() {
                fs::rename(&old, &target)?;
            }
        }
        remove(path)?;
        Ok(())
    }

    /// 恢复失败时写日志；服务端没有启动日志系统，这里按需初始化一次。
    fn log_recovery(root: &Path, path: &Path, error: &Error) {
        static LOG: Once = Once::new();
        LOG.call_once(|| {
            let dir = root.join("logs");
            let _ = fs::create_dir_all(&dir);
            // 日志起不来也要继续恢复，不能因为记日志失败再挂一次
            let _ = mml_log::start(dir);
        });
        let detail = if error.detail.is_empty() {
            error.key.to_string()
        } else {
            error.detail.clone()
        };
        mml_log::error_type(ErrorType::FileSystemError(FileSystemErrorData {
            path: path.to_path_buf(),
            error: detail,
        }));
    }

    fn transaction_path(value: &str) -> Result<PathBuf> {
        let relative = archive::relative_path(value)?;
        let parts: Vec<_> = value.split('/').collect();
        let digest = |s: &str| s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit());
        let allowed = match parts.len() {
            4 => parts[3] == "config" || parts[3] == "config.zip",
            5 => parts[3] == "worlds" && digest(parts[4]),
            6 => parts[3] == "backups" && digest(parts[4]) && Uuid::parse_str(parts[5]).is_ok(),
            7 => {
                parts[3] == "worlds"
                    && digest(parts[4])
                    && parts[5] == "backups"
                    && Uuid::parse_str(parts[6]).is_ok()
            }
            _ => false,
        };
        if parts.len() < 4
            || parts[0] != "accounts"
            || !digest(parts[1])
            || Uuid::parse_str(parts[2]).is_err()
            || !allowed
        {
            return Err(Error::new("err.cloudPath"));
        }
        Ok(relative)
    }

    fn recover_metadata(accounts: &Path) -> Result<()> {
        // 只处理账号下实例这一层，存档内允许出现同名文件。
        for account in fs::read_dir(accounts)? {
            let account = account?;
            if !account.file_type()?.is_dir() {
                continue;
            }
            for instance in fs::read_dir(account.path())? {
                let instance = instance?;
                if !instance.file_type()?.is_dir()
                    || Uuid::parse_str(&instance.file_name().to_string_lossy()).is_err()
                {
                    continue;
                }
                let target = instance.path().join("instance.json");
                let old = target.with_extension("json.old");
                if old.exists() {
                    if !target.exists() {
                        fs::rename(&old, &target)?;
                    } else {
                        fs::remove_file(&old)?;
                    }
                }
                let pending = target.with_extension("json.new");
                if pending.exists() {
                    fs::remove_file(pending)?;
                }
            }
        }
        Ok(())
    }

    fn replace(&self, stage: &Staging, source: &Path, target: &Path) -> Result<()> {
        let transaction = Transaction {
            target: target
                .strip_prefix(&self.root)
                .map_err(|_| Error::new("err.cloudPath"))?
                .to_str()
                .ok_or_else(|| Error::new("err.cloudPath"))?
                .replace('\\', "/"),
        };
        let mut marker = File::create(stage.0.join("transaction.json"))?;
        use std::io::Write;
        marker.write_all(&serde_json::to_vec(&transaction)?)?;
        marker.sync_all()?;
        let old = stage.0.join("old");
        if target.exists() {
            fs::rename(target, &old)?;
        }
        if let Err(error) = fs::rename(source, target) {
            if old.exists() {
                fs::rename(&old, target)?;
            }
            fs::remove_file(stage.0.join("transaction.json"))?;
            return Err(error.into());
        }
        // 新副本已提交，启动恢复会清理未删完的旧目录。
        remove(&old)?;
        fs::remove_file(stage.0.join("transaction.json"))?;
        Ok(())
    }

    fn staging(&self) -> Result<Staging> {
        let path = self.root.join("staging").join(Uuid::new_v4().to_string());
        fs::create_dir_all(&path)?;
        Ok(Staging(path))
    }

    pub(super) fn handle(
        &mut self,
        config: &Config,
        action: &str,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<Reply> {
        let client = header(headers, "clientkey")?;
        let quota = *config
            .clients
            .get(&client)
            .ok_or_else(|| Error::new("err.cloudAuth"))?;
        let account = self.root.join("accounts").join(sha1(client.as_bytes()));
        fs::create_dir_all(&account)?;
        let ok = || Reply::Json(json!({"res":100}));
        match action {
            "check" => return Ok(ok()),
            "getstate" => {
                // 报出去的用量以磁盘为准，顺手校正缓存
                let used = archive::disk_usage(&account)?;
                self.usage
                    .insert(account.to_string_lossy().into_owned(), used);
                return Ok(Reply::Json(
                    json!({"res":100,"use":used,"size":quota}),
                ));
            }
            "getlist" => {
                let mut list = Vec::new();
                for entry in fs::read_dir(&account)? {
                    let entry = entry?;
                    if entry.file_type()?.is_dir()
                        && Uuid::parse_str(&entry.file_name().to_string_lossy()).is_ok()
                    {
                        let item: Instance = load(&entry.path().join("instance.json"))?;
                        list.push(
                            json!({"UUID":entry.file_name().to_string_lossy(),"Name":item.name}),
                        );
                    }
                }
                return Ok(Reply::Json(json!({"res":100,"list":list})));
            }
            _ => {}
        }
        let uuid = Uuid::parse_str(&header(headers, "uuid")?)
            .map_err(|_| Error::new("err.cloudProtocol"))?;
        let instance = account.join(uuid.to_string());
        let meta_path = instance.join("instance.json");
        let mut meta: Instance = load(&meta_path)?;
        match action {
            "haveuuid" => {
                return Ok(Reply::Json(
                    json!({"res":100,"have":meta.enabled,"time":meta.time}),
                ));
            }
            "startuuid" => {
                meta.enabled = true;
                meta.name = name(headers)?;
                self.check_quota(
                    &account,
                    quota,
                    meta_path.metadata().map(|m| m.len()).unwrap_or(0),
                    serde_json::to_vec(&meta)?.len() as u64,
                )?;
                fs::create_dir_all(&instance)?;
                save(&meta_path, &meta)?;
                return Ok(ok());
            }
            "stopuuid" => {
                if !meta_path.exists() {
                    return Err(Error::new("err.cloudMissing"));
                }
                meta.enabled = false;
                save(&meta_path, &meta)?;
                return Ok(ok());
            }
            "deleteinstance" => {
                // 整份删除云端实例：配置、文件、存档与备份一起清掉
                remove(&instance)?;
                self.invalidate_usage(&account);
                return Ok(ok());
            }
            _ => {}
        }
        if !meta.enabled {
            return Err(Error::new("err.cloudNotEnabled"));
        }
        // 模组 / 资源包：在线来源只记清单，其余文件存到 files/ 下
        if action == "putfiles" {
            let list = mml_cloud::files::CloudFiles::from_bytes(body)?;
            let dir = instance.join("files-meta");
            fs::create_dir_all(&dir)?;
            let path = dir.join("manifest.json");
            let old = path.metadata().map(|meta| meta.len()).unwrap_or(0);
            let bytes = list.to_bytes()?;
            self.check_quota(&account, quota, old, bytes.len() as u64)?;
            save(&path, &list)?;
            return Ok(ok());
        }
        if action == "getfiles" {
            let path = instance.join("files-meta/manifest.json");
            if !path.is_file() {
                return Err(Error::new("err.cloudMissing"));
            }
            return Ok(Reply::Bytes(fs::read(path)?));
        }
        if action == "putmodinfo" {
            let dir = instance.join("files-meta");
            fs::create_dir_all(&dir)?;
            let path = dir.join("modfileinfo.json");
            let old = path.metadata().map(|meta| meta.len()).unwrap_or(0);
            serde_json::from_slice::<serde_json::Value>(body)?;
            self.check_quota(&account, quota, old, body.len() as u64)?;
            let temp = path.with_extension("json.new");
            fs::write(&temp, body)?;
            fs::rename(&temp, &path)?;
            return Ok(ok());
        }
        if action == "getmodinfo" {
            let path = instance.join("files-meta/modfileinfo.json");
            if !path.is_file() {
                return Err(Error::new("err.cloudMissing"));
            }
            return Ok(Reply::Bytes(fs::read(path)?));
        }
        if action == "putfile" {
            let relative = archive::relative_path(&text(headers, "path")?)?;
            let target = instance.join("files").join(&relative);
            let old = target.metadata().map(|meta| meta.len()).unwrap_or(0);
            self.check_quota(&account, quota, old, body.len() as u64)?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let temp = target.with_extension("cloud-tmp");
            fs::write(&temp, body)?;
            fs::rename(&temp, &target)?;
            return Ok(ok());
        }
        if action == "getfile" {
            let relative = archive::relative_path(&text(headers, "path")?)?;
            let target = instance.join("files").join(&relative);
            if !target.is_file() {
                return Err(Error::new("err.cloudMissing"));
            }
            return Ok(Reply::Bytes(fs::read(target)?));
        }
        if action == "deletefile" {
            let relative = archive::relative_path(&text(headers, "path")?)?;
            let target = instance.join("files").join(&relative);
            if target.is_file() {
                fs::remove_file(target)?;
                self.invalidate_usage(&account);
            }
            return Ok(ok());
        }
        // 存档：云端只保留当前最新一份 files/，覆盖前把旧版本打成 zip 放 backup/saves/<uuid>/
        if action == "putbase" || action == "putdelta" {
            let save_uuid = Uuid::parse_str(&text(headers, "save")?)
                .map_err(|_| Error::new("err.cloudPath"))?;
            let dir = instance.join("saves").join(save_uuid.to_string());
            let files = dir.join("files");
            let stage = self.staging()?;
            let staged = stage.0.join("files");
            fs::create_dir_all(&staged)?;
            if files.is_dir() {
                archive::copy_tree(&files, &staged)?;
            }
            if action == "putbase" {
                // 完整包：从空目录开始，等于整份替换
                let _ = fs::remove_dir_all(&staged);
                fs::create_dir_all(&staged)?;
            }
            archive::apply(&staged, body, &stage.0.join("apply-backup"))?;

            let mut info: SaveInfo = load(&dir.join("save.json"))?;
            if action == "putbase" {
                info.name = text(headers, "name")?;
                info.revision = 0;
            }
            info.revision += 1;
            info.time = Utc::now().to_rfc3339();

            // 覆盖前留一份压缩包：其它版本都在这里
            if files.is_dir() {
                let manifest = archive::scan(&files)?;
                if !manifest.is_empty() {
                    let backup = instance
                        .join("backup")
                        .join("saves")
                        .join(save_uuid.to_string());
                    fs::create_dir_all(&backup)?;
                    let zip = archive::zip_manifest(&files, &manifest)?;
                    let name = format!("{}.zip", Utc::now().timestamp_millis());
                    fs::write(backup.join(name), zip)?;
                }
            }

            self.check_quota(
                &account,
                quota,
                archive::disk_usage(&dir)?,
                archive::disk_usage(&stage.0)?,
            )?;
            fs::create_dir_all(&dir)?;
            self.replace(&stage, &staged, &files)?;
            save(&dir.join("save.json"), &info)?;
            return Ok(Reply::Json(json!({"res":100,"revision":info.revision})));
        }
        if action == "getsaves" {
            let mut list = Vec::new();
            let dir = instance.join("saves");
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if Uuid::parse_str(&name).is_err() {
                        continue;
                    }
                    let info: SaveInfo = load(&entry.path().join("save.json"))?;
                    let files = entry.path().join("files");
                    list.push(json!({
                        "UUID": name,
                        "Name": info.name,
                        "Revision": info.revision,
                        "Time": info.time,
                        "Size": archive::disk_usage(&files).unwrap_or(0),
                    }));
                }
            }
            return Ok(Reply::Json(json!({"res":100,"list":list})));
        }
        if action == "getsavefiles" {
            let save_uuid = Uuid::parse_str(&text(headers, "save")?)
                .map_err(|_| Error::new("err.cloudPath"))?;
            let files = instance
                .join("saves")
                .join(save_uuid.to_string())
                .join("files");
            if !files.is_dir() {
                return Err(Error::new("err.cloudMissing"));
            }
            return Ok(Reply::Json(json!({"res":100,"list":archive::scan(&files)?})));
        }
        if action == "pullbase" {
            let save_uuid = Uuid::parse_str(&text(headers, "save")?)
                .map_err(|_| Error::new("err.cloudPath"))?;
            let files = instance
                .join("saves")
                .join(save_uuid.to_string())
                .join("files");
            if !files.is_dir() {
                return Err(Error::new("err.cloudMissing"));
            }
            let manifest = archive::scan(&files)?;
            if manifest.is_empty() {
                return Err(Error::new("err.cloudMissing"));
            }
            return Ok(Reply::Zip(archive::zip_manifest(&files, &manifest)?));
        }
        if action == "putbackup" {
            let save_uuid = Uuid::parse_str(&text(headers, "save")?)
                .map_err(|_| Error::new("err.cloudPath"))?;
            let files = instance
                .join("saves")
                .join(save_uuid.to_string())
                .join("files");
            if !files.is_dir() {
                return Err(Error::new("err.cloudMissing"));
            }
            let manifest = archive::scan(&files)?;
            if manifest.is_empty() {
                return Err(Error::new("err.cloudMissing"));
            }
            let dir = instance
                .join("backup")
                .join("saves")
                .join(save_uuid.to_string());
            fs::create_dir_all(&dir)?;
            let zip = archive::zip_manifest(&files, &manifest)?;
            let name = format!("{}.zip", Utc::now().timestamp_millis());
            fs::write(dir.join(&name), &zip)?;
            return Ok(Reply::Json(json!({"res":100,"name":name,"size":zip.len()})));
        }
        if action == "listbackups" {
            let save_uuid = Uuid::parse_str(&text(headers, "save")?)
                .map_err(|_| Error::new("err.cloudPath"))?;
            let dir = instance
                .join("backup")
                .join("saves")
                .join(save_uuid.to_string());
            let mut list = Vec::new();
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if !name.ends_with(".zip") {
                        continue;
                    }
                    let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
                    list.push(json!({"Name": name, "Size": size}));
                }
            }
            return Ok(Reply::Json(json!({"res":100,"list":list})));
        }
        if action == "pullbackup" || action == "deletebackup" {
            let save_uuid = Uuid::parse_str(&text(headers, "save")?)
                .map_err(|_| Error::new("err.cloudPath"))?;
            let name = text(headers, "backup")?;
            archive::validate_name(name.trim_end_matches(".zip"))?;
            let file = instance
                .join("backup")
                .join("saves")
                .join(save_uuid.to_string())
                .join(&name);
            if !file.is_file() {
                return Err(Error::new("err.cloudMissing"));
            }
            if action == "pullbackup" {
                return Ok(Reply::Bytes(fs::read(file)?));
            }
            fs::remove_file(file)?;
            self.invalidate_usage(&account);
            return Ok(ok());
        }
        if action == "deletesave" {
            let save_uuid = Uuid::parse_str(&text(headers, "save")?)
                .map_err(|_| Error::new("err.cloudPath"))?;
            let dir = instance.join("saves").join(save_uuid.to_string());
            if dir.is_dir() {
                fs::remove_dir_all(dir)?;
            }
            let backup = instance
                .join("backup")
                .join("saves")
                .join(save_uuid.to_string());
            if backup.is_dir() {
                fs::remove_dir_all(backup)?;
            }
            self.invalidate_usage(&account);
            return Ok(ok());
        }
        if action == "getconfiginfo" {
            let dir = instance.join("config");
            let config_meta: ConfigMeta = load(&dir.join("config.json"))?;
            if !dir.join("files").is_dir() || config_meta.files.is_empty() {
                return Err(Error::new("err.cloudMissing"));
            }
            return Ok(Reply::Json(json!({
                "res": 100,
                "time": config_meta.time,
                "size": archive::disk_usage(&dir.join("files"))?,
                "files": config_meta.files.len(),
                "revision": revision(&config_meta.files),
            })));
        }
        if action == "getconfigfiles" {
            let dir = instance.join("config");
            let config_meta: ConfigMeta = load(&dir.join("config.json"))?;
            if config_meta.files.is_empty() {
                return Err(Error::new("err.cloudMissing"));
            }
            return Ok(Reply::Json(json!({"res":100,"list":config_meta.files})));
        }
        if action == "putconfig" {
            let dir = instance.join("config");
            let current: ConfigMeta = load(&dir.join("config.json"))?;
            if let Some(expected) = headers.get("if-match").and_then(|v| v.to_str().ok())
                && expected != revision(&current.files)
            {
                return Err(Error::new("err.cloudConflict"));
            }
            let stage = self.staging()?;
            let files = stage.0.join("config/files");
            if dir.join("files").is_dir() {
                archive::copy_tree(&dir.join("files"), &files)?;
            } else {
                fs::create_dir_all(&files)?;
            }
            archive::apply(&files, body, &stage.0.join("apply-backup"))?;
            let config_meta = ConfigMeta {
                time: Utc::now().to_rfc3339(),
                files: archive::scan(&files)?,
            };
            fs::write(
                stage.0.join("config/config.json"),
                serde_json::to_vec(&config_meta)?,
            )?;
            self.check_quota(
                &account,
                quota,
                archive::disk_usage(&dir)?,
                archive::disk_usage(&stage.0.join("config"))?,
            )?;
            self.replace(&stage, &stage.0.join("config"), &dir)?;
            meta.time = config_meta.time.clone();
            save(&meta_path, &meta)?;
            return Ok(Reply::Json(json!({"res":100,"time":config_meta.time})));
        }
        if action == "pullconfig" {
            let dir = instance.join("config");
            let config_meta: ConfigMeta = load(&dir.join("config.json"))?;
            if config_meta.files.is_empty() {
                return Err(Error::new("err.cloudMissing"));
            }
            let local: Manifest = if body.is_empty() {
                Manifest::new()
            } else {
                serde_json::from_slice(body)?
            };
            return match archive::delta(&dir.join("files"), &config_meta.files, &local)? {
                Some(bytes) => Ok(Reply::Zip(bytes)),
                None => Ok(Reply::Json(json!({"res":103}))),
            };
        }
        let worlds = instance.join("worlds");
        fs::create_dir_all(&worlds)?;
        if action == "getworldlist" {
            let mut list = Vec::new();
            for entry in fs::read_dir(&worlds)? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    list.push(self.world(&instance, &entry.path())?);
                }
            }
            list.sort_by(|a, b| a.name.cmp(&b.name));
            return Ok(Reply::Json(json!({"res":100,"list":list})));
        }
        let name = name(headers)?;
        let world_key = sha1(name.as_bytes());
        let target = worlds.join(&world_key);
        let files = target.join("files");
        let backup_root = instance.join("backups").join(&world_key);
        match action {
            "getworldfiles" => {
                if !target.is_dir() {
                    return Err(Error::new("err.cloudMissing"));
                }
                Ok(Reply::Json(
                    json!({"res":100,"list":archive::scan(&files)?}),
                ))
            }
            "getworldbackups" => {
                if !target.is_dir() {
                    return Err(Error::new("err.cloudMissing"));
                }
                Ok(Reply::Json(json!({
                    "res": 100,
                    "list": self.backups(&backup_root)?,
                })))
            }
            "putworldbackup" => {
                if !target.is_dir() {
                    return Err(Error::new("err.cloudMissing"));
                }
                let stage = self.staging()?;
                let backup = stage.0.join("backup");
                archive::apply(&backup.join("files"), body, &stage.0.join("apply-backup"))?;
                let manifest = archive::scan(&backup.join("files"))?;
                if manifest.is_empty() {
                    return Err(Error::new("err.cloudArchive"));
                }
                let info = BackupMeta {
                    time: Utc::now().to_rfc3339(),
                    note: text(headers, "note")?,
                    files: manifest,
                };
                fs::write(backup.join("backup.json"), serde_json::to_vec(&info)?)?;
                self.check_quota(&account, quota, 0, archive::disk_usage(&backup)?)?;
                let id = Uuid::new_v4();
                let dest = backup_root.join(id.to_string());
                fs::create_dir_all(&backup_root)?;
                self.replace(&stage, &backup, &dest)?;
                let saved = dest.join("files");
                Ok(Reply::Json(json!({"res":100,"backup":{
                    "Id": id.to_string(),
                    "Time": info.time,
                    "Note": info.note,
                    "Size": archive::disk_usage(&saved)?,
                    "Files": info.files.len(),
                    "Icon": icon(&saved)?,
                }})))
            }
            "pullworldbackup" => {
                let (dir, info) = self.backup(&backup_root, &text(headers, "backup")?)?;
                // 元数据丢失时按缺失处理，不能拿空清单去删本地存档
                if info.files.is_empty() {
                    return Err(Error::new("err.cloudMissing"));
                }
                // 老客户端不带本地清单，按空清单返回整包，与旧行为一致
                let local: Manifest = if body.is_empty() {
                    Manifest::new()
                } else {
                    serde_json::from_slice(body)?
                };
                match archive::delta(&dir.join("files"), &info.files, &local)? {
                    Some(bytes) => Ok(Reply::Zip(bytes)),
                    None => Ok(ok()),
                }
            }
            "deleteworldbackup" => {
                let (dir, _) = self.backup(&backup_root, &text(headers, "backup")?)?;
                fs::remove_dir_all(dir)?;
                self.invalidate_usage(&account);
                Ok(ok())
            }
            "putworld" => {
                let current = archive::scan(&files)?;
                if let Some(expected) = headers.get("if-match").and_then(|v| v.to_str().ok())
                    && expected != revision(&current)
                {
                    return Err(Error::new("err.cloudConflict"));
                }
                let stage = self.staging()?;
                let new_world = stage.0.join("world");
                archive::copy_tree(&files, &new_world.join("files"))?;
                archive::apply(&new_world.join("files"), body, &stage.0.join("backup"))?;
                let info = World {
                    name,
                    time: Utc::now().to_rfc3339(),
                    icon: String::new(),
                    files: Manifest::new(),
                    size: 0,
                    backups: 0,
                };
                fs::write(new_world.join("world.json"), serde_json::to_vec(&info)?)?;
                self.check_quota(
                    &account,
                    quota,
                    archive::disk_usage(&target)?,
                    archive::disk_usage(&new_world)?,
                )?;
                self.replace(&stage, &new_world, &target)?;
                Ok(ok())
            }
            "pullworld" => {
                if !target.is_dir() {
                    return Err(Error::new("err.cloudMissing"));
                }
                let local: Manifest = serde_json::from_slice(body)?;
                let current = archive::scan(&files)?;
                match archive::delta(&files, &current, &local)? {
                    Some(bytes) => Ok(Reply::Zip(bytes)),
                    None => Ok(Reply::Json(json!({"res":103}))),
                }
            }
            "deleteworld" => {
                if !target.is_dir() {
                    return Err(Error::new("err.cloudMissing"));
                }
                fs::remove_dir_all(target)?;
                if backup_root.is_dir() {
                    fs::remove_dir_all(&backup_root)?;
                }
                self.invalidate_usage(&account);
                Ok(ok())
            }
            _ => Err(Error::new("err.cloudProtocol")),
        }
    }

    /// 账号目录已用字节，第一次用时扫一遍，之后走缓存
    fn usage_of(&mut self, account: &Path) -> Result<u64> {
        let key = account.to_string_lossy().into_owned();
        if let Some(value) = self.usage.get(&key) {
            return Ok(*value);
        }
        let value = archive::disk_usage(account)?;
        self.usage.insert(key, value);
        Ok(value)
    }

    /// 删除一批文件后让缓存的用量失效，下次用到时重新扫
    fn invalidate_usage(&mut self, account: &Path) {
        self.usage.remove(&account.to_string_lossy().into_owned());
    }

    fn check_quota(&mut self, account: &Path, quota: u64, old: u64, new: u64) -> Result<()> {
        let key = account.to_string_lossy().into_owned();
        let used = self.usage_of(account)?;
        let mut next = used.saturating_sub(old).saturating_add(new);
        if next > quota {
            // 缓存是增量维护的，可能差几个字节：超了就以磁盘为准再判一次
            next = archive::disk_usage(account)?
                .saturating_sub(old)
                .saturating_add(new);
            if next > quota {
                return Err(Error::new("err.cloudQuota"));
            }
        }
        self.usage.insert(key, next);
        Ok(())
    }

    fn world(&self, instance: &Path, path: &Path) -> Result<World> {
        let mut world: World = serde_json::from_slice(&fs::read(path.join("world.json"))?)?;
        let files = path.join("files");
        world.files = archive::scan(&files)?;
        world.size = archive::disk_usage(&files)?;
        let key = path.file_name().unwrap_or_default();
        world.backups = Self::backup_count(&instance.join("backups").join(key));
        world.icon = icon(&files)?;
        Ok(world)
    }

    fn backup_count(dir: &Path) -> u32 {
        fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| {
                        entry.file_type().is_ok_and(|kind| kind.is_dir())
                            && Uuid::parse_str(&entry.file_name().to_string_lossy()).is_ok()
                    })
                    .count() as u32
            })
            .unwrap_or(0)
    }

    fn backups(&self, dir: &Path) -> Result<Vec<Value>> {
        let mut list = Vec::new();
        if !dir.is_dir() {
            return Ok(list);
        }
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir()
                || Uuid::parse_str(&entry.file_name().to_string_lossy()).is_err()
            {
                continue;
            }
            let meta: BackupMeta = load(&entry.path().join("backup.json"))?;
            let files = entry.path().join("files");
            list.push(json!({
                "Id": entry.file_name().to_string_lossy(),
                "Time": meta.time,
                "Note": meta.note,
                "Size": archive::disk_usage(&files)?,
                "Files": meta.files.len(),
                "Icon": icon(&files)?,
            }));
        }
        list.sort_by(|left, right| {
            right["Time"]
                .as_str()
                .unwrap_or("")
                .cmp(left["Time"].as_str().unwrap_or(""))
        });
        Ok(list)
    }

    fn backup(&self, root: &Path, id: &str) -> Result<(PathBuf, BackupMeta)> {
        let id = Uuid::parse_str(id).map_err(|_| Error::new("err.cloudPath"))?;
        let dir = root.join(id.to_string());
        if !dir.is_dir() {
            return Err(Error::new("err.cloudMissing"));
        }
        let meta: BackupMeta = load(&dir.join("backup.json"))?;
        Ok((dir, meta))
    }
}

#[cfg(test)]
#[path = "../tests/unit/store_tests.rs"]
mod tests;