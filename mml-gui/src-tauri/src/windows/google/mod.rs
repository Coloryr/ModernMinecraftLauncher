//! Google Drive 文件源：Google OAuth 桌面授权、账户管理与 Drive v3 文件操作。
//!
//! 目录浏览、下载与实例列表的 wire 形态复用 OpenList 的 DTO。

use mml_cloud::google::{Account, Client, LoginPoll};
use tauri::AppHandle;
use uuid::Uuid;

use crate::{
    config::cloud,
    dtos::{
        google_dto::{GoogleAccountDto, GoogleLoginDto, GooglePollDto},
        openlist_dto::{OpenListDownloadDto, OpenListListDto, OpenListNodeDto, OpenListRecordDto},
    },
    err_keys,
};

// 构建时由 build.rs 从本地 OAuth 客户端 JSON 生成；文件缺失时两个常量为空串。
include!(concat!(env!("OUT_DIR"), "/google_oauth_gen.rs"));

/// 这份构建是否注入了默认 Google OAuth 客户端。
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub fn google_has_builtin_client() -> bool {
    !GOOGLE_OAUTH_CLIENT_ID.is_empty()
}

/// 两个客户端字段都留空且构建时注入了默认客户端时，用内嵌的客户端。
fn client_credentials(client_id: String, client_secret: String) -> (String, String) {
    if client_id.trim().is_empty()
        && client_secret.trim().is_empty()
        && !GOOGLE_OAUTH_CLIENT_ID.is_empty()
    {
        (
            GOOGLE_OAUTH_CLIENT_ID.to_string(),
            GOOGLE_OAUTH_CLIENT_SECRET.to_string(),
        )
    } else {
        (client_id, client_secret)
    }
}

fn account_of(id: &str) -> Result<Account, String> {
    let id = Uuid::parse_str(id).map_err(|_| err_keys::UUID.to_string())?;
    cloud::get()
        .entry(id)
        .and_then(|account| account.google())
        .ok_or_else(|| "err.googleAccount".to_string())
}

fn account_dto(account: &Account) -> GoogleAccountDto {
    GoogleAccountDto {
        id: account.id.to_string(),
        name: account.name.clone(),
        email: account.email.clone(),
    }
}

/// 列出已登录的 Google Drive 账户。
///
/// # 返回值
///
/// 全部已保存的 Google Drive 账户，按添加顺序
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_google_accounts() -> Vec<GoogleAccountDto> {
    cloud::get()
        .servers
        .iter()
        .filter_map(|account| account.google())
        .map(|account| account_dto(&account))
        .collect()
}

/// 移除一个 Google Drive 账户。
///
/// - `id`: 要移除的 Google Drive 账户 id
///
/// # 返回值
///
/// 移除成功返回空结果；id 不是 UUID 时返回 `err.uuid`，没找到该账户时返回 `err.googleAccount`
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_google_remove(id: String) -> Result<(), String> {
    let id = Uuid::parse_str(&id).map_err(|_| err_keys::UUID.to_string())?;
    let mut removed = false;
    cloud::update(|value| {
        let before = value.servers.len();
        value.servers.retain(|account| account.id != id);
        removed = value.servers.len() != before;
    });
    if removed {
        Ok(())
    } else {
        Err("err.googleAccount".into())
    }
}

/// 发起 Google 浏览器授权。
///
/// - `client_id`: OAuth 桌面客户端 ID；两个客户端字段都留空时用构建时注入的默认客户端
/// - `client_secret`: OAuth 桌面客户端密钥
///
/// # 返回值
///
/// 授权流程 id 与要打开的 Google 授权地址；凭据为空或请求出错时返回错误键
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_begin_login(
    client_id: String,
    client_secret: String,
) -> Result<GoogleLoginDto, String> {
    let (client_id, client_secret) = client_credentials(client_id, client_secret);
    let start = mml_cloud::google::begin_login(&client_id, &client_secret)
        .await
        .map_err(|error| error.text())?;
    Ok(GoogleLoginDto {
        flow: start.flow.to_string(),
        url: start.url,
    })
}

/// 轮询 Google 浏览器授权；完成后自动保存账户。
///
/// - `flow`: 发起登录时返回的流程 id
///
/// # 返回值
///
/// 本次轮询的状态，完成时带上新账户；`flow` 不是 UUID、流程失效或授权出错时返回错误键
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_poll_login(flow: String) -> Result<GooglePollDto, String> {
    let flow = Uuid::parse_str(&flow).map_err(|_| err_keys::UUID.to_string())?;
    let poll = mml_cloud::google::poll_login(flow)
        .await
        .map_err(|error| error.text())?;
    Ok(match poll {
        LoginPoll::Pending => GooglePollDto {
            status: "pending".into(),
            account: None,
        },
        LoginPoll::Expired => GooglePollDto {
            status: "expired".into(),
            account: None,
        },
        LoginPoll::Done(account) => {
            let dto = account_dto(&account);
            cloud::update(|value| {
                // 同一个 Google 账户重复登录时只更新令牌与凭据，不重复占一行
                if let Some(existing) = value.servers.iter_mut().find(|item| {
                    item.kind == cloud::Kind::Google
                        && !account.email.is_empty()
                        && item.email == account.email
                }) {
                    existing.name = account.name.clone();
                    existing.refresh_token = account.refresh_token.clone();
                    existing.access_token = account.access_token.clone();
                    existing.expires_at = account.expires_at;
                    existing.google_client_id = account.client_id.clone();
                    existing.google_client_secret = account.client_secret.clone();
                } else {
                    value
                        .servers
                        .push(cloud::Server::from_google(account.clone()));
                }
            });
            GooglePollDto {
                status: "done".into(),
                account: Some(dto),
            }
        }
    })
}

/// 确保 Google Drive 根目录有 /mml 文件夹。
///
/// - `id`: Google Drive 账户 id
///
/// # 返回值
///
/// 已存在或创建成功返回 `true`；账户不存在或请求出错时返回错误键
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_ensure_root(id: String) -> Result<bool, String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    client.ensure_mml_root().await.map_err(|error| error.text())
}

/// 读取一个 Google Drive 目录。
///
/// - `id`: Google Drive 账户 id
/// - `path`: 要读取的目录路径，`/` 为根
///
/// # 返回值
///
/// 目录条目与是否可写；账户不存在、目录不存在或请求出错时返回错误键
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_list(id: String, path: String) -> Result<OpenListListDto, String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    let listing = client.list(&path).await.map_err(|error| error.text())?;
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

/// 下载一个 Google Drive 文件。
///
/// - `app`: 用于回报下载进度的应用句柄
/// - `id`: Google Drive 账户 id
/// - `path`: 要下载的文件路径
///
/// # 返回值
///
/// 本地路径、文件名与是否压缩包；账户不存在或下载出错时返回错误键
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_download(
    app: AppHandle,
    id: String,
    path: String,
) -> Result<OpenListDownloadDto, String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    let root = std::env::temp_dir().join("mml-google");
    let file = client
        .download(&path, &root, crate::windows::openlist::progress_hook(app))
        .await
        .map_err(|error| error.text())?;
    Ok(OpenListDownloadDto {
        path: file.path.to_string_lossy().to_string(),
        name: file.name,
        archive: file.archive,
    })
}

/// 读取 /mml/instances.json。
///
/// - `id`: Google Drive 账户 id
///
/// # 返回值
///
/// 实例记录；文件不存在时为空表，账户不存在或读取失败时返回错误键
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_instances(id: String) -> Result<Vec<OpenListRecordDto>, String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    let list = client.instances().await.map_err(|error| error.text())?;
    Ok(list
        .into_iter()
        .map(|record| OpenListRecordDto {
            uuid: record.uuid,
            name: record.name,
            path: "/mml/instances.json".into(),
            created: record.created,
        })
        .collect())
}

/// 往 /mml/instances.json 追加一条记录。
///
/// - `id`: Google Drive 账户 id
/// - `name`: 实例名，不能为空
///
/// # 返回值
///
/// 新记录；名称为空时返回 `err.googleAccount`，账户不存在或写入失败时返回错误键
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_create_instance(id: String, name: String) -> Result<OpenListRecordDto, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("err.googleAccount".into());
    }
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    let created = chrono::Utc::now().to_rfc3339();
    let record = client
        .add_instance(name, &created)
        .await
        .map_err(|error| error.text())?;
    Ok(OpenListRecordDto {
        uuid: record.uuid,
        name: record.name,
        path: "/mml/instances.json".into(),
        created: record.created,
    })
}

/// 新建文件夹。
///
/// - `id`: Google Drive 账户 id
/// - `path`: 新文件夹的完整路径
///
/// # 返回值
///
/// 创建成功返回空结果；同名项已存在时返回错误键。
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_mkdir(id: String, path: String) -> Result<(), String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    client.mkdir(&path).await.map_err(|error| error.text())
}

/// 重命名文件或文件夹（同一目录内改名）。
///
/// - `id`: Google Drive 账户 id
/// - `path`: 原路径
/// - `name`: 新名字
///
/// # 返回值
///
/// 重命名成功返回空结果；同名项已存在或名字非法时返回错误键。
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_rename(id: String, path: String, name: String) -> Result<(), String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    client
        .rename(&path, &name)
        .await
        .map_err(|error| error.text())
}

/// 删除文件或文件夹。
///
/// - `id`: Google Drive 账户 id
/// - `path`: 要删除项的完整路径
///
/// # 返回值
///
/// 删除成功返回空结果。
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_remove(id: String, path: String) -> Result<(), String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    client.remove(&path).await.map_err(|error| error.text())
}

/// 上传本机文件到指定路径。
///
/// - `id`: Google Drive 账户 id
/// - `path`: 目标文件的完整路径
/// - `local_path`: 待上传的本机文件路径
///
/// # 返回值
///
/// 上传成功返回空结果；读本机文件失败时返回 `err.uploadRead`。
#[gui_macros::ipc_group("google")]
#[gui_macros::command]
pub async fn google_upload(id: String, path: String, local_path: String) -> Result<(), String> {
    let data = tokio::fs::read(&local_path)
        .await
        .map_err(|_| "err.uploadRead".to_string())?;
    let client = Client::new(account_of(&id)?).map_err(|error| error.text())?;
    client.put(&path, data).await.map_err(|error| error.text())
}
