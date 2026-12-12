//! OpenList 下载源界面契约。

use serde::{Deserialize, Serialize};

/// 已添加的 OpenList 服务器。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenListServerDto {
    /// 服务器 id，字符串形式的 UUID。
    pub id: String,
    /// 显示名。
    pub name: String,
    /// 服务器根地址。
    pub server: String,
    /// 登录用户名；空串表示 guest。
    pub username: String,
    /// 是否保存了密码。
    pub has_password: bool,
    /// 是否配置了直接使用的 Token。
    pub has_token: bool,
}

/// 文件列表里的一项。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenListNodeDto {
    /// 文件名。
    pub name: String,
    /// 相对服务器根的完整路径，以 `/` 开头。
    pub path: String,
    /// 是否目录。
    pub is_dir: bool,
    /// 文件大小，单位字节；目录为 0。
    pub size: u64,
    /// 修改时间，RFC3339。
    pub modified: String,
    /// 缩略图地址；没有时为空串。
    pub thumb: String,
}

/// 在 OpenList 上新建的实例记录。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenListRecordDto {
    /// 实例记录 UUID。
    pub uuid: String,
    /// 实例名。
    pub name: String,
    /// 记录文件在 OpenList 上的路径。
    pub path: String,
    /// 创建时间，RFC3339。
    pub created: String,
}

/// 一次目录读取的结果。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenListListDto {
    /// 当前目录是否为只读。
    pub write: bool,
    /// 当前目录条目。
    pub nodes: Vec<OpenListNodeDto>,
}

/// 文件源下载进度：前端据此画进度条。
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSourceProgressDto {
    /// 已接收的字节数。
    pub received: u64,
    /// 文件总字节数；服务器没给长度时为 0。
    pub total: u64,
}

/// 下载完成后的本地文件。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenListDownloadDto {
    /// 本地绝对路径。
    pub path: String,
    /// 文件名。
    pub name: String,
    /// 是否是可直接导入的压缩包。
    pub archive: bool,
}
