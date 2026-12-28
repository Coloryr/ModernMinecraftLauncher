//! 设置窗口的云服务器管理：列表、连接状态检测与连接链接。

use std::{
    collections::{HashMap, HashSet},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter};
use uuid::Uuid;

use crate::{
    config::{
        cloud::{self, CloudServer},
        integrations,
    },
    err_keys,
    dtos::integration_dto::{
        CloudConfigDto, CloudServerDto, CloudServerStatusDto, CloudServerTestDto,
    },
    listens,
    windows::cloud::links::{client, server_dto},
};

/// 云服务器列表变更后通知各窗口重拉
///
/// - `app`: 应用句柄，事件发往所有窗口
#[gui_macros::emit]
pub(super) fn emit_cloud_server_change(app: &AppHandle) {
    let _ = app.emit(listens::CLOUD_SERVER_CHANGE, ());
}

/// 状态缓存有效期；过期后下次读取会重新检测
const STATUS_TTL: Duration = Duration::from_secs(300);

/// 上次检测结果，按服务器 id 缓存，带检测时刻
///
/// 只做"少打一次网络"的短时缓存：过了 [`STATUS_TTL`] 就当没有，
/// 否则设置页整场会话都显示启动那一刻的结果。
static STATUS_CACHE: LazyLock<Mutex<HashMap<Uuid, (Instant, CloudServerStatusDto)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 启动时探测可参与实例同步的云服务器（MML、OpenList、OneDrive 与 Google Drive），供主窗口提示离线。
///
/// # 返回值
///
/// 每台服务器的连通状态；没有服务器时为空表。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub async fn settings_cloud_test_servers() -> Vec<CloudServerTestDto> {
    let mut results = Vec::new();
    for item in cloud::get().servers.iter() {
        let (online, error) = match item.kind {
            cloud::Kind::Mml => {
                let Some(server) = item.mml() else {
                    continue;
                };
                let config = CloudConfigDto {
                    server: server.server.clone(),
                    server_key: server.server_key.clone(),
                    client_key: server.client_key.clone(),
                    remote_uuid: String::new(),
                    server_id: server.id.to_string(),
                };
                match client(&config) {
                    Ok(api) => match api.storage().await {
                        Ok(_) => (true, String::new()),
                        Err(reason) => (false, reason.key.to_string()),
                    },
                    Err(reason) => (false, reason),
                }
            }
            cloud::Kind::Openlist => {
                let Some(server) = item.openlist() else {
                    continue;
                };
                match mml_cloud::openlist::Client::new(server) {
                    Ok(api) => match api.test().await {
                        Ok(()) => (true, String::new()),
                        Err(reason) => (false, reason.key.to_string()),
                    },
                    Err(reason) => (false, reason.key.to_string()),
                }
            }
            cloud::Kind::Onedrive => {
                let Some(account) = item.onedrive() else {
                    continue;
                };
                match mml_cloud::onedrive::Client::new(account) {
                    Ok(api) => match api.list("/").await {
                        Ok(_) => (true, String::new()),
                        Err(reason) => (false, reason.key.to_string()),
                    },
                    Err(reason) => (false, reason.key.to_string()),
                }
            }
            cloud::Kind::Google => {
                let Some(account) = item.google() else {
                    continue;
                };
                match mml_cloud::google::Client::new(account) {
                    Ok(api) => match api.list("/").await {
                        Ok(_) => (true, String::new()),
                        Err(reason) => (false, reason.key.to_string()),
                    },
                    Err(reason) => (false, reason.key.to_string()),
                }
            }
        };
        results.push(CloudServerTestDto {
            id: item.id.to_string(),
            name: item.name.clone(),
            online,
            error,
        });
    }
    results
}

/// 检测一台云服务器
///
/// - `entry`: 云服务器条目
///
/// # 返回值
///
/// 连接状态与容量；失败时 `error` 是错误键
async fn check_status(entry: cloud::Server) -> CloudServerStatusDto {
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
        cloud::Kind::Google => {
            if let Some(account) = entry.google() {
                match mml_cloud::google::Client::new(account) {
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
    status
}

/// 逐台检查云服务器：连接状态与容量占用。
///
/// - `force`: 是否重新检测；false 时已检测过的服务器直接返回缓存
///
/// # 返回值
///
/// 每台服务器的状态；各类都可能带 used / quota，OpenList 需要服务端允许展示存储详情。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub async fn settings_cloud_server_statuses(force: bool) -> Vec<CloudServerStatusDto> {
    let entries = cloud::get().servers;
    // 列表变了就丢掉已删除的缓存，避免缓存越攒越多
    let ids: HashSet<Uuid> = entries.iter().map(|entry| entry.id).collect();
    STATUS_CACHE.lock().unwrap().retain(|id, _| ids.contains(id));

    // 缓存命中的直接返回，其余并发检测：一台服务器慢不会把整页拖在「检测中」
    let mut results: Vec<(usize, CloudServerStatusDto)> = Vec::new();
    let mut pending = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        let cached = if force {
            None
        } else {
            STATUS_CACHE
                .lock()
                .unwrap()
                .get(&entry.id)
                .and_then(|(at, status)| (at.elapsed() < STATUS_TTL).then(|| status.clone()))
        };
        match cached {
            Some(status) => results.push((index, status)),
            None => pending.push((index, entry)),
        }
    }

    let mut tasks = tokio::task::JoinSet::new();
    for (index, entry) in pending {
        let id = entry.id;
        tasks.spawn(async move { (index, id, check_status(entry).await) });
    }
    while let Some(joined) = tasks.join_next().await {
        if let Ok((index, id, status)) = joined {
            STATUS_CACHE
                .lock()
                .unwrap()
                .insert(id, (Instant::now(), status.clone()));
            results.push((index, status));
        }
    }
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, status)| status).collect()
}

/// 列出设置里添加的云服务器（各类共用一份列表）。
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

/// 修改一台云服务器的显示名。
///
/// - `app`: 应用句柄，改名后广播列表变更
/// - `id`: 服务器 id
/// - `name`: 新的显示名，会去掉首尾空白
///
/// # 返回值
///
/// 改名后的服务器；名称为空返回 `err.cloudNameEmpty`，id 不存在返回 `err.cloudNoServer`。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_cloud_rename_server(
    app: AppHandle,
    id: String,
    name: String,
) -> Result<CloudServerDto, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("err.cloudNameEmpty".into());
    }
    let id = Uuid::parse_str(&id).map_err(|_| err_keys::UUID.to_string())?;
    let mut renamed = None;
    cloud::update(|value| {
        if let Some(server) = value.servers.iter_mut().find(|server| server.id == id) {
            server.name = name.to_string();
            renamed = Some(server_dto(server));
        }
    });
    let renamed = renamed.ok_or_else(|| "err.cloudNoServer".to_string())?;
    emit_cloud_server_change(&app);
    Ok(renamed)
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
