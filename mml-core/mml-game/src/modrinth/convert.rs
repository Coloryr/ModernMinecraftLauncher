//! Modrinth 版本信息到下载项、在线文件信息的转换

use super::*;
use mml_sys::path_helper::sanitize_file_name;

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
