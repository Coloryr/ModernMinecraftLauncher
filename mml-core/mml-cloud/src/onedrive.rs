//! OneDrive 文件源：微软设备码登录、/mml 目录、目录浏览与单文件下载。
//!
//! 只依赖 Microsoft Graph，不引入 OneDrive SDK；access token 缓存在进程内，
//! refresh token 由调用方持久化到本机配置。

use crate::{
    Error, Quota, Result,
    openlist::{Downloaded, InstanceRecord, Listing, Node, encode_path, is_archive},
};
use reqwest::{Client as HttpClient, Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    sync::{LazyLock, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

/// 启动器现有的微软应用 ID；需要 Files.ReadWrite 与 offline_access 权限。
pub const CLIENT_ID: &str = "aa0dd576-d717-4950-b257-a478d2c20968";
const AUTH: &str = "https://login.microsoftonline.com/common/oauth2/v2.0";
const GRAPH: &str = "https://graph.microsoft.com/v1.0";
const SCOPE: &str = "Files.ReadWrite User.Read offline_access";

/// 一份 OneDrive 账户。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Account {
    /// 本地账户 id。
    pub id: Uuid,
    /// 显示名。
    pub name: String,
    /// 微软账户邮箱。
    pub email: String,
    /// 刷新令牌。
    pub refresh_token: String,
    /// 最近一次访问令牌。
    #[serde(default)]
    pub access_token: String,
    /// 访问令牌过期时间，Unix 秒。
    #[serde(default)]
    pub expires_at: i64,
}

/// 设备码登录开始后返回给界面的信息。
#[derive(Clone, Debug)]
pub struct LoginStart {
    /// 本轮登录 id。
    pub flow: Uuid,
    /// 用户输入到微软页面的代码。
    pub code: String,
    /// 登录页面。
    pub url: String,
    /// 微软给的整句提示。
    pub message: String,
    /// 轮询间隔，单位秒。
    pub interval: u64,
    /// 设备码过期时间，Unix 秒。
    pub expires_at: i64,
}

/// 设备码登录轮询结果。
#[derive(Clone, Debug)]
pub enum LoginPoll {
    /// 用户还没完成登录。
    Pending,
    /// 需要放慢轮询。
    SlowDown,
    /// 登录成功。
    Done(Account),
    /// 设备码过期。
    Expired,
}

struct Pending {
    code: String,
    interval: u64,
    expires_at: i64,
}

static PENDING: LazyLock<Mutex<HashMap<Uuid, Pending>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static TOKENS: LazyLock<Mutex<HashMap<Uuid, (String, i64)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs() as i64)
        .unwrap_or(0)
}

fn network(error: reqwest::Error) -> Error {
    Error {
        key: "err.onedriveNetwork",
        detail: error.to_string(),
    }
}

fn auth_error() -> Error {
    Error::new("err.onedriveAuth")
}

fn protocol() -> Error {
    Error::new("err.onedriveProtocol")
}

/// 发起一次设备码登录。
///
/// # 返回值
///
/// 设备码、验证地址与轮询间隔。
pub async fn begin_login() -> Result<LoginStart> {
    let http = HttpClient::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(network)?;
    let response = http
        .post(format!("{AUTH}/devicecode"))
        .form(&[("client_id", CLIENT_ID), ("scope", SCOPE)])
        .send()
        .await
        .map_err(network)?;
    let value: Value = response.json().await.map_err(network)?;
    let code = value["device_code"].as_str().ok_or_else(protocol)?.to_string();
    let flow = Uuid::new_v4();
    let expires_at = now() + value["expires_in"].as_i64().unwrap_or(900);
    let interval = value["interval"].as_u64().unwrap_or(5);
    PENDING.lock().unwrap().insert(
        flow,
        Pending {
            code,
            interval,
            expires_at,
        },
    );
    Ok(LoginStart {
        flow,
        code: value["user_code"].as_str().unwrap_or_default().to_string(),
        url: value["verification_uri"].as_str().unwrap_or_default().to_string(),
        message: value["message"].as_str().unwrap_or_default().to_string(),
        interval,
        expires_at,
    })
}

/// 轮询一次设备码登录。
///
/// - flow: begin_login 返回的流程 id
///
/// # 返回值
///
/// 见 LoginPoll。
pub async fn poll_login(flow: Uuid) -> Result<LoginPoll> {
    let (code, interval, expires_at) = {
        let pending = PENDING.lock().unwrap();
        let item = pending.get(&flow).ok_or_else(auth_error)?;
        (item.code.clone(), item.interval, item.expires_at)
    };
    if now() >= expires_at {
        PENDING.lock().unwrap().remove(&flow);
        return Ok(LoginPoll::Expired);
    }
    let http = HttpClient::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(network)?;
    let response = http
        .post(format!("{AUTH}/token"))
        .form(&[
            ("client_id", CLIENT_ID),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", code.as_str()),
        ])
        .send()
        .await
        .map_err(network)?;
    let value: Value = response.json().await.map_err(network)?;
    if let Some(access) = value["access_token"].as_str() {
        let refresh = value["refresh_token"].as_str().unwrap_or_default().to_string();
        let expires_at = now() + value["expires_in"].as_i64().unwrap_or(3600);
        let profile = graph_get(&http, access, "/me").await?;
        let name = profile["displayName"]
            .as_str()
            .filter(|text| !text.is_empty())
            .or_else(|| profile["userPrincipalName"].as_str())
            .unwrap_or("OneDrive")
            .to_string();
        let email = profile["mail"]
            .as_str()
            .filter(|text| !text.is_empty())
            .or_else(|| profile["userPrincipalName"].as_str())
            .unwrap_or_default()
            .to_string();
        PENDING.lock().unwrap().remove(&flow);
        let account = Account {
            id: Uuid::new_v4(),
            name,
            email,
            refresh_token: refresh,
            access_token: access.to_string(),
            expires_at,
        };
        TOKENS
            .lock()
            .unwrap()
            .insert(account.id, (access.to_string(), expires_at));
        return Ok(LoginPoll::Done(account));
    }
    match value["error"].as_str().unwrap_or_default() {
        "authorization_pending" => Ok(LoginPoll::Pending),
        "slow_down" => {
            if let Some(item) = PENDING.lock().unwrap().get_mut(&flow) {
                item.interval = interval + 5;
            }
            Ok(LoginPoll::SlowDown)
        }
        "expired_token" | "bad_verification_code" => {
            PENDING.lock().unwrap().remove(&flow);
            Ok(LoginPoll::Expired)
        }
        _ => Err(auth_error()),
    }
}

async fn graph_get(http: &HttpClient, token: &str, path: &str) -> Result<Value> {
    let response = http
        .get(format!("{GRAPH}{path}"))
        .bearer_auth(token)
        .send()
        .await
        .map_err(network)?;
    if !response.status().is_success() {
        return Err(auth_error());
    }
    response.json().await.map_err(network)
}

/// 绑定一份 OneDrive 账户的 Graph 客户端。
pub struct Client {
    account: Account,
    http: HttpClient,
}

impl Client {
    /// 创建客户端。
    pub fn new(account: Account) -> Result<Self> {
        Ok(Self {
            account,
            http: HttpClient::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(120))
                .redirect(reqwest::redirect::Policy::limited(5))
                .build()
                .map_err(network)?,
        })
    }

    async fn token(&self) -> Result<String> {
        let cached = TOKENS.lock().unwrap().get(&self.account.id).cloned();
        if let Some((token, expires_at)) = cached
            && expires_at > now() + 60
        {
            return Ok(token);
        }
        let response = self
            .http
            .post(format!("{AUTH}/token"))
            .form(&[
                ("client_id", CLIENT_ID),
                ("grant_type", "refresh_token"),
                ("refresh_token", self.account.refresh_token.as_str()),
                ("scope", SCOPE),
            ])
            .send()
            .await
            .map_err(network)?;
        let value: Value = response.json().await.map_err(network)?;
        let token = value["access_token"].as_str().ok_or_else(auth_error)?.to_string();
        let expires_at = now() + value["expires_in"].as_i64().unwrap_or(3600);
        TOKENS
            .lock()
            .unwrap()
            .insert(self.account.id, (token.clone(), expires_at));
        Ok(token)
    }

    async fn request(&self, method: Method, path: &str, body: Option<Value>) -> Result<reqwest::Response> {
        let token = self.token().await?;
        let mut request = self
            .http
            .request(method, format!("{GRAPH}{path}"))
            .bearer_auth(token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(network)?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Err(auth_error());
        }
        Ok(response)
    }

    /// 确保根目录有 /mml 文件夹。
    pub async fn ensure_mml_root(&self) -> Result<bool> {
        let children: Value = self
            .request(Method::GET, "/me/drive/root/children", None)
            .await?
            .json()
            .await
            .map_err(network)?;
        let exists = children["value"].as_array().is_some_and(|items| {
            items.iter().any(|item| {
                item["name"].as_str() == Some("mml") && item["folder"].is_object()
            })
        });
        if exists {
            return Ok(true);
        }
        let response = self
            .request(
                Method::POST,
                "/me/drive/root/children",
                Some(json!({"name":"mml","folder":{},"@microsoft.graph.conflictBehavior":"fail"})),
            )
            .await?;
        Ok(response.status().is_success() || response.status() == StatusCode::CONFLICT)
    }

    /// 读取目录。
    pub async fn list(&self, path: &str) -> Result<Listing> {
        let path = normalize(path);
        let target = if path == "/" {
            "/me/drive/root/children".to_string()
        } else {
            format!(
                "/me/drive/root:/{}:/children",
                encode_path(path.trim_start_matches('/'))
            )
        };
        let value: Value = self
            .request(Method::GET, &target, None)
            .await?
            .json()
            .await
            .map_err(network)?;
        let mut nodes = Vec::new();
        for item in value["value"].as_array().cloned().unwrap_or_default() {
            let name = item["name"].as_str().unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            nodes.push(Node {
                name: name.to_string(),
                path: join(&path, name),
                is_dir: item["folder"].is_object(),
                size: item["size"].as_u64().unwrap_or(0),
                modified: item["lastModifiedDateTime"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                thumb: String::new(),
            });
        }
        nodes.sort_by(|left, right| {
            right
                .is_dir
                .cmp(&left.is_dir)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        Ok(Listing { write: true, nodes })
    }

    /// 读取网盘容量。
    ///
    /// # 返回值
    ///
    /// 见 [`Quota`]；账户没有配额信息时返回 `None`
    pub async fn quota(&self) -> Result<Option<Quota>> {
        let value: Value = self
            .request(Method::GET, "/me/drive?$select=quota", None)
            .await?
            .json()
            .await
            .map_err(network)?;
        let total = value["quota"]["total"].as_u64().unwrap_or(0);
        if total == 0 {
            return Ok(None);
        }
        Ok(Some(Quota {
            used: value["quota"]["used"].as_u64().unwrap_or(0),
            total,
        }))
    }

    /// 下载一个文件到 root 下的新目录。
    pub async fn download(&self, path: &str, root: &Path) -> Result<Downloaded> {
        let path = normalize(path);
        let name = path
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .ok_or_else(protocol)?;
        crate::archive::validate_name(name)?;
        let response = self
            .request(
                Method::GET,
                &format!(
                    "/me/drive/root:/{}:/content",
                    encode_path(path.trim_start_matches('/'))
                ),
                None,
            )
            .await?;
        if !response.status().is_success() {
            return Err(auth_error());
        }
        let dir = root.join(Uuid::new_v4().to_string());
        tokio::fs::create_dir_all(&dir).await.map_err(|error| Error {
            key: "err.onedriveIo",
            detail: error.to_string(),
        })?;
        let target = dir.join(name);
        let mut file = tokio::fs::File::create(&target).await.map_err(|error| Error {
            key: "err.onedriveIo",
            detail: error.to_string(),
        })?;
        use tokio::io::AsyncWriteExt;
        let mut response = response;
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            file.write_all(&chunk).await.map_err(|error| Error {
                key: "err.onedriveIo",
                detail: error.to_string(),
            })?;
        }
        file.flush().await.map_err(|error| Error {
            key: "err.onedriveIo",
            detail: error.to_string(),
        })?;
        Ok(Downloaded {
            path: target,
            name: name.to_string(),
            archive: is_archive(name),
        })
    }

    async fn put(&self, path: &str, data: Vec<u8>) -> Result<()> {
        let token = self.token().await?;
        let response = self
            .http
            .put(format!(
                "{GRAPH}/me/drive/root:/{}:/content",
                encode_path(path.trim_start_matches('/'))
            ))
            .bearer_auth(token)
            .header("Content-Type", "application/json")
            .body(data)
            .send()
            .await
            .map_err(network)?;
        if !response.status().is_success() {
            return Err(protocol());
        }
        Ok(())
    }

    /// 读取 /mml/instances.json。
    pub async fn instances(&self) -> Result<Vec<InstanceRecord>> {
        let response = self
            .request(Method::GET, "/me/drive/root:/mml/instances.json:/content", None)
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(Vec::new());
        }
        if !response.status().is_success() {
            return Err(protocol());
        }
        let bytes = response.bytes().await.map_err(network)?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| protocol())?;
        serde_json::from_value(value["Instances"].clone()).map_err(|_| protocol())
    }

    /// 往 /mml/instances.json 追加一条记录。
    pub async fn add_instance(&self, name: &str, created: &str) -> Result<InstanceRecord> {
        self.ensure_mml_root().await?;
        let mut list = self.instances().await?;
        let record = InstanceRecord {
            uuid: Uuid::new_v4().to_string(),
            name: name.to_string(),
            created: created.to_string(),
        };
        list.push(record.clone());
        let body = json!({"Version": 1, "Instances": list});
        self.put(
            "/mml/instances.json",
            serde_json::to_vec_pretty(&body).map_err(|_| protocol())?,
        )
        .await?;
        Ok(record)
    }
}

fn normalize(path: &str) -> String {
    let path = path.trim();
    if path.is_empty() || path == "/" {
        "/".into()
    } else if path.starts_with('/') {
        path.trim_end_matches('/').to_string()
    } else {
        format!("/{}", path.trim_end_matches('/'))
    }
}

fn join(parent: &str, name: &str) -> String {
    let parent = parent.trim_end_matches('/');
    if parent.is_empty() {
        format!("/{name}")
    } else {
        format!("{parent}/{name}")
    }
}
