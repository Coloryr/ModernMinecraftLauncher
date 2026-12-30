//! GUI 状态，配置文件 gui_config.json
//!
//! 配置文件使用**大驼峰**字段名；枚举取变体名，locale 的值沿用内核 `Lang`。
//! 仅当经 Tauri IPC 传输到前端时转成 `crate::dtos::GuiConfigDto`，TS 命名 camelCase。
//! 读写统一走 [`init`] 初始化后的内存缓存，保存经 `config_save` 异步落盘。

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

use mml_base::serialize_tools;
use mml_config::config_save;
use mml_names::{Lang, names, uuids};
use serde::{Deserialize, Serialize};

/// 主题；serde 按变体名序列化，与前端同名
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Theme {
    /// 跟随系统深浅色
    #[default]
    System,
    /// 浅色
    Light,
    /// 深色
    Dark,
}

/// 窗口模式：多窗口 / 单窗口
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum WindowMode {
    /// 多窗口，默认
    #[default]
    Multi,
    /// 单窗口
    Single,
}

/// 窗口背景来源：无 / 地形背景图 / 自定义背景图；serde 按变体名序列化，与前端同名
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum BgMode {
    /// 不显示背景图
    #[default]
    None,
    /// 实验性现算地形背景图
    Terrain,
    /// 用户设置的本地或网址背景图
    Custom,
}

/// 侧栏位置
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum SidebarSide {
    /// 左侧，默认
    #[default]
    Left,
    /// 右侧
    Right,
}

/// 主窗口实例列表显示模式；wire 名小写，与前端一致
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    /// 列表，默认
    #[default]
    List,
    /// 分组
    Group,
}

impl<'de> Deserialize<'de> for ViewMode {
    /// 旧配置里的 grid 是已删除的平铺模式，并入分组；其余无法识别的值按默认列表
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "group" | "grid" => ViewMode::Group,
            _ => ViewMode::List,
        })
    }
}

/// 启动器启动时主窗口先显示哪一屏；serde 按变体名序列化，与前端同名
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum StartupPage {
    /// 启动器主页，默认
    #[default]
    Home,
    /// 项目列表
    List,
}

/// 皮肤显示模式；serde 按变体名序列化，与前端同名
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum SkinDisplay {
    /// 2D 平面图 TypeA；兼容旧值的 "Skin2D" 别名
    #[serde(alias = "Skin2D")]
    Skin2DA,
    /// 2D 大图，TypeB，默认
    #[default]
    Skin2DB,
    /// 3D 等距模型，面朝上，仰视
    Skin3D,
    /// 3D 等距模型，面朝下，俯视
    Skin3DD,
    /// 3D 等距模型，按配置的 pitch / yaw 旋转
    Skin3DRotate,
}

/// 皮肤显示设置，账户列表与设置页预览共用
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct SkinConfig {
    /// 显示模式：Skin2DA / Skin2DB / Skin3D / Skin3DD / Skin3DRotate
    pub display: SkinDisplay,
    /// 3D 旋转模式绕 X 轴旋转角度，单位度；只有 Skin3DRotate 用
    pub pitch: f32,
    /// 3D 旋转模式绕 Y 轴旋转角度，单位度；只有 Skin3DRotate 用
    pub yaw: f32,
}

impl Default for SkinConfig {
    /// 默认 2D 大图；旋转角度取 X 15 度 / Y 45 度，与内置的两个固定 3D 档观感接近
    fn default() -> Self {
        Self {
            display: SkinDisplay::default(),
            pitch: 15.0,
            yaw: 45.0,
        }
    }
}

/// 头像类型；serde 按变体名序列化，与前端同名
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum HeadType {
    /// 2D 平面头像
    Head2DA,
    /// 3D 头像，面朝下，俯视
    Head3DA,
    /// 3D 头像，按 X / Y 旋转
    Head3DB,
    /// 3D 头像，面朝上，仰视
    Head3DC,
    /// 2D 大头像，默认
    #[default]
    Head2DB,
}

/// 披风显示模式；serde 按变体名序列化，与前端同名
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum CapeDisplay {
    /// 披风 2D 正反面，默认；卡片出正面，悬浮大图并排正面 + 背面
    #[default]
    Cape2D,
    /// 披风 3D 等距图
    Cape3D,
    /// 鞘翅 3D 等距图
    Elytra,
}

/// 披风渲染设置，账户列表与设置页预览共用
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct CapeConfig {
    /// 显示模式：Cape2D / Cape3D / Elytra
    pub display: CapeDisplay,
    /// 披风 3D 绕 X 轴旋转角度，单位度；只有 Cape3D 用
    pub pitch: f32,
    /// 披风 3D 绕 Y 轴旋转角度，单位度；只有 Cape3D 用
    pub yaw: f32,
}

impl Default for CapeConfig {
    /// 默认 2D 正反面；3D 角度取 X 0 度 / Y 30 度，侧一点更立体
    fn default() -> Self {
        Self {
            display: CapeDisplay::default(),
            pitch: 0.0,
            yaw: 30.0,
        }
    }
}

/// 头像渲染设置，账户列表与设置页预览共用
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct HeadConfig {
    /// 头像类型：Head2DA / Head2DB / Head3DA / Head3DB / Head3DC
    pub head_type: HeadType,
    /// 3D 头像绕 X 轴旋转角度，单位度；只有 Head3DB 用
    pub x: f32,
    /// 3D 头像绕 Y 轴旋转角度，单位度；只有 Head3DB 用
    pub y: f32,
}

impl Default for HeadConfig {
    /// 默认 2D 大头像，旋转角 X 15 度 / Y 65 度
    fn default() -> Self {
        Self {
            head_type: HeadType::default(),
            x: 15.0,
            y: 65.0,
        }
    }
}

/// 主窗口配置；落盘键为大驼峰，前端走 DTO 的 camelCase
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct MainWindowConfig {
    /// 侧栏位置：Left / Right
    pub sidebar_side: SidebarSide,
    /// 侧栏是否收起
    pub sidebar_collapsed: bool,
    /// 实例列表显示模式：list / group，默认 list；旧的 grid 读入时并入 group
    pub view_mode: ViewMode,
    /// 启动时先显示哪一屏：Home / List，默认 Home
    pub startup_page: StartupPage,
    /// 当前选中实例 uuid；空串表示未选中
    pub selected_instance: String,
}

impl Default for MainWindowConfig {
    /// 默认：侧栏在左且收起、列表模式、启动进启动器主页、未选中实例
    fn default() -> Self {
        Self {
            sidebar_side: Default::default(),
            // 首次启动或没有配置时默认收起侧栏
            sidebar_collapsed: true,
            view_mode: ViewMode::default(),
            startup_page: StartupPage::default(),
            selected_instance: String::new(),
        }
    }
}

/// 收藏界面设置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct CollectWindowConfig {
    /// 显示整合包
    pub modpack: bool,
    /// 显示模组
    pub show_mod: bool,
    /// 显示资源包
    pub resource_pack: bool,
    /// 显示光影包
    pub shaderpack: bool,
}

impl Default for CollectWindowConfig {
    /// 默认：四类资源都显示
    fn default() -> Self {
        Self {
            modpack: true,
            show_mod: true,
            resource_pack: true,
            shaderpack: true,
        }
    }
}

/// 登录方式锁定的一个条目
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct LoginLockObj {
    /// 账户添加类型：offline / microsoft / littleskin / selflittleskin / authlib / nide8
    #[serde(rename = "Type")]
    pub ty: String,
    /// 登录模型名字，即添加账户时下拉里的显示名；空串表示用类型名或服务器地址显示
    pub name: String,
    /// 锁定的服务器：authlib 填认证服务器地址，nide8 填服务器 ID，空串表示不指定
    pub server: String,
}

/// 一条已安装的自定义 CSS
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct CustomCssItemObj {
    /// 条目 id，样式包在 `custom_ui/css` 下叫 `<id>.zip`
    pub id: String,
    /// 显示名，导入时的文件名
    pub name: String,
    /// 是否启用；停用的条目保留文件但不注入
    pub enabled: bool,
}

/// 一条已导入的主题包
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct CustomPageItemObj {
    /// 条目 id，主题包在 `custom_ui/pages` 下叫 `<id>.zip`
    pub id: String,
    /// 显示名，优先取包根 theme.json 的 name
    pub name: String,
}

/// 顶部栏各入口的显示开关
///
/// 每个字段三态：`None` 按「是否启用自定义主页面」自动决定，`Some(true)` / `Some(false)` 显式显示 / 隐藏。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct TopbarConfig {
    /// 启动器主页切换按钮
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<bool>,
    /// 设置入口
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<bool>,
    /// 统计入口
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<bool>,
    /// 资源收藏入口
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collect: Option<bool>,
    /// 帮助入口
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<bool>,
    /// 账户选择器
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<bool>,
    /// 手柄入口
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gamepad: Option<bool>,
    /// 下载进度指示器
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download: Option<bool>,
    /// 整合包安装进度指示器
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modpack: Option<bool>,
    /// 资源下载进度指示器
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<bool>,
    /// Java 安装进度指示器
    #[serde(skip_serializing_if = "Option::is_none")]
    pub java: Option<bool>,
    /// 后台联机大厅入口
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lobby: Option<bool>,
}

/// 旧配置的实例锁定是单个 uuid 字符串，新配置是 uuid 数组；两种都接受
fn deserialize_lock_instances<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        List(Vec<String>),
        One(String),
    }

    Ok(match Option::<Value>::deserialize(deserializer)? {
        Some(Value::List(list)) => list,
        Some(Value::One(uuid)) => vec![uuid],
        None => Vec::new(),
    })
}

/// 客户端设置：MOTD 卡片、登录方式锁定、自定义界面、自定义音乐与窗口外观
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct ClientConfig {
    /// 主窗口实例设置里显示 MOTD 卡片
    pub motd_card: bool,
    /// MOTD 卡片刷新间隔，单位秒
    pub motd_interval: u32,
    /// 登录方式锁定总开关；false 时锁定列表不生效，任何类型都可添加
    pub login_lock_on: bool,
    /// 登录方式锁定列表；空表表示不锁定，可添加多个条目
    pub login_lock: Vec<LoginLockObj>,
    /// 游戏自动进服，启动时自动进入 `auto_join_server`
    pub auto_join: bool,
    /// 启动实例时检查账户是否已被其它运行中的实例占用
    pub account_check: bool,
    /// 实例配了"启动后自动进入存档"时，启动前是否弹窗确认
    pub auto_save_notice: bool,
    /// 启动后直接进入实例配的存档，不再询问；开启时上面的提醒设置不再生效
    pub auto_enter_save: bool,
    /// 实例配了启动前 / 启动后命令时，启动前是否弹窗确认要不要执行
    pub command_notice: bool,
    /// 游戏自动进服地址，host 或 host:port；空串表示不自动进服
    pub auto_join_server: String,
    /// MOTD 显示地址，host 或 host:port；空串表示不显示真实服务器信息
    pub motd_server: String,
    /// 实例锁定：锁定的实例 uuid 列表，空列表表示未锁定；锁定时主窗口只能使用列表内的实例
    #[serde(alias = "LockInstance", deserialize_with = "deserialize_lock_instances")]
    pub lock_instances: Vec<String>,
    /// 自定义主页面：启用后主窗口的启动器主页换成 base_dir/home 里的 index.html
    pub custom_home: bool,
    /// 自定义主页面更新清单地址：清单 JSON 的直链，空串表示只用本地导入的包
    pub custom_home_url: String,
    /// 自定义主页面：启动时按 `custom_home_url` 检查并拉取新包
    pub custom_home_auto_update: bool,
    /// 自定义 CSS 总开关；关闭后已安装的样式保留但不生效
    pub custom_css_on: bool,
    /// 已安装的自定义 CSS，顺序即注入顺序；文件本身在 `custom_ui/css`
    pub custom_css: Vec<CustomCssItemObj>,
    /// 完全自定义界面总开关；关闭后主窗口回内置界面，整页包保留
    pub custom_page_on: bool,
    /// 当前选中的主题包 id；空串表示没选
    pub custom_page_id: String,
    /// 已导入的主题包；同一时间只有一个被选中
    pub custom_pages: Vec<CustomPageItemObj>,
    /// 顶部栏各入口的显示开关；自定义主页面启用时按精简默认值显示
    pub topbar: TopbarConfig,
    /// 自定义音乐：启用后主窗口播放 `music_source`，标题栏给播放 / 暂停 / 停止入口
    pub music_on: bool,
    /// 自定义音乐来源：本地音频文件路径或 http(s) 直链；空串表示没配
    pub music_source: String,
    /// 界面动画开关：关闭后各窗口的过渡与入场动画瞬时完成
    pub animations: bool,
    /// 窗口材质：`none` / `mica` / `acrylic`；不是 `none` 时窗口才开透明
    pub window_effect: String,
    /// 窗口底色不透明度，单位百分比；界面底色按它混透明，材质才透得出来
    pub window_opacity: u8,
    /// 自定义程序图标：运行目录下的文件名，空串表示用内置图标
    pub program_icon: String,
}

impl Default for ClientConfig {
    /// 默认：不开 MOTD 卡片、不锁登录方式、不自动进服、三种自定义界面都不启用；
    /// 自动进入存档的启动提醒默认开
    fn default() -> Self {
        Self {
            motd_card: false,
            motd_interval: 15,
            login_lock_on: false,
            login_lock: Vec::new(),
            auto_join: false,
            account_check: true,
            auto_save_notice: true,
            auto_enter_save: false,
            command_notice: true,
            auto_join_server: String::new(),
            motd_server: String::new(),
            lock_instances: Vec::new(),
            custom_home: false,
            custom_home_url: String::new(),
            custom_home_auto_update: true,
            custom_css_on: false,
            custom_css: Vec::new(),
            custom_page_on: false,
            custom_page_id: String::new(),
            custom_pages: Vec::new(),
            topbar: TopbarConfig::default(),
            music_on: false,
            music_source: String::new(),
            animations: true,
            window_effect: String::from("none"),
            window_opacity: 85,
            program_icon: String::new(),
        }
    }
}

/// 启动器功能 / 实验性开关
///
/// `launcher_admin`、`instance_admin` 与 `resource_link` 已接线；`uri_launch` 与 `sandbox_launch`
/// 目前只保存选择，生效要等各自的实现落地。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct ExperimentalConfig {
    /// 启动器自身以管理员身份运行
    pub launcher_admin: bool,
    /// 启动实例时提升到管理员身份
    pub instance_admin: bool,
    /// 模组与资源包下载到公共目录，实例内用硬链接映射；默认开启，兼容模式下强制关闭
    pub resource_link: bool,
    /// 允许通过 URI（自定义协议）直接启动实例
    pub uri_launch: bool,
    /// 在沙盒里启动实例
    pub sandbox_launch: bool,
    /// .minecraft 文件夹兼容（尚未实现，预留配置）
    pub minecraft_folder_compat: bool,
    /// 旧版地形背景开关，仅用于读取旧配置迁移到 `bg_mode`，不再序列化或暴露给前端
    #[serde(default, rename = "TerrainBg", skip_serializing)]
    pub legacy_terrain_bg: bool,
}

impl Default for ExperimentalConfig {
    /// 资源映射默认开启，其余启动器功能 / 实验性开关默认关闭
    fn default() -> Self {
        Self {
            launcher_admin: false,
            instance_admin: false,
            resource_link: true,
            uri_launch: false,
            sandbox_launch: false,
            minecraft_folder_compat: false,
            legacy_terrain_bg: false,
        }
    }
}

/// 启动前检查开关
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct LaunchCheckConfig {
    /// 实例有模组、加载器却是原版时提醒
    pub check_loader: bool,
    /// 模组偏多、最大内存偏低时提醒
    pub check_memory: bool,
}

impl Default for LaunchCheckConfig {
    /// 两项检查默认都开
    fn default() -> Self {
        Self {
            check_loader: true,
            check_memory: true,
        }
    }
}

/// 界面设置，跨窗口共用的那份界面状态
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct GuiConfig {
    /// 主题：System / Light / Dark
    pub theme: Theme,
    /// 渐变色模式：关掉后强调色渐变与实例图标渐变换成纯色
    pub gradient: bool,
    /// 强调色：预设 id（blue / green / …）或 custom
    pub accent: String,
    /// 自定义强调色，`#rrggbb`；`accent` 为 custom 时生效
    pub custom_accent: String,
    /// 语言，取值是内核的 Lang：zh_cn / en_us
    pub locale: Lang,
    /// 窗口模式：Multi / Single
    pub window_mode: WindowMode,
    /// 主窗口配置
    pub main_window: MainWindowConfig,
    /// 头像设置
    pub head: HeadConfig,
    /// 收藏界面设置
    pub collect_window: CollectWindowConfig,
    /// 客户端设置
    pub client: ClientConfig,
    /// 实验性功能开关
    pub experimental: ExperimentalConfig,
    /// 启动前检查
    pub launch_check: LaunchCheckConfig,
    /// 界面字体族名；空串表示用默认字体栈
    pub font: String,
    /// 皮肤显示设置：Skin2DA / Skin2DB / Skin3D / Skin3DD / Skin3DRotate 与旋转角度
    pub skin: SkinConfig,
    /// 披风显示设置：Cape2D / Cape3D / Elytra 与 3D 角度
    pub cape: CapeConfig,
    /// 背景来源：None / Terrain / Custom；None 仅兼容旧配置缺字段，init 时迁移成 Some
    pub bg_mode: Option<BgMode>,
    /// .minecraft 兼容模式使用的 .minecraft 目录或包含它的 HMCL / PCL 文件夹；空串表示自动探测
    pub mc_folder: String,
    /// 背景图来源：文件路径或网址，空串表示无自定义背景图
    pub bg_source: String,
    /// 背景图不透明度，单位百分比，取值 5 到 100
    pub bg_opacity: u32,
    /// 背景图模糊半径，单位像素，取值 0 到 40，保留两位小数
    pub bg_blur: f64,
    /// 背景图模式下的透明高斯模糊：叠在背景图上的表面用背景模糊代替单纯的半透明
    pub bg_frosted: bool,
    /// 背景图原始分辨率，单位百分比，取值 10 到 100；后端按此把源图缩放后落盘
    pub bg_native_size: u32,
    /// 窗口底色不透明度，单位百分比，取值 0 到 100；背景图模式下内容区垫的那层底，
    /// 100 表示完全盖住背景图，0 表示完全不垫
    pub bg_base_opacity: u32,
    /// 窗口底色的颜色，`#rrggbb`；空串表示没设过，界面按默认的亮灰
    pub bg_base_color: String,
    /// 添加资源 / 下载整合包两个窗口的浏览偏好
    pub resource_window: ResourceWindowConfig,
    /// 配置文件窗口的布局偏好
    pub config_window: ConfigWindowConfig,
}

impl Default for GuiConfig {
    /// 默认：跟随系统主题、简体中文、多窗口、无背景图
    fn default() -> Self {
        Self {
            theme: Default::default(),
            gradient: false,
            accent: "blue".to_string(),
            custom_accent: "#4f8cff".to_string(),
            locale: Lang::zh_cn,
            window_mode: Default::default(),
            main_window: Default::default(),
            head: Default::default(),
            collect_window: Default::default(),
            client: Default::default(),
            experimental: Default::default(),
            launch_check: Default::default(),
            font: String::new(),
            skin: Default::default(),
            cape: Default::default(),
            bg_mode: Some(BgMode::None),
            mc_folder: String::new(),
            bg_source: String::new(),
            bg_opacity: 100,
            bg_blur: 0.0,
            bg_frosted: true,
            bg_native_size: 100,
            bg_base_opacity: 100,
            bg_base_color: String::new(),
            resource_window: Default::default(),
            config_window: Default::default(),
        }
    }
}

/// 添加资源 / 下载整合包两个窗口的浏览偏好
///
/// 两项都是"上次选了哪个下载源"，属于用户偏好而不是设置页上的项：由各自的窗口命令维护
/// （`add_resource_*_last_source` / `add_modpack_*_last_source`），设置页保存时整份带过来。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ResourceWindowConfig {
    /// 添加资源窗口上次选的下载源；空串表示没选过，界面落回列表第一个
    pub add_resource_source: String,
    /// 下载整合包窗口上次选的下载源
    pub add_modpack_source: String,
}

/// 配置文件窗口的布局偏好
///
/// 属于用户偏好而不是设置页上的项：由窗口命令 `config_tree_width` / `config_set_tree_width` 维护，
/// 设置页保存时整份带过来，见 `window_save_gui_config`。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ConfigWindowConfig {
    /// 左侧文件树的宽度，单位像素；拖中间那条分隔线改的就是它
    pub tree_width: f64,
}

impl Default for ConfigWindowConfig {
    /// 默认左栏 300 像素，与主窗口侧栏同宽
    fn default() -> Self {
        Self { tree_width: 300.0 }
    }
}

/// 配置文件路径，init 时设置
static FILE: OnceLock<PathBuf> = OnceLock::new();
/// 内存配置缓存，init 时设置
static CONFIG: OnceLock<Arc<RwLock<GuiConfig>>> = OnceLock::new();
/// 启动时没有配置文件，说明用户还没做过任何显式设置，默认主题应跟随系统
static FRESH_CONFIG: AtomicBool = AtomicBool::new(false);

/// 读取配置，启动时调用
///
/// - `path`: 运行路径，配置文件放它下面
pub fn init<P: AsRef<Path>>(path: P) {
    let file = FILE.get_or_init(|| path.as_ref().join(names::GUI_CONFIG_FILE));

    let mut config = if file.is_file()
        && let Ok(data) = serialize_tools::json_from_file::<GuiConfig>(file)
    {
        data
    } else {
        FRESH_CONFIG.store(true, Ordering::Release);
        let mut config = GuiConfig::default();
        // 首次启动：界面语言跟系统走，用户没在任何地方选过之前每次启动都按当前系统语言
        config.locale = system_locale();
        config
    };
    normalize_window_effect(&mut config);
    normalize_bg_mode(&mut config);
    normalize_lock_instances(&mut config);
    mml_link::set_enabled(resource_link_enabled(&config));
    let _ = CONFIG.set(Arc::new(RwLock::new(config)));
}

/// 资源映射是否应启用：配置开启且不在兼容模式
///
/// - `config`: 当前 GUI 配置
///
/// # 返回值
///
/// 配置开启且未处于兼容模式时为 `true`
fn resource_link_enabled(config: &GuiConfig) -> bool {
    config.experimental.resource_link
        && !config.experimental.minecraft_folder_compat
        && mml_game::launcher_path::legacy_game_root().is_none()
}

/// 把老配置里的材质值归一到现在这几个选项
///
/// `auto` 已删除，`blur` 不再单列：不认的值一律当作不铺材质，否则设置页下拉会落到不存在的选项上。
///
/// - `config`: 要归一的配置
fn normalize_window_effect(config: &mut GuiConfig) {
    config.client.window_effect = match config.client.window_effect.as_str() {
        "mica" => "mica",
        "acrylic" | "blur" => "acrylic",
        _ => "none",
    }
    .to_string();
}

/// 把旧配置里没有 BgMode 的情况迁移成明确模式
///
/// 旧版同时开着地形开关并留有自定义图时，界面实际显示自定义图，迁成 Custom；只开地形迁成 Terrain，
/// 都没有迁成 None；已有显式模式（含显式 None）原样保留。
fn normalize_bg_mode(config: &mut GuiConfig) {
    if config.bg_mode.is_some() {
        return;
    }
    config.bg_mode = Some(if !config.bg_source.is_empty() {
        BgMode::Custom
    } else if config.experimental.legacy_terrain_bg {
        BgMode::Terrain
    } else {
        BgMode::None
    });
}

/// 实例锁定列表去空去重，保留第一次出现的顺序
///
/// - `config`: 要归一的配置
fn normalize_lock_instances(config: &mut GuiConfig) {
    let mut list = Vec::new();
    for raw in std::mem::take(&mut config.client.lock_instances) {
        let uuid = raw.trim();
        if !uuid.is_empty() && !list.iter().any(|item: &String| item.eq_ignore_ascii_case(uuid)) {
            list.push(uuid.to_string());
        }
    }
    config.client.lock_instances = list;
}

/// 系统语言：首次启动没有配置文件时按它选界面语言
///
/// # 返回值
///
/// 见 [`lang_of_locale`]；检测不到时按英文
fn system_locale() -> Lang {
    lang_of_locale(sys_locale::get_locale().as_deref().unwrap_or_default())
}

/// 语言标识转界面语言：界面只有中文与英文两套
///
/// - `locale`: 系统语言标识，如 `zh-CN` / `en-US` / `ja-JP`
///
/// # 返回值
///
/// 以 `zh` 开头取简体中文，其余一律取英文
fn lang_of_locale(locale: &str) -> Lang {
    if locale.to_ascii_lowercase().starts_with("zh") {
        Lang::zh_cn
    } else {
        Lang::en_us
    }
}

/// 启动时是否没有配置文件，前端据此让默认主题跟随系统
///
/// # 返回值
///
/// 无配置文件返回 `true`
pub fn is_fresh() -> bool {
    FRESH_CONFIG.load(Ordering::Acquire)
}

/// 当前配置
///
/// # 返回值
///
/// 返回配置快照；未初始化返回默认值
pub fn get() -> GuiConfig {
    CONFIG
        .get()
        .map(|c| c.read().unwrap().clone())
        .unwrap_or_default()
}

/// 当前界面语言
///
/// 只要语言时走这条：它不克隆整份配置
///
/// # 返回值
///
/// 配置里的 locale；未初始化返回默认值
pub fn locale() -> Lang {
    CONFIG
        .get()
        .map(|c| c.read().unwrap().locale)
        .unwrap_or_default()
}

/// 配置目录，背景图等派生文件放这里
///
/// # 返回值
///
/// 配置所在目录；未初始化返回 `None`
pub fn dir() -> Option<PathBuf> {
    FILE.get().and_then(|p| p.parent()).map(Path::to_path_buf)
}

/// 让内核侧文案，即日志，跟随界面语言
///
/// 内核语言另有 `lang.txt` 一份，不跟随时会一直停在启动时的语言上。
///
/// - `locale`: 界面语言
pub fn sync_core_lang(locale: Lang) {
    // 已经一致就别再写一次 lang.txt
    if mml_names::get_lang_type() == locale {
        return;
    }

    if let Err(err) = mml_names::set_lang(locale) {
        mml_log::error(
            crate::log_text::LogText::LangFileSaveFailed {
                error: format!("{err:?}"),
            }
            .text(),
        );
    }
}

/// 更新配置并保存
///
/// - `config`: 新配置
pub fn set(config: GuiConfig) {
    sync_core_lang(config.locale);
    mml_link::set_enabled(resource_link_enabled(&config));

    if let Some(c) = CONFIG.get() {
        *c.write().unwrap() = config;
    }
    // 用户做过显式设置：配置已落盘，不再视为首次启动
    FRESH_CONFIG.store(false, Ordering::Release);
    save();
}

/// 保存配置，异步写入 gui_config.json；未初始化时忽略
pub fn save() {
    let Some(file) = FILE.get() else {
        return;
    };
    let data = CONFIG.get().unwrap().read().unwrap();
    config_save::save(uuids::GUI_CONFIG_FILE_UUID, &*data, file);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 删掉的「平铺」模式不能让旧配置读不出来：grid 并入 group，认不出的值落回 list
    #[test]
    fn view_mode_reads_legacy_grid_as_group() {
        for (raw, want) in [
            ("list", ViewMode::List),
            ("group", ViewMode::Group),
            ("grid", ViewMode::Group),
            ("whatever", ViewMode::List),
        ] {
            let cfg: MainWindowConfig =
                serde_json::from_str(&format!("{{\"ViewMode\":\"{raw}\"}}")).expect("旧配置要能读");
            assert_eq!(cfg.view_mode, want, "raw={raw}");
        }
    }

    /// 删掉的材质选项要收口，别让设置页那个下拉落到不存在的值上
    #[test]
    fn window_effect_normalizes_removed_options() {
        let mut config = GuiConfig::default();
        for (raw, want) in [
            ("auto", "none"),
            ("blur", "acrylic"),
            ("mica", "mica"),
            ("acrylic", "acrylic"),
            ("", "none"),
        ] {
            config.client.window_effect = raw.to_string();
            normalize_window_effect(&mut config);
            assert_eq!(config.client.window_effect, want, "raw={raw}");
        }
    }

    /// 首次启动按系统语言选界面语言：只有中文与英文两套，其余语言落英文
    #[test]
    fn system_locale_maps_to_supported_languages() {
        for (raw, want) in [
            ("zh-CN", Lang::zh_cn),
            ("zh-TW", Lang::zh_cn),
            ("ZH-HANS", Lang::zh_cn),
            ("en-US", Lang::en_us),
            ("ja-JP", Lang::en_us),
            ("", Lang::en_us),
        ] {
            assert_eq!(lang_of_locale(raw), want, "raw={raw}");
        }
    }

    /// 顶部栏三态开关：没写的字段落成 null（自动），显式值才落盘
    #[test]
    fn topbar_config_keeps_explicit_values_only() {
        let config = TopbarConfig {
            account: Some(false),
            stats: Some(true),
            ..Default::default()
        };
        let json = serde_json::to_string(&config).expect("序列化顶部栏开关");
        assert!(json.contains("\"Account\":false"), "{json}");
        assert!(json.contains("\"Stats\":true"), "{json}");
        assert!(!json.contains("\"Home\""), "没配的字段不落盘：{json}");

        let back: TopbarConfig =
            serde_json::from_str(r#"{"Collect":false,"Help":true}"#).expect("读配置");
        assert_eq!(back.collect, Some(false));
        assert_eq!(back.help, Some(true));
        assert_eq!(back.home, None, "没写的字段保持自动");
    }

    /// 资源映射默认开启；旧配置缺字段也按默认开启，兼容模式下强制关闭
    #[test]
    fn resource_link_defaults_on_and_compat_disables_it() {
        let config = GuiConfig::default();
        assert!(config.experimental.resource_link);
        let old: ExperimentalConfig = serde_json::from_str("{}").expect("旧配置要能读");
        assert!(old.resource_link);
        let mut compat = config;
        compat.experimental.minecraft_folder_compat = true;
        assert!(!resource_link_enabled(&compat));
    }

    /// 旧配置的单个 LockInstance 字符串要迁成数组；新数组原样读取，写出一律用 LockInstances
    #[test]
    fn instance_lock_reads_legacy_single_and_new_list() {
        let old: ClientConfig =
            serde_json::from_str(r#"{"LockInstance":"11111111-2222-3333-4444-555555555555"}"#)
                .expect("旧单实例锁定要能读");
        assert_eq!(old.lock_instances.len(), 1);
        assert_eq!(old.lock_instances[0], "11111111-2222-3333-4444-555555555555");

        let new: ClientConfig =
            serde_json::from_str(r#"{"LockInstances":["a","b"]}"#).expect("新数组要能读");
        assert_eq!(new.lock_instances, vec!["a".to_string(), "b".to_string()]);
        let json = serde_json::to_string(&new).expect("序列化");
        assert!(json.contains(r#""LockInstances":["a","b"]"#), "{json}");
        assert!(!json.contains(r#""LockInstance""#), "{json}");
    }

    /// 实例锁列表去掉空串与重复项，保留首次出现顺序
    #[test]
    fn instance_lock_normalizes_empty_and_duplicates() {
        let mut config = GuiConfig::default();
        config.client.lock_instances = vec!["a".into(), " ".into(), "A".into(), "b".into(), "b".into()];
        normalize_lock_instances(&mut config);
        assert_eq!(config.client.lock_instances, vec!["a".to_string(), "b".to_string()]);
    }
}
