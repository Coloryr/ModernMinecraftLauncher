//! 联机大厅视图 DTO，前端 wire 为 camelCase
//!
//! 不包含账户令牌，也不暴露陶瓦的本地控制端口。陶瓦只在本机回环地址上跑，
//! 这里给前端的是房间状态快照；状态序号与世代号随视图一起下发，
//! 前后端都据它们丢弃迟到的旧响应。

use serde::{Deserialize, Serialize};

/// 房间成员上报的账户资料
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyProfileDto {
    /// 陶瓦侧的设备标识，成员列表按它做 key
    pub id: String,
    /// 玩家名
    pub name: String,
    /// 角色，`HOST` 为房主
    pub kind: String,
    /// 认证来源，非房主成员显示在角色位置
    pub vendor: String,
}

/// 陶瓦房间状态快照
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyStateDto {
    /// 状态机 id：stopped / waiting / host-scanning / host-starting / host-ok /
    /// guest-connecting / guest-starting / guest-ok；前端按 id 翻文案
    pub state: String,
    /// 状态序号，陶瓦每次状态变化递增；后端用它丢弃迟到的旧轮询
    pub index: u64,
    /// 当前房间的邀请码；不在房间里为 None
    pub room: Option<String>,
    /// 直连地址；房主是本机转发端口，加入方是房主地址，没有房间时为 None
    pub address: Option<String>,
    /// 连接难度文本，由陶瓦给出，界面原样显示
    pub difficulty: Option<String>,
    /// 异常码，取值 0–5，与前端 `lobby.exception.*` 一一对应；没出错为 None
    pub exception: Option<u32>,
    /// 房间成员，房主在内
    pub profiles: Vec<LobbyProfileDto>,
}

/// frpc 进程与下载状态
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyFrpDto {
    /// frpc 是否在跑
    pub running: bool,
    /// 启动来源：natfrp / openfrp / custom；没在跑时为空串
    pub kind: String,
    /// 映射的隧道 id；自定义来源为空串
    pub tunnel: String,
    /// 识别到的外网地址；还没识别到时为空串
    pub address: String,
    /// 最近的日志行，最新的在末尾
    pub log: Vec<String>,
    /// 正在下载 frpc
    pub downloading: bool,
    /// frpc 下载进度，单位百分比
    pub download_percent: u32,
}

/// 本地保存的 FRP 凭据
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyFrpKeysDto {
    /// NATFRP 访问密钥
    pub natfrp: String,
    /// OpenFRP 登录凭据
    pub openfrp: String,
}

/// 一条 FRP 隧道
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyTunnelDto {
    /// 隧道 id，映射时原样传回后端
    pub id: String,
    /// 隧道名称
    pub name: String,
    /// 隧道协议，如 tcp / http
    pub kind: String,
    /// 外网连接地址，形如 域名:端口
    pub remote: String,
    /// 本地地址，形如 127.0.0.1:25565；平台没给时为空串
    pub local: String,
}

/// 大厅页面的完整视图，即 prepare / status / start 三个命令的返回值
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyViewDto {
    /// 已锁定的正版账户名，空串表示还没验证
    pub account: String,
    /// 已锁定的账户 uuid，空串表示大厅已关闭
    pub account_uuid: String,
    /// 陶瓦版本，取自它的 `/meta`；启动前为空串
    pub version: String,
    /// 陶瓦重建时递增，用于丢弃旧会话的迟到响应。
    pub session_generation: u32,
    /// 陶瓦已下载并通过摘要校验
    pub installed: bool,
    /// 陶瓦已就绪，即工作进程在跑且读到了版本
    pub ready: bool,
    /// 正在下载或校验陶瓦程序
    pub downloading: bool,
    /// 陶瓦下载进度，单位百分比
    pub download_percent: u32,
    /// 公共节点列表，创建 / 加入房间时勾选
    pub nodes: Vec<String>,
    /// 本机实时检测到的局域网游戏
    pub local_games: Vec<LobbyLocalGameDto>,
    /// 本机局域网实时扫描是否开着
    pub local_scanning: bool,
    /// 房间状态快照
    pub state: LobbyStateDto,
    /// frpc 进程与下载状态
    pub frp: LobbyFrpDto,
}

/// 本机 Minecraft 对局域网开放时广播出来的游戏
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyLocalGameDto {
    /// 局域网广播里的 MOTD，已去掉颜色控制符
    pub motd: String,
    /// 游戏对局域网开放的端口
    pub port: u16,
    /// 本机直连地址，形如 `127.0.0.1:12345`
    pub address: String,
}

/// NATFRP 节点，创建隧道时选一个
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyFrpNodeDto {
    /// 节点 id，创建隧道时作为 node 传回
    pub id: i32,
    /// 节点名称
    pub name: String,
    /// 节点地址，形如 xxx.natfrp.io
    pub host: String,
    /// VIP 等级，0 为普通节点，1 及以上是 VIP 节点
    pub vip: i32,
    /// 节点说明，界面上跟在名称后面显示
    pub description: String,
    /// 现在能不能建隧道；节点满载时平台会关掉
    pub creatable: bool,
    /// 是否允许穿透公开游戏服务器，只有「多线」节点是
    pub public_game: bool,
    /// 是否允许 HTTP / HTTPS 隧道
    pub http: bool,
}

/// NATFRP 账户信息，用来判断能建哪些节点
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyFrpAccountDto {
    /// 用户名
    pub name: String,
    /// 用户组名称
    pub group: String,
    /// 用户组等级，VIP 节点按它判断能不能用
    pub level: i32,
    /// 隧道数上限
    pub max_tunnels: i32,
}

/// 后台联机会话：大厅窗口已关但房间还在时给主窗口标题栏用
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyBackgroundDto {
    /// 房间码；加入方陶瓦不返回，为空串
    pub room: String,
    /// 陶瓦状态，如 host-ok / guest-ok
    pub state: String,
    /// 房间里的人数
    pub members: i32,
}

/// 自定义 FRP 条目：自建 frps 的地址、端口与认证信息
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyCustomFrpDto {
    /// 条目 id，新增时为空串，由后端生成
    pub id: String,
    /// 条目名称，留空时用服务器地址
    pub name: String,
    /// frps 服务器地址
    pub server: String,
    /// frps 服务端口，一般是 7000
    pub server_port: u16,
    /// 认证令牌，服务器没开认证时为空串
    pub token: String,
    /// 远程端口，frps 上对外暴露的端口
    pub remote_port: u16,
}

/// 创建隧道时提交的参数
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LobbyFrpCreateDto {
    /// 隧道名
    pub name: String,
    /// 隧道协议：tcp / udp / http / https / etcp / eudp
    pub kind: String,
    /// 节点 id
    pub node: i32,
    /// 本地地址，留空按 127.0.0.1 处理
    pub local_ip: String,
    /// 本地端口，1 到 65535
    pub local_port: i32,
    /// 绑定域名，HTTP / HTTPS 必填
    pub remote: String,
    /// 备注，可为空
    pub note: String,
}
