//! 游戏实例 DTO
use serde::{Deserialize, Serialize};

/// 游戏实例信息
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceInfoDto {
    /// 实例 UUID
    pub uuid: String,
    /// 实例名
    pub name: String,
    /// 分组 uuid，`null` 表示默认分组
    pub group: Option<String>,
    /// 游戏版本号
    pub version: String,
    /// 游戏版本类型：release / snapshot / other
    pub version_type: Option<String>,
    /// 该版本是否支持 quick play（1.20 及以上）：前端据此决定要不要给「进入存档」入口
    pub quick_play: bool,
    /// 启动后自动进入的存档目录名，即 saves 下的一级目录；`null` 表示没配
    pub auto_save: Option<String>,
    /// 加载器类型
    pub loader: String,
    /// 加载器版本号
    pub loader_version: Option<String>,
    /// 实例目录名
    pub dir: String,
    /// 是否正在运行
    pub running: bool,
    /// 是否处于启动准备中，进程还没起来
    #[serde(default)]
    pub launching: bool,
    /// 整合包平台：CurseForge / Modrinth / McMod / 本地压缩包 / 文件夹
    pub modpack_type: Option<String>,
    /// 整合包项目 ID
    pub pid: Option<String>,
    /// 整合包文件 ID
    pub fid: Option<String>,
    /// 在线网络整合包地址，即 ServerPack
    pub server_url: Option<String>,
    /// 手动追加的清单来源，按顺序排在清单自带的 Sources 之后
    #[serde(default)]
    pub server_sources: Vec<String>,
    /// 游戏内语言
    pub lang: Option<String>,
    /// 渲染器：default / opengl / vulkan，取自实例 options.txt 的 preferredGraphicsBackend；
    /// `None` 表示该版本没有这个选项
    pub renderer: Option<String>,
    /// 日志编码：utf8 / gbk
    pub log_encoding: Option<String>,
    /// 来源：导入的压缩包 / 文件夹 / 在线网址
    pub source: Option<String>,
    /// 组内排列次序，来自分组表 `group_save.json` 的 `order`，升序
    pub order: i32,
    /// 是否有操作占着这个实例：运行中、下载、扫描、导出、生成都算，期间不能删 / 改名
    #[serde(default)]
    pub busy: bool,
    /// 文件补全阶段：`check` 检查中、`download` 下载中；`None` 表示没在补全
    #[serde(default)]
    pub preparing: Option<String>,
    /// 是否用方块设置作实例图标；主窗口据此显示「移除方块图标」入口
    #[serde(default)]
    pub block_icon: bool,
    /// 是否使用自定义图片图标；二者互斥，主窗口据此显示「移除自定义图标」入口
    #[serde(default)]
    pub custom_icon: bool,
}

/// 分组条目
///
/// 分组以 **uuid 为身份**、组名为显示数据，见 mml-game 的 `game_group`，
/// 所以跨 IPC 传的是这一对，而不是光一个组名。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupDto {
    /// 分组 uuid
    pub uuid: String,
    /// 分组显示名，默认分组是空白，由前端翻译成"默认分组"
    pub name: String,
}
