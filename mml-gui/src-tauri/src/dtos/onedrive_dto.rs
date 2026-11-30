//! OneDrive 账户与设备码登录的 IPC DTO。

use serde::Serialize;

/// 已登录的 OneDrive 账户。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OneDriveAccountDto {
    /// 本地账户 id。
    pub id: String,
    /// 显示名。
    pub name: String,
    /// 微软账户邮箱。
    pub email: String,
}

/// 设备码登录开始。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OneDriveLoginDto {
    /// 本轮登录 id。
    pub flow: String,
    /// 用户输入到微软页面的代码。
    pub code: String,
    /// 登录页面。
    pub url: String,
    /// 微软给的整句提示。
    pub message: String,
    /// 轮询间隔，单位秒。
    pub interval: u64,
}

/// 设备码登录轮询结果。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OneDrivePollDto {
    /// pending、slow、done 或 expired。
    pub status: String,
    /// 登录完成时的账户。
    pub account: Option<OneDriveAccountDto>,
}
