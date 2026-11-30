//! 云连接与跨电脑实例绑定由 Rust 持久化，文件 integrations.json。
//!
//! 与 [`crate::collect_utils`] 同一套路：内存一份、改动后异步落盘。
//! 服务器可以有多台；每个本地实例绑定其中一台，并记录云端实例 UUID。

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

/// 一台云同步服务器。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CloudServer {
    /// 本地生成的稳定 id，重命名或改地址都不变。
    pub id: Uuid,
    /// 界面显示名。
    pub name: String,
    /// 服务器根地址。
    pub server: String,
    /// 服务器共享密钥。
    pub server_key: String,
    /// 客户端独立密钥。
    pub client_key: String,
}

/// OpenList 服务器由 mml-cloud 统一建模。
pub use mml_cloud::openlist::Server as OpenListServer;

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
    /// 旧版单服务器连接参数，迁移后清空。
    pub cloud: mml_cloud::client::Settings,
    /// 旧版本地实例到云端实例 UUID 的绑定，迁移后清空。
    pub cloud_instances: HashMap<Uuid, Uuid>,
    /// 已添加的云同步服务器。
    pub cloud_servers: Vec<CloudServer>,
    /// 已添加的 OpenList 下载源。
    pub openlist_servers: Vec<OpenListServer>,
    /// 已登录的 OneDrive 账户，可多份。
    pub onedrive_accounts: Vec<mml_cloud::onedrive::Account>,
    /// 本地实例到服务器与云端 UUID 的绑定。
    pub cloud_bindings: HashMap<Uuid, CloudBinding>,
}

impl Config {
    /// 按 id 查服务器。
    ///
    /// - `id`: 服务器 id
    ///
    /// # 返回值
    ///
    /// 不存在时返回 `None`。
    pub fn server(&self, id: Uuid) -> Option<&CloudServer> {
        self.cloud_servers.iter().find(|server| server.id == id)
    }

    /// 把旧版单服务器配置迁到服务器列表与绑定表。
    ///
    /// # 返回值
    ///
    /// 有改动时返回 `true`，调用方据此落盘。
    fn migrate(&mut self) -> bool {
        let mut changed = false;
        if self.cloud_servers.is_empty() && !self.cloud.server.trim().is_empty() {
            let id = Uuid::new_v4();
            self.cloud_servers.push(CloudServer {
                id,
                name: "MML Cloud".into(),
                server: self.cloud.server.clone(),
                server_key: self.cloud.server_key.clone(),
                client_key: self.cloud.client_key.clone(),
            });
            for (local, remote) in self.cloud_instances.drain() {
                self.cloud_bindings.insert(
                    local,
                    CloudBinding {
                        server: id,
                        remote_uuid: remote,
                    },
                );
            }
            self.cloud = Default::default();
            changed = true;
        } else if !self.cloud_instances.is_empty() {
            // 服务器列表已经在，只是旧绑定没迁：统统挂到第一台
            if let Some(id) = self.cloud_servers.first().map(|server| server.id) {
                for (local, remote) in self.cloud_instances.drain() {
                    self.cloud_bindings.entry(local).or_insert(CloudBinding {
                        server: id,
                        remote_uuid: remote,
                    });
                }
            }
            changed = true;
        }
        changed
    }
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
        let mut config: Config = serialize_tools::json_from_file(path)?;
        if config.migrate() {
            // 迁移结果立刻落盘，避免每次启动都换一个新服务器 id
            config_save::save_compact(uuids::INTEGRATIONS_UUID, &config, path);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_single_server() {
        let local = Uuid::new_v4();
        let remote = Uuid::new_v4();
        let mut config = Config {
            cloud: mml_cloud::client::Settings {
                server: "https://cloud.example.com".into(),
                server_key: "server-secret-123456789".into(),
                client_key: "client-secret-123456789".into(),
            },
            cloud_instances: HashMap::from([(local, remote)]),
            ..Config::default()
        };
        assert!(config.migrate());
        assert_eq!(config.cloud_servers.len(), 1);
        let server = &config.cloud_servers[0];
        assert_eq!(server.server, "https://cloud.example.com");
        let binding = config.cloud_bindings.get(&local).unwrap();
        assert_eq!(binding.server, server.id);
        assert_eq!(binding.remote_uuid, remote);
        assert!(config.cloud.server.is_empty());
        assert!(config.cloud_instances.is_empty());
        // 已经迁移过就不会每次启动再换一个新服务器 id
        assert!(!config.migrate());
    }
}
