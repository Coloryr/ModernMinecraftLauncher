//! OpenList 下载源：GUI 只负责配置与 IPC，协议实现见 mml_cloud::openlist。
//!
//! 浏览目录与下载单文件，另外维护 `/mml/instances.json` 的实例列表；完整云同步不在这里。

use mml_cloud::openlist::{Client, Server};
use uuid::Uuid;

use crate::{
    config::integrations,
    dtos::openlist_dto::{
        OpenListDownloadDto, OpenListListDto, OpenListNodeDto, OpenListRecordDto,
        OpenListServerDto,
    },
    err_keys,
};

fn server_of(id: &str) -> Result<Server, String> {
    let id = Uuid::parse_str(id).map_err(|_| err_keys::UUID.to_string())?;
    integrations::get()
        .openlist_servers
        .into_iter()
        .find(|server| server.id == id)
        .ok_or_else(|| "err.openlistMissing".to_string())
}

fn client(server: Server) -> Result<Client, String> {
    Client::new(server).map_err(|error| error.key.to_string())
}

/// 把核心错误转成界面错误键；网络异常只保留键，不把密钥带进前端。
fn error_key(error: mml_cloud::Error) -> String {
    error.key.to_string()
}

fn server_dto(server: &Server) -> OpenListServerDto {
    OpenListServerDto {
        id: server.id.to_string(),
        name: server.name.clone(),
        server: server.server.clone(),
        username: server.username.clone(),
        has_password: !server.password.is_empty(),
        has_token: !server.token.is_empty(),
    }
}

/// 列出已添加的 OpenList 服务器。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_openlist_servers() -> Vec<OpenListServerDto> {
    integrations::get()
        .openlist_servers
        .iter()
        .map(server_dto)
        .collect()
}

/// 添加一台 OpenList 服务器，并立即验证地址与账号。
///
/// - `name`: 显示名，空串用主机名
/// - `server`: 服务器根地址
/// - `username`: 用户名；空串表示 guest
/// - `password`: 密码；guest 时为空
///
/// # 返回值
///
/// 新服务器；地址或登录失败时返回错误键。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub async fn settings_openlist_add_server(
    name: String,
    server: String,
    username: String,
    password: String,
    token: String,
) -> Result<OpenListServerDto, String> {
    let server = server.trim().trim_end_matches('/').to_string();
    let host = server
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("OpenList")
        .to_string();
    let name = name.trim();
    let item = Server {
        id: Uuid::new_v4(),
        name: if name.is_empty() { host } else { name.to_string() },
        server,
        username: username.trim().to_string(),
        password,
        token: token.trim().to_string(),
    };
    let api = client(item.clone())?;
    api.test().await.map_err(error_key)?;
    // 只读账号建不了目录时不阻止添加，仍然可以浏览公开文件
    let _ = api.ensure_mml_root().await;
    let dto = server_dto(&item);
    integrations::update(|value| value.openlist_servers.push(item));
    Ok(dto)
}

/// 删除一台 OpenList 服务器。
///
/// - `id`: 服务器 id
///
/// # 返回值
///
/// 删除成功时返回空结果。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_openlist_remove_server(id: String) -> Result<(), String> {
    let id = Uuid::parse_str(&id).map_err(|_| err_keys::UUID.to_string())?;
    let mut removed = false;
    integrations::update(|value| {
        let before = value.openlist_servers.len();
        value.openlist_servers.retain(|server| server.id != id);
        removed = value.openlist_servers.len() != before;
    });
    if removed {
        Ok(())
    } else {
        Err("err.openlistMissing".into())
    }
}

/// 确保服务器的 `/mml` 文件夹存在。
///
/// - `server_id`: 服务器 id
///
/// # 返回值
///
/// 已存在或创建成功返回 `true`；只读账号返回 `false`。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_ensure_root(server_id: String) -> Result<bool, String> {
    let server = server_of(&server_id)?;
    let api = client(server)?;
    match api.ensure_mml_root().await {
        Ok(()) => Ok(true),
        Err(error) if error.key == "err.openlistForbidden" => Ok(false),
        Err(error) => Err(error.key.to_string()),
    }
}

/// 往 `/mml/instances.json` 追加一个实例记录。
///
/// - `server_id`: 服务器 id
/// - `name`: 实例名
///
/// # 返回值
///
/// 新记录；没有写权限或名称为空时返回错误键。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_create_instance(
    server_id: String,
    name: String,
) -> Result<OpenListRecordDto, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("err.openlistSettings".into());
    }
    let server = server_of(&server_id)?;
    let api = client(server)?;
    let created = chrono::Utc::now().to_rfc3339();
    let record = api
        .add_instance(name, &created)
        .await
        .map_err(error_key)?;
    Ok(OpenListRecordDto {
        uuid: record.uuid,
        name: record.name,
        path: mml_cloud::openlist::INSTANCE_FILE.to_string(),
        created: record.created,
    })
}

/// 读取 `/mml/instances.json` 里的实例列表。
///
/// - `server_id`: 服务器 id
///
/// # 返回值
///
/// 实例记录；文件不存在时为空表。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_instances(server_id: String) -> Result<Vec<OpenListRecordDto>, String> {
    let server = server_of(&server_id)?;
    let api = client(server)?;
    let list = api.instances().await.map_err(error_key)?;
    Ok(list
        .into_iter()
        .map(|record| OpenListRecordDto {
            uuid: record.uuid,
            name: record.name,
            path: mml_cloud::openlist::INSTANCE_FILE.to_string(),
            created: record.created,
        })
        .collect())
}

/// 读取一个目录。
///
/// - `server_id`: 服务器 id
/// - `path`: 以 `/` 开头的目录路径
/// - `password`: 路径密码，没有时为空串
///
/// # 返回值
///
/// 目录条目与是否可写。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_list(
    server_id: String,
    path: String,
    password: String,
) -> Result<OpenListListDto, String> {
    let server = server_of(&server_id)?;
    let api = client(server)?;
    let listing = api
        .list(&path, &password)
        .await
        .map_err(error_key)?;
    Ok(OpenListListDto {
        write: listing.write,
        nodes: listing
            .nodes
            .into_iter()
            .map(|node| OpenListNodeDto {
                name: node.name,
                path: node.path,
                is_dir: node.is_dir,
                size: node.size,
                modified: node.modified,
                thumb: node.thumb,
            })
            .collect(),
    })
}

/// 下载一个文件到本机临时目录。
///
/// - `server_id`: 服务器 id
/// - `path`: 以 `/` 开头的文件路径
/// - `password`: 路径密码，没有时为空串
///
/// # 返回值
///
/// 本地路径、文件名与是否压缩包；解压/导入交给调用方。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_download(
    server_id: String,
    path: String,
    password: String,
) -> Result<OpenListDownloadDto, String> {
    let server = server_of(&server_id)?;
    let api = client(server)?;
    let root = std::env::temp_dir().join("mml-openlist");
    let file = api
        .download(&path, &password, &root)
        .await
        .map_err(error_key)?;
    Ok(OpenListDownloadDto {
        path: file.path.to_string_lossy().to_string(),
        name: file.name,
        archive: file.archive,
    })
}

/// 探测服务器是否可访问。
///
/// - `id`: 服务器 id
///
/// # 返回值
///
/// 可访问时返回空结果。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_test(id: String) -> Result<(), String> {
    let server = server_of(&id)?;
    let api = client(server)?;
    api.test().await.map_err(error_key)?;
    Ok(())
}
