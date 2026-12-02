//! 本地实例到云端实例的绑定，文件 integrations.json。
//!
//! 云服务器本身在 cloud.json（见 [`crate::config::cloud`]）；
//! 这里只留每个实例绑定的服务器 id 与云端实例 UUID，旧版连接参数与服务器列表不再读取。

use mml_base::serialize_tools;
use mml_config::config_save;
use mml_names::{i18_items::error_type::CoreResult, names, uuids};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, OnceLock, RwLock},
};
use uuid::Uuid;

/// 一个本地实例绑定的服务器与云端实例 UUID。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CloudBinding {
    /// 绑定的服务器 id。
    pub server: Uuid,
    /// 云端实例 UUID，跨电脑使用相同值。
    pub remote_uuid: Uuid,
}

/// 独立于界面缓存的集成配置。
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Config {
    /// 本地实例到服务器与云端 UUID 的绑定。
    pub cloud_bindings: HashMap<Uuid, CloudBinding>,
}

/// 配置文件路径，init 时设置
static FILE: OnceLock<PathBuf> = OnceLock::new();
/// 内存配置
static CONFIG: LazyLock<RwLock<Config>> = LazyLock::new(|| RwLock::new(Config::default()));

/// 记录配置位置。
///
/// - `path`: 启动器运行目录
pub fn init(path: &Path) {
    FILE.get_or_init(|| path.join(names::INTEGRATIONS_FILE));
}

/// 在日志系统就绪后加载配置。
///
/// # 返回值
///
/// 配置损坏时返回解析错误，不覆盖原文件。
pub fn load() -> CoreResult<()> {
    let path = FILE.get().unwrap();
    if path.exists() {
        let config: Config = serialize_tools::json_from_file(path)?;
        *CONFIG.write().unwrap() = config;
    }
    Ok(())
}

/// 读取配置快照。
///
/// # 返回值
///
/// 调用方可独立修改的副本。
pub fn get() -> Config {
    CONFIG.read().unwrap().clone()
}

/// 原子修改内存配置并排队落盘。
///
/// - `update`: 只修改本次负责的配置部分
pub fn update(update: impl FnOnce(&mut Config)) {
    let mut config = CONFIG.write().unwrap();
    update(&mut config);
    config_save::save_compact(uuids::INTEGRATIONS_UUID, &*config, FILE.get().unwrap());
}
