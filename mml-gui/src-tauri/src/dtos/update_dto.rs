//! 自更新：GitHub 最新发布与本机可用的下载产物

use serde::{Deserialize, Serialize};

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
    /// 发布方给出的该产物包 SHA1，小写十六进制；拿不到时为空串
    pub sha1: String,
    /// 该产物解压后可执行文件的 SHA1（服务器按系统提供），拿不到时为空串
    pub exe_sha1: String,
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

/// 自更新任务状态：下载进度事件与更新后的 SHA1 校验记录共用
///
/// 进度事件只填 downloaded / total，校验记录只填 before_sha1 / latest_sha1；
/// 两边不用的字段是空串或 0，前端按来源各取所需。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTaskDto {
    /// 已接收并写盘的字节数；校验记录时为 0
    pub downloaded: u64,
    /// 响应总字节数；0 表示服务器没给 Content-Length；校验记录时为 0
    pub total: u64,
    /// 落盘时的本机 exe SHA1（更新前旧值）；界面弹校验前会换成重启后当前 exe 的 SHA1
    pub before_sha1: String,
    /// 服务器最新版本下载包的 SHA1（按本机系统所选产物，实际下载后计算）
    pub latest_sha1: String,
}

impl UpdateTaskDto {
    /// 下载进度事件用的载荷（校验字段留空）
    pub fn progress(downloaded: u64, total: u64) -> Self {
        Self {
            downloaded,
            total,
            before_sha1: String::new(),
            latest_sha1: String::new(),
        }
    }

    /// 更新后 SHA1 校验记录用的载荷（进度字段不用给 0）
    pub fn verify(before_sha1: String, latest_sha1: String) -> Self {
        Self {
            downloaded: 0,
            total: 0,
            before_sha1,
            latest_sha1,
        }
    }
}
