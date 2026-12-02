//! 存档云同步只在实例停止时运行，窗口关闭时取消网络请求。
//!
//! 同步顺序：先实例配置与模组，再存档。实例配置只覆盖固定路径，不碰存档与日志。

use super::{model, parse_instance};
use crate::{
    config::{
        cloud::{self, CloudServer},
        integrations,
    },
    dtos::integration_dto::{
        CloudBackupDto, CloudConfigDto, CloudConfigFileDto, CloudInstanceDto, CloudServerDto,
        CloudServerStatusDto, CloudServerTestDto, CloudStatusDto, CloudWorldDto,
    },
    err_keys,
    gui_setting::{self, GameCloudSettingObj},
    windows::{instance_task, main::launch_gate},
};
use mml_cloud::{
    archive,
    client::{Client, Settings},
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    sync::{LazyLock, Mutex},
};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

use crate::listens;

/// 云服务器列表变更后通知各窗口重拉
///
/// - `app`: 应用句柄，事件发往所有窗口
#[gui_macros::emit]
pub(super) fn emit_cloud_server_change(app: &AppHandle) {
    let _ = app.emit(listens::CLOUD_SERVER_CHANGE, ());
}

/// 上次检测结果，按服务器 id 缓存
static STATUS_CACHE: LazyLock<Mutex<HashMap<Uuid, CloudServerStatusDto>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 实例同步的文件范围：模组、模组配置与游戏选项，存档单独同步。
fn instance_paths() -> Vec<String> {
    let game = mml_names::names::GAME_DIR;
    // game.json 也上传：换电脑后要按它重建 game version / loader
    let mut paths = vec!["game.json".to_string()];
    paths.extend(
        [
            "config",
            "defaultconfigs",
            "kubejs",
            "scripts",
            "mods",
            "resourcepacks",
            "options.txt",
            "optionsof.txt",
            "servers.dat",
        ]
        .into_iter()
        .map(|item| format!("{game}/{item}")),
    );
    paths
}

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
    let modified = meta
        .modified()
        .ok()
        .map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339())
        .unwrap_or_default();
    out.push(CloudConfigFileDto {
        path: rel.to_string(),
        size: meta.len(),
        modified,
    });
    Ok(())
}

/// 服务端只回原始 Base64 PNG，界面要 data URL。
/// 把云同步绑定写进实例自己的 gui_setting.json。
fn bind_instance(instance: &mml_game::GameInstance, server: Uuid, remote: Uuid) {
    let game = instance.read().unwrap();
    let mut settings = gui_setting::load(&game);
    settings.cloud = GameCloudSettingObj {
        server: Some(server),
        remote_uuid: Some(remote),
    };
    gui_setting::save(&game, &settings);
}

fn icon_url(icon: &str) -> String {
    if icon.is_empty() {
        String::new()
    } else {
        format!("data:image/png;base64,{icon}")
    }
}

/// 组装当前实例的云连接参数
///
/// 绑定优先取实例 `gui_setting.json` 的 `Cloud` 段，旧版全局绑定只作迁移兜底。
///
/// - `uuid`: 本地实例 uuid，只用来校验与查绑定
///
/// # 返回值
///
/// 见 [`CloudConfigDto`]；uuid 非法返回 `err.uuid`，实例不存在返回 `err.gameNotFound`
fn connection(uuid: &str, server_id: Option<&str>) -> Result<CloudConfigDto, String> {
    let id = Uuid::parse_str(uuid).map_err(|_| err_keys::UUID.to_string())?;
    let instance = parse_instance(uuid)?;
    let bindings = integrations::get();
    let list = cloud::get();
    // 绑定存在实例自己的 gui_setting.json；旧版 integrations.json 绑定在这里迁移
    let mut settings = gui_setting::load(&instance.read().unwrap());
    if (settings.cloud.server.is_none() || settings.cloud.remote_uuid.is_none())
        && let Some(binding) = bindings.cloud_bindings.get(&id)
    {
        settings.cloud = GameCloudSettingObj {
            server: Some(binding.server),
            remote_uuid: Some(binding.remote_uuid),
        };
        gui_setting::save(&instance.read().unwrap(), &settings);
    }
    let (bound_server, bound_remote) = match (settings.cloud.server, settings.cloud.remote_uuid) {
        (Some(server), Some(remote)) => (Some(server), Some(remote)),
        _ => bindings
            .cloud_bindings
            .get(&id)
            .map(|binding| (Some(binding.server), Some(binding.remote_uuid)))
            .unwrap_or((None, None)),
    };
    let find = |server: Uuid| list
        .mml_servers()
        .find(|item| item.id == server)
        .and_then(|item| item.mml());
    let server = match server_id {
        Some(text) => {
            let server_id = Uuid::parse_str(text).map_err(|_| err_keys::UUID.to_string())?;
            find(server_id).ok_or_else(|| "err.cloudNoServer".to_string())?
        }
        None => bound_server
            .and_then(find)
            .or_else(|| list.mml_servers().next().and_then(|item| item.mml()))
            .ok_or_else(|| "err.cloudNoServer".to_string())?,
    };
    let remote = bound_remote
        .filter(|_| bound_server == Some(server.id))
        .unwrap_or(id);
    Ok(CloudConfigDto {
        server: server.server,
        server_key: server.server_key,
        client_key: server.client_key,
        remote_uuid: remote.to_string(),
        server_id: server.id.to_string(),
    })
}

/// 归一连接参数：校验云端 uuid，去掉服务器地址的尾部斜杠
///
/// - `config`: 界面传进来的连接参数
///
/// # 返回值
///
/// 归一后的参数；云端 uuid 不是合法 uuid 时返回 `err.cloudSettings`
fn normalize(mut config: CloudConfigDto) -> Result<CloudConfigDto, String> {
    config.remote_uuid = Uuid::parse_str(config.remote_uuid.trim())
        .map_err(|_| "err.cloudSettings".to_string())?
        .to_string();
    config.server = config.server.trim().trim_end_matches('/').into();
    Ok(config)
}

/// 按连接参数建云客户端
///
/// - `config`: 已归一的连接参数
///
/// # 返回值
///
/// 见 [`Client`]；服务器地址或密钥不被接受时返回错误键
fn client(config: &CloudConfigDto) -> Result<Client, String> {
    Client::new(Settings {
        server: config.server.clone(),
        server_key: config.server_key.clone(),
        client_key: config.client_key.clone(),
    })
    .map_err(|error| error.key.to_string())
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

/// 读取实例已绑定的云同步服务器 id。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 已绑定的服务器 id；没有绑定时为空
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub fn resource_cloud_bound_server(uuid: String) -> Result<Option<String>, String> {
    let instance = parse_instance(&uuid)?;
    let settings = gui_setting::load(&instance.read().unwrap());
    if let Some(server) = settings.cloud.server {
        return Ok(Some(server.to_string()));
    }
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    Ok(integrations::get()
        .cloud_bindings
        .get(&id)
        .map(|binding| binding.server.to_string()))
}

/// 获取当前实例的云连接和远端绑定。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 连接参数；首次使用时以本地 UUID 作为远端 UUID。
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub fn resource_cloud_get_config(
    uuid: String,
    server_id: Option<String>,
) -> Result<CloudConfigDto, String> {
    connection(&uuid, server_id.as_deref())
}

/// 启动时探测所有云同步服务器，供主窗口提示离线。
///
/// # 返回值
///
/// 每台服务器的连通状态；没有服务器时为空表。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub async fn settings_cloud_test_servers() -> Vec<CloudServerTestDto> {
    let mut results = Vec::new();
    for item in cloud::get().mml_servers() {
        let Some(server) = item.mml() else {
            continue;
        };
        let config = CloudConfigDto {
            server: server.server.clone(),
            server_key: server.server_key,
            client_key: server.client_key,
            remote_uuid: String::new(),
            server_id: server.id.to_string(),
        };
        let (online, error) = match client(&config) {
            Ok(api) => match api.storage().await {
                Ok(_) => (true, String::new()),
                Err(reason) => (false, reason.key.to_string()),
            },
            Err(reason) => (false, reason),
        };
        results.push(CloudServerTestDto {
            id: server.id.to_string(),
            name: server.name,
            online,
            error,
        });
    }
    results
}

/// 逐台检查云服务器：连接状态与容量占用。
///
/// - `force`: 是否重新检测；false 时已检测过的服务器直接返回缓存
///
/// # 返回值
///
/// 每台服务器的状态；三类都可能带 used / quota，OpenList 需要服务端允许展示存储详情。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub async fn settings_cloud_server_statuses(force: bool) -> Vec<CloudServerStatusDto> {
    let entries = cloud::get().servers;
    // 列表变了就丢掉已删除的缓存，避免缓存越攒越多
    let ids: HashSet<Uuid> = entries.iter().map(|entry| entry.id).collect();
    STATUS_CACHE.lock().unwrap().retain(|id, _| ids.contains(id));

    let mut results = Vec::new();
    for entry in entries {
        let cached = if force {
            None
        } else {
            STATUS_CACHE.lock().unwrap().get(&entry.id).cloned()
        };
        if let Some(status) = cached {
            results.push(status);
            continue;
        }
        let mut status = CloudServerStatusDto {
            id: entry.id.to_string(),
            online: false,
            error: String::new(),
            used: 0,
            quota: 0,
            has_capacity: false,
        };
        match entry.kind {
            cloud::Kind::Mml => {
                if let Some(server) = entry.mml() {
                    let config = CloudConfigDto {
                        server: server.server.clone(),
                        server_key: server.server_key,
                        client_key: server.client_key,
                        remote_uuid: String::new(),
                        server_id: server.id.to_string(),
                    };
                    match client(&config) {
                        Ok(api) => match api.storage().await {
                            Ok(storage) => {
                                status.online = true;
                                status.used = storage.used;
                                status.quota = storage.size;
                                status.has_capacity = true;
                            }
                            Err(error) => status.error = error.key.to_string(),
                        },
                        Err(error) => status.error = error,
                    }
                }
            }
            cloud::Kind::Openlist => {
                if let Some(server) = entry.openlist() {
                    match mml_cloud::openlist::Client::new(server) {
                        Ok(api) => match api.test().await {
                            Ok(()) => {
                                status.online = true;
                                if let Ok(Some(quota)) = api.quota().await {
                                    status.used = quota.used;
                                    status.quota = quota.total;
                                    status.has_capacity = true;
                                }
                            }
                            Err(error) => status.error = error.key.to_string(),
                        },
                        Err(error) => status.error = error.key.to_string(),
                    }
                }
            }
            cloud::Kind::Onedrive => {
                if let Some(account) = entry.onedrive() {
                    match mml_cloud::onedrive::Client::new(account) {
                        Ok(api) => match api.list("/").await {
                            Ok(_) => {
                                status.online = true;
                                if let Ok(Some(quota)) = api.quota().await {
                                    status.used = quota.used;
                                    status.quota = quota.total;
                                    status.has_capacity = true;
                                }
                            }
                            Err(error) => status.error = error.key.to_string(),
                        },
                        Err(error) => status.error = error.key.to_string(),
                    }
                }
            }
        }
        STATUS_CACHE.lock().unwrap().insert(entry.id, status.clone());
        results.push(status);
    }
    results
}

/// 读取某台云服务器下这个实例的连接参数，不写绑定。
///
/// - `uuid`: 本地实例 UUID
/// - `server_id`: 服务器 id
///
/// # 返回值
///
/// 连接参数；还没绑定云端实例时远端 UUID 用本机 UUID 占位。
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub fn resource_cloud_select_server(
    uuid: String,
    server_id: String,
) -> Result<CloudConfigDto, String> {
    parse_instance(&uuid)?;
    let server = Uuid::parse_str(&server_id).map_err(|_| err_keys::UUID.to_string())?;
    if !cloud::get()
        .mml_servers()
        .any(|item| item.id == server)
    {
        return Err("err.cloudNoServer".into());
    }
    connection(&uuid, Some(&server_id))
}

/// 在云端新建一个实例，并把本地实例绑定到它。
///
/// - `uuid`: 本地实例 UUID
/// - `server_id`: 服务器 id
///
/// # 返回值
///
/// 新云端实例的连接参数；远端 UUID 是新生成的，不会复用本地 UUID。
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_cloud_new_instance(
    uuid: String,
    server_id: String,
) -> Result<CloudConfigDto, String> {
    let instance = parse_instance(&uuid)?;
    let server = Uuid::parse_str(&server_id).map_err(|_| err_keys::UUID.to_string())?;
    let remote = Uuid::new_v4();
    let name = instance.read().unwrap().name.clone();
    let current = connection(&uuid, Some(&server_id))?;
    let client = client(&current)?;
    client
        .set_enabled(&remote.to_string(), &name, true)
        .await
        .map_err(|error| error.key.to_string())?;
    bind_instance(&instance, server, remote);
    connection(&uuid, Some(&server_id))
}

/// 把一个已有云端实例绑定到本地实例。
///
/// - `uuid`: 本地实例 UUID
/// - `server_id`: 服务器 id
/// - `remote_uuid`: 另一台电脑创建时用的云端实例 UUID
///
/// # 返回值
///
/// 绑定后的连接参数；云端实例不存在或未启用时返回服务端错误。
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_cloud_bind_instance(
    uuid: String,
    server_id: String,
    remote_uuid: String,
) -> Result<CloudConfigDto, String> {
    let instance = parse_instance(&uuid)?;
    let server = Uuid::parse_str(&server_id).map_err(|_| err_keys::UUID.to_string())?;
    let remote = Uuid::parse_str(&remote_uuid).map_err(|_| err_keys::UUID.to_string())?;
    let name = instance.read().unwrap().name.clone();
    let current = connection(&uuid, Some(&server_id))?;
    let client = client(&current)?;
    client
        .set_enabled(&remote.to_string(), &name, true)
        .await
        .map_err(|error| error.key.to_string())?;
    bind_instance(&instance, server, remote);
    connection(&uuid, Some(&server_id))
}

/// 解析服务器生成的连接链接。
///
/// - `uuid`: 本地实例 UUID，链接没带云端实例时用它补默认值
/// - `link`: 粘贴进来的链接
///
/// # 返回值
///
/// 可直接填进连接表单的参数；链接损坏时返回 `err.cloudSettings`。
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub fn resource_cloud_parse_link(uuid: String, link: String) -> Result<CloudConfigDto, String> {
    parse_instance(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let link = mml_cloud::link::decode(&link).map_err(|error| error.key.to_string())?;
    let remote_uuid = if link.remote_uuid.is_empty() {
        id
    } else {
        Uuid::parse_str(&link.remote_uuid).map_err(|_| "err.cloudSettings".to_string())?
    };
    Ok(CloudConfigDto {
        server: link.settings.server,
        server_key: link.settings.server_key,
        client_key: link.settings.client_key,
        remote_uuid: remote_uuid.to_string(),
        server_id: String::new(),
    })
}

/// 生成分享给另一台电脑的实例链接，带上当前云端实例 UUID。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
///
/// # 返回值
///
/// 可粘贴的链接；参数非法时返回错误键。
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub fn resource_cloud_make_link(uuid: String, config: CloudConfigDto) -> Result<String, String> {
    parse_instance(&uuid)?;
    let config = normalize(config)?;
    Ok(mml_cloud::link::encode(
        &Settings {
            server: config.server,
            server_key: config.server_key,
            client_key: config.client_key,
        },
        &config.remote_uuid,
        "",
    ))
}

fn server_dto(server: &cloud::Server) -> CloudServerDto {
    CloudServerDto {
        id: server.id.to_string(),
        kind: match server.kind {
            cloud::Kind::Mml => "mml",
            cloud::Kind::Openlist => "openlist",
            cloud::Kind::Onedrive => "onedrive",
        }
        .to_string(),
        name: server.name.clone(),
        server: server.server.clone(),
        server_key: server.server_key.clone(),
        client_key: server.client_key.clone(),
        username: server.username.clone(),
        email: server.email.clone(),
    }
}

/// 列出设置里添加的云服务器（三类共用一份列表）。
///
/// # 返回值
///
/// 按添加顺序排列的服务器；没有服务器时为空表。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_cloud_servers() -> Vec<CloudServerDto> {
    cloud::get().servers.iter().map(server_dto).collect()
}

/// 解析连接链接，供设置页预览服务器地址与密钥。
///
/// - `link`: 服务器生成的 `mmlcloud://` 链接
///
/// # 返回值
///
/// 链接里的连接参数；链接损坏时返回 `err.cloudSettings`。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_cloud_parse_link(link: String) -> Result<CloudConfigDto, String> {
    let link = mml_cloud::link::decode(&link).map_err(|error| error.key.to_string())?;
    Ok(CloudConfigDto {
        server: link.settings.server,
        server_key: link.settings.server_key,
        client_key: link.settings.client_key,
        remote_uuid: link.remote_uuid,
        server_id: String::new(),
    })
}

/// 添加一台 MML 云同步服务器。
///
/// - `app`: 应用句柄，添加后广播列表变更
/// - `name`: 显示名；空串时用服务器主机名
/// - `link`: 服务器生成的 `mmlcloud://` 链接
///
/// # 返回值
///
/// 新服务器；链接损坏或地址密钥不被接受时返回错误键。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_cloud_add_server(
    app: AppHandle,
    name: String,
    link: String,
) -> Result<CloudServerDto, String> {
    let parsed = settings_cloud_parse_link(link)?;
    let _ = client(&parsed)?;
    let host = parsed
        .server
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("MML Cloud")
        .to_string();
    let name = name.trim();
    let name = if name.is_empty() { host } else { name.to_string() };
    let entry = cloud::Server::from_mml(CloudServer {
        id: Uuid::new_v4(),
        name,
        server: parsed.server,
        server_key: parsed.server_key,
        client_key: parsed.client_key,
    });
    let mut added = None;
    cloud::update(|value| {
        if let Some(existing) = value.servers.iter().find(|server| {
            server.kind == cloud::Kind::Mml
                && server.server == entry.server
                && server.client_key == entry.client_key
        }) {
            added = Some(server_dto(existing));
            return;
        }
        added = Some(server_dto(&entry));
        value.servers.push(entry);
    });
    let added = added.ok_or_else(|| "err.cloudIo".to_string())?;
    emit_cloud_server_change(&app);
    Ok(added)
}

/// 删除一台云服务器，并清掉指向它的实例绑定。
///
/// - `app`: 应用句柄，删除后广播列表变更
/// - `id`: 服务器 id
///
/// # 返回值
///
/// 删除成功时返回空结果；id 非法或不存在返回 `err.cloudNoServer`。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_cloud_remove_server(app: AppHandle, id: String) -> Result<(), String> {
    let id = Uuid::parse_str(&id).map_err(|_| err_keys::UUID.to_string())?;
    let mut removed = false;
    cloud::update(|value| {
        let before = value.servers.len();
        value.servers.retain(|server| server.id != id);
        removed = value.servers.len() != before;
    });
    if !removed {
        return Err("err.cloudNoServer".into());
    }
    integrations::update(|value| {
        value.cloud_bindings.retain(|_, binding| binding.server != id);
    });
    emit_cloud_server_change(&app);
    Ok(())
}

/// 查询云空间、实例开关、实例配置与云端存档。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
///
/// # 返回值
///
/// 云端状态；网络错误或窗口关闭时返回错误键。
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_cloud_status(
    uuid: String,
    config: CloudConfigDto,
) -> Result<CloudStatusDto, String> {
    parse_instance(&uuid)?;
    let config = normalize(config)?;
    let client = client(&config)?;
    let model = model::window_model(&uuid)?;
    let op = model.begin();
    let cancel = op.token();
    let request = async {
        let storage = client.storage().await?;
        let state = client.state(&config.remote_uuid).await?;
        let instance = if state.have {
            match client.config_info(&config.remote_uuid).await {
                Ok(info) => CloudInstanceDto {
                    exists: true,
                    time: info.time,
                    size: info.size,
                    files: info.files,
                },
                Err(error) if error.key == "err.cloudMissing" => CloudInstanceDto {
                    exists: false,
                    time: String::new(),
                    size: 0,
                    files: 0,
                },
                Err(error) => return Err(error),
            }
        } else {
            CloudInstanceDto {
                exists: false,
                time: String::new(),
                size: 0,
                files: 0,
            }
        };
        let worlds = if state.have {
            client.worlds(&config.remote_uuid).await?
        } else {
            Vec::new()
        };
        Ok::<_, mml_cloud::Error>(CloudStatusDto {
            enabled: state.have,
            used: storage.used,
            quota: storage.size,
            instance,
            worlds: worlds
                .into_iter()
                .map(|world| CloudWorldDto {
                    name: world.name,
                    time: world.time,
                    files: world.files.len() as u32,
                    size: world.size,
                    backups: world.backups,
                    icon: icon_url(&world.icon),
                })
                .collect(),
        })
    };
    tokio::select! {
        _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
        result = request => result.map_err(|error| error.key.to_string()),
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
#[gui_macros::ipc_group("resource")]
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
    let task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(id)?;
    let instance = parse_instance(&uuid)?;
    let (root, backups) = {
        let game = instance.read().unwrap();
        (
            game.get_base_path(),
            game.get_backup_path().join("cloud").join("instance"),
        )
    };
    let client = client(&config)?;
    let model = model::window_model(&uuid)?;
    let op = model.begin();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request = async {
                if direction == "upload" {
                    let paths = instance_paths();
                    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
                    let manifest = archive::scan_paths(&root, &refs)?;
                    client
                        .upload_config(&config.remote_uuid, &root, &manifest)
                        .await
                } else {
                    let paths = instance_paths();
                    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
                    let manifest = archive::scan_paths(&root, &refs)?;
                    client
                        .download_config(&config.remote_uuid, &root, &backups, &manifest)
                        .await
                }
            };
            tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result.map_err(|error| error.key.to_string()),
            }
        })
    })
    .await
    .map_err(|_| "err.cloudIo".to_string())?
}

/// 列出本地实例里参与云同步的配置文件。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 按路径排序的本地文件；只读目录与大小，不算哈希
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub fn resource_cloud_config_files(uuid: String) -> Result<Vec<CloudConfigFileDto>, String> {
    let instance = parse_instance(&uuid)?;
    let root = instance.read().unwrap().get_base_path();
    let mut files = Vec::new();
    for rel in instance_paths() {
        collect_config_files(&root, &rel, &mut files).map_err(|_| "err.cloudIo".to_string())?;
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

/// 上传选中的配置文件和模组。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
/// - `paths`: 选中的相对路径，来自配置文件列表
///
/// # 返回值
///
/// true 表示有内容变化；未选中的路径保持云端版本，不会删除云端文件
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_cloud_upload_config(
    uuid: String,
    config: CloudConfigDto,
    paths: Vec<String>,
) -> Result<bool, String> {
    let config = normalize(config)?;
    if paths.is_empty() {
        return Ok(false);
    }
    let task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(id)?;
    let instance = parse_instance(&uuid)?;
    let root = instance.read().unwrap().get_base_path();
    let client = client(&config)?;
    let model = model::window_model(&uuid)?;
    let op = model.begin();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request = client.upload_config_selected(&config.remote_uuid, &root, &paths);
            tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result.map_err(|error| error.key.to_string()),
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
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_cloud_set_enabled(
    uuid: String,
    config: CloudConfigDto,
    enabled: bool,
) -> Result<(), String> {
    let config = normalize(config)?;
    let _task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let _sync = launch_gate::begin_sync(id)?;
    let instance = parse_instance(&uuid)?;
    let name = instance.read().unwrap().name.clone();
    let client = client(&config)?;
    let model = model::window_model(&uuid)?;
    let op = model.begin();
    let token = op.token();
    tokio::select! {
        _ = token.cancelled() => Err(err_keys::CANCELLED.into()),
        result = client.set_enabled(&config.remote_uuid, &name, enabled) =>
            result.map_err(|error| error.key.to_string()),
    }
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
#[gui_macros::ipc_group("resource")]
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
    let task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(id)?;
    let (root, backups) = save_dirs(&uuid, &name)?;
    let client = client(&config)?;
    let model = model::window_model(&uuid)?;
    let op = model.begin();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    tauri::async_runtime::spawn_blocking(move || {
        // 取消只打断网络等待，磁盘提交结束后才释放实例预约。
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request = async {
                match direction.as_str() {
                    "upload" => client.upload(&config.remote_uuid, &name, &root).await,
                    "download" => {
                        client
                            .download(&config.remote_uuid, &name, &root, &backups)
                            .await
                    }
                    _ => client
                        .delete(&config.remote_uuid, &name)
                        .await
                        .map(|_| true),
                }
            };
            tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result.map_err(|error| error.key.to_string()),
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
#[gui_macros::ipc_group("resource")]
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
    let model = model::window_model(&uuid)?;
    let op = model.begin();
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
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_cloud_upload_backup(
    uuid: String,
    config: CloudConfigDto,
    name: String,
    note: String,
) -> Result<CloudBackupDto, String> {
    let config = normalize(config)?;
    archive::validate_name(&name).map_err(|error| error.key.to_string())?;
    let task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(id)?;
    let (root, _) = save_dirs(&uuid, &name)?;
    let client = client(&config)?;
    let model = model::window_model(&uuid)?;
    let op = model.begin();
    let cancel = op.token();
    let runtime = tokio::runtime::Handle::current();
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request = client.upload_world_backup(&config.remote_uuid, &name, &root, &note);
            tokio::select! {
                _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
                result = request => result
                    .map(|backup| CloudBackupDto {
                        id: backup.id,
                        time: backup.time,
                        note: backup.note,
                        size: backup.size,
                        files: backup.files,
                        icon: icon_url(&backup.icon),
                    })
                    .map_err(|error| error.key.to_string()),
            }
        })
    })
    .await
    .map_err(|_| "err.cloudIo".to_string())?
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
#[gui_macros::ipc_group("resource")]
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
    let model = model::window_model(&uuid)?;
    let op = model.begin();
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
#[gui_macros::ipc_group("resource")]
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
    let model = model::window_model(&uuid)?;
    let op = model.begin();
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
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub fn resource_cloud_open_backups(uuid: String) -> Result<(), String> {
    let instance = parse_instance(&uuid)?;
    let path = instance.read().unwrap().get_backup_path().join("cloud");
    std::fs::create_dir_all(&path).map_err(|_| "err.cloudIo".to_string())?;
    mml_sys::open_helper::open_dir(&path);
    Ok(())
}
