//! OpenFrp 远程登录
//!
//! 生成一次性 X25519 密钥对，把公钥交给平台换一个浏览器授权地址；用户在浏览器里
//! 完成授权后，平台用我们的公钥加密 Authorization，这里再用 NaCl box（X25519 +
//! XSalsa20-Poly1305）解出来。

use crate::err_keys;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE},
};
use crypto_box::{Nonce, PublicKey, SalsaBox, SecretKey, aead::Aead};
use rand_core::OsRng;
use serde::Deserialize;

/// 发起登录
const REQUEST_URL: &str = "https://access.openfrp.net/argoAccess/requestLogin";
/// 轮询授权
const POLL_URL: &str = "https://access.openfrp.net/argoAccess/pollLogin";
/// 服务端公钥响应头
const PUBLIC_KEY_HEADER: &str = "x-request-public-key";

/// 等待用户授权的总时长，单位秒
pub(super) const TIMEOUT_SECS: u64 = 300;

/// 一次等待中的登录
pub(super) struct Login {
    /// 浏览器授权地址
    pub url: String,
    /// 本次请求的 uuid
    uuid: String,
    /// 自己的一次性私钥
    secret: SecretKey,
}

/// 发起登录的响应
#[derive(Deserialize)]
struct RequestResponse {
    /// 状态码，200 为成功
    code: u32,
    /// 平台说明
    msg: String,
    /// 登录数据
    data: Option<RequestData>,
}

/// 发起登录的数据
#[derive(Deserialize)]
struct RequestData {
    /// 浏览器授权地址
    authorization_url: String,
    /// 本次请求的 uuid
    request_uuid: String,
}

/// 轮询的响应
#[derive(Deserialize)]
struct PollResponse {
    /// 状态码
    code: u32,
    /// 平台说明；未完成授权时平台也会给，界面不展示
    #[serde(rename = "msg")]
    _msg: String,
    /// 授权数据，未完成授权时为空
    data: Option<PollData>,
}

/// 轮询数据
#[derive(Deserialize)]
struct PollData {
    /// 加密后的 Authorization
    authorization_data: Option<String>,
}

/// 发起远程登录
///
/// 登录流量走登录客户端，与其余登录流程共用代理设置。
///
/// # 返回值
///
/// 浏览器地址与轮询上下文；平台拒绝时返回平台说明
pub(super) async fn request() -> Result<Login, String> {
    let secret = SecretKey::generate(&mut OsRng);
    let public = URL_SAFE.encode(secret.public_key().as_bytes());
    let response = mml_net::get_login_client()
        .post_json_get_req(REQUEST_URL, &serde_json::json!({ "public_key": public }))
        .await
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    let text = response
        .text()
        .await
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    let parsed: RequestResponse = serde_json::from_str(&text)
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    if parsed.code != 200 {
        return Err(parsed.msg);
    }
    let data = parsed.data.ok_or(parsed.msg)?;
    Ok(Login {
        url: data.authorization_url,
        uuid: data.request_uuid,
        secret,
    })
}

/// 轮询一次授权结果
///
/// 等待授权期间平台返回 204 且响应体为空，那是"还没授权"，不是失败。
///
/// # 返回值
///
/// 已授权时返回 Authorization；还在等待时返回 None
pub(super) async fn poll(login: &Login) -> Result<Option<String>, String> {
    // 平台这个接口是 GET，参数放查询串；POST 会返回 route not found
    let url = format!("{POLL_URL}?request_uuid={}", login.uuid);
    let response = mml_net::get_login_client()
        .get(&url)
        .await
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    let server_key = response
        .headers()
        .get(PUBLIC_KEY_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let text = response
        .text()
        .await
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    let parsed: PollResponse = serde_json::from_str(&text)
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    if parsed.code != 200 {
        return Ok(None);
    }
    let Some(data) = parsed.data else {
        return Ok(None);
    };
    let Some(cipher) = data.authorization_data else {
        return Ok(None);
    };
    let server_key = server_key.ok_or_else(|| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    decrypt(login, &server_key, &cipher).map(Some)
}

/// 用自己的一次性私钥解出 Authorization
///
/// - `login`: 本次登录的私钥
/// - `server_key`: 平台公钥，base64url
/// - `data`: 加密数据，base64；前 24 字节是 nonce
///
/// # 返回值
///
/// 解密出的 Authorization
fn decrypt(login: &Login, server_key: &str, data: &str) -> Result<String, String> {
    let key = URL_SAFE
        .decode(server_key)
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    let public =
        PublicKey::from_slice(&key).map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    let cipher = SalsaBox::new(&public, &login.secret);
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    if bytes.len() < 24 {
        return Err(err_keys::LOBBY_FRP_LOGIN_FAILED.into());
    }
    let nonce = Nonce::from_slice(&bytes[..24]);
    let plain = cipher
        .decrypt(nonce, &bytes[24..])
        .map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())?;
    String::from_utf8(plain).map_err(|_| err_keys::LOBBY_FRP_LOGIN_FAILED.to_string())
}
