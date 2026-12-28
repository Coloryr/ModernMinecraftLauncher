//! ColorMC 兼容云同步：SHA1 清单、差异压缩包与 HTTP 客户端；
//! 以及 OpenList 只读文件源（登录、目录、下载）。

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::{collections::BTreeMap, fmt, io};

pub mod archive;
pub mod backup;
pub mod client;
pub mod files;
pub mod google;
pub mod link;
pub mod onedrive;
pub mod openlist;
pub mod saves;
pub mod selection;
pub mod storage;

/// 相对文件名到 SHA1 的映射，排序保证修订号稳定。
pub type Manifest = BTreeMap<String, String>;

/// 客户端标识请求头：服务端只接受带这个头的请求，浏览器直连会被拒
pub const CLIENT_HEADER: &str = "MML";
/// 客户端标识头的值，前缀必须是 `MML/`
pub const CLIENT_VALUE: &str = "MML/0.1";
/// 服务端认可的值前缀
pub const CLIENT_PREFIX: &str = "MML/";

/// 删除清单在压缩包中的保留名字。
pub const DELETE_FILE: &str = "cloud_delete.json";
/// 单个请求压缩包上限，单位字节。
pub const MAX_ARCHIVE: usize = 256 * 1024 * 1024;
/// 单个请求解开后的上限，单位字节；防压缩炸弹，与总量分开算。
pub const MAX_PACKAGE: u64 = 1024 * 1024 * 1024;
/// 一份存档或配置的合计上限，单位字节；大存档按包分批，不受单请求限制。
pub const MAX_UNPACKED: u64 = 16 * 1024 * 1024 * 1024;
/// 一份存档或配置的文件数上限。
pub const MAX_FILES: usize = 500_000;
/// 单个上传包里文件的字节预算，单位字节；压缩后要落在单请求上限以内。
pub const SAVE_BATCH: u64 = 192 * 1024 * 1024;

/// 网盘容量
#[derive(Clone, Copy, Debug)]
pub struct Quota {
    /// 已用字节
    pub used: u64,
    /// 总容量字节
    pub total: u64,
}

/// 云同步错误，key 由调用界面翻译，detail 保留原始异常。
#[derive(Debug)]
pub struct Error {
    /// 界面语言表键。
    pub key: &'static str,
    /// 文件系统或 HTTP 的原始异常。
    pub detail: String,
}

impl Error {
    /// 创建没有额外异常文本的协议错误。
    ///
    /// - `key`: 界面语言表键
    ///
    /// # 返回值
    ///
    /// 错误键为 `key`、原始异常为空的错误
    pub fn new(key: &'static str) -> Self {
        Self {
            key,
            detail: String::new(),
        }
    }

    /// 按服务端回的错误键生成错误
    ///
    /// res 码只覆盖协议层那几种，内部错误（解析失败、设置不对）只能靠服务端的 `key`
    /// 区分，否则界面一律显示「请求格式无效」。
    ///
    /// - `value`: 服务端返回的 JSON
    /// - `code`: 其中的 res 码
    ///
    /// # 返回值
    ///
    /// 带服务端 `detail` 的错误；`key` 是已知错误键时沿用（`err.cloudLimit` 归为 `err.cloudQuota`），否则按 res 码映射
    pub fn from_response(value: &serde_json::Value, code: i64) -> Self {
        let key = value["key"].as_str().unwrap_or_default();
        let known = match key {
            "err.cloudNotEnabled" => Some("err.cloudNotEnabled"),
            "err.cloudMissing" => Some("err.cloudMissing"),
            "err.cloudQuota" | "err.cloudLimit" => Some("err.cloudQuota"),
            "err.cloudConflict" => Some("err.cloudConflict"),
            "err.cloudPath" => Some("err.cloudPath"),
            "err.cloudArchive" => Some("err.cloudArchive"),
            "err.cloudBusy" => Some("err.cloudBusy"),
            "err.cloudIo" => Some("err.cloudIo"),
            "err.cloudSettings" => Some("err.cloudSettings"),
            "err.cloudAuth" => Some("err.cloudAuth"),
            "err.cloudNetwork" => Some("err.cloudNetwork"),
            _ => None,
        };
        let mut error = match known {
            Some(key) => Self::new(key),
            None => Self::protocol(code),
        };
        // 服务端给了细节就带上：界面在错误弹窗里附在译文后面
        error.detail = value["detail"].as_str().unwrap_or_default().to_string();
        error
    }

    /// 交给界面的错误文本
    ///
    /// 形如 `err.cloudProtocol` 或 `err.cloudProtocol|细节`，界面 tErr 按 `|` 拆开：
    /// 前半段翻译、后半段原样附上。
    ///
    /// # 返回值
    ///
    /// 没有 detail 时是错误键，否则是 `错误键|原始细节`
    pub fn text(&self) -> String {
        if self.detail.is_empty() {
            self.key.to_string()
        } else {
            format!("{}|{}", self.key, self.detail)
        }
    }

    /// 把 ColorMC 返回码转换成界面错误。
    ///
    /// - `code`: 服务端 res 返回码
    ///
    /// # 返回值
    ///
    /// 按返回码映射的错误；未知码归为 `err.cloudProtocol`
    pub fn protocol(code: i64) -> Self {
        Self::new(match code {
            101 => "err.cloudNotEnabled",
            102 => "err.cloudMissing",
            104 => "err.cloudQuota",
            105 => "err.cloudConflict",
            106 => "err.cloudPath",
            107 => "err.cloudArchive",
            108 => "err.cloudBusy",
            300 => "err.cloudAuth",
            500 => "err.cloudIo",
            _ => "err.cloudProtocol",
        })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.key, self.detail)
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Self {
            key: "err.cloudIo",
            detail: err.to_string(),
        }
    }
}
impl From<zip::result::ZipError> for Error {
    fn from(err: zip::result::ZipError) -> Self {
        Self {
            key: "err.cloudArchive",
            detail: err.to_string(),
        }
    }
}
impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self {
            key: "err.cloudProtocol",
            detail: err.to_string(),
        }
    }
}
impl From<reqwest::Error> for Error {
    fn from(err: reqwest::Error) -> Self {
        // reqwest 异常可能带 URL；不把密钥放进 URL。
        Self {
            key: "err.cloudNetwork",
            detail: err.without_url().to_string(),
        }
    }
}

/// 云同步操作结果。
pub type Result<T> = std::result::Result<T, Error>;

/// 云端存档元数据，与 ColorMC 的 JSON 字段保持一致。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct World {
    /// 存档 UUID；老布局没有这个字段，缺省为空串。
    #[serde(default, rename = "UUID")]
    pub uuid: String,
    /// saves 下的目录名。
    pub name: String,
    /// 服务器 UTC 更新时间。
    pub time: String,
    /// 可选的 Base64 PNG，缺省为空。
    #[serde(default)]
    pub icon: String,
    /// 完整文件清单；列表请求里留空，见 file_count。
    #[serde(default)]
    pub files: Manifest,
    /// 文件数量：列表只带这个数，不下发整份清单。
    #[serde(default)]
    pub file_count: u32,
    /// 云端展开后的总字节数。
    #[serde(default)]
    pub size: u64,
    /// 已上传的备份份数。
    #[serde(default)]
    pub backups: u32,
}

/// 某份存档在云端的一份完整备份。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Backup {
    /// 备份 id，服务器生成的 UUID。
    pub id: String,
    /// 服务器 UTC 上传时间。
    pub time: String,
    /// 用户填写的备注，缺省为空。
    #[serde(default)]
    pub note: String,
    /// 展开后的总字节数。
    #[serde(default)]
    pub size: u64,
    /// 文件数量。
    #[serde(default)]
    pub files: u32,
    /// 备份里的存档图标，Base64 PNG；没有则为空。
    #[serde(default)]
    pub icon: String,
}

/// 生成小写 SHA1。
///
/// - `bytes`: 要计算的数据
///
/// # 返回值
///
/// 40 位十六进制字符串。
pub fn sha1(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 计算清单修订号，用于拒绝覆盖并发更新。
///
/// - `manifest`: 排序后的文件清单
///
/// # 返回值
///
/// 清单 JSON 的 SHA1。
pub fn revision(manifest: &Manifest) -> String {
    sha1(&serde_json::to_vec(manifest).expect("string map"))
}
