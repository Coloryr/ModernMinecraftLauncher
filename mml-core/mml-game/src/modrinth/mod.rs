//! Modrinth 内容查询与整合包安装
//!
//! 子模块按职责划分：
//! - `search`: 分类、加载器、游戏版本与作者头像查询
//! - `pack`: 整合包内文件解析
//! - `upgrade`: 整合包升级
//! - `deps`: 模组依赖递归解析
//! - `instance`: 实例在线信息的自动标记
//!
//! 本模块还包含版本信息转下载项与在线文件信息的转换。

pub(crate) use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Mutex, OnceLock},
};

pub(crate) use mml_base::{
    archives::{BaseArchive, BaseArchiveGui},
    file_item::{FileHash, FileItemObj, LaterRun},
    tools,
};
pub(crate) use mml_names::{
    i18_items::error_type::{CoreResult, ErrorType},
    names,
};
pub(crate) use mml_net::{
    modrinth_api::{
        self, ModrinthCategoriesObj,
        search_obj::HitObj,
        version_obj::{DependencieObj, ModrinthVersionObj},
    },
    urls,
};
pub(crate) use mml_sys::path_helper::sanitize_file_name;
pub(crate) use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
pub(crate) use tokio_util::sync::CancellationToken;

pub(crate) use crate::error::modrinth_avatar_err;
pub(crate) use crate::{
    GameInstance,
    gui_hook::{AddModPackGui, AddModPackState},
    launcher::{
        FileType, file_online_info_obj::OnlineInfoObj, instance_setting_obj::InstanceSettingObj,
    },
    loader::LoaderType,
    modpack::{BaseModPackWorker, ModPackWorker, modrinth_worker::ModrinthPackWorker},
    modrinth::pack_obj::{ModrinthPackFileObj, ModrinthPackObj},
    resource::DownloadItemRes,
};

pub mod pack_obj;

/// 分类信息缓存
static CATEGORISE: OnceLock<Vec<ModrinthCategoriesObj>> = OnceLock::new();
/// 加载器名缓存，即 `tag/loader` 的名字表
static LOADERS: OnceLock<Vec<String>> = OnceLock::new();
/// 游戏版本列表缓存
static GAME_VERSIONS: OnceLock<Vec<String>> = OnceLock::new();

mod deps;
mod instance;
mod pack;
mod search;
mod upgrade;

pub use self::{
    deps::{ModrinthModDependenciesRes, get_mod_dependencies},
    pack::get_mod_info,
    search::{author_avatars, get_categories, get_categories_icon, get_game_versions, order_tags},
    upgrade::upgrade_modpack,
};

/// 转换为 Modrinth 的加载器 ID
///
/// - `loader`: 加载器类型
///
/// # 返回值
///
/// 返回加载器 ID；该加载器不被 Modrinth 支持返回 `None`
pub fn to_loader_id(loader: &LoaderType) -> Option<String> {
    match loader {
        LoaderType::Forge => Some(loader.id().to_string()),
        LoaderType::Fabric => Some(loader.id().to_string()),
        LoaderType::Quilt => Some(loader.id().to_string()),
        LoaderType::NeoForge => Some(loader.id().to_string()),
        LoaderType::Cleanroom => Some(String::from("forge")),
        _ => None,
    }
}

/// 创建下载项目
///
/// - `obj`: Modrinth 版本信息
/// - `path`: 保存目录
///
/// # 返回值
///
/// 返回主文件下载项
pub fn make_download_obj<P: AsRef<Path>>(obj: &ModrinthVersionObj, path: P) -> FileItemObj {
    // 条目里没有文件时返回空下载项，交给下载器报错，不要在这里越界
    let Some(file) = obj
        .files
        .iter()
        .find(|item| item.primary)
        .or_else(|| obj.files.first())
    else {
        return FileItemObj::default();
    };
    FileItemObj {
        name: obj.name.clone(),
        file: path.as_ref().join(sanitize_file_name(&file.filename)),
        url: file.url.clone(),
        hash: FileHash::Sha1Sha512(file.hashes.sha1.clone(), file.hashes.sha512.clone()),
        later: LaterRun::None,
    }
}

/// 创建整合包内文件的下载项目
///
/// - `obj`: 整合包文件信息
/// - `path`: 保存目录
///
/// # 返回值
///
/// 返回下载项
pub fn make_pack_download_obj<P: AsRef<Path>>(obj: &ModrinthPackFileObj, path: P) -> FileItemObj {
    FileItemObj {
        // 条目里没有下载地址时留空，由下载器报错，不要在这里 panic
        url: obj.downloads.first().cloned().unwrap_or_default(),
        name: obj.path.clone(),
        file: path.as_ref().join(&obj.path),
        hash: FileHash::Sha1Sha512(obj.hashes.sha1.clone(), obj.hashes.sha512.clone()),
        ..Default::default()
    }
}

/// 创建在线文件信息
///
/// - `obj`: Modrinth 版本信息
/// - `path`: 实例内相对目录
///
/// # 返回值
///
/// 返回在线文件信息
pub fn make_file_online_obj(obj: &ModrinthVersionObj, path: &str) -> OnlineInfoObj {
    let Some(file) = obj
        .files
        .iter()
        .find(|item| item.primary)
        .or_else(|| obj.files.first())
    else {
        return OnlineInfoObj {
            path: path.to_string(),
            name: obj.name.clone(),
            file: String::new(),
            sha1: String::new(),
            url: String::new(),
            modid: obj.project_id.clone(),
            fileid: obj.id.clone(),
        };
    };
    OnlineInfoObj {
        path: path.to_string(),
        name: obj.name.clone(),
        file: sanitize_file_name(&file.filename),
        sha1: file.hashes.sha1.clone(),
        url: file.url.clone(),
        modid: obj.project_id.clone(),
        fileid: obj.id.clone(),
    }
}

