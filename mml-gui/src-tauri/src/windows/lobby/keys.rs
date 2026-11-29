//! FRP 凭据的本地保存
//!
//! 与账户数据库（auth.json）同目录的 frp.json，整份读写；凭据只用于拉隧道与映射，
//! 不随大厅视图下发，也不进日志。

use crate::dtos::LobbyFrpKeysDto;
use mml_base::{inner_path, serialize_tools};
use mml_names::names;
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, RwLock};

/// 磁盘上的 FRP 凭据
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct FrpKeys {
    /// NATFRP 访问密钥
    natfrp: String,
    /// OpenFRP 登录凭据
    openfrp: String,
}

/// 内存里的凭据，第一次用到时从磁盘载入
static KEYS: LazyLock<RwLock<FrpKeys>> = LazyLock::new(|| RwLock::new(load()));

/// 凭据文件路径：与账户数据库同目录
fn path() -> std::path::PathBuf {
    inner_path::get_inner_path().join(names::FRP_FILE)
}

/// 从磁盘读凭据，文件不存在或解析失败都按空处理
///
/// # 返回值
///
/// 磁盘上的凭据；读不到时为默认值
fn load() -> FrpKeys {
    let path = path();
    if !path.exists() {
        return FrpKeys::default();
    }
    serialize_tools::json_from_file(&path).unwrap_or_else(|err| {
        mml_log::error_type(err);
        FrpKeys::default()
    })
}

/// 取当前保存的凭据
///
/// # 返回值
///
/// 见 [`LobbyFrpKeysDto`]
pub(super) fn get() -> LobbyFrpKeysDto {
    let keys = KEYS.read().unwrap();
    LobbyFrpKeysDto {
        natfrp: keys.natfrp.clone(),
        openfrp: keys.openfrp.clone(),
    }
}

/// 保存凭据到内存与磁盘
///
/// - `natfrp`: NATFRP 访问密钥
/// - `openfrp`: OpenFRP 登录凭据
///
/// # 返回值
///
/// 写盘成功返回 `Ok(())`；写盘失败返回错误
pub(super) fn set(natfrp: String, openfrp: String) -> Result<(), String> {
    let mut keys = KEYS.write().unwrap();
    keys.natfrp = natfrp;
    keys.openfrp = openfrp;
    serialize_tools::json_to_file(&*keys, path()).map_err(|e| e.to_string())
}
