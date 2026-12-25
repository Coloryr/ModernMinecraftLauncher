//! 自定义 FRP 条目
//!
//! 用户填一堆 frps 信息，这里把它存成条目并生成 frpc 配置；条目落在内部数据目录的
//! frp_custom.json，与账户、FRP 凭据分开。

use crate::{dtos::LobbyCustomFrpDto, err_keys};
use mml_base::{inner_path, serialize_tools};
use mml_names::names;
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, RwLock};

/// 磁盘上的一条
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Entry {
    /// 条目 id，UUID
    id: String,
    /// 条目名称
    name: String,
    /// frps 服务器地址
    server: String,
    /// frps 服务端口
    server_port: u16,
    /// 认证令牌，可为空
    token: String,
    /// 远程端口
    remote_port: u16,
}

/// 磁盘文件内容
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Store {
    /// 全部条目
    entries: Vec<Entry>,
}

/// 内存里的条目，第一次用到时从磁盘载入
static STORE: LazyLock<RwLock<Store>> = LazyLock::new(|| RwLock::new(load()));

/// 条目文件路径
fn path() -> std::path::PathBuf {
    inner_path::get_inner_path().join(names::FRP_CUSTOM_FILE)
}

/// 从磁盘读条目，文件不存在或解析失败都按空处理
///
/// # 返回值
///
/// 磁盘上的条目；读不到时为默认值
fn load() -> Store {
    let path = path();
    if !path.exists() {
        return Store::default();
    }
    serialize_tools::json_from_file(&path).unwrap_or_else(|err| {
        mml_log::error_type(err);
        Store::default()
    })
}

/// 把条目写回磁盘
///
/// - `store`: 要保存的条目
///
/// # 返回值
///
/// 写盘成功返回 Ok(())；失败返回错误
fn save(store: &Store) -> Result<(), String> {
    serialize_tools::json_to_file(store, path()).map_err(|e| e.to_string())
}

/// 与前端交互用的那份条目
///
/// - `entry`: 内存里的条目
///
/// # 返回值
///
/// 见 LobbyCustomFrpDto
fn dto_of(entry: &Entry) -> LobbyCustomFrpDto {
    LobbyCustomFrpDto {
        id: entry.id.clone(),
        name: entry.name.clone(),
        server: entry.server.clone(),
        server_port: entry.server_port,
        token: entry.token.clone(),
        remote_port: entry.remote_port,
    }
}

/// 校验前端提交的条目
///
/// 名称留空时用服务器地址；端口 0 说明没填，直接拒绝。
///
/// - `form`: 前端提交的内容
///
/// # 返回值
///
/// 清洗后的条目；地址为空或端口为 0 时返回错误
fn validate(form: &LobbyCustomFrpDto) -> Result<Entry, String> {
    let server = form.server.trim();
    let name = form.name.trim();
    if server.is_empty() || form.server_port == 0 || form.remote_port == 0 {
        return Err(err_keys::LOBBY_FRP_CREATE_FORM.into());
    }
    Ok(Entry {
        id: form.id.trim().to_string(),
        name: if name.is_empty() {
            server.to_string()
        } else {
            name.to_string()
        },
        server: server.to_string(),
        server_port: form.server_port,
        token: form.token.trim().to_string(),
        remote_port: form.remote_port,
    })
}

/// TOML 字符串转义
///
/// - `value`: 原值
///
/// # 返回值
///
/// 可以放进双引号里的文本
fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// 按条目生成 frpc 配置
///
/// - `entry`: 条目
/// - `local_port`: 映射到的本地端口；None 用 25565
///
/// # 返回值
///
/// TOML 配置文本
fn config_of(entry: &Entry, local_port: Option<u16>) -> String {
    let local = local_port.unwrap_or(25565);
    let mut config = format!(
        "serverAddr = \"{}\"\nserverPort = {}\n",
        escape(&entry.server),
        entry.server_port
    );
    if !entry.token.is_empty() {
        config.push_str(&format!("auth.token = \"{}\"\n", escape(&entry.token)));
    }
    config.push_str(&format!(
        "\n[[proxies]]\nname = \"mml_{}\"\ntype = \"tcp\"\nlocalIP = \"127.0.0.1\"\nlocalPort = {}\nremotePort = {}\n",
        entry.remote_port, local, entry.remote_port
    ));
    config
}

/// 全部条目
///
/// # 返回值
///
/// 按保存顺序排列的条目
pub(super) fn list() -> Vec<LobbyCustomFrpDto> {
    let store = STORE.read().unwrap();
    store.entries.iter().map(dto_of).collect()
}

/// 新增或更新一条
///
/// - `form`: 前端提交的条目；id 为空表示新增
///
/// # 返回值
///
/// 保存后的全部条目；校验失败或 id 不存在时返回错误
pub(super) fn upsert(form: LobbyCustomFrpDto) -> Result<Vec<LobbyCustomFrpDto>, String> {
    let mut entry = validate(&form)?;
    let mut store = STORE.write().unwrap();
    if entry.id.is_empty() {
        entry.id = uuid::Uuid::new_v4().to_string();
        store.entries.push(entry);
    } else {
        let slot = store
            .entries
            .iter_mut()
            .find(|item| item.id == entry.id)
            .ok_or_else(|| err_keys::LOBBY_FRP.to_string())?;
        *slot = entry;
    }
    save(&store)?;
    Ok(store.entries.iter().map(dto_of).collect())
}

/// 删除一条
///
/// - `id`: 条目 id
///
/// # 返回值
///
/// 删除后的全部条目；id 不存在时返回错误
pub(super) fn remove(id: &str) -> Result<Vec<LobbyCustomFrpDto>, String> {
    let mut store = STORE.write().unwrap();
    let before = store.entries.len();
    store.entries.retain(|item| item.id != id);
    if store.entries.len() == before {
        return Err(err_keys::LOBBY_FRP.into());
    }
    save(&store)?;
    Ok(store.entries.iter().map(dto_of).collect())
}

/// 取某个条目生成的 frpc 配置
///
/// - `id`: 条目 id
/// - `local_port`: 映射到的本地端口；None 用 25565
///
/// # 返回值
///
/// TOML 配置文本；id 不存在时返回错误
pub(super) fn config(id: &str, local_port: Option<u16>) -> Result<String, String> {
    let store = STORE.read().unwrap();
    let entry = store
        .entries
        .iter()
        .find(|item| item.id == id)
        .ok_or_else(|| err_keys::LOBBY_FRP.to_string())?;
    Ok(config_of(entry, local_port))
}

#[cfg(test)]
mod tests {
    //! 自定义 FRP 条目：配置生成与表单校验

    use super::*;

    /// 一组可用的条目
    fn entry() -> Entry {
        Entry {
            id: "id".to_string(),
            name: "家宽".to_string(),
            server: "frp.example.com".to_string(),
            server_port: 7000,
            token: String::new(),
            remote_port: 25566,
        }
    }

    /// 没令牌时不写 auth 行，本地地址固定回环
    #[test]
    fn config_without_token() {
        let config = config_of(&entry(), None);
        assert!(config.contains("serverAddr = \"frp.example.com\""));
        assert!(config.contains("serverPort = 7000"));
        assert!(config.contains("localPort = 25565"));
        assert!(config.contains("remotePort = 25566"));
        assert!(!config.contains("auth.token"));
    }

    /// 令牌要写进 auth.token，引号与反斜杠转义
    #[test]
    fn config_escapes_token() {
        let mut item = entry();
        item.token = "a\"b\\c".to_string();
        let config = config_of(&item, None);
        assert!(config.contains("auth.token = \"a\\\"b\\\\c\""));
    }

    /// 本地端口可以按游戏端口覆盖
    #[test]
    fn config_overrides_local_port() {
        assert!(config_of(&entry(), Some(10652)).contains("localPort = 10652"));
    }

    /// 地址为空、端口为 0 的表单拒绝
    #[test]
    fn validate_rejects_empty_form() {
        let mut form = LobbyCustomFrpDto::default();
        assert!(validate(&form).is_err());

        form.server = "frp.example.com".to_string();
        form.server_port = 7000;
        form.remote_port = 25566;
        let entry = validate(&form).expect("完整表单应通过");
        // 名称留空时用地址
        assert_eq!(entry.name, "frp.example.com");

        form.remote_port = 0;
        assert!(validate(&form).is_err());
    }
}
