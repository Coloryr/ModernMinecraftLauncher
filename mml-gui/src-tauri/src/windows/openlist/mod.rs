//! OpenList 下载源：GUI 只负责配置与 IPC，协议实现见 mml_cloud::openlist。
//!
//! 浏览目录与下载单文件，另外维护 `/mml/instances.json` 的实例列表；完整云同步不在这里。

use std::time::{Duration, Instant};

use mml_cloud::openlist::{Client, Server};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

use crate::{
    config::cloud,
    dtos::openlist_dto::{
        FileSourceProgressDto, OpenListDownloadDto, OpenListListDto, OpenListNodeDto,
        OpenListRecordDto, OpenListServerDto,
    },
    err_keys, listens,
};

/// 下载进度事件的最短间隔
const PROGRESS_GAP: Duration = Duration::from_millis(80);

fn server_of(id: &str) -> Result<Server, String> {
    let id = Uuid::parse_str(id).map_err(|_| err_keys::UUID.to_string())?;
    cloud::get()
        .entry(id)
        .and_then(|server| server.openlist())
        .ok_or_else(|| "err.openlistMissing".to_string())
}

fn client(server: Server) -> Result<Client, String> {
    Client::new(server).map_err(|error| error.key.to_string())
}

/// 把核心错误转成界面错误键；网络异常只保留键，不把密钥带进前端。
fn error_key(error: mml_cloud::Error) -> String {
    error.key.to_string()
}

/// 文件源下载进度：前端据此画进度条
///
/// - `app`: 应用句柄
/// - `dto`: 已接收字节与总字节
#[gui_macros::emit]
pub fn emit_file_source_progress(app: &AppHandle, dto: FileSourceProgressDto) {
    let _ = app.emit(listens::FILE_SOURCE_PROGRESS, dto);
}

/// 下载进度回调：按 [`PROGRESS_GAP`] 节流，最后一帧一定发
///
/// - `app`: 应用句柄
///
/// # 返回值
///
/// 可直接交给 `Client::download` 的闭包
pub(crate) fn progress_hook(app: AppHandle) -> impl FnMut(u64, u64) {
    let mut last = Instant::now() - PROGRESS_GAP;
    move |received, total| {
        // 已收满说明这条流到头了，最后一帧不能被节流丢掉
        let done = total > 0 && received >= total;
        if !done && last.elapsed() < PROGRESS_GAP {
            return;
        }
        last = Instant::now();
        emit_file_source_progress(&app, FileSourceProgressDto { received, total });
    }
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
///
/// # 返回值
///
/// 已添加的 OpenList 服务器列表；密码与 token 只返回是否已设置
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_openlist_servers() -> Vec<OpenListServerDto> {
    cloud::get()
        .servers
        .iter()
        .filter_map(|server| server.openlist())
        .map(|server| server_dto(&server))
        .collect()
}

/// 添加一台 OpenList 服务器，并立即验证地址与账号。
///
/// - `name`: 显示名，空串用主机名
/// - `server`: 服务器根地址
/// - `username`: 用户名；空串表示 guest
/// - `password`: 密码；guest 时为空
/// - `token`: 直接使用的 Authorization 值，非空时优先于账号密码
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
    cloud::update(|value| value.servers.push(cloud::Server::from_openlist(item)));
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
    cloud::update(|value| {
        let before = value.servers.len();
        value.servers.retain(|server| server.id != id);
        removed = value.servers.len() != before;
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
/// - `app`: 用于回报下载进度的应用句柄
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
    app: AppHandle,
    server_id: String,
    path: String,
    password: String,
) -> Result<OpenListDownloadDto, String> {
    let server = server_of(&server_id)?;
    let api = client(server)?;
    let root = std::env::temp_dir().join("mml-openlist");
    let file = api
        .download(&path, &password, &root, progress_hook(app))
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

/// 新建文件夹。
///
/// - `server_id`: 服务器 id
/// - `path`: 新文件夹的完整路径
///
/// # 返回值
///
/// 创建成功返回空结果；同名项已存在时返回错误键。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_mkdir(server_id: String, path: String) -> Result<(), String> {
    let server = server_of(&server_id)?;
    let api = client(server)?;
    api.mkdir(&path).await.map_err(error_key)
}

/// 重命名文件或文件夹（同一目录内改名）。
///
/// - `server_id`: 服务器 id
/// - `path`: 原路径
/// - `name`: 新名字
///
/// # 返回值
///
/// 重命名成功返回空结果；同名项已存在或名字非法时返回错误键。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_rename(server_id: String, path: String, name: String) -> Result<(), String> {
    let server = server_of(&server_id)?;
    let api = client(server)?;
    api.rename(&path, &name).await.map_err(error_key)
}

/// 删除文件或文件夹。
///
/// - `server_id`: 服务器 id
/// - `path`: 要删除项的完整路径
///
/// # 返回值
///
/// 删除成功返回空结果。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_remove(server_id: String, path: String) -> Result<(), String> {
    let server = server_of(&server_id)?;
    let api = client(server)?;
    api.remove(&path).await.map_err(error_key)
}

/// 上传本机文件到指定路径。
///
/// - `server_id`: 服务器 id
/// - `path`: 目标文件的完整路径
/// - `local_path`: 待上传的本机文件路径
///
/// # 返回值
///
/// 上传成功返回空结果；读本机文件失败时返回 `err.uploadRead`。
#[gui_macros::ipc_group("openlist")]
#[gui_macros::command]
pub async fn openlist_upload(
    server_id: String,
    path: String,
    local_path: String,
) -> Result<(), String> {
    let data = tokio::fs::read(&local_path)
        .await
        .map_err(|_| "err.uploadRead".to_string())?;
    let server = server_of(&server_id)?;
    let api = client(server)?;
    api.put(&path, data).await.map_err(error_key)
}
