//! CurseForge 内容查询与整合包安装
//!
//! 子模块按职责划分：
//! - `search`: 分类与游戏版本查询
//! - `deps`: 模组依赖递归解析
//! - `pack`: 整合包文件信息获取与条目路径解析
//! - `upgrade`: 整合包升级
//!
//! 本模块还包含排序字段、加载器 ID 与版本信息转下载项 / 在线文件信息的转换。

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use tokio_util::sync::CancellationToken;

use crate::{
    GameInstance,
    curseforge::pack_obj::CurseForgePackObj,
    gui_hook::{AddModPackGui, AddModPackState},
    launcher::{
        FileType, file_online_info_obj::OnlineInfoObj, instance_setting_obj::InstanceSettingObj,
    },
    loader::LoaderType,
    modpack::{BaseModPackWorker, ModPackWorker, curseforge_worker::CurseForgeWorker},
    resource::{DownloadItemRes, ItemPathRes},
};
use mml_base::{
    archives::{BaseArchive, BaseArchiveGui},
    file_item::{FileHash, FileItemObj, LaterRun},
};
use mml_names::{
    i18_items::error_type::{CoreResult, ErrorType},
    names,
};
use mml_net::curseforge_api::{
    self, CurseFogreArg,
    categories_obj::CurseForgeCategoriesObj,
    file_obj::{CurseForgeFileDataObj, CurseForgeFileObj, DependenciesObj},
    version_obj::{CurseForgeVersionDataObj, CurseForgeVersionTypeDataObj},
};
use mml_sys::path_helper::sanitize_file_name;

pub mod pack_obj;

/// 分类信息缓存
static CATEGORIES: OnceLock<CurseForgeCategoriesObj> = OnceLock::new();
/// 游戏版本列表缓存
static GAME_VERSION: OnceLock<Vec<String>> = OnceLock::new();

mod deps;
mod pack;
mod search;
mod upgrade;

pub use self::{
    deps::{CurseForgeModDependenciesRes, get_mod_dependencies},
    pack::get_modpack_info,
    search::{get_categories, get_game_versions},
    upgrade::upgrade_modpack,
};

/// 排序编号
pub enum CurseForgeSortField {
    /// 精选
    Featured,
    /// 热度
    Popularity,
    /// 最后更新
    LastUpdated,
    /// 名字
    Name,
    /// 作者
    Author,
    /// 下载量
    TotalDownloads,
    /// 分类
    Category,
    /// 游戏版本
    GameVersion,
}

impl CurseForgeSortField {
    /// 获取排序编号
    ///
    /// # 返回值
    ///
    /// 返回 CurseForge API 对应的排序 ID
    pub fn get_id(&self) -> u32 {
        match self {
            CurseForgeSortField::Featured => 1,
            CurseForgeSortField::Popularity => 2,
            CurseForgeSortField::LastUpdated => 3,
            CurseForgeSortField::Name => 4,
            CurseForgeSortField::Author => 5,
            CurseForgeSortField::TotalDownloads => 6,
            CurseForgeSortField::Category => 7,
            CurseForgeSortField::GameVersion => 8,
        }
    }
}

/// 转换为 CurseForge 的加载器 ID
///
/// - `loader`: 加载器类型
///
/// # 返回值
///
/// 返回加载器 ID；该加载器不被 CurseForge 支持返回 `None`
pub fn to_loader_id(loader: &LoaderType) -> Option<u32> {
    match loader {
        LoaderType::Forge => Some(1),
        LoaderType::Fabric => Some(4),
        LoaderType::Quilt => Some(5),
        LoaderType::NeoForge => Some(6),
        LoaderType::Cleanroom => Some(1),
        _ => None,
    }
}

/// 创建下载项目
///
/// - `obj`: CurseForge 文件信息
/// - `path`: 保存目录
///
/// # 返回值
///
/// 返回主文件下载项
pub fn make_file_item_obj<P: AsRef<Path>>(obj: &mut CurseForgeFileDataObj, path: P) -> FileItemObj {
    obj.fix_download_url();

    FileItemObj {
        url: obj.download_url.clone().unwrap(),
        name: obj.display_name.clone(),
        file: path.as_ref().join(sanitize_file_name(&obj.file_name)),
        hash: FileHash::Sha1(obj.sha1_hash()),
        later: LaterRun::None,
    }
}

/// 创建在线文件信息
///
/// - `obj`: CurseForge 文件信息
/// - `path`: 实例内相对目录
///
/// # 返回值
///
/// 返回在线文件信息
pub fn make_file_online_info_obj(obj: &mut CurseForgeFileDataObj, path: &str) -> OnlineInfoObj {
    obj.fix_download_url();

    OnlineInfoObj {
        path: path.to_string(),
        name: obj.display_name.clone(),
        file: sanitize_file_name(&obj.file_name),
        sha1: obj.sha1_hash(),
        url: obj.download_url.clone().unwrap_or_default(),
        modid: obj.mod_id.to_string(),
        fileid: obj.id.to_string(),
    }
}

