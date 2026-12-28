//! Google Drive 账户与浏览器授权登录的 IPC DTO。

use serde::Serialize;

/// 已登录的 Google Drive 账户。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleAccountDto {
    /// 本地账户 id。
    pub id: String,
    /// 显示名。
    pub name: String,
    /// Google 账户邮箱。
    pub email: String,
}

/// 浏览器授权开始。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleLoginDto {
    /// 本轮登录 id。
    pub flow: String,
    /// 要打开的 Google 授权地址。
    pub url: String,
}

/// 浏览器授权轮询结果。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GooglePollDto {
    /// pending、done 或 expired。
    pub status: String,
    /// 登录完成时的账户。
    pub account: Option<GoogleAccountDto>,
}
