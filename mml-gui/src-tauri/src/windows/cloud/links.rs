//! 实例与云账号、云服务器的绑定与链接换算。
//!
//! 只做配置口径与身份换算，网络请求交给同模块的 client。

use super::{files as cloud_files, storage as cloud_storage};
use crate::windows::resource::parse_instance;
use crate::{
    config::{
        cloud,
        integrations,
    },
    dtos::integration_dto::{CloudConfigDto, CloudServerDto},
    err_keys,
    gui_setting::{self, GameCloudSettingObj},
};
use mml_cloud::client::{Client, Settings};
use uuid::Uuid;

/// 把云同步绑定写进实例自己的 gui_setting.json。
fn bind_instance(instance: &mml_game::GameInstance, server: Uuid, remote: Uuid) {
    let game = instance.read().unwrap();
    let mut settings = gui_setting::load(&game);
    settings.cloud = GameCloudSettingObj {
        server: Some(server),
        remote_uuid: Some(remote),
    };
    gui_setting::save(&game, &settings);
    // 换了云端实例：勾选与「已同步」都作废，界面回到"默认全勾、什么都没传"的状态
    reset_selection(&game.get_base_path());
}

/// 删掉实例目录里的云同步清单
///
/// 没有清单时界面按默认全勾展示，自动同步也不会自己开跑——必须等用户点一次上传，
/// 把这次的选择写进清单之后才会自动跟。
fn reset_selection(base: &std::path::Path) {
    let _ = std::fs::remove_file(base.join(mml_cloud::selection::SELECTION_FILE));
}

/// 解除本地绑定：清掉 gui_setting.json 的 Cloud 段与旧版 integrations 记录
fn unbind_instance(instance: &mml_game::GameInstance, id: Uuid) {
    let game = instance.read().unwrap();
    let mut settings = gui_setting::load(&game);
    settings.cloud = GameCloudSettingObj {
        server: None,
        remote_uuid: None,
    };
    gui_setting::save(&game, &settings);
    integrations::update(|config| {
        config.cloud_bindings.remove(&id);
    });
    // 云端实例都没了，本地这份清单也就没有意义
    reset_selection(&game.get_base_path());
}

/// 服务端只回原始 Base64 PNG，界面要 data URL。
pub(super) fn icon_url(icon: &str) -> String {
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
    // 目标服务器：界面点名的那台优先；没点名就按绑定走，实在没有绑定再用第一台 MML 服务器。
    // 绑定到网盘（OpenList / OneDrive）时不能落到 MML 服务器上 —— 那样自动同步会把
    // 实例数据推到另一套后端去，云端 uuid 也对不上。
    let target = match server_id {
        Some(text) => Uuid::parse_str(text).map_err(|_| err_keys::UUID.to_string())?,
        None => bound_server
            .filter(|server| list.entry(*server).is_some())
            .or_else(|| list.mml_servers().next().map(|item| item.id))
            .ok_or_else(|| "err.cloudNoServer".to_string())?,
    };
    let entry = list
        .entry(target)
        .ok_or_else(|| "err.cloudNoServer".to_string())?;
    let remote = bound_remote
        .filter(|_| bound_server == Some(target))
        .unwrap_or(id);
    if is_storage(entry) {
        return Ok(storage_config(target, remote));
    }
    let server = entry.mml().ok_or_else(|| "err.cloudNoServer".to_string())?;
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
pub(super) fn normalize(mut config: CloudConfigDto) -> Result<CloudConfigDto, String> {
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
pub(crate) fn client(config: &CloudConfigDto) -> Result<Client, String> {
    Client::new(Settings {
        server: config.server.clone(),
        server_key: config.server_key.clone(),
        client_key: config.client_key.clone(),
    })
    .map_err(|error| error.text())
}

/// 按连接参数里的服务器 id 取服务器条目
pub(crate) fn server_entry(config: &CloudConfigDto) -> Result<cloud::Server, String> {
    let id = Uuid::parse_str(&config.server_id).map_err(|_| err_keys::UUID.to_string())?;
    cloud::get()
        .entry(id)
        .cloned()
        .ok_or_else(|| "err.cloudNoServer".to_string())
}

/// 读取实例已绑定的云同步服务器 id。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 已绑定的服务器 id；没有绑定时为空
#[gui_macros::ipc_group("cloud")]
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
#[gui_macros::ipc_group("cloud")]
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




/// 读取某台云服务器下这个实例的连接参数，不写绑定。
///
/// - `uuid`: 本地实例 UUID
/// - `server_id`: 服务器 id
///
/// # 返回值
///
/// 连接参数；还没绑定云端实例时远端 UUID 用本机 UUID 占位。
#[gui_macros::ipc_group("cloud")]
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
/// 新云端实例的连接参数；云端 UUID 用本地实例自己的 UUID，换机器后天然对得上。
#[gui_macros::ipc_group("cloud")]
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
    let remote = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    // 建云端实例要现读实例目录再传身份文件：运行中的实例先拦住，别传到一半被游戏占住
    let _task = crate::windows_manager::instance_task::begin(&uuid)?;
    if mml_game::is_running(&remote) {
        return Err(err_keys::INSTANCE_RUNNING.to_string());
    }
    if is_storage(&entry) {
        cloud_storage::create_instance(&uuid, &entry, &remote.to_string()).await?;
        let instance = parse_instance(&uuid)?;
        bind_instance(&instance, id, remote);
        // 绑定异步落盘，紧接着 load 读到的还是旧文件；这里直接带上新远端
        let config = storage_config(id, remote);
        // 新建后先把实例身份文件与模组在线信息传上去
        upload_initial_config(&uuid, &config, &entry).await?;
        return Ok(config);
    }
    let instance = parse_instance(&uuid)?;
    let name = instance.read().unwrap().name.clone();
    let mut config = connection(&uuid, Some(&server_id))?;
    let client = client(&config)?;
    client
        .set_enabled(&remote.to_string(), &name, true)
        .await
        .map_err(|error| error.text())?;
    bind_instance(&instance, id, remote);
    config.remote_uuid = remote.to_string();
    upload_initial_config(&uuid, &config, &entry).await?;
    Ok(config)
}

/// 新建云端实例后先传实例身份文件，其余内容交给后台自动上传
///
/// game.json 与 gui_setting.json 决定版本、加载器与界面设置，换电脑时少了它们实例起不来。
/// 整份配置可能上万个文件，同步会一直占着界面，所以这里只传几个身份文件，其余排进自动上传。
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 刚绑定好的连接参数
async fn upload_initial_config(
    uuid: &str,
    config: &CloudConfigDto,
    entry: &cloud::Server,
) -> Result<(), String> {
    let instance = parse_instance(uuid)?;
    let base = instance.read().unwrap().get_base_path();
    let paths: Vec<String> = mml_cloud::storage::identity_paths()
        .iter()
        .filter(|rel| base.join(rel).is_file())
        .map(|rel| rel.to_string())
        .collect();
    if !paths.is_empty() {
        super::config_sync::upload_config_inner(None, uuid.to_string(), config.clone(), paths).await?;
    }
    // 模组的在线信息也一起传：另一台电脑按 modfileinfo.json 里的地址去平台重下
    cloud_files::upload_online_info(uuid, config, entry).await?;
    // 模组清单要逐个读文件算哈希，几百个模组要跑几分钟，交给后台，
    // 新建按钮不能卡在这里；清单与文件都由自动上传补齐
    super::auto::request(uuid);
    Ok(())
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
#[gui_macros::ipc_group("cloud")]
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
        .map_err(|error| error.text())?;
    bind_instance(&instance, server, remote);
    config.remote_uuid = remote.to_string();
    Ok(config)
}

/// 删除云端实例：先清服务端整份数据，再解除本地绑定
///
/// - `uuid`: 本地实例 UUID
/// - `config`: 界面已确认的连接快照
///
/// # 返回值
///
/// 云端已不存在时也按成功处理
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub async fn resource_cloud_delete_instance(
    uuid: String,
    config: CloudConfigDto,
) -> Result<(), String> {
    let instance = parse_instance(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let config = normalize(config)?;
    let entry = server_entry(&config)?;
    if is_storage(&entry) {
        cloud_storage::delete_instance(&config, &entry).await?;
    } else {
        client(&config)?
            .delete_instance(&config.remote_uuid)
            .await
            .map_err(|error| error.text())?;
    }
    unbind_instance(&instance, id);
    Ok(())
}

/// 解析服务器生成的连接链接。
///
/// - `uuid`: 本地实例 UUID，链接没带云端实例时用它补默认值
/// - `link`: 粘贴进来的链接
///
/// # 返回值
///
/// 可直接填进连接表单的参数；链接损坏时返回 `err.cloudSettings`。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub fn resource_cloud_parse_link(uuid: String, link: String) -> Result<CloudConfigDto, String> {
    parse_instance(&uuid)?;
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let link = mml_cloud::link::decode(&link).map_err(|error| error.text())?;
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
#[gui_macros::ipc_group("cloud")]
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

/// 走存储协议的网盘：OpenList、OneDrive 与 Google Drive
pub(super) fn is_storage(entry: &cloud::Server) -> bool {
    matches!(
        entry.kind,
        cloud::Kind::Openlist | cloud::Kind::Onedrive | cloud::Kind::Google
    )
}

pub(crate) fn server_dto(server: &cloud::Server) -> CloudServerDto {
    CloudServerDto {
        id: server.id.to_string(),
        kind: match server.kind {
            cloud::Kind::Mml => "mml",
            cloud::Kind::Openlist => "openlist",
            cloud::Kind::Onedrive => "onedrive",
            cloud::Kind::Google => "google",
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
