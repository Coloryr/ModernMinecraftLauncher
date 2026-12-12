//! OneDrive 文件源：微软设备码登录、账户管理与 /mml 文件操作。
//!
//! 目录浏览、下载与实例列表的 wire 形态复用 OpenList 的 DTO。

use mml_cloud::onedrive::{Account, Client, LoginPoll};
use tauri::AppHandle;
use uuid::Uuid;

use crate::{
    dtos::{
        onedrive_dto::{OneDriveAccountDto, OneDriveLoginDto, OneDrivePollDto},
        openlist_dto::{OpenListDownloadDto, OpenListListDto, OpenListNodeDto, OpenListRecordDto},
    },
    config::cloud,
    err_keys,
};

fn account_of(id: &str) -> Result<Account, String> {
    let id = Uuid::parse_str(id).map_err(|_| err_keys::UUID.to_string())?;
    cloud::get()
        .entry(id)
        .and_then(|account| account.onedrive())
        .ok_or_else(|| "err.onedriveAccount".to_string())
}

fn account_dto(account: &Account) -> OneDriveAccountDto {
    OneDriveAccountDto {
        id: account.id.to_string(),
        name: account.name.clone(),
        email: account.email.clone(),
    }
}

/// 列出已登录的 OneDrive 账户。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_onedrive_accounts() -> Vec<OneDriveAccountDto> {
    cloud::get()
        .servers
        .iter()
        .filter_map(|account| account.onedrive())
        .map(|account| account_dto(&account))
        .collect()
}

/// 移除一个 OneDrive 账户。
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub fn settings_onedrive_remove(id: String) -> Result<(), String> {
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
        Err("err.onedriveAccount".into())
    }
}

/// 发起微软设备码登录。
#[gui_macros::ipc_group("onedrive")]
#[gui_macros::command]
pub async fn onedrive_begin_login() -> Result<OneDriveLoginDto, String> {
    let start = mml_cloud::onedrive::begin_login()
        .await
        .map_err(|error| error.key.to_string())?;
    Ok(OneDriveLoginDto {
        flow: start.flow.to_string(),
        code: start.code,
        url: start.url,
        message: start.message,
        interval: start.interval,
    })
}

/// 轮询设备码登录；完成后自动保存账户。
#[gui_macros::ipc_group("onedrive")]
#[gui_macros::command]
pub async fn onedrive_poll_login(flow: String) -> Result<OneDrivePollDto, String> {
    let flow = Uuid::parse_str(&flow).map_err(|_| err_keys::UUID.to_string())?;
    let poll = mml_cloud::onedrive::poll_login(flow)
        .await
        .map_err(|error| error.key.to_string())?;
    Ok(match poll {
        LoginPoll::Pending => OneDrivePollDto {
            status: "pending".into(),
            account: None,
        },
        LoginPoll::SlowDown => OneDrivePollDto {
            status: "slow".into(),
            account: None,
        },
        LoginPoll::Expired => OneDrivePollDto {
            status: "expired".into(),
            account: None,
        },
        LoginPoll::Done(account) => {
            let dto = account_dto(&account);
            cloud::update(|value| {
                // 同一个微软账户重复登录时只更新令牌，不重复占一行
                if let Some(existing) = value
                    .servers
                    .iter_mut()
                    .find(|item| item.kind == cloud::Kind::Onedrive && item.email == account.email)
                {
                    existing.name = account.name;
                    existing.refresh_token = account.refresh_token;
                    existing.access_token = account.access_token;
                    existing.expires_at = account.expires_at;
                } else {
                    value.servers.push(cloud::Server::from_onedrive(account));
                }
            });
            OneDrivePollDto {
                status: "done".into(),
                account: Some(dto),
            }
        }
    })
}

/// 确保 OneDrive 根目录有 /mml 文件夹。
#[gui_macros::ipc_group("onedrive")]
#[gui_macros::command]
pub async fn onedrive_ensure_root(id: String) -> Result<bool, String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.key.to_string())?;
    client
        .ensure_mml_root()
        .await
        .map_err(|error| error.key.to_string())
}

/// 读取一个 OneDrive 目录。
#[gui_macros::ipc_group("onedrive")]
#[gui_macros::command]
pub async fn onedrive_list(id: String, path: String) -> Result<OpenListListDto, String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.key.to_string())?;
    let listing = client
        .list(&path)
        .await
        .map_err(|error| error.key.to_string())?;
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

/// 下载一个 OneDrive 文件。
#[gui_macros::ipc_group("onedrive")]
#[gui_macros::command]
pub async fn onedrive_download(
    app: AppHandle,
    id: String,
    path: String,
) -> Result<OpenListDownloadDto, String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.key.to_string())?;
    let root = std::env::temp_dir().join("mml-onedrive");
    let file = client
        .download(&path, &root, crate::windows::openlist::progress_hook(app))
        .await
        .map_err(|error| error.key.to_string())?;
    Ok(OpenListDownloadDto {
        path: file.path.to_string_lossy().to_string(),
        name: file.name,
        archive: file.archive,
    })
}

/// 读取 /mml/instances.json。
#[gui_macros::ipc_group("onedrive")]
#[gui_macros::command]
pub async fn onedrive_instances(id: String) -> Result<Vec<OpenListRecordDto>, String> {
    let client = Client::new(account_of(&id)?).map_err(|error| error.key.to_string())?;
    let list = client
        .instances()
        .await
        .map_err(|error| error.key.to_string())?;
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
#[gui_macros::ipc_group("onedrive")]
#[gui_macros::command]
pub async fn onedrive_create_instance(
    id: String,
    name: String,
) -> Result<OpenListRecordDto, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("err.onedriveAccount".into());
    }
    let client = Client::new(account_of(&id)?).map_err(|error| error.key.to_string())?;
    let created = chrono::Utc::now().to_rfc3339();
    let record = client
        .add_instance(name, &created)
        .await
        .map_err(|error| error.key.to_string())?;
    Ok(OpenListRecordDto {
        uuid: record.uuid,
        name: record.name,
        path: "/mml/instances.json".into(),
        created: record.created,
    })
}
