//! 实例配置同步：状态查询、整份同步、单文件上传与开关。
//!
//! 存档不在这里，见同模块的 saves。

use super::{
    emit::emit_cloud_upload_progress,
    files as cloud_files,
    links::{client, icon_url, is_storage, normalize, server_entry},
    ops::begin_op,
    storage as cloud_storage,
};
use crate::{
    config::cloud,
    dtos::integration_dto::{
        CloudConfigDto, CloudConfigFileDto, CloudInstanceDto, CloudStatusDto,
        CloudUploadProgressDto, CloudWorldDto,
    },
    err_keys,
    windows::{main::launch_gate, resource::parse_instance},
    windows_manager::instance_task,
};
use mml_cloud::{archive, selection::FileSelection};
use tauri::AppHandle;
use std::{fs, path::Path};
use uuid::Uuid;

/// 递归收集一个同步路径下的普通文件，不算哈希。
///
/// - `root`: 实例根目录
/// - `rel`: 相对路径，形如 `game/mods`；目录会继续展开
/// - `out`: 收集结果
fn collect_config_files(root: &Path, rel: &str, out: &mut Vec<CloudConfigFileDto>) -> std::io::Result<()> {
    let path = root.join(rel);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        // 目录本身也记一条：文件树靠它把空目录画出来
        out.push(CloudConfigFileDto {
            path: rel.to_string(),
            size: 0,
            modified: modified_of(&meta),
            synced: false,
            locked: false,
            pid: String::new(),
            fid: String::new(),
            source: String::new(),
            selectable: false,
            dir: true,
        });
        for entry in fs::read_dir(&path)? {
            let name = entry?.file_name();
            let child = format!("{rel}/{}", name.to_string_lossy());
            collect_config_files(root, &child, out)?;
        }
        return Ok(());
    }
    if !meta.is_file() || rel.ends_with("session.lock") {
        return Ok(());
    }
    let modified = modified_of(&meta);
    out.push(CloudConfigFileDto {
        path: rel.to_string(),
        size: meta.len(),
        modified,
        synced: false,
        locked: false,
        pid: String::new(),
        fid: String::new(),
        source: String::new(),
        selectable: true,
        dir: false,
    });
    Ok(())
}

/// 从下载链接认出平台名
///
/// - `url`: 在线信息里的下载地址
///
/// # 返回值
///
/// `modrinth` / `curseforge`；认不出来时为空串
fn download_source(url: &str) -> String {
    if url.contains("modrinth") {
        "modrinth".to_string()
    } else if url.contains("curseforge") || url.contains("forgecdn") {
        "curseforge".to_string()
    } else {
        String::new()
    }
}

/// 由云端自己管理的文件：身份文件与模组在线信息，不写进 cloud_files.json
fn is_managed(path: &str) -> bool {
    mml_cloud::storage::identity_paths().contains(&path)
        || path == mml_names::names::MOD_INFO_FILE
}

/// 本地修改时间转 UTC RFC3339，取不到时为空串
fn modified_of(meta: &fs::Metadata) -> String {
    meta.modified()
        .ok()
        .map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339())
        .unwrap_or_default()
}

/// 云同步清单的进程内互斥
///
/// 手工上传、下载后的整体标记、自动同步都会改同一个 `cloud_files.json`；
/// 两边同时读-改-写会互相覆盖（表现为"传过了但还是没勾上已同步"）。
static SELECTION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 把这批文件记成已同步，体积与修改时间一起记下
///
/// - `uuid`: 本地实例 UUID
/// - `paths`: 相对实例根目录的路径，已经不在的文件跳过
pub(super) fn mark_synced(uuid: &str, paths: &[String]) -> Result<(), String> {
    let _guard = SELECTION_LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
    let instance = parse_instance(uuid)?;
    let base = instance.read().unwrap().get_base_path();
    let mut selection = FileSelection::read(&base).unwrap_or_default();
    for path in paths {
        let Ok(meta) = fs::metadata(base.join(path)) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        // 身份文件与 modfileinfo 由云端自己管，不进勾选清单
        if is_managed(path) {
            continue;
        }
        selection.mark(path, meta.len(), &modified_of(&meta));
    }
    selection.prune(is_managed);
    selection.write(&base).map_err(|_| "err.cloudIo".to_string())
}

/// 把当前本地全部配置记成已同步，云端覆盖本地之后调用
fn mark_all_synced(uuid: &str) -> Result<(), String> {
    let paths: Vec<String> = collect_config_list(uuid)?
        .into_iter()
        .filter(|file| !file.dir)
        .map(|file| file.path)
        .collect();
    mark_synced(uuid, &paths)
}

/// 查询云空间、实例开关、实例配置与云端存档。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
///
/// # 返回值
///
/// 云端状态；网络错误或窗口关闭时返回错误键。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_status(
    uuid: String,
    config: CloudConfigDto,
) -> Result<CloudStatusDto, String> {
    parse_instance(&uuid)?;
    // 运行中的实例不能再建云端副本、也不能传文件：界面据此禁用按钮并给提示
    let running = Uuid::parse_str(&uuid)
        .map(|id| mml_game::is_running(&id))
        .unwrap_or(false);
    let config = normalize(config)?;
    let entry = server_entry(&config)?;
    if is_storage(&entry) {
        // 网盘状态要连发几个请求：关云窗口时能取消，别让它在后台一直等
        let op = begin_op();
        let cancel = op.token();
        let result = tokio::select! {
            _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
            result = cloud_storage::status(&config, &entry) => result,
        };
        drop(op);
        return result.map(|mut status| {
            status.running = running;
            status
        });
    }
    let client = client(&config)?;
    let op = begin_op();
    let cancel = op.token();
    let request = async {
        let snapshot = client.snapshot(&config.remote_uuid).await?;
        Ok::<_, mml_cloud::Error>(CloudStatusDto {
            enabled: snapshot.enabled,
            used: snapshot.used,
            quota: snapshot.quota,
            instance: match snapshot.config {
                // 只有身份文件时算"云端还没有配置"：那是新建实例自己传上去的，下载它没有意义
                Some(info) if info.owned > 0 => CloudInstanceDto {
                    exists: true,
                    time: info.time,
                    size: info.size,
                    files: info.files,
                },
                _ => CloudInstanceDto {
                    exists: false,
                    time: String::new(),
                    size: 0,
                    files: 0,
                },
            },
            worlds: snapshot
                .worlds
                .into_iter()
                .map(|world| CloudWorldDto {
                    uuid: world.uuid,
                    name: world.name,
                    time: world.time,
                    files: world.file_count,
                    size: world.size,
                    backups: world.backups,
                    icon: icon_url(&world.icon),
                })
                .collect(),
            running,
        })
    };
    tokio::select! {
        _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
        result = request => result.map_err(|error| error.text()),
    }
}

/// 上传或下载实例配置与模组，不触碰存档。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `direction`: upload 上传本地，download 用云端覆盖本地
///
/// # 返回值
///
/// true 表示有内容变化；被覆盖的本地文件保留在实例备份目录。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_sync_instance(
    uuid: String,
    config: CloudConfigDto,
    direction: String,
) -> Result<bool, String> {
    let config = normalize(config)?;
    if !matches!(direction.as_str(), "upload" | "download") {
        return Err("err.cloudProtocol".into());
    }
    let entry = server_entry(&config)?;
    let download = direction == "download";
    if is_storage(&entry) {
        let task = instance_task::begin(&uuid)?;
        let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
        let sync = launch_gate::begin_sync(id)?;
        let op = begin_op();
        let cancel = op.token();
        let result = tokio::select! {
            _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
            result = async {
                if !download {
                    cloud_storage::upload_config(&uuid, &config, &entry).await
                } else {
                    let changed = cloud_storage::download_config(&uuid, &config, &entry).await?;
                    // 模组与资源包按清单补齐：在线来源下载，其余取回存的文件
                    let files = cloud_files::download(&uuid, &config, &entry).await?;
                    Ok(changed || files)
                }
            } => result,
        };
        drop((task, sync, op));
        if download && result.is_ok() {
            mark_all_synced(&uuid)?;
        }
        return result;
    }
    let task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(id)?;
    let instance = parse_instance(&uuid)?;
    let (root, backups, name, dir) = {
        let game = instance.read().unwrap();
        (
            game.get_base_path(),
            game.get_backup_path().join("cloud").join("instance"),
            game.name.clone(),
            game.dir.clone(),
        )
    };
    let client = client(&config)?;
    let op = begin_op();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    // 闭包要拿走 uuid，外面还要用它记「已同步」
    let owner = uuid.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request = async {
                if !download {
                    return client
                        .upload_instance(&config.remote_uuid, &root)
                        .await
                        .map_err(|error| error.text());
                }
                let changed = client
                    .download_instance(&config.remote_uuid, &root, &backups)
                    .await
                    .map_err(|error| error.text())?;
                if changed {
                    // game.json 也会同步；身份沿用云端会让重启后的分组、选中项与实例锁全部对不上
                    archive::restore_instance_identity(&root, &owner, &name, &dir)
                        .map_err(|error| error.text())?;
                }
                let files = cloud_files::download(&owner, &config, &entry).await?;
                Ok(changed || files)
            };
            tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result,
            }
        })
    })
    .await
    .map_err(|_| "err.cloudIo".to_string())?;
    if download && result.is_ok() {
        mark_all_synced(&uuid)?;
    }
    result
}

/// 列出本地实例里参与云同步的配置文件。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 按路径排序的本地文件；只读目录与大小，不算哈希
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_config_files(uuid: String) -> Result<Vec<CloudConfigFileDto>, String> {
    // 上万文件的目录遍历放在阻塞线程：同步命令跑在主线程上，会直接把窗口冻住
    tauri::async_runtime::spawn_blocking(move || collect_config_list(&uuid))
        .await
        .map_err(|_| "err.cloudIo".to_string())?
}

/// 列本地参与同步的文件（阻塞版，由命令丢进阻塞线程）
pub(super) fn collect_config_list(uuid: &str) -> Result<Vec<CloudConfigFileDto>, String> {
    let instance = parse_instance(uuid)?;
    let root = instance.read().unwrap().get_base_path();
    let mut files = Vec::new();
    for rel in mml_cloud::storage::config_paths() {
        collect_config_files(&root, &rel, &mut files).map_err(|_| "err.cloudIo".to_string())?;
    }
    // 是否算「已同步」只看上次上传时记下的体积与修改时间，不在这里算哈希
    let selection = FileSelection::read(&root).unwrap_or_default();
    let locked = mml_cloud::storage::identity_paths();
    let online = crate::windows::export::list::online_of(&instance.read().unwrap());
    for file in &mut files {
        if file.dir {
            continue;
        }
        // 身份文件不记清单：它们在每次同步里都会被带上，直接按「已同步」展示
        file.synced = if is_managed(&file.path) {
            true
        } else {
            selection.is_synced(&file.path, file.size, &file.modified)
        };
        file.locked = locked.contains(&file.path.as_str());
        if cloud_files::is_scope(&file.path) {
            // 模组与资源包靠在线信息同步：别的电脑按 pid / fileid 去平台重下
            let name = file.path.rsplit('/').next().unwrap_or_default();
            if let Some(info) = online.get(name) {
                file.pid = info.modid.clone();
                file.fid = info.fileid.clone();
                file.source = download_source(&info.url);
            }
        }
        // 树里所有文件都能勾：没有在线信息的按文件本身传
        file.selectable = !file.locked;
    }
    // 身份文件由云端自己带，界面上不列：勾不勾都不影响，列出来只会让人以为可选
    let locked_paths = mml_cloud::storage::identity_paths();
    files.retain(|file| !locked_paths.contains(&file.path.as_str()));
    // 实例根下没进同步范围的条目（libraries / patches / backup 这类）也列出来，
    // 只展示不给勾：下载配置会按云端清单删掉本地多出来的文件，它们进去就有被删的风险
    let known: std::collections::HashSet<String> =
        files.iter().map(|file| file.path.clone()).collect();
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == mml_names::names::GAME_DIR
                || SYNC_INTERNAL.contains(&name.as_str())
                || locked_paths.contains(&name.as_str())
                || known.contains(&name)
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let dir = meta.is_dir();
            files.push(CloudConfigFileDto {
                path: name,
                size: if dir { 0 } else { meta.len() },
                modified: modified_of(&meta),
                synced: false,
                locked: false,
                pid: String::new(),
                fid: String::new(),
                source: String::new(),
                selectable: false,
                dir,
            });
        }
    }
    // 游戏目录下没进同步范围的条目同样列出来（存档另有页签，这里跳过），
    // 只展示不给勾：以前它们整个不出现，看着像"文件被吞了"
    let game = root.join(mml_names::names::GAME_DIR);
    if let Ok(entries) = fs::read_dir(&game) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == mml_names::names::GAME_SAVES_DIR {
                continue;
            }
            let rel = format!("{}/{}", mml_names::names::GAME_DIR, name);
            if known.contains(&rel) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let start = files.len();
            if meta.is_dir() {
                collect_config_files(&root, &rel, &mut files)
                    .map_err(|_| "err.cloudIo".to_string())?;
            } else {
                files.push(CloudConfigFileDto {
                    path: rel,
                    size: meta.len(),
                    modified: modified_of(&meta),
                    synced: false,
                    locked: false,
                    pid: String::new(),
                    fid: String::new(),
                    source: String::new(),
                    selectable: false,
                    dir: false,
                });
            }
            for file in &mut files[start..] {
                file.selectable = false;
            }
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

/// 实例根下由启动器自己维护、不该出现在同步清单里的文件
const SYNC_INTERNAL: [&str; 5] = [
    "cloud_files.json",
    "cloud_saves.json",
    "modfileinfo.json",
    "link_info.json",
    "manifest.json",
];

/// 读取勾选的同步文件清单。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 勾选的相对路径；没选过时返回 `None`，界面据此默认全选。
/// 新建实例上传身份文件也会写出清单，那份清单里没有勾选，同样按没选过处理
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub fn resource_cloud_checked(uuid: String) -> Result<Option<Vec<String>>, String> {
    let instance = parse_instance(&uuid)?;
    let base = instance.read().unwrap().get_base_path();
    let Some(mut selection) = FileSelection::read(&base) else {
        return Ok(None);
    };
    // 老版本的清单里记了身份文件与 modfileinfo：顺手清掉，别越积越多
    let before = selection.synced.len();
    selection.prune(is_managed);
    if selection.synced.len() != before {
        let _ = selection.write(&base);
    }
    if !selection.has_choice() {
        return Ok(None);
    }
    Ok(Some(selection.checked))
}

/// 保存勾选的同步文件清单，已同步记录保持不动。
///
/// - `uuid`: 本地实例 UUID
/// - `paths`: 勾选的相对路径
///
/// # 返回值
///
/// 保存成功返回空结果；实例不存在或清单写入失败时返回错误
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub fn resource_cloud_set_checked(uuid: String, paths: Vec<String>) -> Result<(), String> {
    let _guard = SELECTION_LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
    let instance = parse_instance(&uuid)?;
    let base = instance.read().unwrap().get_base_path();
    let mut selection = FileSelection::read(&base).unwrap_or_default();
    // 记下来这是用户自己选的：空清单从此表示"一个都不勾"，不再回落到默认全选
    selection.chosen = true;
    // 身份文件是隐式勾选，不写进清单
    let locked = mml_cloud::storage::identity_paths();
    selection.checked = paths
        .into_iter()
        .filter(|path| !locked.contains(&path.as_str()))
        .collect();
    selection.prune(is_managed);
    selection.write(&base).map_err(|_| "err.cloudIo".to_string())
}

/// 读取配置同步方式。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// true 表示整份打成压缩包上传，false 表示逐文件；只有网盘用得到这个开关
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub fn resource_cloud_sync_mode(uuid: String) -> Result<bool, String> {
    parse_instance(&uuid)?;
    Ok(cloud_storage::packed(&uuid))
}

/// 设置配置同步方式，写回实例根目录的清单。
///
/// - `uuid`: 本地实例 UUID
/// - `packed`: true 整包上传，false 逐文件
///
/// # 返回值
///
/// 设置成功返回空结果；实例不存在或清单写入失败时返回错误
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub fn resource_cloud_set_sync_mode(uuid: String, packed: bool) -> Result<(), String> {
    let _guard = SELECTION_LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
    let instance = parse_instance(&uuid)?;
    let base = instance.read().unwrap().get_base_path();
    let mut selection = FileSelection::read(&base).unwrap_or_default();
    selection.packed = packed;
    selection.write(&base).map_err(|_| "err.cloudIo".to_string())
}

/// 上传选中的配置文件和模组。
///
/// - `app`: 用于回报上传进度的应用句柄
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `paths`: 选中的相对路径，来自配置文件列表
///
/// # 返回值
///
/// true 表示有内容变化；未选中的路径保持云端版本，不会删除云端文件
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_upload_config(
    app: AppHandle,
    uuid: String,
    config: CloudConfigDto,
    paths: Vec<String>,
) -> Result<bool, String> {
    upload_config_inner(Some(app), uuid, config, paths).await
}

/// 上传进度的回报入口，没有窗口句柄时什么都不做（自动同步就是这种）
///
/// - `app`: 窗口句柄，空表示没有界面在等
/// - `stage`: pack / upload / finish
/// - `done`: 已完成数量
/// - `total`: 总数，0 表示不定进度
/// - `name`: 当前处理的文件，没有具体文件时传空串
fn report(app: &Option<AppHandle>, stage: &str, done: u32, total: u32, name: &str) {
    if let Some(app) = app {
        emit_cloud_upload_progress(
            app,
            CloudUploadProgressDto {
                stage: stage.to_string(),
                done,
                total,
                name: name.to_string(),
            },
        );
    }
}

/// 上传选中的配置与模组，进度通过事件推给界面
pub(super) async fn upload_config_inner(
    app: Option<AppHandle>,
    uuid: String,
    config: CloudConfigDto,
    paths: Vec<String>,
) -> Result<bool, String> {
    report(&app, "pack", 0, 0, "");
    let config = normalize(config)?;
    // 实例身份文件始终跟着传：界面没勾也补进来，少了它们另一台电脑拿到的是空壳
    let mut paths = paths;
    let instance = parse_instance(&uuid)?;
    let base = instance.read().unwrap().get_base_path();
    for rel in mml_cloud::storage::identity_paths() {
        if !paths.iter().any(|item| item == rel) && base.join(rel).is_file() {
            paths.push(rel.to_string());
        }
    }
    if paths.is_empty() {
        return Ok(false);
    }
    let entry = server_entry(&config)?;
    // 网盘选了整包上传：模组也进同一个包，不再逐文件传
    let packed = is_storage(&entry) && cloud_storage::packed(&uuid);
    // 模组与资源包按文件处理：有在线信息只记清单，其余传文件；配置文件仍走配置同步
    let (files, plain): (Vec<String>, Vec<String>) = if packed {
        (Vec::new(), paths)
    } else {
        paths.into_iter().partition(|path| cloud_files::is_scope(path))
    };

    let mut changed = false;
    if !plain.is_empty() {
        changed = upload_plain(&uuid, &config, &entry, &plain, &app).await?;
        // 这一批传完就先记账：模组那批失败或被关窗打断，也不影响这里的「已同步」
        mark_synced(&uuid, &plain)?;
    }
    if !files.is_empty() {
        let task = instance_task::begin(&uuid)?;
        let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
        let sync = launch_gate::begin_sync(id)?;
        let op = begin_op();
        let cancel = op.token();
        // 算哈希要逐个读完模组文件，几百 MB 时不能占着 async 工作线程
        let handle = app.clone();
        let owner = uuid.clone();
        let runtime = tokio::runtime::Handle::current();
        let progress = move |stage: &str, done: u32, total: u32, name: &str| {
            report(&handle, stage, done, total, name)
        };
        // 闭包要拿走清单，外面还要用它记账
        let batch = files.clone();
        let job = tauri::async_runtime::spawn_blocking(move || {
            let (_task, _sync, _op) = (task, sync, op);
            runtime.block_on(async move {
                let request = cloud_files::upload(&owner, &config, &entry, &files, &progress);
                tokio::select! {
                    _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                    result = request => result,
                }
            })
        });
        let result = job.await.map_err(|_| "err.cloudIo".to_string())?;
        changed |= result?;
        mark_synced(&uuid, &batch)?;
    }
    report(&app, "finish", 1, 1, "");
    Ok(changed)
}

/// 上传配置文件与模组目录之外的固定路径，两种协议各走自己的通道
async fn upload_plain(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    paths: &[String],
    app: &Option<AppHandle>,
) -> Result<bool, String> {
    if is_storage(entry) {
        let task = instance_task::begin(uuid)?;
        let id = Uuid::parse_str(uuid).map_err(|_| err_keys::UUID.to_string())?;
        let sync = launch_gate::begin_sync(id)?;
        let op = begin_op();
        let cancel = op.token();
        report(app, "upload", 0, 0, "");
        let owner = uuid.to_string();
        let remote = config.clone();
        let server = entry.clone();
        let files = paths.to_vec();
        let runtime = tokio::runtime::Handle::current();
        // 网盘是逐文件 PUT：把当前文件与件数报给界面，不然几千个文件只看到一条滚动条
        let handle = app.clone();
        let progress = move |done: u32, total: u32, name: &str| {
            report(&handle, "upload", done, total, name)
        };
        let job = tauri::async_runtime::spawn_blocking(move || {
            let (_task, _sync, _op) = (task, sync, op);
            runtime.block_on(async move {
                let request = cloud_storage::upload_config_selected(
                    &owner, &remote, &server, &files, &progress,
                );
                tokio::select! {
                    _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                    result = request => result,
                }
            })
        });
        let result = job.await.map_err(|_| "err.cloudIo".to_string())?;
        report(app, "finish", 1, 1, "");
        return result;
    }
    let task = instance_task::begin(uuid)?;
    let id = Uuid::parse_str(uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(id)?;
    let instance = parse_instance(uuid)?;
    let root = instance.read().unwrap().get_base_path();
    let client = client(config)?;
    let op = begin_op();
    let cancel = op.token();
    let paths = paths.to_vec();
    let remote = config.remote_uuid.clone();
    let runtime = tokio::runtime::Handle::current();
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let progress = |stage: &str, done: u32, total: u32| {
                report(&handle, stage, done, total, "");
            };
            let request = client.upload_config_selected_with(&remote, &root, &paths, &progress);
            tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result.map_err(|error| error.text()),
            }
        })
    })
    .await
    .map_err(|_| "err.cloudIo".to_string())?
}


/// 开启或暂停云端实例，暂停保留云端存档。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `enabled`: 是否开放同步
///
/// # 返回值
///
/// 服务端确认后的结果。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_set_enabled(
    uuid: String,
    config: CloudConfigDto,
    enabled: bool,
) -> Result<(), String> {
    let config = normalize(config)?;
    if is_storage(&server_entry(&config)?) {
        // 存储型同步没有"暂停"：目录在就同步，直接当成功
        return Ok(());
    }
    let _task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let _sync = launch_gate::begin_sync(id)?;
    let instance = parse_instance(&uuid)?;
    let name = instance.read().unwrap().name.clone();
    let client = client(&config)?;
    let op = begin_op();
    let token = op.token();
    tokio::select! {
        _ = token.cancelled() => Err(err_keys::CANCELLED.into()),
        result = client.set_enabled(&config.remote_uuid, &name, enabled) =>
            result.map_err(|error| error.text()),
    }
}
