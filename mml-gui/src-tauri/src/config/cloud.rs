//! 云服务器列表，存放在账户目录的 cloud.json（与 auth.json 同级）。
//!
//! 四类共用一份列表：MML 云同步、OpenList、OneDrive、Google Drive。MML 条目用于实例云同步，
//! 网盘条目同时供文件源窗口与存储型云同步使用。

use mml_base::{inner_path, serialize_tools};
use mml_config::config_save;
use mml_names::{i18_items::error_type::CoreResult, names, uuids};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{LazyLock, RwLock},
};
use uuid::Uuid;

/// 云服务器类型
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// MML 云同步服务器
    #[default]
    Mml,
    /// OpenList 文件源
    Openlist,
    /// OneDrive 文件源
    Onedrive,
    /// Google Drive 文件源
    Google,
}

/// 一条云服务器记录；三类字段放在同一张表里，按类型取用
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Server {
    /// 本地生成的稳定 id
    pub id: Uuid,
    /// 类型
    pub kind: Kind,
    /// 界面显示名
    pub name: String,
    /// MML 服务器根地址
    pub server: String,
    /// MML 服务器共享密钥
    pub server_key: String,
    /// MML 客户端密钥
    pub client_key: String,
    /// OpenList 用户名
    pub username: String,
    /// OpenList 密码
    pub password: String,
    /// OpenList 直接使用的 Authorization 值
    pub token: String,
    /// OneDrive 邮箱
    pub email: String,
    /// OneDrive 刷新令牌
    pub refresh_token: String,
    /// OneDrive 访问令牌
    pub access_token: String,
    /// OneDrive / Google Drive 访问令牌过期时间，Unix 秒
    pub expires_at: i64,
    /// Google OAuth 桌面客户端 ID
    pub google_client_id: String,
    /// Google OAuth 桌面客户端密钥
    pub google_client_secret: String,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            id: Uuid::nil(),
            kind: Kind::Mml,
            name: String::new(),
            server: String::new(),
            server_key: String::new(),
            client_key: String::new(),
            username: String::new(),
            password: String::new(),
            token: String::new(),
            email: String::new(),
            refresh_token: String::new(),
            access_token: String::new(),
            expires_at: 0,
            google_client_id: String::new(),
            google_client_secret: String::new(),
        }
    }
}

/// MML 云同步服务器的连接视图
#[derive(Clone, Debug)]
pub struct CloudServer {
    /// 服务器 id
    pub id: Uuid,
    /// 显示名
    pub name: String,
    /// 服务器根地址
    pub server: String,
    /// 服务器共享密钥
    pub server_key: String,
    /// 客户端密钥
    pub client_key: String,
}

impl Server {
    /// 按类型取 MML 连接视图
    ///
    /// # 返回值
    ///
    /// 不是 MML 条目或地址为空时返回 None
    pub fn mml(&self) -> Option<CloudServer> {
        if self.kind != Kind::Mml || self.server.trim().is_empty() {
            return None;
        }
        Some(CloudServer {
            id: self.id,
            name: self.name.clone(),
            server: self.server.clone(),
            server_key: self.server_key.clone(),
            client_key: self.client_key.clone(),
        })
    }

    /// 按类型取 OpenList 服务器
    ///
    /// # 返回值
    ///
    /// 不是 OpenList 条目时返回 None
    pub fn openlist(&self) -> Option<mml_cloud::openlist::Server> {
        if self.kind != Kind::Openlist {
            return None;
        }
        Some(mml_cloud::openlist::Server {
            id: self.id,
            name: self.name.clone(),
            server: self.server.clone(),
            username: self.username.clone(),
            password: self.password.clone(),
            token: self.token.clone(),
        })
    }

    /// 按类型取 OneDrive 账户
    ///
    /// # 返回值
    ///
    /// 不是 OneDrive 条目时返回 None
    pub fn onedrive(&self) -> Option<mml_cloud::onedrive::Account> {
        if self.kind != Kind::Onedrive {
            return None;
        }
        Some(mml_cloud::onedrive::Account {
            id: self.id,
            name: self.name.clone(),
            email: self.email.clone(),
            refresh_token: self.refresh_token.clone(),
            access_token: self.access_token.clone(),
            expires_at: self.expires_at,
        })
    }

    /// 按类型取 Google Drive 账户
    ///
    /// # 返回值
    ///
    /// 不是 Google Drive 条目时返回 None
    pub fn google(&self) -> Option<mml_cloud::google::Account> {
        if self.kind != Kind::Google {
            return None;
        }
        Some(mml_cloud::google::Account {
            id: self.id,
            name: self.name.clone(),
            email: self.email.clone(),
            refresh_token: self.refresh_token.clone(),
            access_token: self.access_token.clone(),
            expires_at: self.expires_at,
            client_id: self.google_client_id.clone(),
            client_secret: self.google_client_secret.clone(),
        })
    }
}

impl Server {
    /// 从 MML 连接视图建条目
    ///
    /// - `item`: 已解析的连接参数
    ///
    /// # 返回值
    ///
    /// 新的 MML 条目，未用到的字段取默认值
    pub fn from_mml(item: CloudServer) -> Self {
        Self {
            id: item.id,
            kind: Kind::Mml,
            name: item.name,
            server: item.server,
            server_key: item.server_key,
            client_key: item.client_key,
            ..Default::default()
        }
    }

    /// 从 OpenList 服务器建条目
    ///
    /// - `item`: 已校验的 OpenList 服务器
    ///
    /// # 返回值
    ///
    /// 新的 OpenList 条目，未用到的字段取默认值
    pub fn from_openlist(item: mml_cloud::openlist::Server) -> Self {
        Self {
            id: item.id,
            kind: Kind::Openlist,
            name: item.name,
            server: item.server,
            username: item.username,
            password: item.password,
            token: item.token,
            ..Default::default()
        }
    }

    /// 从 OneDrive 账户建条目
    ///
    /// - `item`: 设备码登录成功的账户
    ///
    /// # 返回值
    ///
    /// 新的 OneDrive 条目，未用到的字段取默认值
    pub fn from_onedrive(item: mml_cloud::onedrive::Account) -> Self {
        Self {
            id: item.id,
            kind: Kind::Onedrive,
            name: item.name,
            email: item.email,
            refresh_token: item.refresh_token,
            access_token: item.access_token,
            expires_at: item.expires_at,
            ..Default::default()
        }
    }

    /// 从 Google Drive 账户建条目
    ///
    /// - `item`: 浏览器授权成功的账户
    ///
    /// # 返回值
    ///
    /// 新的 Google Drive 条目，未用到的字段取默认值
    pub fn from_google(item: mml_cloud::google::Account) -> Self {
        Self {
            id: item.id,
            kind: Kind::Google,
            name: item.name,
            email: item.email,
            refresh_token: item.refresh_token,
            access_token: item.access_token,
            expires_at: item.expires_at,
            google_client_id: item.client_id,
            google_client_secret: item.client_secret,
            ..Default::default()
        }
    }
}

/// 云服务器列表文件
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Config {
    /// 全部服务器，按添加顺序
    pub servers: Vec<Server>,
}

impl Config {
    /// 按 id 查一条
    ///
    /// - `id`: 服务器 id
    ///
    /// # 返回值
    ///
    /// 匹配到的服务器；id 不存在时返回 `None`
    pub fn entry(&self, id: Uuid) -> Option<&Server> {
        self.servers.iter().find(|server| server.id == id)
    }

    /// 全部 MML 云同步服务器
    ///
    /// # 返回值
    ///
    /// 按添加顺序遍历 MML 条目的迭代器
    pub fn mml_servers(&self) -> impl Iterator<Item = &Server> {
        self.servers.iter().filter(|server| server.kind == Kind::Mml)
    }
}

/// 内存配置
static CONFIG: LazyLock<RwLock<Config>> = LazyLock::new(|| RwLock::new(Config::default()));

/// cloud.json 的完整路径，账户目录下
///
/// # 返回值
///
/// 账户目录下的 `cloud.json` 路径
pub fn path() -> PathBuf {
    inner_path::get_inner_path().join(names::CLOUD_FILE)
}

/// 加载云服务器列表
///
/// # 返回值
///
/// 文件不存在时保持空表；解析失败返回错误，不覆盖原文件
pub fn load() -> CoreResult<()> {
    let file = path();
    if file.exists() {
        let config: Config = serialize_tools::json_from_file(&file)?;
        *CONFIG.write().unwrap() = config;
    }
    Ok(())
}

/// 读取配置快照
///
/// # 返回值
///
/// 当前内存配置的副本
pub fn get() -> Config {
    CONFIG.read().unwrap().clone()
}

/// 原子修改并排队落盘
///
/// - `update`: 只修改本次负责的部分
pub fn update(update: impl FnOnce(&mut Config)) {
    let mut config = CONFIG.write().unwrap();
    update(&mut config);
    config_save::save_compact(uuids::CLOUD_FILE_UUID, &*config, path());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_round_trip_by_kind() {
        let mut config = Config::default();
        config.servers.push(Server::from_mml(CloudServer {
            id: Uuid::new_v4(),
            name: "主服".into(),
            server: "https://cloud.example.com".into(),
            server_key: "server-key".into(),
            client_key: "client-key".into(),
        }));
        config.servers.push(Server::from_openlist(mml_cloud::openlist::Server {
            id: Uuid::new_v4(),
            name: "网盘".into(),
            server: "https://openlist.example.com".into(),
            username: "u".into(),
            password: "p".into(),
            token: String::new(),
        }));
        config.servers.push(Server::from_onedrive(mml_cloud::onedrive::Account {
            id: Uuid::new_v4(),
            name: "微软".into(),
            email: "a@example.com".into(),
            refresh_token: "refresh".into(),
            access_token: "access".into(),
            expires_at: 123,
        }));
        config.servers.push(Server::from_google(mml_cloud::google::Account {
            id: Uuid::new_v4(),
            name: "谷歌".into(),
            email: "g@example.com".into(),
            refresh_token: "refresh-g".into(),
            access_token: "access-g".into(),
            expires_at: 456,
            client_id: "client-id".into(),
            client_secret: "client-secret".into(),
        }));

        let text = serde_json::to_string(&config).unwrap();
        assert!(text.contains("\"Kind\":\"mml\""));
        assert!(text.contains("\"Kind\":\"openlist\""));
        assert!(text.contains("\"Kind\":\"onedrive\""));
        assert!(text.contains("\"Kind\":\"google\""));
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back.servers.len(), 4);
        assert_eq!(back.mml_servers().count(), 1);
        assert_eq!(
            back.servers[1].openlist().unwrap().server,
            "https://openlist.example.com"
        );
        assert_eq!(
            back.servers[2].onedrive().unwrap().email,
            "a@example.com"
        );
        let google = back.servers[3].google().unwrap();
        assert_eq!(google.email, "g@example.com");
        assert_eq!(google.client_id, "client-id");
        assert_eq!(google.client_secret, "client-secret");
    }
}
