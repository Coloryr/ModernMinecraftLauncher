//! 网络请求模块
//!
//! HTTP 客户端层，封装 `reqwest`。两个独立客户端：`WORK_CLIENT` 走下载与 API 调用，
//! `LOGIN_CLIENT` 走 OAuth / Yggdrasil 登录，两者可分别配代理，让登录与下载走不同通道。

use std::sync::LazyLock;

use mml_names::i18_items::error_type::ErrorType;

pub mod adoptium_api;
pub mod authlib_api;
pub mod chunkbase_api;
pub mod coloryrapi;
pub mod curseforge_api;
pub mod fabric_api;
pub mod foojay_api;
pub mod github;
mod html_scan;
pub mod input_file;
pub mod liberica_api;
pub mod liteloader_api;
pub mod maven_utils;
pub mod mclo_api;
pub mod modrinth_api;
pub mod mojang_api;
pub mod nide8_api;
pub mod openfrp_api;
pub mod openj9_api;
pub mod optifine_api;
pub mod quilt_api;
pub mod sakurafrp_api;
pub mod url_helper;
pub mod urls;
pub mod zulu_api;

mod abort;
mod client;
mod error;
mod form;
mod global;
mod post;
mod ratelimit;
mod response;

/// 默认 HTTP 超时时间，单位秒：连接超时与单次读取超时共用
///
/// 注意是 `read_timeout` 单次读空闲超时，而非请求总超时：总超时会掐断
/// 慢速网络下的大文件下载，客户端 jar 有 40+MB
const DEFAULT_TIMEOUT: u64 = 10;

/// 默认 User-Agent 标识：版本号取仓库根 `docs/version`，不再写死旧版本
static DEFAULT_USER_AGENT: LazyLock<String> =
    LazyLock::new(|| format!("mml/{}", include_str!("../../../docs/version").trim()));

/// 记录一次失败的请求
///
/// 请求失败一律在这里落一条错误日志，`logs.log` 里就能看到地址与原因。
/// - `err`: 失败原因
pub(crate) fn log_request_error(err: &ErrorType) {
    mml_log::error_type(err.clone());
}

pub(crate) use self::error::{http_error, serializer_err};

pub use self::abort::is_aborted;
pub use self::client::Client;
pub use self::form::FormField;
pub use self::global::{abort_all, get_login_client, get_work_client, init, rebuild};
pub use self::response::{handle_response, serialize_err_context};
