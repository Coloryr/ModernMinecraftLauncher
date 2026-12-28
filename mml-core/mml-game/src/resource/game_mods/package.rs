//! 拖入的模组包扫描：从文件夹、模组 jar 与压缩包里找出候选 jar 并做简单扫描
//!
//! 只读基础元数据，不扫 class、mixin、ASM、图标或内置 jar；结果只用于选择导入，
//! 导入后的正式列表仍由 `InstanceSettingObj::read_mod` 完整扫描。

use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

use mml_base::archives::{ArchiveType, BaseArchive, is_junk_path};
use mml_names::{
    i18_items::error_type::CoreResult,
    names,
};
use mml_sys::path_helper;

use super::{
    ModObj,
    jar::{read_mod_info_simple, read_mod_info_simple_from},
};

/// 候选模组 jar 的读取来源
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModPackageSource {
    /// 磁盘上的普通文件
    File(PathBuf),
    /// 压缩包内的条目
    ArchiveEntry {
        /// 压缩包路径
        archive: PathBuf,
        /// 包内条目名，保留压缩包里的原始写法
        entry: String,
    },
}

/// 拖入内容里扫描出的一个候选模组
pub struct ModPackageCandidate {
    /// 候选在本批拖入内容里的唯一键，由来源下标与来源内相对路径组成
    pub key: String,
    /// 模组 jar 的文件名，即导入后的落点名
    pub file: String,
    /// 在拖动源内的相对路径：文件夹取相对路径，压缩包取包内条目名，直接拖入的 jar 取文件名
    pub origin: String,
    /// 未压缩大小，单位字节；压缩包内条目取条目声明值
    pub size: u64,
    /// 简单扫描出的模组信息；读取失败时为 `None`
    pub mod_info: Option<ModObj>,
    /// jar 是否打不开或不是合法 ZIP
    pub broken: bool,
    /// 文件名带禁用后缀
    pub disabled: bool,
    /// 读取这个候选的来源
    pub source: ModPackageSource,
}

/// 是否是模组 jar 文件名：`.jar` 或带禁用后缀的 `.jar.disable` / `.jar.disabled`
///
/// - `name`: 文件名或压缩包内路径
///
/// # 返回值
///
/// 符合模组文件名时为 `true`
pub fn is_mod_jar_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let base = lower
        .strip_suffix(names::DISABLED_DOT_EXT)
        .or_else(|| lower.strip_suffix(names::DISABLE_DOT_EXT))
        .unwrap_or(&lower);
    base.ends_with(names::JAR_DOT_EXT)
}

/// 文件名是否带禁用后缀
fn is_disabled_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(names::DISABLED_DOT_EXT) || lower.ends_with(names::DISABLE_DOT_EXT)
}

/// 取路径最后一段，取不到时为空串
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// 从路径或压缩包条目名取最后一段
fn last_segment(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

/// 扫描一批拖入的路径，找出其中可直接导入的模组 jar
///
/// 支持文件夹（递归）、单个 `.jar` 与 zip / 7z / tar 等压缩包（扫包内 `.jar` 条目）；
/// 压缩包自身若是 `.jar`，只把它当作一个模组候选，不展开内置 jar。路径顺序决定候选键里的来源下标。
///
/// - `paths`: 拖入项的绝对路径
///
/// # 返回值
///
/// 候选列表；打不开的 jar 保留并标 `broken`，不是模组内容的路径直接忽略
pub fn scan_mod_packages(paths: &[PathBuf]) -> Vec<ModPackageCandidate> {
    let mut out = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        if path.is_dir() {
            scan_folder(index, path, &mut out);
        } else if path.is_file() {
            let name = file_name(path);
            if is_mod_jar_name(&name) {
                if let Some(candidate) = disk_candidate(index, path, &name, &name, None) {
                    out.push(candidate);
                }
            } else if ArchiveType::try_from_path(path).is_some() {
                out.extend(archive_candidates(index, path));
            }
        }
    }
    out
}

/// 递归扫描文件夹里的模组 jar，跳过系统垃圾文件
fn scan_folder(index: usize, dir: &Path, out: &mut Vec<ModPackageCandidate>) {
    let mut files: Vec<(String, PathBuf)> = path_helper::get_all_files(dir)
        .into_iter()
        .filter_map(|file| {
            let rel = file.strip_prefix(dir).ok()?;
            if is_junk_path(rel) {
                return None;
            }
            let name = file_name(&file);
            if is_mod_jar_name(&name) {
                Some((rel.to_string_lossy().replace('\\', "/"), file))
            } else {
                None
            }
        })
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for (origin, file) in files {
        let name = file_name(&file);
        if let Some(candidate) = disk_candidate(index, &file, &name, &origin, None) {
            out.push(candidate);
        }
    }
}

/// 读盘上的一个模组 jar，简单扫描后组装候选
fn disk_candidate(
    index: usize,
    path: &Path,
    file: &str,
    origin: &str,
    size_hint: Option<u64>,
) -> Option<ModPackageCandidate> {
    let (mod_info, broken) = match read_mod_info_simple(path) {
        Ok(info) => (Some(info), false),
        Err(err) => {
            mml_log::error_type(err);
            (None, true)
        }
    };
    let size = size_hint
        .or_else(|| std::fs::metadata(path).ok().map(|meta| meta.len()))
        .unwrap_or(0);
    Some(ModPackageCandidate {
        key: format!("{index}:{origin}"),
        file: file.to_string(),
        origin: origin.to_string(),
        size,
        mod_info,
        broken,
        disabled: is_disabled_name(file),
        source: ModPackageSource::File(path.to_path_buf()),
    })
}

/// 扫描一个压缩包里的模组 jar 条目
fn archive_candidates(index: usize, archive_path: &Path) -> Vec<ModPackageCandidate> {
    let Ok(archive) = BaseArchive::open_readonly(archive_path) else {
        return Vec::new();
    };
    let archive_name = file_name(archive_path);
    let entries: Vec<(String, u64)> = archive
        .entries()
        .iter()
        .filter(|entry| !entry.is_dir)
        .filter_map(|entry| {
            let rel = Path::new(&entry.name);
            if is_junk_path(rel) || !is_mod_jar_name(&entry.name) {
                return None;
            }
            Some((entry.name.clone(), entry.size))
        })
        .collect();
    let mut out = Vec::new();
    for (entry_name, size) in entries {
        let file = last_segment(&entry_name).to_string();
        let origin = format!("{archive_name}/{entry_name}");
        let key = format!("{index}:{origin}");
        let (mod_info, broken) = match archive.read(&entry_name) {
            Ok(bytes) => match read_mod_info_simple_from(Cursor::new(bytes), Path::new(&entry_name)) {
                Ok(info) => (Some(info), false),
                Err(err) => {
                    mml_log::error_type(err);
                    (None, true)
                }
            },
            Err(err) => {
                mml_log::error_type(err);
                (None, true)
            }
        };
        out.push(ModPackageCandidate {
            key,
            disabled: is_disabled_name(&file),
            file,
            origin,
            size,
            mod_info,
            broken,
            source: ModPackageSource::ArchiveEntry {
                archive: archive_path.to_path_buf(),
                entry: entry_name,
            },
        });
    }
    out
}

/// 读一个候选 jar 的原始字节，供导入时落盘
///
/// - `source`: 候选来源
///
/// # 返回值
///
/// jar 的完整字节；来源文件或压缩包条目读取失败返回对应错误
pub fn read_mod_package_bytes(source: &ModPackageSource) -> CoreResult<Vec<u8>> {
    match source {
        ModPackageSource::File(path) => path_helper::read_byte(path),
        ModPackageSource::ArchiveEntry { archive, entry } => {
            BaseArchive::open_readonly(archive)?.read(entry)
        }
    }
}
