//! 本地 MCP 服务配置，文件 mcp.json。
//!
//! 独立于 GUI 配置：设置窗口与工具调用都改这一份，落盘走 config_save 异步写。
//! 令牌为空时首次加载会生成一份并落盘，供 MCP 客户端配置使用。

use std::{
    path::{Path, PathBuf},
    sync::{LazyLock, OnceLock, RwLock},
};

use mml_base::serialize_tools;
use mml_config::config_save;
use mml_names::{i18_items::error_type::CoreResult, names, uuids};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// 默认监听端口；只绑定回环地址
pub const DEFAULT_PORT: u16 = 47821;

/// 本地 MCP 服务的用户配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Config {
    /// 是否启用本地 MCP 服务
    pub enabled: bool,
    /// 仅绑定 127.0.0.1 的监听端口
    pub port: u16,
    /// Bearer 令牌；加载时为空串会自动生成
    pub token: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
            token: String::new(),
        }
    }
}

/// 配置文件路径，init 时设置
static FILE: OnceLock<PathBuf> = OnceLock::new();
/// 内存配置
static CONFIG: LazyLock<RwLock<Config>> = LazyLock::new(|| RwLock::new(Config::default()));

/// 记录配置位置
///
/// - `path`: 启动器运行目录
pub fn init(path: &Path) {
    FILE.get_or_init(|| path.join(names::MCP_CONFIG_FILE));
}

/// 生成新的访问令牌：32 位十六进制 UUID v4 随机值
pub fn new_token() -> String {
    Uuid::new_v4().simple().to_string()
}

/// 在日志系统就绪后加载配置；缺失或损坏时回落到默认值并生成令牌
///
/// # 返回值
///
/// 文件解析失败时返回错误，不覆盖原文件
pub fn load() -> CoreResult<()> {
    let path = FILE.get().unwrap();
    let existed = path.exists();
    if existed {
        let config: Config = serialize_tools::json_from_file(path)?;
        *CONFIG.write().unwrap() = config;
    }
    let mut config = CONFIG.write().unwrap();
    let mut changed = false;
    if config.token.trim().is_empty() {
        config.token = new_token();
        changed = true;
    }
    if config.port == 0 {
        config.port = DEFAULT_PORT;
        changed = true;
    }
    if changed || !existed {
        config_save::save_compact(uuids::MCP_CONFIG_UUID, &*config, path);
    }
    Ok(())
}

/// 读取配置快照
pub fn get() -> Config {
    CONFIG.read().unwrap().clone()
}

/// 原子修改内存配置并排队落盘
///
/// - `change`: 只修改本次负责的配置部分
pub fn update(change: impl FnOnce(&mut Config)) {
    let mut config = CONFIG.write().unwrap();
    change(&mut config);
    if config.port == 0 {
        config.port = DEFAULT_PORT;
    }
    config_save::save_compact(uuids::MCP_CONFIG_UUID, &*config, FILE.get().unwrap());
}
