//! Google Drive 文件源：Google OAuth 2.0 桌面授权、Drive v3 目录浏览、上传下载与实例列表。
//!
//! 目录按路径在树里逐段找到文件 id，再调 Drive REST v3；access token 缓存在进程内，
//! refresh token 与 OAuth 客户端参数由调用方持久化到本机配置。

use crate::{
    Error, Quota, Result,
    openlist::{Downloaded, InstanceRecord, Listing, Node, encode_path, is_archive},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client as HttpClient, Method, StatusCode, header};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::Path,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use url::Url;
use uuid::Uuid;

const AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
const DRIVE_ENDPOINT: &str = "https://www.googleapis.com/drive/v3";
const UPLOAD_ENDPOINT: &str = "https://www.googleapis.com/upload/drive/v3";
const SCOPE: &str = "https://www.googleapis.com/auth/drive openid email profile";
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
/// 单请求上传的上限，单位字节；超过它改走可续传上传。
const SIMPLE_UPLOAD_MAX: usize = 5 * 1024 * 1024;
/// 可续传上传的分片大小，单位字节；必须是 256 KiB 的整数倍。
const UPLOAD_CHUNK: usize = 10 * 1024 * 1024;
/// 浏览器授权等待的最长时间。
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

const PAGE_OK: &str = "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>M²L</title></head><body><p>Google Drive 授权完成，可以关闭此页面。</p><p>Google Drive authorization complete. You can close this page.</p></body></html>";
const PAGE_FAIL: &str = "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>M²L</title></head><body><p>Google Drive 授权未完成，请返回启动器重试。</p><p>Google Drive authorization was not completed. Return to the launcher and try again.</p></body></html>";
const PAGE_NOT_FOUND: &str = "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>M²L</title></head><body><p>没有可处理的请求。</p></body></html>";

/// 一份 Google Drive 账户。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Account {
    /// 本地账户 id。
    pub id: Uuid,
    /// 显示名。
    pub name: String,
    /// Google 账户邮箱。
    pub email: String,
    /// 刷新令牌；登录时由 Google 下发。
    #[serde(default)]
    pub refresh_token: String,
    /// 最近一次访问令牌。
    #[serde(default)]
    pub access_token: String,
    /// 访问令牌过期时间，Unix 秒。
    #[serde(default)]
    pub expires_at: i64,
    /// OAuth 桌面客户端 ID。
    #[serde(default)]
    pub client_id: String,
    /// OAuth 桌面客户端密钥；Google 的桌面客户端也会下发。
    #[serde(default)]
    pub client_secret: String,
}

/// 浏览器授权开始后返回给界面的信息。
#[derive(Clone, Debug)]
pub struct LoginStart {
    /// 本轮登录 id。
    pub flow: Uuid,
    /// 需要在浏览器打开的 Google 授权地址。
    pub url: String,
}

/// 浏览器授权轮询结果。
#[derive(Clone, Debug)]
pub enum LoginPoll {
    /// 用户还没完成授权。
    Pending,
    /// 授权成功并已取得账户信息。
    Done(Account),
    /// 授权链接已过期。
    Expired,
}

/// 一次浏览器授权流程在后端的状态。
enum FlowStatus {
    /// 还在等浏览器回跳或交换令牌。
    Waiting,
    /// 授权完成，账户信息已取到。
    Done(Account),
    /// 授权失败，错误留给下一次轮询返回。
    Failed(Error),
}

/// 后端记住的一轮授权流程。
struct PendingLogin {
    /// 授权过期时间，Unix 秒。
    expires_at: i64,
    /// 当前流程状态。
    status: FlowStatus,
}

static PENDING: LazyLock<Mutex<HashMap<Uuid, PendingLogin>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static TOKENS: LazyLock<Mutex<HashMap<Uuid, (String, i64)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs() as i64)
        .unwrap_or(0)
}

fn fail(key: &'static str, detail: impl Into<String>) -> Error {
    Error {
        key,
        detail: detail.into(),
    }
}

fn network(error: reqwest::Error) -> Error {
    fail("err.googleNetwork", error.to_string())
}

fn protocol() -> Error {
    Error::new("err.googleProtocol")
}

fn auth_error() -> Error {
    Error::new("err.googleAuth")
}

/// 按 HTTP 状态码给出错误键，别把所有失败都说成数据格式不对。
fn status_error(status: StatusCode) -> Error {
    match status {
        StatusCode::NOT_FOUND => Error::new("err.googleMissing"),
        StatusCode::FORBIDDEN => Error::new("err.googleForbidden"),
        StatusCode::UNAUTHORIZED => auth_error(),
        StatusCode::TOO_MANY_REQUESTS => Error::new("err.googleBusy"),
        StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT => {
            Error::new("err.googleNetwork")
        }
        _ => protocol(),
    }
}

fn json_u64(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or(0)
}

/// Drive 查询里的字符串字面量转义：先反斜杠，再单引号。
fn escape_query(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\'', "\\'")
}

/// 拼出 Google 的授权页地址，PKCE 与 state 都由调用方生成。
fn authorization_url(
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
) -> Result<String> {
    let mut url = Url::parse(AUTH_ENDPOINT).map_err(|_| protocol())?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    Ok(url.to_string())
}

/// 发起一次浏览器授权：先监听本机回环端口，再返回授权地址。
///
/// - `client_id`: OAuth 桌面客户端 ID
/// - `client_secret`: OAuth 桌面客户端密钥
///
/// # 返回值
///
/// 本轮登录 id 与要打开的授权地址；凭据为空返回 `err.googleClient`，监听端口失败返回网络错误
pub async fn begin_login(client_id: &str, client_secret: &str) -> Result<LoginStart> {
    let client_id = client_id.trim();
    let client_secret = client_secret.trim();
    if client_id.is_empty() || client_secret.is_empty() {
        return Err(Error::new("err.googleClient"));
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|error| fail("err.googleNetwork", error.to_string()))?;
    let port = listener
        .local_addr()
        .map_err(|error| fail("err.googleNetwork", error.to_string()))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}");
    let state = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let url = authorization_url(client_id, &redirect_uri, &state, &challenge)?;
    let flow = Uuid::new_v4();
    let expires_at = now() + LOGIN_TIMEOUT.as_secs() as i64;
    {
        let mut pending = PENDING.lock().unwrap();
        pending.retain(|_, item| item.expires_at > now());
        pending.insert(
            flow,
            PendingLogin {
                expires_at,
                status: FlowStatus::Waiting,
            },
        );
    }
    let client_id = client_id.to_string();
    let client_secret = client_secret.to_string();
    let _ = tokio::spawn(async move {
        let outcome = match wait_for_code(listener, &state).await {
            Ok(code) => {
                exchange_code(&client_id, &client_secret, &code, &redirect_uri, &verifier).await
            }
            Err(error) => Err(error),
        };
        let mut pending = PENDING.lock().unwrap();
        if let Some(entry) = pending.get_mut(&flow)
            && matches!(entry.status, FlowStatus::Waiting)
        {
            entry.status = match outcome {
                Ok(account) => FlowStatus::Done(account),
                Err(error) => FlowStatus::Failed(error),
            };
        }
    });
    Ok(LoginStart { flow, url })
}

/// 轮询一次浏览器授权。
///
/// - `flow`: begin_login 返回的流程 id
///
/// # 返回值
///
/// 见 [`LoginPoll`]；流程失效或 Google 拒绝授权时返回错误
pub async fn poll_login(flow: Uuid) -> Result<LoginPoll> {
    let mut pending = PENDING.lock().unwrap();
    let Some(entry) = pending.get_mut(&flow) else {
        return Err(auth_error());
    };
    if now() >= entry.expires_at {
        pending.remove(&flow);
        return Ok(LoginPoll::Expired);
    }
    match std::mem::replace(&mut entry.status, FlowStatus::Waiting) {
        FlowStatus::Waiting => Ok(LoginPoll::Pending),
        FlowStatus::Done(account) => {
            pending.remove(&flow);
            Ok(LoginPoll::Done(account))
        }
        FlowStatus::Failed(error) => {
            pending.remove(&flow);
            Err(error)
        }
    }
}

/// 等待浏览器回跳本机端口，取到授权码；期间忽略 favicon 之类的顺手请求。
async fn wait_for_code(listener: TcpListener, expected_state: &str) -> Result<String> {
    let deadline = Instant::now() + LOGIN_TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Error::new("err.googleExpired"));
        }
        let (mut stream, _) = tokio::time::timeout(remaining, listener.accept())
            .await
            .map_err(|_| Error::new("err.googleExpired"))?
            .map_err(|error| fail("err.googleNetwork", error.to_string()))?;
        // 浏览器的一次请求可能分多个 TCP 包到达；累到请求头结束或 16 KiB 再解析。
        let mut raw = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let read = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut buffer)).await;
            let Ok(Ok(read)) = read else {
                break;
            };
            if read == 0 {
                break;
            }
            raw.extend_from_slice(&buffer[..read]);
            if raw.windows(4).any(|window| window == b"\r\n\r\n") || raw.len() >= 16 * 1024 {
                break;
            }
        }
        if raw.is_empty() {
            continue;
        }
        let request = String::from_utf8_lossy(&raw);
        let target = request.split_whitespace().nth(1).unwrap_or("/").to_string();
        let Ok(url) = Url::parse(&format!("http://127.0.0.1{target}")) else {
            respond(&mut stream, "400 Bad Request", PAGE_FAIL).await;
            continue;
        };
        let mut code = None;
        let mut state = None;
        let mut error = None;
        let mut description = None;
        for (key, value) in url.query_pairs() {
            match key.as_ref() {
                "code" => code = Some(value.into_owned()),
                "state" => state = Some(value.into_owned()),
                "error" => error = Some(value.into_owned()),
                "error_description" => description = Some(value.into_owned()),
                _ => {}
            }
        }
        if code.is_none() && error.is_none() {
            respond(&mut stream, "404 Not Found", PAGE_NOT_FOUND).await;
            continue;
        }
        if let Some(error) = error {
            respond(&mut stream, "200 OK", PAGE_FAIL).await;
            return Err(fail("err.googleAuth", description.unwrap_or(error)));
        }
        if state.as_deref() != Some(expected_state) {
            // state 不是本轮流量的请求（探活 / 旧标签页）直接拒掉，继续等真正的回调。
            respond(&mut stream, "400 Bad Request", PAGE_FAIL).await;
            continue;
        }
        let Some(code) = code else {
            continue;
        };
        respond(&mut stream, "200 OK", PAGE_OK).await;
        return Ok(code);
    }
}

/// 回一个能让浏览器自己收尾的简单页面。
async fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.flush().await;
}

/// 从 Google API 的错误 JSON 里取可读原因；取不到返回空串。
fn google_error_detail(value: &Value) -> String {
    if let Some(message) = value["error"]["message"].as_str() {
        return message.to_string();
    }
    if let Some(description) = value["error_description"].as_str() {
        return description.to_string();
    }
    if let Some(error) = value["error"].as_str() {
        return error.to_string();
    }
    String::new()
}

/// 把 Google API 的非成功响应体映射为错误键与细节；Drive API 未启用单独给提示键。
fn api_error(status: StatusCode, text: &str) -> Error {
    let mut error = status_error(status);
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        let reason = value["error"]["errors"][0]["reason"].as_str().unwrap_or_default();
        let message = google_error_detail(&value);
        if reason == "accessNotConfigured"
            || message.contains("has not been used in project")
            || message.contains("it is disabled")
        {
            error.key = "err.googleApiDisabled";
        }
        error.detail = message;
    } else if !text.is_empty() {
        error.detail = text.chars().take(240).collect();
    }
    error
}

/// 把非成功的 Google API 响应转成带原始原因的错误。
async fn response_error(response: reqwest::Response) -> Error {
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    api_error(status, &text)
}

/// 用授权码换令牌，再取账户显示名与邮箱。
async fn exchange_code(
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> Result<Account> {
    let http = HttpClient::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(network)?;
    let response = http
        .post(TOKEN_ENDPOINT)
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code", code),
            ("code_verifier", verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
        ])
        .send()
        .await
        .map_err(network)?;
    let value: Value = response.json().await.map_err(network)?;
    let Some(access) = value["access_token"]
        .as_str()
        .filter(|token| !token.is_empty())
    else {
        return Err(fail("err.googleAuth", google_error_detail(&value)));
    };
    let access = access.to_string();
    let refresh = value["refresh_token"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let expires_at = now() + value["expires_in"].as_i64().unwrap_or(3600);
    // 读账户资料走 OIDC userinfo（授权时已请求 openid email profile），不依赖 Drive API 是否就绪；
    // 失败时把 HTTP 状态与 Google 的错误原因带出来，避免一律说成登录失效。
    let profile = http
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .bearer_auth(&access)
        .send()
        .await
        .map_err(network)?;
    let status = profile.status();
    let text = profile.text().await.map_err(network)?;
    if !status.is_success() {
        let detail = serde_json::from_str::<Value>(&text)
            .map(|value| google_error_detail(&value))
            .unwrap_or_default();
        let mut error = if status == StatusCode::UNAUTHORIZED {
            auth_error()
        } else {
            status_error(status)
        };
        error.detail = detail;
        return Err(error);
    }
    let profile: Value = serde_json::from_str(&text).map_err(|_| protocol())?;
    let name = profile["name"]
        .as_str()
        .filter(|text| !text.is_empty())
        .or_else(|| profile["email"].as_str())
        .unwrap_or("Google Drive")
        .to_string();
    let email = profile["email"].as_str().unwrap_or_default().to_string();
    let account = Account {
        id: Uuid::new_v4(),
        name,
        email,
        refresh_token: refresh,
        access_token: access.clone(),
        expires_at,
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
    };
    TOKENS
        .lock()
        .unwrap()
        .insert(account.id, (access, expires_at));
    Ok(account)
}

/// 把文件切成上传分片。
fn upload_ranges(total: usize) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = 0usize;
    while start < total {
        let end = (start + UPLOAD_CHUNK).min(total);
        ranges.push((start, end));
        start = end;
    }
    ranges
}

/// Drive 上的一个文件或文件夹。
#[derive(Clone, Debug)]
struct DriveFile {
    /// Drive 文件 id。
    id: String,
    /// 文件或文件夹名。
    name: String,
    /// 是否为文件夹。
    is_dir: bool,
    /// 文件大小，单位字节；文件夹为 0。
    size: u64,
    /// 最后修改时间，RFC3339；没有时为空串。
    modified: String,
}

/// 绑定一份 Google Drive 账户的 Drive v3 客户端。
pub struct Client {
    account: Account,
    http: HttpClient,
    /// 本次客户端内已解析过的目录路径 → Drive 文件 id。
    dirs: Mutex<HashMap<String, String>>,
}

impl Client {
    /// 创建客户端。
    ///
    /// - `account`: 已授权的 Google Drive 账户，含刷新令牌与 OAuth 客户端参数
    ///
    /// # 返回值
    ///
    /// 可发起 Drive v3 请求的客户端；HTTP 客户端构建失败时返回网络错误
    pub fn new(account: Account) -> Result<Self> {
        // 已保存的访问令牌还没过期就先放进缓存，免得每次重启都强制刷新；
        // 重新登录同一账户后 saved token 更新，也要覆盖旧缓存。
        if !account.access_token.is_empty() && account.expires_at > now() + 60 {
            let mut tokens = TOKENS.lock().unwrap();
            let newer = tokens
                .get(&account.id)
                .map_or(true, |(_, expires_at)| account.expires_at > *expires_at);
            if newer {
                tokens.insert(account.id, (account.access_token.clone(), account.expires_at));
            }
        }
        let mut dirs = HashMap::new();
        dirs.insert("/".to_string(), "root".to_string());
        Ok(Self {
            account,
            http: HttpClient::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(120))
                .redirect(reqwest::redirect::Policy::limited(5))
                .build()
                .map_err(network)?,
            dirs: Mutex::new(dirs),
        })
    }

    async fn token(&self) -> Result<String> {
        let cached = TOKENS.lock().unwrap().get(&self.account.id).cloned();
        if let Some((token, expires_at)) = cached
            && expires_at > now() + 60
        {
            return Ok(token);
        }
        self.refresh_token().await
    }

    async fn refresh_token(&self) -> Result<String> {
        if self.account.refresh_token.is_empty() {
            return Err(fail("err.googleAuth", "missing refresh_token"));
        }
        if self.account.client_id.is_empty() || self.account.client_secret.is_empty() {
            return Err(fail("err.googleAuth", "missing OAuth client credentials"));
        }
        let response = self
            .http
            .post(TOKEN_ENDPOINT)
            .form(&[
                ("client_id", self.account.client_id.as_str()),
                ("client_secret", self.account.client_secret.as_str()),
                ("refresh_token", self.account.refresh_token.as_str()),
                ("grant_type", "refresh_token"),
            ])
            .send()
            .await
            .map_err(network)?;
        let status = response.status();
        let text = response.text().await.map_err(network)?;
        let value: Value = serde_json::from_str(&text).map_err(|_| protocol())?;
        let Some(token) = value["access_token"]
            .as_str()
            .filter(|token| !token.is_empty())
        else {
            let mut error = auth_error();
            let detail = google_error_detail(&value);
            error.detail = if detail.is_empty() {
                format!("HTTP {}", status.as_u16())
            } else {
                detail
            };
            return Err(error);
        };
        let token = token.to_string();
        let expires_at = now() + value["expires_in"].as_i64().unwrap_or(3600);
        TOKENS
            .lock()
            .unwrap()
            .insert(self.account.id, (token.clone(), expires_at));
        Ok(token)
    }

    /// 发一次带鉴权的请求；401 时换令牌重试一次，仍 401 才当作登录失效。
    async fn retry_unauthorized(
        &self,
        mut build: impl FnMut(&str) -> reqwest::RequestBuilder,
    ) -> Result<reqwest::Response> {
        let token = self.token().await?;
        let response = build(&token).send().await.map_err(network)?;
        if response.status() != StatusCode::UNAUTHORIZED {
            return Ok(response);
        }
        let token = self.refresh_token().await?;
        let response = build(&token).send().await.map_err(network)?;
        if response.status() == StatusCode::UNAUTHORIZED {
            return Err(auth_error());
        }
        Ok(response)
    }

    async fn request_json(&self, method: Method, url: &str, body: Option<&Value>) -> Result<Value> {
        let response = self
            .retry_unauthorized(|token| {
                let mut request = self.http.request(method.clone(), url).bearer_auth(token);
                if let Some(body) = body {
                    request = request.json(body);
                }
                request
            })
            .await?;
        if !response.status().is_success() {
            return Err(response_error(response).await);
        }
        response.json().await.map_err(network)
    }

    fn cached_dir(&self, path: &str) -> Option<String> {
        self.dirs.lock().unwrap().get(path).cloned()
    }

    fn cache_dir(&self, path: &str, id: &str) {
        self.dirs
            .lock()
            .unwrap()
            .insert(path.to_string(), id.to_string());
    }

    fn clear_dirs(&self) {
        let mut dirs = self.dirs.lock().unwrap();
        dirs.clear();
        dirs.insert("/".to_string(), "root".to_string());
    }

    /// 按 Drive 查询条件分页取全部匹配项，并过滤 Google 文档 / 表格这类不能按二进制下载的类型。
    async fn query_files(&self, q: &str) -> Result<Vec<DriveFile>> {
        let mut files = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let mut url = Url::parse(&format!("{DRIVE_ENDPOINT}/files")).map_err(|_| protocol())?;
            {
                let mut query = url.query_pairs_mut();
                query
                    .append_pair("q", q)
                    .append_pair(
                        "fields",
                        "nextPageToken,files(id,name,mimeType,size,modifiedTime)",
                    )
                    .append_pair("pageSize", "1000")
                    .append_pair("supportsAllDrives", "true")
                    .append_pair("includeItemsFromAllDrives", "true");
                if let Some(token) = &page {
                    query.append_pair("pageToken", token);
                }
            }
            let response = self
                .retry_unauthorized(|token| self.http.get(url.as_str()).bearer_auth(token))
                .await?;
            let status = response.status();
            if status == StatusCode::NOT_FOUND {
                return Err(Error::new("err.googleMissing"));
            }
            if !status.is_success() {
                return Err(response_error(response).await);
            }
            let value: Value = response.json().await.map_err(network)?;
            for item in value["files"].as_array().cloned().unwrap_or_default() {
                let Some(id) = item["id"].as_str().filter(|id| !id.is_empty()) else {
                    continue;
                };
                let Some(name) = item["name"].as_str().filter(|name| !name.is_empty()) else {
                    continue;
                };
                let mime = item["mimeType"].as_str().unwrap_or_default();
                let is_dir = mime == FOLDER_MIME;
                if !is_dir && mime.starts_with("application/vnd.google-apps.") {
                    continue;
                }
                files.push(DriveFile {
                    id: id.to_string(),
                    name: name.to_string(),
                    is_dir,
                    size: json_u64(&item["size"]),
                    modified: item["modifiedTime"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                });
            }
            page = value["nextPageToken"]
                .as_str()
                .filter(|token| !token.is_empty())
                .map(str::to_string);
            if page.is_none() {
                break;
            }
        }
        Ok(files)
    }

    /// 读一个文件夹下的全部非回收站子项。
    async fn children(&self, parent_id: &str) -> Result<Vec<DriveFile>> {
        self.query_files(&format!(
            "'{}' in parents and trashed = false",
            escape_query(parent_id)
        ))
        .await
    }

    /// 在一个父文件夹下按名字找一个子项；Drive 的搜索不区分大小写，这里再按原文精确筛一次。
    async fn find_child(&self, parent_id: &str, name: &str) -> Result<Option<DriveFile>> {
        let files = self
            .query_files(&format!(
                "name = '{}' and '{}' in parents and trashed = false",
                escape_query(name),
                escape_query(parent_id)
            ))
            .await?;
        Ok(files.into_iter().find(|item| item.name == name))
    }

    /// 沿路径逐段找文件夹 id；缓存命中直接返回，没有这一级时返回 `None`。
    async fn resolve_dir(&self, path: &str) -> Result<Option<String>> {
        let path = normalize(path);
        if path == "/" {
            return Ok(Some("root".to_string()));
        }
        let mut current = "/".to_string();
        let mut id = "root".to_string();
        for part in path
            .trim_start_matches('/')
            .split('/')
            .filter(|part| !part.is_empty())
        {
            let next = join(&current, part);
            if let Some(hit) = self.cached_dir(&next) {
                id = hit;
                current = next;
                continue;
            }
            let Some(folder) = self.find_child(&id, part).await?.filter(|item| item.is_dir) else {
                return Ok(None);
            };
            id = folder.id;
            self.cache_dir(&next, &id);
            current = next;
        }
        Ok(Some(id))
    }

    /// 解析路径对应的文件或文件夹；路径不存在时返回 `None`。
    async fn resolve_file(&self, path: &str) -> Result<Option<DriveFile>> {
        let path = normalize(path);
        if path == "/" {
            return Ok(None);
        }
        let (parent, name) = split_parent(&path)?;
        let Some(parent_id) = self.resolve_dir(parent).await? else {
            return Ok(None);
        };
        self.find_child(&parent_id, name).await
    }

    /// 读取目录。
    ///
    /// - `path`: 以 `/` 开头的目录路径
    ///
    /// # 返回值
    ///
    /// 目录条目，目录在前、同级按名称不分大小写排序；目录不存在返回 `err.googleMissing`
    pub async fn list(&self, path: &str) -> Result<Listing> {
        let path = normalize(path);
        let id = self
            .resolve_dir(&path)
            .await?
            .ok_or_else(|| Error::new("err.googleMissing"))?;
        let mut nodes: Vec<Node> = self
            .children(&id)
            .await?
            .into_iter()
            .map(|item| Node {
                path: join(&path, &item.name),
                name: item.name,
                is_dir: item.is_dir,
                size: item.size,
                modified: item.modified,
                thumb: String::new(),
            })
            .collect();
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
    /// 见 [`Quota`]；账户没有配额上限时返回 `None`
    pub async fn quota(&self) -> Result<Option<Quota>> {
        let value = self
            .request_json(
                Method::GET,
                &format!("{DRIVE_ENDPOINT}/about?fields=storageQuota"),
                None,
            )
            .await?;
        let quota = &value["storageQuota"];
        let total = json_u64(&quota["limit"]);
        if total == 0 {
            return Ok(None);
        }
        let used = if quota["usage"].is_null() {
            json_u64(&quota["usageInDrive"])
        } else {
            json_u64(&quota["usage"])
        };
        Ok(Some(Quota { used, total }))
    }

    fn media_url(id: &str) -> String {
        format!(
            "{DRIVE_ENDPOINT}/files/{}?alt=media&supportsAllDrives=true",
            encode_path(id)
        )
    }

    /// 读取一个文件的内容。
    ///
    /// - `path`: 以 `/` 开头的文件路径
    ///
    /// # 返回值
    ///
    /// 文件内容；不存在时返回 `None`
    pub async fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        self.read_with_limit(path, crate::MAX_ARCHIVE).await
    }

    /// 按指定上限读取一个文件的内容。
    ///
    /// - `path`: 以 `/` 开头的文件路径
    /// - `limit`: 允许的最大字节数
    ///
    /// # 返回值
    ///
    /// 文件内容；不存在时返回 `None`，超过上限返回 `err.cloudLimit`
    pub async fn read_with_limit(&self, path: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        let Some(file) = self.resolve_file(path).await? else {
            return Ok(None);
        };
        if file.is_dir {
            return Ok(None);
        }
        let response = self
            .retry_unauthorized(|token| self.http.get(Self::media_url(&file.id)).bearer_auth(token))
            .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(response_error(response).await);
        }
        if response
            .content_length()
            .is_some_and(|len| len > limit as u64)
        {
            return Err(Error::new("err.cloudLimit"));
        }
        let bytes = response.bytes().await.map_err(network)?;
        if bytes.len() > limit {
            return Err(Error::new("err.cloudLimit"));
        }
        Ok(Some(bytes.to_vec()))
    }

    /// 下载一个文件到 root 下的新目录。
    ///
    /// - `path`: 以 `/` 开头的文件路径
    /// - `root`: 保存根目录，实际落在 `root/<uuid>/<文件名>`
    /// - `on_progress`: 进度回调，参数是（已接收字节，总字节）；总字节未知时为 0
    ///
    /// # 返回值
    ///
    /// 落盘文件路径、文件名和是否压缩包；路径非法、下载响应失败、网络中断或本地写入失败时返回错误
    pub async fn download<F>(
        &self,
        path: &str,
        root: &Path,
        mut on_progress: F,
    ) -> Result<Downloaded>
    where
        F: FnMut(u64, u64),
    {
        let path = normalize(path);
        let name = path
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .ok_or_else(protocol)?;
        crate::archive::validate_name(name)?;
        let Some(file) = self.resolve_file(&path).await? else {
            return Err(Error::new("err.googleMissing"));
        };
        if file.is_dir {
            return Err(Error::new("err.googleMissing"));
        }
        let response = self
            .retry_unauthorized(|token| self.http.get(Self::media_url(&file.id)).bearer_auth(token))
            .await?;
        if !response.status().is_success() {
            return Err(response_error(response).await);
        }
        let dir = root.join(Uuid::new_v4().to_string());
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|error| fail("err.googleIo", error.to_string()))?;
        let target = dir.join(name);
        let mut out = tokio::fs::File::create(&target)
            .await
            .map_err(|error| fail("err.googleIo", error.to_string()))?;
        let mut response = response;
        let total = response.content_length().unwrap_or(0);
        let mut received = 0u64;
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            received += chunk.len() as u64;
            on_progress(received, total);
            out.write_all(&chunk)
                .await
                .map_err(|error| fail("err.googleIo", error.to_string()))?;
        }
        out.flush()
            .await
            .map_err(|error| fail("err.googleIo", error.to_string()))?;
        Ok(Downloaded {
            path: target,
            name: name.to_string(),
            archive: is_archive(name),
        })
    }

    async fn create_folder(&self, parent_id: &str, name: &str) -> Result<String> {
        let url = format!("{DRIVE_ENDPOINT}/files?fields=id&supportsAllDrives=true");
        let value = self
            .request_json(
                Method::POST,
                &url,
                Some(&json!({
                    "name": name,
                    "mimeType": FOLDER_MIME,
                    "parents": [parent_id],
                })),
            )
            .await?;
        value["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .ok_or_else(protocol)
    }

    async fn create_file(&self, parent_id: &str, name: &str) -> Result<String> {
        let url = format!("{DRIVE_ENDPOINT}/files?fields=id&supportsAllDrives=true");
        let value = self
            .request_json(
                Method::POST,
                &url,
                Some(&json!({
                    "name": name,
                    "parents": [parent_id],
                    "mimeType": "application/octet-stream",
                })),
            )
            .await?;
        value["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .ok_or_else(protocol)
    }

    /// 把字节写到已有文件 id 上：小文件走单请求，大文件走可续传会话。
    async fn update_content(&self, id: &str, name: &str, data: Vec<u8>) -> Result<()> {
        if data.len() <= SIMPLE_UPLOAD_MAX {
            let url = format!(
                "{UPLOAD_ENDPOINT}/files/{}?uploadType=media&supportsAllDrives=true",
                encode_path(id)
            );
            let response = self
                .retry_unauthorized(|token| {
                    self.http
                        .patch(&url)
                        .bearer_auth(token)
                        .header(header::CONTENT_TYPE, "application/octet-stream")
                        .body(data.clone())
                })
                .await?;
            if !response.status().is_success() {
                return Err(response_error(response).await);
            }
            return Ok(());
        }
        self.resumable_put(id, name, data).await
    }

    /// 可续传上传：先开会话拿到 Location，再按 10 MiB 分片 PUT。
    async fn resumable_put(&self, id: &str, name: &str, data: Vec<u8>) -> Result<()> {
        let url = format!(
            "{UPLOAD_ENDPOINT}/files/{}?uploadType=resumable&supportsAllDrives=true",
            encode_path(id)
        );
        let response = self
            .retry_unauthorized(|token| {
                self.http
                    .patch(&url)
                    .bearer_auth(token)
                    .json(&json!({"name": name}))
            })
            .await?;
        if !response.status().is_success() {
            return Err(response_error(response).await);
        }
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.is_empty())
            .ok_or_else(protocol)?
            .to_string();
        let total = data.len();
        for (start, end) in upload_ranges(total) {
            let chunk = data[start..end].to_vec();
            let response = self
                .http
                .put(&location)
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .header(
                    header::CONTENT_RANGE,
                    format!("bytes {start}-{}/{total}", end - 1),
                )
                .body(chunk)
                .send()
                .await
                .map_err(network)?;
            let status = response.status();
            if status == StatusCode::PERMANENT_REDIRECT {
                continue;
            }
            if status.is_success() && end == total {
                return Ok(());
            }
            return Err(response_error(response).await);
        }
        Ok(())
    }

    /// 确保一个目录存在，不存在就按层创建。
    ///
    /// - `path`: 以 `/` 开头的目录路径
    ///
    /// # 返回值
    ///
    /// 已存在或创建成功返回空结果；同级已有同名文件时返回 `err.sourceExists`
    pub async fn ensure_dir(&self, path: &str) -> Result<()> {
        let path = normalize(path);
        if path == "/" {
            return Ok(());
        }
        let mut current = "/".to_string();
        let mut id = "root".to_string();
        for part in path
            .trim_start_matches('/')
            .split('/')
            .filter(|part| !part.is_empty())
        {
            let next = join(&current, part);
            if let Some(hit) = self.cached_dir(&next) {
                id = hit;
                current = next;
                continue;
            }
            let existing = self.find_child(&id, part).await?;
            match existing {
                Some(item) if item.is_dir => {
                    id = item.id;
                }
                Some(_) => return Err(Error::new("err.sourceExists")),
                None => {
                    id = self.create_folder(&id, part).await?;
                }
            }
            self.cache_dir(&next, &id);
            current = next;
        }
        Ok(())
    }

    /// 确保账户根目录有 /mml 文件夹。
    ///
    /// # 返回值
    ///
    /// 已存在或创建成功返回 true；创建请求失败时返回错误
    pub async fn ensure_mml_root(&self) -> Result<bool> {
        self.ensure_dir("/mml").await?;
        Ok(true)
    }

    /// 在指定父目录下新建一个文件夹。
    ///
    /// - `path`: 新文件夹以 `/` 开头的完整路径
    ///
    /// # 返回值
    ///
    /// 创建成功返回空结果；父目录不存在返回 `err.googleMissing`，已存在返回 `err.sourceExists`
    pub async fn mkdir(&self, path: &str) -> Result<()> {
        let path = normalize(path);
        let (parent, name) = split_parent(&path)?;
        let parent_id = self
            .resolve_dir(parent)
            .await?
            .ok_or_else(|| Error::new("err.googleMissing"))?;
        if self.find_child(&parent_id, name).await?.is_some() {
            return Err(Error::new("err.sourceExists"));
        }
        let id = self.create_folder(&parent_id, name).await?;
        self.cache_dir(&path, &id);
        Ok(())
    }

    /// 同一目录内重命名一个文件或文件夹。
    ///
    /// - `path`: 原路径
    /// - `name`: 新名字，不能为空、不能含 `/`
    ///
    /// # 返回值
    ///
    /// 重命名成功返回空结果；新名字已被占用返回 `err.sourceExists`
    pub async fn rename(&self, path: &str, name: &str) -> Result<()> {
        let path = normalize(path);
        let name = name.trim();
        if name.is_empty() || name.contains('/') {
            return Err(Error::new("err.sourceName"));
        }
        let Some(file) = self.resolve_file(&path).await? else {
            return Err(Error::new("err.googleMissing"));
        };
        if file.name == name {
            return Ok(());
        }
        let (parent, _) = split_parent(&path)?;
        let Some(parent_id) = self.resolve_dir(parent).await? else {
            return Err(Error::new("err.googleMissing"));
        };
        if self
            .find_child(&parent_id, name)
            .await?
            .is_some_and(|item| item.id != file.id)
        {
            return Err(Error::new("err.sourceExists"));
        }
        let url = format!(
            "{DRIVE_ENDPOINT}/files/{}?fields=id&supportsAllDrives=true",
            encode_path(&file.id)
        );
        self.request_json(Method::PATCH, &url, Some(&json!({"name": name})))
            .await?;
        self.clear_dirs();
        Ok(())
    }

    /// 删除一个文件或目录（目录连同子项一起删除）。
    ///
    /// - `path`: 以 `/` 开头的路径
    ///
    /// # 返回值
    ///
    /// 删除成功或本来就不存在时返回空结果
    pub async fn remove(&self, path: &str) -> Result<()> {
        let path = normalize(path);
        let Some(file) = self.resolve_file(&path).await? else {
            return Ok(());
        };
        let url = format!(
            "{DRIVE_ENDPOINT}/files/{}?supportsAllDrives=true",
            encode_path(&file.id)
        );
        let response = self
            .retry_unauthorized(|token| self.http.delete(&url).bearer_auth(token))
            .await?;
        let status = response.status();
        if status.is_success() || status == StatusCode::NOT_FOUND {
            self.clear_dirs();
            return Ok(());
        }
        Err(response_error(response).await)
    }

    /// 上传一段字节到指定路径，父目录必须已存在。
    ///
    /// - `path`: 以 `/` 开头的目标路径
    /// - `data`: 文件内容
    ///
    /// # 返回值
    ///
    /// 上传成功返回空结果；父目录不存在时返回 `err.googleMissing`，同名项是目录时返回 `err.sourceExists`
    pub async fn put(&self, path: &str, data: Vec<u8>) -> Result<()> {
        let path = normalize(path);
        let (parent, name) = split_parent(&path)?;
        let parent_id = self
            .resolve_dir(parent)
            .await?
            .ok_or_else(|| Error::new("err.googleMissing"))?;
        let existing = self.find_child(&parent_id, name).await?;
        if let Some(file) = existing {
            if file.is_dir {
                return Err(Error::new("err.sourceExists"));
            }
            return self.update_content(&file.id, &file.name, data).await;
        }
        let id = self.create_file(&parent_id, name).await?;
        self.update_content(&id, name, data).await
    }

    /// 读取 /mml/instances.json。
    ///
    /// # 返回值
    ///
    /// 实例记录列表，文件不存在时为空列表；请求失败或内容格式不对时返回错误
    pub async fn instances(&self) -> Result<Vec<InstanceRecord>> {
        let Some(bytes) = self.read("/mml/instances.json").await? else {
            return Ok(Vec::new());
        };
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| protocol())?;
        match value.get("Instances") {
            Some(list) => serde_json::from_value(list.clone()).map_err(|_| protocol()),
            None => Ok(Vec::new()),
        }
    }

    /// 往 /mml/instances.json 追加一条记录。
    ///
    /// - `name`: 实例显示名
    /// - `created`: 创建时间，RFC3339
    ///
    /// # 返回值
    ///
    /// 新建并写入的实例记录；确保目录、读取、序列化或上传失败时返回错误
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

/// 拆出父目录与最后一段名字；根路径没有名字，按非法处理。
fn split_parent(path: &str) -> Result<(&str, &str)> {
    let trimmed = path.trim_end_matches('/');
    let (parent, name) = trimmed
        .rsplit_once('/')
        .filter(|(_, name)| !name.is_empty())
        .ok_or_else(|| Error::new("err.sourceName"))?;
    Ok((if parent.is_empty() { "/" } else { parent }, name))
}

fn join(parent: &str, name: &str) -> String {
    let parent = parent.trim_end_matches('/');
    if parent.is_empty() {
        format!("/{name}")
    } else {
        format!("{parent}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_ranges_cover_file_in_aligned_chunks() {
        assert!(upload_ranges(0).is_empty());
        assert_eq!(
            UPLOAD_CHUNK % (256 * 1024),
            0,
            "分片必须是 256 KiB 的整数倍"
        );
        let total = UPLOAD_CHUNK * 2 + 100;
        let ranges = upload_ranges(total);
        assert_eq!(ranges.len(), 3);
        assert_eq!(ranges[0], (0, UPLOAD_CHUNK));
        assert_eq!(ranges[1], (UPLOAD_CHUNK, UPLOAD_CHUNK * 2));
        assert_eq!(ranges[2], (UPLOAD_CHUNK * 2, total));
        assert_eq!(ranges.last().unwrap().1, total);
    }

    #[test]
    fn query_literal_escapes_backslash_then_quote() {
        assert_eq!(escape_query("a'b\\c"), "a\\'b\\\\c");
    }

    #[test]
    fn authorization_url_carries_pkce_and_offline_request() {
        let url = authorization_url(
            "client-id",
            "http://127.0.0.1:4321",
            "state-1",
            "challenge-1",
        )
        .unwrap();
        let parsed = Url::parse(&url).unwrap();
        let params: HashMap<String, String> = parsed.query_pairs().into_owned().collect();
        assert_eq!(params["client_id"], "client-id");
        assert_eq!(params["redirect_uri"], "http://127.0.0.1:4321");
        assert_eq!(params["response_type"], "code");
        assert_eq!(params["state"], "state-1");
        assert_eq!(params["code_challenge"], "challenge-1");
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["access_type"], "offline");
        assert!(params["scope"].contains("auth/drive"));
    }

    #[test]
    fn paths_normalize_and_split_without_changing_root() {
        assert_eq!(normalize(" mml/sync/"), "/mml/sync");
        assert_eq!(normalize("/"), "/");
        assert_eq!(split_parent("/mml/sync/abc").unwrap(), ("/mml/sync", "abc"));
        assert_eq!(join("/mml", "sync"), "/mml/sync");
        assert_eq!(join("/", "mml"), "/mml");
    }

    #[tokio::test]
    async fn loopback_callback_returns_the_code() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(wait_for_code(listener, "state-ok"));
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream
            .write_all(b"GET /?state=state-ok&code=the-code HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply).await;
        assert_eq!(task.await.unwrap().unwrap(), "the-code");
        assert!(reply.contains("Google Drive"));
    }
    #[tokio::test]
    async fn loopback_callback_ignores_wrong_state_and_waits_for_full_request() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(wait_for_code(listener, "state-ok"));

        // state 不对的探针只回 400，不让整个登录失败
        let mut wrong = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        wrong
            .write_all(b"GET /?state=wrong&code=nope HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        let mut wrong_reply = String::new();
        let _ = wrong.read_to_string(&mut wrong_reply).await;
        assert!(wrong_reply.contains("400 Bad Request"));

        // 正确回调的请求头分两个 TCP 包到达，仍能读出授权码
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream
            .write_all(b"GET /?state=state-ok&code=split-code HTTP/1.1\r\nHost: 127.0.0.1\r\n")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(30)).await;
        stream.write_all(b"\r\n").await.unwrap();
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply).await;
        assert_eq!(task.await.unwrap().unwrap(), "split-code");
        assert!(reply.contains("200 OK"));
    }

    #[test]
    fn access_not_configured_maps_to_api_disabled_error() {
        let body = r#"{"error":{"code":403,"message":"Google Drive API has not been used in project 1 before or it is disabled.","errors":[{"reason":"accessNotConfigured","message":"Enable it."}]}}"#;
        let error = api_error(StatusCode::FORBIDDEN, body);
        assert_eq!(error.key, "err.googleApiDisabled");
        assert!(error.detail.contains("Google Drive API"));
        let error = api_error(StatusCode::INTERNAL_SERVER_ERROR, "oops");
        assert_eq!(error.key, "err.googleProtocol");
        assert_eq!(error.detail, "oops");
    }

    #[test]
    fn google_error_detail_reads_both_error_shapes() {
        let drive = json!({"error": {"code": 403, "message": "The user does not have sufficient permissions"}});
        assert_eq!(google_error_detail(&drive), "The user does not have sufficient permissions");
        let token = json!({"error": "invalid_grant", "error_description": "Token has been expired or revoked."});
        assert_eq!(google_error_detail(&token), "Token has been expired or revoked.");
        assert_eq!(google_error_detail(&json!({})), "");
    }
}
