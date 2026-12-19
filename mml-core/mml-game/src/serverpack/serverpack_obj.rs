//! 服务器整合包信息 DTO

use mml_config::config_obj::{RunArgObj, WindowSettingObj};
use serde::{Deserialize, Serialize};

use crate::{
    launcher::instance_setting_obj::{AdvanceJvmObj, ServerObj},
    loader::LoaderType,
};

/// 服务器实例
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerPackObj {
    /// 实例名；新协议改由 `server_info.json` 提供，旧清单仍可能带
    #[serde(rename = "Name", skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// 图标文件名，相对发布目录，如 `icon.png`；没有图标时为空
    #[serde(rename = "Icon")]
    pub icon: Option<String>,
    /// 游戏版本
    #[serde(rename = "Version")]
    pub version: String,
    /// 加载器类型
    #[serde(rename = "Loader")]
    pub loader: LoaderType,
    /// 加载器版本
    #[serde(rename = "LoaderVersion")]
    pub loader_version: Option<String>,
    /// Jvm参数
    #[serde(rename = "JvmArg")]
    pub run_arg: Option<RunArgObj>,
    /// 窗口设置
    #[serde(rename = "Window")]
    pub window: Option<WindowSettingObj>,
    /// 加入服务器设置
    #[serde(rename = "StartServer")]
    pub start_server: Option<ServerObj>,
    /// 高级Jvm设置
    #[serde(rename = "AdvanceJvm")]
    pub advance_jvm: Option<AdvanceJvmObj>,

    /// 服务器包信息
    #[serde(rename = "Text")]
    pub text: String,
    /// 服务器包版本；新协议改由 `server_info.json` 提供，旧清单仍可能带
    #[serde(rename = "PackVersion", skip_serializing_if = "String::is_empty")]
    pub pack_version: String,
    /// 模组列表
    #[serde(rename = "Files")]
    pub online_list: Vec<ServerItemObj>,
    /// 配置文件列表
    #[serde(rename = "Archives")]
    pub archive_list: Vec<ServerArchiveItemObj>,
    /// 基础文件包：解压到实例根目录，导入时下载一次，后续版本不再下载
    #[serde(rename = "Base")]
    pub base: Option<ServerBaseObj>,
    /// 外链基础压缩包：填写时客户端改下载它，按导入压缩包的方式新建实例，
    /// 不再下载 [`ServerBaseObj`] 里的 base.zip
    #[serde(
        rename = "BaseArchive",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub base_archive: String,
    /// 外链基础压缩包的包类型 ID，取值同添加实例的压缩包类型；
    /// 空表示按包内元数据自动识别
    #[serde(
        rename = "BaseArchiveType",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub base_archive_type: String,

    /// 候选清单源，顺序即优先级；旧包可能包在 `Sync` 里
    #[serde(rename = "Sources", default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// 下载镜像：把发布基址换成本轮可用的地址
    #[serde(rename = "DownloadSources", default, skip_serializing_if = "Vec::is_empty")]
    pub download_sources: Vec<ServerDownloadSourceObj>,
    /// 大文件分片索引
    #[serde(rename = "Chunks", default, skip_serializing_if = "Option::is_none")]
    pub chunks: Option<ServerChunkIndexObj>,
    /// 一次更新：不在 `Files` 里、按轮次单独下发的路径
    #[serde(rename = "UpdateOnce", default, skip_serializing_if = "Vec::is_empty")]
    pub update_once: Vec<ServerUpdateOnceObj>,
    /// 旧包的 `Sync` 包裹层；新包不再写
    #[serde(rename = "Sync", default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<ServerSyncObj>,

    /// 本轮清单的发布目录，末尾不带斜杠；不写盘，拉取时填，下载镜像的 From 缺省靠它
    #[serde(skip)]
    pub source_base: String,

    /// 本轮 server_info.json 里的包版本；不写盘，拉取时填，一次更新按它判断是否换版本
    #[serde(skip)]
    pub pack_version_info: String,
}

impl ServerPackObj {
    /// 清单自带的候选源；顶层为空时回落到旧包的 `Sync` 段
    ///
    /// # 返回值
    ///
    /// 按优先级排列的清单地址，含非法项，由调用方再校验
    pub fn sync_sources(&self) -> &[String] {
        if !self.sources.is_empty() {
            return &self.sources;
        }
        self.sync
            .as_ref()
            .map(|sync| sync.sources.as_slice())
            .unwrap_or(&[])
    }

    /// 下载镜像；顶层为空时回落到旧包的 `Sync` 段
    ///
    /// # 返回值
    ///
    /// 顶层下载镜像，为空时返回旧包 `Sync` 段的镜像；两处都没有时为空切片
    pub fn sync_download_sources(&self) -> &[ServerDownloadSourceObj] {
        if !self.download_sources.is_empty() {
            return &self.download_sources;
        }
        self.sync
            .as_ref()
            .map(|sync| sync.download_sources.as_slice())
            .unwrap_or(&[])
    }

    /// 分片索引；顶层没有时回落到旧包的 `Sync` 段
    ///
    /// # 返回值
    ///
    /// 顶层分片索引，没有时返回旧包 `Sync` 段的分片索引；都没有时为 `None`
    pub fn sync_chunks(&self) -> Option<&ServerChunkIndexObj> {
        self.chunks
            .as_ref()
            .or_else(|| self.sync.as_ref().and_then(|sync| sync.chunks.as_ref()))
    }

    /// 一次更新规则；顶层为空时回落到旧包的 `Sync` 段
    ///
    /// # 返回值
    ///
    /// 顶层一次更新规则，为空时返回旧包 `Sync` 段的规则；都没有时为空切片
    pub fn sync_update_once(&self) -> &[ServerUpdateOnceObj] {
        if !self.update_once.is_empty() {
            return &self.update_once;
        }
        self.sync
            .as_ref()
            .map(|sync| sync.update_once.as_slice())
            .unwrap_or(&[])
    }

    /// 展示用包名：新协议在 `server_info.json`，旧清单仍在 `Name`
    ///
    /// - `info`: 本轮取到的包信息，可能没有
    ///
    /// # 返回值
    ///
    /// 包信息里的名字优先，为空时退回清单自己的
    pub fn display_name(&self, info: Option<&ServerInfoObj>) -> String {
        info.map(|item| item.name.trim())
            .filter(|item| !item.is_empty())
            .unwrap_or(self.name.trim())
            .to_string()
    }

    /// 展示用包版本：新协议在 `server_info.json`，旧清单仍在 `PackVersion`
    ///
    /// - `info`: 本轮取到的包信息，可能没有
    ///
    /// # 返回值
    ///
    /// 包信息里的版本优先，为空时退回清单自己的
    pub fn display_version(&self, info: Option<&ServerInfoObj>) -> String {
        info.map(|item| item.pack_version.trim())
            .filter(|item| !item.is_empty())
            .unwrap_or(self.pack_version.trim())
            .to_string()
    }
}

/// 旧包 `Sync` 包裹层
///
/// 只用于兼容读取；新包把这些字段直接写在清单顶层。
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerSyncObj {
    /// 候选清单源
    #[serde(rename = "Sources")]
    pub sources: Vec<String>,
    /// 下载镜像
    #[serde(rename = "DownloadSources")]
    pub download_sources: Vec<ServerDownloadSourceObj>,
    /// 分片索引
    #[serde(rename = "Chunks")]
    pub chunks: Option<ServerChunkIndexObj>,
    /// 一次更新规则
    #[serde(rename = "UpdateOnce")]
    pub update_once: Vec<ServerUpdateOnceObj>,
}

/// 一条下载镜像
#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq, Eq)]
#[serde(default)]
pub struct ServerDownloadSourceObj {
    /// 原基址；缺省时由清单地址去掉最后一段推出
    #[serde(rename = "From")]
    pub from: String,
    /// 新基址，读取时补尾斜杠
    #[serde(rename = "To")]
    pub to: String,
}

/// 大文件分片索引
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerChunkIndexObj {
    /// 索引版本，固定 1
    #[serde(rename = "Version")]
    pub version: u32,
    /// 这些来源按整件下载，不走分片：主机名或带尾斜杠的发布基址
    #[serde(rename = "WholeFileSources")]
    pub whole_file_sources: Vec<String>,
    /// 文件相对路径 → 分片描述
    #[serde(rename = "Files")]
    pub files: std::collections::BTreeMap<String, ServerChunkFileObj>,
}

/// 一个文件的分片描述
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerChunkFileObj {
    /// 整件大小，单位字节
    #[serde(rename = "Size")]
    pub size: u64,
    /// 整件 SHA-256，64 位十六进制
    #[serde(rename = "Sha256")]
    pub sha256: String,
    /// 片大小，单位字节；不超过 8 MiB
    #[serde(rename = "ChunkSize")]
    pub chunk_size: u64,
    /// 分片清单，顺序即拼接顺序
    #[serde(rename = "Parts")]
    pub parts: Vec<ServerChunkPartObj>,
}

/// 一个分片
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerChunkPartObj {
    /// 片大小，单位字节
    #[serde(rename = "Size")]
    pub size: u64,
    /// 片 SHA-256，64 位十六进制
    #[serde(rename = "Sha256")]
    pub sha256: String,
}

/// 一次更新条目的动作
#[derive(Serialize, Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ServerUpdateOnceAction {
    /// 下载并写入文件；老清单没有 `Action` 时按它处理
    #[default]
    Add,
    /// 删除客户端上的这个文件，不下载
    Delete,
}

impl ServerUpdateOnceAction {
    /// 是否为添加；只有删除条目才需要写 `Action`
    ///
    /// # 返回值
    ///
    /// 动作是添加时返回 true，删除时返回 false
    pub fn is_add(&self) -> bool {
        matches!(self, Self::Add)
    }
}

/// 一条一次更新规则
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerUpdateOnceObj {
    /// 相对游戏目录的路径，如 `config/example.cfg`
    #[serde(rename = "File")]
    pub file: String,
    /// 轮次，整数且不小于 1；同一路径取最大的一条
    #[serde(rename = "Generation")]
    pub generation: i64,
    /// 是否启用；缺省为 true
    #[serde(rename = "Enabled", default = "default_true")]
    pub enabled: bool,
    /// 动作：添加（默认）或删除；删除条目不需要地址与哈希
    #[serde(
        rename = "Action",
        default,
        skip_serializing_if = "ServerUpdateOnceAction::is_add"
    )]
    pub action: ServerUpdateOnceAction,
    /// 绝对下载地址
    #[serde(rename = "Url")]
    pub url: String,
    /// SHA1 校验；与 `Sha256` 至少给一个
    #[serde(rename = "Sha1")]
    pub sha1: Option<String>,
    /// SHA256 校验；与 `Sha1` 至少给一个
    #[serde(rename = "Sha256")]
    pub sha256: Option<String>,
    /// 可选条目：按自选规则决定启用 / 停用副本
    #[serde(rename = "Optional", default)]
    pub optional: bool,
    /// 发布端填的说明，玩家选择可选条目时展示
    #[serde(rename = "Text")]
    pub text: String,
    /// 条目是压缩包：下载后解压到 `Path`，不直接落成文件
    #[serde(rename = "Archive", default)]
    pub archive: bool,
    /// 解压目标目录，相对游戏目录；只有压缩包条目用
    #[serde(rename = "Path", default)]
    pub path: String,
    /// 解压前先删掉目标目录；只有压缩包条目用
    #[serde(rename = "Over", default)]
    pub over: bool,
}

/// `server_info.json`：包名、版本、更新日志与清单 SHA-1
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerInfoObj {
    /// 文件格式版本，固定 1
    #[serde(rename = "Version")]
    pub version: u32,
    /// 包版本，客户端标题与日志显示它
    #[serde(rename = "PackVersion")]
    pub pack_version: String,
    /// 包名
    #[serde(rename = "Name")]
    pub name: String,
    /// 本轮清单的生成时间，原样展示
    #[serde(rename = "UpdatedAt")]
    pub updated_at: String,
    /// 本轮 `server.json` 的 SHA-1，40 位十六进制
    #[serde(rename = "Sha1")]
    pub sha1: String,
    /// 更新日志；字符串数组或单个 Markdown 字符串都认
    #[serde(rename = "Notes", deserialize_with = "de_notes")]
    pub notes: Vec<String>,
}

impl ServerInfoObj {
    /// 清单 SHA-1；不是 40 位十六进制时返回 `None`
    ///
    /// # 返回值
    ///
    /// 去掉首尾空白后的 SHA-1；不是 40 位十六进制时返回 `None`
    pub fn valid_sha1(&self) -> Option<&str> {
        let value = self.sha1.trim();
        (value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())).then_some(value)
    }
}

/// 更新日志：数组按元素收，单个字符串收成一条
fn de_notes<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::String(text)) => vec![text],
        Some(serde_json::Value::Array(items)) => items
            .into_iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    })
}

fn default_true() -> bool {
    true
}

/// 基础文件压缩包
///
/// 内容按实例根目录的相对路径打包，解压目标就是 .minecraft 所在目录；
/// 只在实例第一次同步时下发，后续版本更新不再拉取。
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerBaseObj {
    /// 压缩包文件名，如 base.zip
    #[serde(rename = "File")]
    pub file: String,
    /// 下载地址
    #[serde(rename = "Url")]
    pub url: String,
    /// SHA1 校验
    #[serde(rename = "Sha1")]
    pub sha1: Option<String>,
    /// SHA256 校验
    #[serde(rename = "Sha256")]
    pub sha256: Option<String>,
}

/// 配置条目要做什么
///
/// 清单里写成 `"Action": "extract"` / `"deletePath"` / `"deleteFile"`；缺字段按解压处理。
#[derive(Serialize, Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ServerArchiveAction {
    /// 下载压缩包并解压到 `Path`
    #[default]
    Extract,
    /// 删除 `Path` 指向的整个目录，不下载
    DeletePath,
    /// 删除 `Path` 指向的单个文件，不下载
    DeleteFile,
}

impl ServerArchiveAction {
    /// 是否为删除条目
    ///
    /// 删除条目不下载压缩包，只处理 `Path` 指向的目标。
    ///
    /// # 返回值
    ///
    /// 删除目录或删除文件时返回 true，解压时为 false
    pub fn is_delete(self) -> bool {
        matches!(self, Self::DeletePath | Self::DeleteFile)
    }
}

/// 配置条目：解压一个压缩包，或删除一个目录 / 文件
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerArchiveItemObj {
    /// 动作：解压压缩包 / 删除目录 / 删除文件；老清单没有这个字段时按解压处理
    #[serde(rename = "Action", default)]
    pub action: ServerArchiveAction,
    /// 压缩包文件名；删除条目为空
    #[serde(rename = "File", default)]
    pub file: String,
    /// 解压目标；删除条目是要删的路径
    #[serde(rename = "Path")]
    pub dir: String,
    /// 解压前是否先删掉旧目录；删除条目不看这个
    #[serde(rename = "Over")]
    pub delete_old: bool,
    /// 下载地址；删除条目为 `null`
    #[serde(rename = "Url", default)]
    pub url: Option<String>,
    /// SHA1 校验；没有时为 `null`
    #[serde(rename = "Sha1")]
    pub sha1: Option<String>,
    /// SHA256 校验；没有时为 `null`
    #[serde(rename = "Sha256")]
    pub sha256: Option<String>,
}

/// 服务器包里的模组文件条目
#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct ServerItemObj {
    /// 游戏目录下的相对路径，如 `mods/foo.jar`、`config/bar.toml`
    #[serde(rename = "File")]
    pub file: String,
    /// 模组说明，发布端给玩家看的文字；没有时为空串
    #[serde(rename = "Text")]
    pub text: String,
    /// 项目编号
    #[serde(rename = "ProjectId")]
    pub pid: Option<String>,
    /// 文件编号
    #[serde(rename = "FileId")]
    pub fid: Option<String>,
    /// 下载地址
    #[serde(rename = "Url")]
    pub url: Option<String>,
    /// SHA1 校验
    #[serde(rename = "Sha1")]
    pub sha1: Option<String>,
    /// SHA256 校验
    #[serde(rename = "Sha256")]
    pub sha256: Option<String>,
    /// 是否为自动生成的自定义编号；true 时 ProjectId / FileId 不按平台编号解析
    #[serde(rename = "Custom", default)]
    pub custom: bool,
    /// 是否为可选模组：客户端首次同步时装成禁用状态，玩家可自行启用
    #[serde(rename = "Optional", default)]
    pub optional: bool,
}

