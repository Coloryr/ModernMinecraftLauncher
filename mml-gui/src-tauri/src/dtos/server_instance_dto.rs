//! 服务器实例生成 DTO：前端 wire，camelCase
//!
//! 生成选项 / 进度事件 / 结果。清单本身的结构在 `mml-game` 的 `serverpack` 下。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 生成服务器实例的选项，即 `server_instance_generate` 的入参
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceOptionsDto {
    /// 输出文件夹，前端目录对话框选好的完整路径；不存在会创建
    pub folder: String,
    /// 发布地址，玩家填进启动器的那个网址；托管文件按它拼出下载地址
    pub url: String,
    /// 服务器实例名，写进清单
    pub name: String,
    /// 包版本，写进 `PackVersion`
    pub version: String,
    /// 说明，写进 `Text`
    #[serde(default)]
    pub text: String,
    /// 勾选的模组，路径相对游戏目录；目录会展开成其中的文件
    #[serde(default)]
    pub mods: Vec<ServerInstancePickDto>,
    /// 要同步的配置目录，每个目录各自带同步方式
    #[serde(default)]
    pub configs: Vec<ServerInstanceConfigDto>,
    /// 基础文件，相对实例根目录；打包成固定 zip，只在首次同步时下载
    #[serde(default)]
    pub base_files: Vec<String>,
    /// 外链基础压缩包地址；填写后客户端不再下载 base.zip，改用该压缩包导入成实例
    #[serde(default)]
    pub base_archive: String,
    /// 外链基础压缩包的包类型 ID，取值同添加实例的压缩包类型
    #[serde(default)]
    pub base_archive_type: String,
    /// 要同步的资源包文件，路径相对游戏目录，可带手填编号与地址
    #[serde(default)]
    pub resource_packs: Vec<ServerInstancePickDto>,
    /// 自定义条目：额外纳入同步的文件，或让客户端删掉的文件
    #[serde(default)]
    pub custom: Vec<ServerInstanceCustomDto>,
    /// 候选清单源；空表示只写发布地址自动推出来的一条
    #[serde(default)]
    pub sources: Vec<String>,
    /// 下载镜像
    #[serde(default)]
    pub mirrors: Vec<ServerInstanceMirrorDto>,
    /// 分片门限，单位 MiB；0 表示不生成分片
    #[serde(default)]
    pub chunk_threshold: u32,
    /// 分片大小，单位 MiB；最大 8，缺省按 8 处理
    #[serde(default = "default_chunk_size")]
    pub chunk_size: u32,
    /// 一次更新条目
    #[serde(default)]
    pub update_once: Vec<ServerInstanceUpdateOnceDto>,
}

/// 一条下载镜像
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceMirrorDto {
    /// 原基址；空表示由发布地址推出
    #[serde(default)]
    pub from: String,
    /// 新基址
    #[serde(default)]
    pub to: String,
}

/// 一条一次更新条目
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceUpdateOnceDto {
    /// 相对游戏目录的路径
    #[serde(default)]
    pub file: String,
    /// 轮次，整数且不小于 1
    #[serde(default)]
    pub generation: i64,
    /// 是否启用
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 动作：`add` 下发文件 / `delete` 删除客户端文件；缺省按添加处理
    #[serde(default = "default_once_action")]
    pub action: String,
    /// 添加时直接写成客户端文件的内容；`None` 表示从实例或本地文件取
    #[serde(default)]
    pub content: Option<String>,
    /// 添加时取用的本地文件绝对路径；空表示不放本地文件
    #[serde(default)]
    pub local: String,
    /// 添加的条目是否标成可选：客户端首次下发时装成禁用，玩家可自行启用
    #[serde(default)]
    pub optional: bool,
    /// 删除时的校验 SHA1；与客户端文件不一致时不删
    #[serde(default)]
    pub sha1: String,
    /// 删除时的校验 SHA256；与客户端文件不一致时不删
    #[serde(default)]
    pub sha256: String,
    /// 说明，玩家选择可选条目时展示
    #[serde(default)]
    pub text: String,
    /// 条目是压缩包：客户端下载后解压到 `unpack`
    #[serde(default)]
    pub archive: bool,
    /// 压缩包的解压目标目录，相对游戏目录
    #[serde(default)]
    pub unpack: String,
    /// 解压前先删掉目标目录
    #[serde(default)]
    pub over: bool,
}

/// 一次更新动作的缺省值
fn default_once_action() -> String {
    "add".to_string()
}

/// 缺省启用
fn default_true() -> bool {
    true
}

/// 分片大小的缺省值，单位 MiB
fn default_chunk_size() -> u32 {
    8
}

/// 一次更新轮次的缺省值
fn default_once_generation() -> i64 {
    1
}

/// 一条自定义同步项
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceCustomDto {
    /// 相对游戏目录的路径
    #[serde(default)]
    pub path: String,
    /// 动作：`add` 纳入同步 / `delete` 删除客户端文件
    #[serde(default)]
    pub action: String,
    /// 添加时直接写成客户端文件的内容；`None` 表示从实例里取现有文件
    #[serde(default)]
    pub content: Option<String>,
    /// 轮次，整数且不小于 1；同路径要再下发一次时把轮次提高
    #[serde(default = "default_once_generation")]
    pub generation: i64,
}

/// 前端勾选的一个路径
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstancePickDto {
    /// 相对游戏目录的路径；目录会展开成其中的文件
    pub path: String,
    /// 这一条是取消勾选，把该目录或文件从勾选里去掉；默认是勾选
    #[serde(default)]
    pub exclude: bool,
    /// 手动填的下载地址；空串表示用实例记录的那一份
    #[serde(default)]
    pub url: String,
    /// 模组说明，写进清单的 `Text`；空串表示不写
    #[serde(default)]
    pub text: String,
    /// 手动填的项目编号；空串表示用实例记录的那一份
    #[serde(default)]
    pub pid: String,
    /// 手动填的文件编号；空串表示用实例记录的那一份
    #[serde(default)]
    pub fid: String,
    /// 是否使用自定义编号；用于保留「自定义」标记
    #[serde(default)]
    pub custom: bool,
    /// 编号是否被用户改过；改过时优先用手填值，不再套用映射
    #[serde(default)]
    pub edited: bool,
    /// 编号类型是否被用户改过；改过时以 custom 为准
    #[serde(default)]
    pub type_changed: bool,
    /// 是否标成可选模组：客户端首次同步时装成禁用，玩家可自行启用
    #[serde(default)]
    pub optional: bool,
}

/// 一个要同步的配置目录
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceConfigDto {
    /// 目录名，相对游戏目录，如 `config`、`config/setting`
    pub dir: String,
    /// 同步方式：`archiveAll` / `archiveSelf` / `filesAll` / `filesSelf` / `delete`
    #[serde(default)]
    pub mode: String,
    /// 取消勾选的文件，相对游戏目录；只对这个目录负责的范围生效
    #[serde(default)]
    pub exclude: Vec<String>,
    /// 下次同步要删掉的文件，相对游戏目录；不进包，客户端按 delete 条目删除
    #[serde(default)]
    pub delete: Vec<String>,
    /// 压缩包解压前先删掉客户端旧目录；`None` 按同步方式的默认值
    #[serde(default)]
    pub delete_old: Option<bool>,
}

/// 配置文件相对上次生成的变化，即 `server_instance_config_diff` 的返回值
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceConfigDiffDto {
    /// 有没有可对比的上次生成快照；没生成过时是 `false`
    pub generated: bool,
    /// 上次生成之后新增的文件，相对游戏目录
    pub added: Vec<String>,
    /// 内容变了的文件
    pub modified: Vec<String>,
    /// 上次生成时有、现在磁盘上已经没有的文件
    pub deleted: Vec<String>,
    /// 当前参与同步的全部文件路径，搜索用
    pub files: Vec<String>,
}

/// 生成进度事件，事件名 `server-instance-progress`
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceProgressDto {
    /// 当前处理数，从 0 开始
    pub now: u64,
    /// 总数
    pub total: u64,
    /// 当前处理的文件名，相对游戏目录
    pub text: String,
}

/// 已保存的自定义编号，即 `server_instance_get_ids` 的返回值
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceIdDto {
    /// 相对游戏目录的路径
    pub path: String,
    /// 项目编号
    pub project_id: String,
    /// 文件编号
    pub file_id: String,
}

/// 上次生成保存的选项，即 `server_instance_get_meta` 的返回值
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceMetaDto {
    /// 服务器实例名
    pub name: String,
    /// 包版本
    pub version: String,
    /// 说明
    pub text: String,
    /// 发布地址
    pub url: String,
    /// 保存文件夹
    pub folder: String,
    /// 勾选的基础文件，相对实例根目录
    pub base_files: Vec<String>,
    /// 外链基础压缩包地址；空表示按 base.zip 处理
    pub base_archive: String,
    /// 外链基础压缩包的包类型 ID；空表示按包内元数据识别
    pub base_archive_type: String,
    /// 配置文件目录；老数据没有这个字段时为 `None`，前端按默认列表铺
    pub configs: Option<Vec<ServerInstanceConfigDto>>,
    /// 模组说明：相对游戏目录的路径 → 发布端填的文字；老数据为空表
    pub mod_texts: BTreeMap<String, String>,
    /// 上次生成的自定义条目；老数据为空表
    pub custom: Vec<ServerInstanceCustomDto>,
    /// 候选清单源
    pub sources: Vec<String>,
    /// 下载镜像
    pub mirrors: Vec<ServerInstanceMirrorDto>,
    /// 分片门限，单位 MiB
    pub chunk_threshold: u32,
    /// 分片大小，单位 MiB
    pub chunk_size: u32,
    /// 一次更新条目
    pub update_once: Vec<ServerInstanceUpdateOnceDto>,
}

/// 上次生成保存的模组 / 资源包快照
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceSnapshotDto {
    /// 映射文件是否来自上次生成；false 时表示还没有基线
    pub generated: bool,
    /// 上次生成写进清单的模组
    pub mods: Vec<ServerInstanceSnapshotEntryDto>,
    /// 上次生成写进清单的资源包
    pub packs: Vec<ServerInstanceSnapshotEntryDto>,
}

/// 快照里的一个文件
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceSnapshotEntryDto {
    /// 相对游戏目录的路径
    pub path: String,
    /// 上次生成时的文件 SHA1
    pub sha1: String,
    /// 上次生成时是否标成可选模组
    pub optional: bool,
}

/// 条目变化汇总，用于生成后给模组 / 资源包表格着色
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceChangesDto {
    /// 新增的模组路径
    pub added: Vec<String>,
    /// 删除的模组路径
    pub removed: Vec<String>,
    /// 内容或路径变化的模组路径
    pub modified: Vec<String>,
}

/// 生成结果，即 `server_instance_generate` 的返回值
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInstanceResultDto {
    /// 写出的主清单文件名，如 `server.json`
    pub manifest: String,
    /// 写出的顶层条目，相对输出文件夹：配置压缩包名或复制进去的目录名
    pub files: Vec<String>,
    /// 同步的文件数
    pub count: usize,
    /// 与上次生成相比有变化的相对路径或配置目录
    pub changed: Vec<String>,
    /// 模组新增 / 删除 / 修改汇总
    pub mod_changes: ServerInstanceChangesDto,
    /// 资源包新增 / 删除 / 修改汇总
    pub pack_changes: ServerInstanceChangesDto,
}
