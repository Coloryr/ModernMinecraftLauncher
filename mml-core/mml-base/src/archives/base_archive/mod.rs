//! 压缩包处理核心逻辑
//!
//! 实现压缩/解压的统一入口，根据 [`ArchiveType`] 分派到对应格式的读取器。

use std::path::PathBuf;
use std::sync::Mutex;

use crate::archives::{ArchiveHandle, ArchiveType};

mod add;
mod extract;
mod info;
mod open;
mod util;

/// 走 mmap 并行解压的压缩包大小下限，单位字节
///
/// 更小的包线程调度与逐线程解析中央目录的开销盖过解压本身，顺序解压更快
const ZIP_PARALLEL_MIN_SIZE: u64 = 64 * 1024 * 1024;

/// 并行解压最多开几个工作线程
///
/// 每个线程要在内存里解析一份中央目录，线程数并不是越多越好
const ZIP_PARALLEL_MAX_THREADS: usize = 8;

/// 压缩包条目信息
#[derive(Debug, Clone)]
pub struct ArchiveEntryInfo {
    /// 条目名称，即压缩包内路径
    pub name: String,
    /// 是否为目录条目
    pub is_dir: bool,
    /// 未压缩大小，单位字节；目录条目恒为 `0`
    pub size: u64,
}

/// 统一的压缩包处理器，自动检测格式并提供读写功能
///
/// # 示例
///
/// ```ignore
/// use mml_base::archives::BaseArchive;
///
/// // 打开压缩包，根据后缀自动检测类型
/// let archive = BaseArchive::open("path/to/file.zip").unwrap();
///
/// // 遍历条目
/// for entry in archive.entries() {
///     println!("{} ({} bytes)", entry.name, entry.size);
/// }
///
/// // 提取单个文件
/// archive.extract_file("readme.txt", "output/readme.txt", None).unwrap();
///
/// // 提取全部文件
/// archive.extract_all("output_dir/", None, None, None).unwrap();
/// ```
pub struct BaseArchive {
    /// 压缩包在磁盘上的路径
    pub(super) path: PathBuf,
    /// 打开时按文件名后缀判定出的压缩包格式
    pub(super) archive_type: ArchiveType,
    /// 打开时读取并缓存的条目列表，增删后同步刷新
    pub(super) entries: Vec<ArchiveEntryInfo>,
    /// 已打开的读取句柄，各格式实现见对应读取器
    pub(super) handle: Mutex<Box<dyn ArchiveHandle>>,
}

/// 一条待提取任务，供批量解压的串行与并行路径共用
///
/// 目标路径已在收集阶段由 [`BaseArchive::resolve_output_path`] 解析完毕，
/// 提取时直接落盘，不再参与路径计算。
#[derive(Clone)]
pub(super) struct ExtractTask {
    /// 条目在压缩包内的名称/路径，如 `assets/a.txt`
    pub(super) name: String,
    /// 条目解包后写入的目标磁盘路径，已含重命名与非法字符处理结果
    pub(super) output_path: PathBuf,
}

#[cfg(test)]
mod tests {
    use std::fs;

    use uuid::Uuid;

    use crate::archives::base_archive::util::replace_archive;
    use crate::archives::{ArchiveType, base_archive::BaseArchive};

    #[test]
    fn replacement_failure_keeps_original() {
        let root = mml_testutil::temp_path(format!("archive_replace_{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let original = root.join("original.tar.gz");
        fs::write(&original, b"original").unwrap();
        assert!(replace_archive(&root.join("missing.tmp"), &original).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"original");
        let replacement = root.join("replacement.tmp");
        fs::write(&replacement, b"replacement").unwrap();
        replace_archive(&replacement, &original).unwrap();
        assert_eq!(fs::read(&original).unwrap(), b"replacement");
        assert!(!replacement.exists());
    }

    #[test]
    fn created_archive_opens_by_type_even_with_temp_file_name() {
        let root = mml_testutil::temp_path(format!("archive_part_{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        // 导出写的是 xxx.part：扩展名认不出格式，仍要能按 zip 继续写
        let path = root.join("pack.zip.1234.part");
        let mut archive = BaseArchive::create_empty(ArchiveType::Zip, &path).unwrap();
        archive.add_data("manifest.json", b"{}").unwrap();
        assert_eq!(archive.entries().len(), 1);
        drop(archive);
        let reopened = BaseArchive::open_readonly_as(&path, ArchiveType::Zip).unwrap();
        assert_eq!(reopened.entries().len(), 1);
        fs::remove_dir_all(&root).unwrap();
    }
}
