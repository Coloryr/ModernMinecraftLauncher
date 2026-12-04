//! 存档云同步只在实例停止时运行，窗口关闭时取消网络请求。
//!
//! 同步顺序：先实例配置与模组，再存档。实例配置只覆盖固定路径，不碰存档与日志。
//!
//! 取消令牌登记在本模块（cancel_ops），不挂资源窗口的模型：云窗口是静态窗口，
//! 挂到资源窗口上会变成「关资源窗口掐断云同步、关云窗口反而取消不了」。

use super::{cloud_files, cloud_storage, parse_instance};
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
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::listens;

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

/// 云同步窗口里正在跑的请求，关窗时统一取消
///
/// 取消令牌**不能**挂资源窗口的模型：那个模型属于资源管理窗口，关它会把云同步掐断，
/// 而关云窗口反倒取消不了。
static CLOUD_OPS: LazyLock<Mutex<HashMap<u64, CancellationToken>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 下一个请求的序号
static NEXT_OP: AtomicU64 = AtomicU64::new(0);

/// 一次云同步请求的守卫，Drop 时把令牌摘掉
struct OpGuard {
    /// 本请求的序号
    id: u64,
    /// 本请求的取消令牌
    token: CancellationToken,
}

impl OpGuard {
    /// 本请求的取消令牌，交给 tokio::select! 用
    ///
    /// # 返回值
    ///
    /// 与本请求共享取消状态的一份令牌
    fn token(&self) -> CancellationToken {
        self.token.clone()
    }
}

impl Drop for OpGuard {
    /// 请求结束或被打断时把令牌从表里摘掉
    fn drop(&mut self) {
        CLOUD_OPS.lock().unwrap().remove(&self.id);
    }
}

/// 登记一个在跑的请求
///
/// # 返回值
///
/// 见 [`OpGuard`]
fn begin_op() -> OpGuard {
    let id = NEXT_OP.fetch_add(1, Ordering::Relaxed);
    let token = CancellationToken::new();
    CLOUD_OPS.lock().unwrap().insert(id, token.clone());
    OpGuard { id, token }
}

/// 取消云同步窗口里全部在跑的请求，关窗前调用
pub(crate) fn cancel_ops() {
    for (_, token) in CLOUD_OPS.lock().unwrap().iter() {
        token.cancel();
    }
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

/// 存储型网盘的连接参数：没有服务端地址与密钥，只带服务器 id 与远端 UUID
fn storage_config(server: Uuid, remote: Uuid) -> CloudConfigDto {
    CloudConfigDto {
        server: String::new(),
        server_key: String::new(),
        client_key: String::new(),
        remote_uuid: remote.to_string(),
        server_id: server.to_string(),
    }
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
pub(super) fn client(config: &CloudConfigDto) -> Result<Client, String> {
    Client::new(Settings {
        server: config.server.clone(),
        server_key: config.server_key.clone(),
        client_key: config.client_key.clone(),
    })
    .map_err(|error| error.key.to_string())
}

/// 按连接参数里的服务器 id 取服务器条目
fn server_entry(config: &CloudConfigDto) -> Result<cloud::Server, String> {
    let id = Uuid::parse_str(&config.server_id).map_err(|_| err_keys::UUID.to_string())?;
    cloud::get()
        .entry(id)
        .cloned()
        .ok_or_else(|| "err.cloudNoServer".to_string())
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
    if let Some(id) = server_id.as_deref()
        && let Ok(id) = Uuid::parse_str(id)
        && cloud::get().entry(id).is_some_and(is_storage)
    {
        // 存储型同步没有服务端实例注册：远端 UUID 取实例自己的绑定，没有就用本地 UUID
        let instance = parse_instance(&uuid)?;
        let settings = gui_setting::load(&instance.read().unwrap());
        let remote = match (settings.cloud.server, settings.cloud.remote_uuid) {
            (Some(server), Some(remote)) if server == id => remote,
            _ => Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?,
        };
        return Ok(storage_config(id, remote));
    }
    connection(&uuid, server_id.as_deref())
}

/// 启动时探测可参与实例同步的云服务器（MML、OpenList 与 OneDrive），供主窗口提示离线。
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
    }
    status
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
    let entry = cloud::get()
        .entry(server)
        .cloned()
        .ok_or_else(|| err_keys::CLOUD_SERVER_GONE.to_string())?;
    if is_storage(&entry) {
        // 存储型同步没有服务端实例注册：只读连接参数。
        // 换下拉不该改绑定，绑定只由「新建云端实例」「绑定已有实例」写。
        return resource_cloud_get_config(uuid, Some(server_id));
    }
    if entry.kind != cloud::Kind::Mml {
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
    let id = Uuid::parse_str(&server_id).map_err(|_| err_keys::UUID.to_string())?;
    let entry = cloud::get()
        .entry(id)
        .cloned()
        .ok_or_else(|| "err.cloudNoServer".to_string())?;
    if is_storage(&entry) {
        let remote = Uuid::new_v4();
        cloud_storage::create_instance(&uuid, &entry, &remote.to_string()).await?;
        let instance = parse_instance(&uuid)?;
        bind_instance(&instance, id, remote);
        // 绑定异步落盘，紧接着 load 读到的还是旧文件；这里直接带上新远端
        let config = storage_config(id, remote);
        // 新建后先把实例元数据传上去，换电脑时才有版本、加载器、界面设置与图标
        cloud_files::upload_meta(&uuid, &config, &entry).await?;
        return Ok(config);
    }
    let instance = parse_instance(&uuid)?;
    let server = Uuid::parse_str(&server_id).map_err(|_| err_keys::UUID.to_string())?;
    let remote = Uuid::new_v4();
    let name = instance.read().unwrap().name.clone();
    let mut config = connection(&uuid, Some(&server_id))?;
    let client = client(&config)?;
    client
        .set_enabled(&remote.to_string(), &name, true)
        .await
        .map_err(|error| error.key.to_string())?;
    bind_instance(&instance, server, remote);
    config.remote_uuid = remote.to_string();
    cloud_files::upload_meta(&uuid, &config, &entry).await?;
    Ok(config)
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
    let id = Uuid::parse_str(&server_id).map_err(|_| err_keys::UUID.to_string())?;
    let entry = cloud::get()
        .entry(id)
        .cloned()
        .ok_or_else(|| "err.cloudNoServer".to_string())?;
    if is_storage(&entry) {
        let remote = Uuid::parse_str(&remote_uuid).map_err(|_| err_keys::UUID.to_string())?;
        if !cloud_storage::exists(&entry, &remote.to_string()).await? {
            return Err("err.cloudMissing".into());
        }
        let instance = parse_instance(&uuid)?;
        bind_instance(&instance, id, remote);
        return Ok(storage_config(id, remote));
    }
    let instance = parse_instance(&uuid)?;
    let server = Uuid::parse_str(&server_id).map_err(|_| err_keys::UUID.to_string())?;
    let remote = Uuid::parse_str(&remote_uuid).map_err(|_| err_keys::UUID.to_string())?;
    let name = instance.read().unwrap().name.clone();
    let mut config = connection(&uuid, Some(&server_id))?;
    let client = client(&config)?;
    client
        .set_enabled(&remote.to_string(), &name, true)
        .await
        .map_err(|error| error.key.to_string())?;
    bind_instance(&instance, server, remote);
    config.remote_uuid = remote.to_string();
    Ok(config)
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

/// 走存储协议的网盘：OpenList 与 OneDrive
fn is_storage(entry: &cloud::Server) -> bool {
    matches!(entry.kind, cloud::Kind::Openlist | cloud::Kind::Onedrive)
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
        return result;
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
                Some(info) => CloudInstanceDto {
                    exists: true,
                    time: info.time,
                    size: info.size,
                    files: info.files,
                },
                None => CloudInstanceDto {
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
                if direction == "upload" {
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
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request = async {
                if direction == "upload" {
                    return client
                        .upload_instance(&config.remote_uuid, &root)
                        .await
                        .map_err(|error| error.key.to_string());
                }
                let changed = client
                    .download_instance(&config.remote_uuid, &root, &backups)
                    .await
                    .map_err(|error| error.key.to_string())?;
                if changed {
                    // game.json 也会同步；身份沿用云端会让重启后的分组、选中项与实例锁全部对不上
                    archive::restore_instance_identity(&root, &uuid, &name, &dir)
                        .map_err(|error| error.key.to_string())?;
                }
                let files = cloud_files::download(&uuid, &config, &entry).await?;
                Ok(changed || files)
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
    for rel in mml_cloud::storage::config_paths() {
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
    let entry = server_entry(&config)?;
    // 模组与资源包按文件处理：有在线信息只记清单，其余传文件；配置文件仍走配置同步
    let (files, plain): (Vec<String>, Vec<String>) =
        paths.into_iter().partition(|path| cloud_files::is_scope(path));

    let mut changed = false;
    if !plain.is_empty() {
        changed = upload_plain(&uuid, &config, &entry, &plain).await?;
    }
    if !files.is_empty() {
        let task = instance_task::begin(&uuid)?;
        let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
        let sync = launch_gate::begin_sync(id)?;
        let op = begin_op();
        let cancel = op.token();
        let result = tokio::select! {
            _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
            result = cloud_files::upload(&uuid, &config, &entry, &files) => result,
        };
        drop((task, sync, op));
        changed |= result?;
    }
    Ok(changed)
}

/// 上传配置文件与模组目录之外的固定路径，两种协议各走自己的通道
async fn upload_plain(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
    paths: &[String],
) -> Result<bool, String> {
    if is_storage(entry) {
        let task = instance_task::begin(uuid)?;
        let id = Uuid::parse_str(uuid).map_err(|_| err_keys::UUID.to_string())?;
        let sync = launch_gate::begin_sync(id)?;
        let op = begin_op();
        let cancel = op.token();
        let result = tokio::select! {
            _ = cancel.cancelled() => Err(err_keys::CANCELLED.into()),
            result = cloud_storage::upload_config_selected(uuid, config, entry, paths) => result,
        };
        drop((task, sync, op));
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
    tauri::async_runtime::spawn_blocking(move || {
        let (_task, _sync, _op) = (task, sync, op);
        runtime.block_on(async move {
            let request = client.upload_config_selected(&remote, &root, &paths);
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
                    "upload" => cloud_storage::upload_world(&uuid, &config, &entry, &name).await,
                    "download" => cloud_storage::download_world(&uuid, &config, &entry, &name).await,
                    _ => cloud_storage::delete_world(&config, &entry, &name)
                        .await
                        .map(|_| true),
                }
            } => result,
        };
        drop((task, sync, op));
        return result;
    }
    let task = instance_task::begin(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let sync = launch_gate::begin_sync(id)?;
    let (root, backups) = save_dirs(&uuid, &name)?;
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
    let op = begin_op();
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
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub fn resource_cloud_open_backups(uuid: String) -> Result<(), String> {
    let instance = parse_instance(&uuid)?;
    let path = instance.read().unwrap().get_backup_path().join("cloud");
    std::fs::create_dir_all(&path).map_err(|_| "err.cloudIo".to_string())?;
    mml_sys::open_helper::open_dir(&path);
    Ok(())
}
