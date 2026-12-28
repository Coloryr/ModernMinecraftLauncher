//! Java 下载窗口 DTO
use serde::{Deserialize, Serialize};

/// Java 搜索源，wire 名小写，即源名称本身
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum JavaTypes {
    /// Adoptium，即 Eclipse Temurin
    Adoptium,
    /// Azul Zulu
    Zulu,
    /// IBM Semeru，基于 OpenJ9
    OpenJ9,
    /// Foojay Disco，聚合各发行版
    Foojay,
    /// BellSoft Liberica
    Liberica,
    /// 自定义导入：指定 exe 或拖入压缩包后选择 exe
    Custom,
}

impl JavaTypes {
    /// 全部搜索源，即下拉框的候选列表
    ///
    /// # 返回值
    ///
    /// 返回全部搜索源，顺序即下拉框展示顺序
    pub fn all() -> Vec<Self> {
        vec![
            Self::Adoptium,
            Self::Zulu,
            Self::OpenJ9,
            Self::Foojay,
            Self::Liberica,
            Self::Custom,
        ]
    }
}

/// Java 下载列表项，即按当前筛选条件匹配出的单个包
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaDownloadItemDto {
    /// 包 ID，搜索源侧标识，下载时用
    pub uuid: String,
    /// 名字
    pub name: String,
    /// OpenJDK 版本号，如 21.0.5+11
    pub java_version: String,
    /// 包文件名
    pub filename: String,
    /// 包大小，单位字节
    pub size: u64,
}

/// Java 下载可选项，即四个下拉框的候选列表
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaDownloadOptionsDto {
    /// 发行类型：JDK / JRE
    pub types: Vec<String>,
    /// 主版本号：8 / 11 / 17 / 21 …
    pub majors: Vec<u32>,
    /// 系统：windows / linux / macos
    pub systems: Vec<String>,
    /// 架构：x86 / x64 / arm64
    pub archs: Vec<String>,
    /// 发行版：仅 Foojay 聚合源有候选，其他源为空
    pub distributions: Vec<String>,
}

/// 自定义 Java 压缩包解压结果
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaArchiveExtractDto {
    /// 解压目录
    pub dir: String,
    /// 找到的 Java 可执行文件路径
    pub exes: Vec<String>,
}

/// Java 安装的阶段
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum JavaInstallStageDto {
    /// 下载 zip
    Download,
    /// 解压
    Extract,
    /// 识别并注册
    Probe,
    /// 完成
    Done,
    /// 失败
    Failed,
    /// 用户取消
    Cancelled,
}

/// 一条 Java 安装任务，`java-install-status` 事件与 `java_download_status` 共用
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaInstallTaskDto {
    /// 列表项 uuid
    pub id: String,
    /// 显示名
    pub name: String,
    /// 当前阶段
    pub stage: JavaInstallStageDto,
    /// 当前阶段进度，0.0 到 1.0
    pub progress: f32,
    /// 失败原因；非失败阶段为 null
    pub error: Option<String>,
}
