//! 云同步界面契约，服务器列表由 config/cloud 的 cloud.json 管理。

use serde::{Deserialize, Serialize};

/// 一个实例的云连接配置。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudConfigDto {
    /// 云服务器地址。
    pub server: String,
    /// 服务器密钥。
    pub server_key: String,
    /// 当前客户端密钥。
    pub client_key: String,
    /// 云端实例 UUID，跨电脑使用相同值。
    pub remote_uuid: String,
    /// 选中的云服务器 id，空串表示还没添加服务器。
    pub server_id: String,
}

/// 云同步服务器条目。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudServerDto {
    /// 服务器 id，字符串形式的 UUID。
    pub id: String,
    /// 类型：mml / openlist / onedrive。
    pub kind: String,
    /// 显示名。
    pub name: String,
    /// 服务器根地址；OneDrive 为空。
    pub server: String,
    /// 服务器共享密钥；只有 mml 有。
    pub server_key: String,
    /// 客户端独立密钥；只有 mml 有。
    pub client_key: String,
    /// OpenList 用户名；其它类型为空。
    pub username: String,
    /// OneDrive 邮箱；其它类型为空。
    pub email: String,
}

/// 启动时探测云同步服务器的结果。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudServerTestDto {
    /// 服务器 id。
    pub id: String,
    /// 显示名。
    pub name: String,
    /// 是否连得上。
    pub online: bool,
    /// 失败原因键；成功时为空串。
    pub error: String,
}

/// 添加实例窗口里可下载的云端实例。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRemoteInstanceDto {
    /// 云端实例 UUID。
    pub uuid: String,
    /// 云端实例名。
    pub name: String,
    /// 本机是否已经绑定这个云端实例。
    pub downloaded: bool,
    /// 已绑定的本地实例 uuid；未绑定时为空串。
    pub local_uuid: String,
    /// 已绑定的本地实例名；未绑定时为空串。
    pub local_name: String,
}

/// 云端实例配置（实例同步）的状态。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudInstanceDto {
    /// 云端是否已有配置快照。
    pub exists: bool,
    /// 最近上传时间，UTC；没有快照时为空串。
    pub time: String,
    /// 展开后的总字节数。
    pub size: u64,
    /// 文件数量。
    pub files: u32,
}

/// 本地实例里参与云同步的配置文件。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudConfigFileDto {
    /// 相对实例根目录的路径，统一用斜杠。
    pub path: String,
    /// 本地字节数。
    pub size: u64,
    /// 本地修改时间，UTC RFC3339；取不到时为空串。
    pub modified: String,
    /// 是否与上次上传时一个样，界面据此显示「已同步」
    pub synced: bool,
    /// 是否始终同步（实例身份文件），界面不给取消勾选
    pub locked: bool,
    /// 模组 / 资源包的工程 id，来自实例的在线信息；没有时为空串
    pub pid: String,
    /// 模组 / 资源包的文件 id，来自实例的在线信息；没有时为空串
    pub fid: String,
    /// 下载源：modrinth / curseforge；没有在线信息时为空串
    pub source: String,
    /// 能不能勾选：身份文件与没有在线信息的模组 / 资源包都不能
    pub selectable: bool,
    /// 是不是目录条目：只为让文件树把空目录也画出来，不参与勾选
    pub dir: bool,
}

/// 云端存档条目。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudWorldDto {
    /// 云端存档 UUID，本地没绑定过这份存档时靠它定位。
    pub uuid: String,
    /// 存档目录名。
    pub name: String,
    /// 云端 UTC 修改时间。
    pub time: String,
    /// 云端文件数量。
    pub files: u32,
    /// 云端展开后的总字节数。
    pub size: u64,
    /// 已上传的备份份数。
    pub backups: u32,
    /// 存档图标 data URL，没有时为空串。
    pub icon: String,
}

/// 某份云端存档的完整备份。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudBackupDto {
    /// 备份 id。
    pub id: String,
    /// 上传时间，UTC。
    pub time: String,
    /// 用户备注。
    pub note: String,
    /// 展开后的总字节数。
    pub size: u64,
    /// 文件数量。
    pub files: u32,
    /// 备份里的存档图标 data URL，没有时为空串。
    pub icon: String,
}

/// 云同步面板当前状态。
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatusDto {
    /// 实例是否开放同步。
    pub enabled: bool,
    /// 当前客户端已用空间，单位字节。
    pub used: u64,
    /// 当前客户端配额，单位字节。
    pub quota: u64,
    /// 云端实例配置状态。
    pub instance: CloudInstanceDto,
    /// 云端存档，停用时为空。
    pub worlds: Vec<CloudWorldDto>,
    /// 实例是否正在运行：运行中不能新建云端实例，也不能上传下载配置与存档
    pub running: bool,
}

/// 云服务器条目的容量与连接状态
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CloudServerStatusDto {
    /// 服务器 id。
    pub id: String,
    /// 是否连得上。
    pub online: bool,
    /// 失败原因键；成功时为空串。
    pub error: String,
    /// 已用字节；没有容量信息时为 0。
    pub used: u64,
    /// 总配额，单位字节；没有容量信息时为 0。
    pub quota: u64,
    /// 是否有容量信息；视类型与服务端设置而定，OpenList 需要服务端允许展示存储详情。
    pub has_capacity: bool,
}

/// 云同步上传进度
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudUploadProgressDto {
    /// 阶段：pack 打包 / upload 上传 / finish 收尾
    pub stage: String,
    /// 已完成数量
    pub done: u32,
    /// 总数；0 表示不定进度
    pub total: u32,
    /// 当前正在传的文件（相对实例根目录）；没有具体文件时为空串
    pub name: String,
}
