//! 云同步里按文件粒度处理模组与资源包
//!
//! - `modfileinfo.json`：实例的在线信息，先随文件处理完再上传
//! - `manifest.json`：清单最后写，传到一半失败不会让云端以为文件齐了

use mml_base::hash_helper::{gen_hash_from_file, HashType};
use mml_cloud::files::{CloudFile, CloudFiles, FileSource, ModFileInfoList};

use super::{cloud_storage, parse_instance};
use crate::{config::cloud, dtos::integration_dto::CloudConfigDto};

/// 实例里要随云同步走的元数据：都是小文件，跟配置包一起传
pub(crate) const META_FILES: [&str; 3] = ["game.json", "gui_setting.json", "icon.png"];

/// 模组与资源包的路径判断：首个目录是游戏目录，第二个是 `mods` / `resourcepacks`
pub(crate) fn is_scope(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts.len() > 2 && (parts[1] == "mods" || parts[1] == "resourcepacks")
}

/// 按相对路径拆出游戏目录下的目录与文件名
fn split_rel(relative: &str) -> Option<(&str, &str)> {
    let (_, rest) = relative.split_once('/')?;
    let (dir, file) = rest.rsplit_once('/')?;
    Some((dir, file))
}

fn local(uuid: &str) -> Result<(std::path::PathBuf, mml_game::launcher_path::instance_path::OnlineInfoList), String> {
    let instance = parse_instance(uuid)?;
    let game = instance.read().unwrap();
    Ok((game.get_base_path(), game.read_online_info()))
}

/// 上传选中的模组 / 资源包：在线来源只记清单，其余传文件，最后写清单
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 云连接参数
/// - `entry`: 云服务器条目
/// - `paths`: 选中的相对路径
///
/// # 返回值
///
/// 有内容上传时返回 true
pub(crate) async fn upload(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    paths: &[String],
) -> Result<bool, String> {
    let (base, online) = local(uuid)?;
    let selected: Vec<&String> = paths.iter().filter(|path| is_scope(path)).collect();
    if selected.is_empty() {
        return Ok(false);
    }

    let mut list = CloudFiles::default();
    let mut stored: Vec<(String, Vec<u8>)> = Vec::new();
    for relative in selected {
        let full = base.join(relative);
        if !full.is_file() {
            continue;
        }
        let sha1 = gen_hash_from_file(HashType::Sha1, &full).map_err(|_| "err.cloudIo".to_string())?;
        let size = std::fs::metadata(&full).map(|meta| meta.len()).unwrap_or(0);
        let (dir, file) = split_rel(relative).ok_or_else(|| "err.cloudPath".to_string())?;
        let can_online = online
            .values()
            .find(|item| item.path == dir && item.file == file)
            .is_some_and(|item| {
                !item.url.is_empty()
                    && (item.sha1.is_empty() || item.sha1.eq_ignore_ascii_case(&sha1))
            });
        if can_online {
            list.files.push(CloudFile {
                path: relative.to_string(),
                sha1,
                size,
                source: FileSource::Online,
            });
        } else {
            let bytes = std::fs::read(&full).map_err(|error| error.to_string())?;
            list.files.push(CloudFile {
                path: relative.to_string(),
                sha1,
                size,
                source: FileSource::Stored,
            });
            stored.push((relative.to_string(), bytes));
        }
    }
    if list.files.is_empty() {
        return Ok(false);
    }

    // 1) 占空间的文件先传
    for (relative, bytes) in stored {
        match entry.kind {
            cloud::Kind::Mml => super::cloud::client(config)?
                .put_file(&config.remote_uuid, &relative, bytes)
                .await
                .map_err(|error| error.key.to_string())?,
            _ => cloud_storage::put_stored_file(uuid, config, entry, &relative, bytes).await?,
        }
    }
    // 2) 在线信息（实例里那份原样上传）
    upload_online_info(uuid, config, entry).await?;
    // 3) 清单最后写
    match entry.kind {
        cloud::Kind::Mml => super::cloud::client(config)?
            .put_files(&config.remote_uuid, &list)
            .await
            .map_err(|error| error.key.to_string())?,
        _ => cloud_storage::put_files(uuid, config, entry, &list).await?,
    }
    Ok(true)
}

/// 把实例的在线信息原样传到云端 `modfileinfo.json`
async fn upload_online_info(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<(), String> {
    let instance = parse_instance(uuid)?;
    let file = instance.read().unwrap().get_online_info_file();
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(_) => return Ok(()),
    };
    match entry.kind {
        cloud::Kind::Mml => super::cloud::client(config)?
            .put_modinfo(&config.remote_uuid, bytes)
            .await
            .map_err(|error| error.key.to_string())?,
        _ => cloud_storage::put_modinfo(uuid, config, entry, bytes).await?,
    }
    Ok(())
}

/// 按云端清单补齐本地的模组与资源包
///
/// 在线来源按 `modfileinfo.json` 里的地址下载，存在云端的取回文件；SHA1 不一致的重新取。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 云连接参数
/// - `entry`: 云服务器条目
///
/// # 返回值
///
/// 有文件被写入时返回 true
pub(crate) async fn download(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<bool, String> {
    let list = match entry.kind {
        cloud::Kind::Mml => super::cloud::client(config)?
            .get_files(&config.remote_uuid)
            .await
            .map_err(|error| error.key.to_string())?,
        _ => cloud_storage::read_files(uuid, config, entry).await?,
    };
    let Some(list) = list else {
        return Ok(false);
    };
    let info = match entry.kind {
        cloud::Kind::Mml => super::cloud::client(config)?
            .get_modinfo(&config.remote_uuid)
            .await
            .map_err(|error| error.key.to_string())?
            .map(|bytes| ModFileInfoList::from_bytes(&bytes))
            .transpose()
            .map_err(|error| error.key.to_string())?
            .unwrap_or_default(),
        _ => cloud_storage::read_modinfo(uuid, config, entry)
            .await?
            .map(|bytes| ModFileInfoList::from_bytes(&bytes))
            .transpose()
            .map_err(|error| error.key.to_string())?
            .unwrap_or_default(),
    };

    let (base, _) = local(uuid)?;
    let mut changed = false;
    for item in list.files {
        let full = base.join(&item.path);
        if full.is_file() {
            let current = gen_hash_from_file(HashType::Sha1, &full).map_err(|_| "err.cloudIo".to_string())?;
            if current.eq_ignore_ascii_case(&item.sha1) {
                continue;
            }
        }
        let bytes = match item.source {
            FileSource::Online => {
                let (dir, file) = split_rel(&item.path).ok_or_else(|| "err.cloudPath".to_string())?;
                let url = info
                    .find(dir, file)
                    .map(|entry| entry.url.clone())
                    .filter(|url| !url.is_empty())
                    .ok_or_else(|| "err.cloudMissing".to_string())?;
                mml_net::get_work_client()
                    .get_bytes(&url)
                    .await
                    .map_err(|_| "err.cloudIo".to_string())?
            }
            FileSource::Stored => match entry.kind {
                cloud::Kind::Mml => super::cloud::client(config)?
                    .get_file(&config.remote_uuid, &item.path)
                    .await
                    .map_err(|error| error.key.to_string())?
                    .ok_or_else(|| "err.cloudMissing".to_string())?,
                _ => cloud_storage::read_stored_file(uuid, config, entry, &item.path)
                    .await?
                    .ok_or_else(|| "err.cloudMissing".to_string())?,
            },
        };
        if !item.sha1.is_empty() {
            let got = mml_base::hash_helper::gen_hash(HashType::Sha1, &bytes);
            if !got.eq_ignore_ascii_case(&item.sha1) {
                return Err("err.cloudArchive".to_string());
            }
        }
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let temp = full.with_extension("cloud-tmp");
        std::fs::write(&temp, &bytes).map_err(|error| error.to_string())?;
        std::fs::rename(&temp, &full).map_err(|error| error.to_string())?;
        changed = true;
    }
    Ok(changed)
}

/// 新建云端实例后先把实例元数据传上去：`game.json` / `gui_setting.json` / `icon.png`
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 云连接参数
/// - `entry`: 云服务器条目
pub(crate) async fn upload_meta(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<bool, String> {
    let instance = parse_instance(uuid)?;
    let (base, _) = local(uuid)?;
    let manifest: mml_cloud::Manifest = {
        let paths: Vec<&str> = META_FILES.to_vec();
        mml_cloud::archive::scan_paths(&base, &paths).map_err(|error| error.key.to_string())?
    };
    if manifest.is_empty() {
        return Ok(false);
    }
    let _ = instance;
    match entry.kind {
        cloud::Kind::Mml => {
            super::cloud::client(config)?
                .upload_config(&config.remote_uuid, &base, &manifest)
                .await
                .map_err(|error| error.key.to_string())?;
        }
        _ => {
            let paths: Vec<String> = META_FILES.iter().map(|name| name.to_string()).collect();
            cloud_storage::upload_config_selected(uuid, config, entry, &paths).await?;
        }
    }
    Ok(true)
}
