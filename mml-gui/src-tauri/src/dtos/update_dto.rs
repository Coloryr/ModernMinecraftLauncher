//! 自更新：GitHub 最新发布与本机可用的下载产物

use serde::Serialize;

/// 一个可下载的发布产物
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAssetDto {
    /// 产物文件名，如 `mml-windows-x64-0.1.19.msi`
    pub name: String,
    /// 字节数；GitHub 没给时是 0
    pub size: u64,
    /// 下载地址
    pub url: String,
    /// 本机怎么用它：`exe` / `msi` / `app` / `appimage` / `deb` / `rpm`
    pub kind: String,
}

/// 自更新检查结果
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfoDto {
    /// 当前版本号
    pub current: String,
    /// 最新版本号，已去掉 `v` 前缀
    pub latest: String,
    /// 最新版本是否比当前新
    pub available: bool,
    /// 发布说明，Markdown 原文
    pub notes: String,
    /// 本机平台上可用的产物，按推荐顺序排列
    pub assets: Vec<UpdateAssetDto>,
}
