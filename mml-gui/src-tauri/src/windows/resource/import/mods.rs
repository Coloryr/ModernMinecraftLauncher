//! 资源管理窗口的模组拖入：先简单扫描列出候选 jar，勾选后再导入
//!
//! 扫描只读基础元数据，不读图标、不扫 class / mixin / ASM，也不展开内置 jar；
//! 拖入可以是单个 jar、文件夹（递归找 jar）或压缩包（包内 jar 条目）。导入沿用拖入文件的
//! 落盘口径，同名冲突仍按 check → overwrite / skip / rename。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        LazyLock,
        Mutex,
    },
};

use mml_game::game_mods::{
    ModItemObj,
    ModObj,
    ModPackageCandidate,
    ModPackageSource,
    is_mod_jar_name,
    read_mod_package_bytes,
    scan_mod_packages,
};
use mml_names::i18_items::error_type::CoreResult;
use mml_sys::path_helper;

use crate::dtos::{ModImportCandidateDto, ResourceDropDto};
use crate::err_keys;

use super::common::{MODE_CHECK, MODE_RENAME, MODE_SKIP, file_name, unique_name};
use crate::windows::resource::{KIND_MODS, dir_of, parse_instance};

/// 一次拖入扫描的候选：记录每个候选键来自哪个磁盘文件或压缩包条目
#[derive(Default)]
struct ScanBatch {
    /// 候选键 → 读取来源
    keys: HashMap<String, ModPackageSource>,
}

/// 最近一次拖入扫描的结果，按实例分开记
///
/// 只记候选的来源，不把 jar 字节留在内存；真正导入时按来源重新读取。
static SCAN_BATCHES: LazyLock<Mutex<HashMap<String, ScanBatch>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 把一个候选条目转成前端显示用的 DTO，简单扫描的数据直接平铺出来
fn candidate_dto(item: &ModPackageCandidate, mods_dir: &Path) -> ModImportCandidateDto {
    let info = best_info(item.mod_info.as_ref());
    let mod_id = info.map(|entry| entry.mod_id.clone()).unwrap_or_default();
    let name = info.map(|entry| entry.name.clone()).unwrap_or_default();
    let conflict = !item.file.is_empty() && mods_dir.join(&item.file).exists();
    ModImportCandidateDto {
        key: item.key.clone(),
        file: item.file.clone(),
        origin: item.origin.clone(),
        size: item.size,
        name,
        mod_id,
        version: info
            .and_then(|entry| entry.version.clone())
            .unwrap_or_default(),
        author: info
            .map(|entry| entry.author.join(", "))
            .unwrap_or_default(),
        loaders: mod_loaders(item.mod_info.as_ref()),
        disabled: item.disabled,
        broken: item.broken,
        conflict,
    }
}

/// 取候选里展示用的那条元数据：优先第一条带 modid 或名字的，全空时返回 None
fn best_info(mod_info: Option<&ModObj>) -> Option<&ModItemObj> {
    let info_list = mod_info.map(|item| item.info.as_slice())?;
    info_list
        .iter()
        .find(|info| !info.mod_id.trim().is_empty() || !info.name.trim().is_empty())
        .or_else(|| info_list.first())
}

/// 候选支持的加载器：按内核声明顺序去重，去掉 `normal`（没说是哪个加载器）
fn mod_loaders(mod_info: Option<&ModObj>) -> Vec<String> {
    let Some(mod_info) = mod_info else {
        return Vec::new();
    };
    let mut list: Vec<(u8, String)> = Vec::new();
    for entry in &mod_info.info {
        let name = entry.loaders.id();
        if name == "normal" {
            continue;
        }
        if list.iter().any(|(_, existing)| existing == name) {
            continue;
        }
        list.push((entry.loaders as u8, name.to_string()));
    }
    list.sort_by_key(|(order, _)| *order);
    list.into_iter().map(|(_, name)| name).collect()
}

/// 记下扫描结果：同一实例的新扫描覆盖旧的，导入时只认最近一次
fn remember(uuid: &str, batch: ScanBatch) {
    SCAN_BATCHES.lock().unwrap().insert(uuid.to_string(), batch);
}

/// 按实例、候选键找回这次扫描的来源
fn find_source(uuid: &str, keys: &[String]) -> Result<Vec<(String, ModPackageSource)>, String> {
    let all = SCAN_BATCHES.lock().unwrap();
    let mut found = Vec::with_capacity(keys.len());
    for key in keys {
        let source = all.get(uuid).and_then(|batch| batch.keys.get(key).cloned());
        match source {
            Some(source) => found.push((key.clone(), source)),
            None => return Err(err_keys::MOD_SCAN_EXPIRED.to_string()),
        }
    }
    Ok(found)
}

/// 扫描拖入内容并组装 DTO 与来源表，纯读操作便于单测
///
/// - `input`: 拖入项路径
/// - `mods_dir`: 当前模组目录，用来预检同名冲突
///
/// # 返回值
///
/// DTO 列表与要记下的来源表；没有候选时来源表为空
fn prepare_scan(
    input: &[PathBuf],
    mods_dir: &Path,
) -> (Vec<ModImportCandidateDto>, HashMap<String, ModPackageSource>) {
    let candidates = scan_mod_packages(input);
    let sources: HashMap<String, ModPackageSource> = candidates
        .iter()
        .map(|item| (item.key.clone(), item.source.clone()))
        .collect();
    let list = candidates
        .iter()
        .map(|item| candidate_dto(item, mods_dir))
        .collect();
    (list, sources)
}

/// 简单扫描拖入的模组包：接受 jar、压缩包（看包内 jar）与文件夹（递归找 jar）
///
/// - `uuid`: 实例 uuid
/// - `paths`: 拖入项的绝对路径
/// - `mods_dir`: 当前模组目录
///
/// # 返回值
///
/// 候选 jar 的简单扫描结果；全都没有可认的 jar 时返回空表
fn scan(uuid: &str, paths: &[String], mods_dir: &Path) -> Vec<ModImportCandidateDto> {
    let input: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let (list, sources) = prepare_scan(&input, mods_dir);
    if !sources.is_empty() {
        remember(uuid, ScanBatch { keys: sources });
    }
    list
}

/// 按候选键把选中的模组读出来落进模组目录
///
/// - `uuid`: 实例 uuid
/// - `keys`: 勾选的候选键
/// - `mode`: 同名冲突处理方式；`check` 只预检
/// - `mods_dir`: 目标模组目录
///
/// # 返回值
///
/// 本次结果：`imported` / `skipped` / `conflicts` 三个名单
fn import_mods(
    uuid: &str,
    keys: &[String],
    mode: &str,
    mods_dir: &Path,
) -> Result<ResourceDropDto, String> {
    let picked = find_source(uuid, keys)?;
    let mut result = ResourceDropDto::default();
    if mode != MODE_CHECK {
        path_helper::create_dir_all(mods_dir).map_err(|err| err.to_string())?;
    }
    for (_, source) in picked {
        let Some(name) = source_file(&source) else {
            continue;
        };
        let exists = mods_dir.join(&name).exists();
        if mode == MODE_CHECK {
            if exists {
                result.conflicts.push(name);
            }
            continue;
        }
        if exists && mode == MODE_SKIP {
            result.skipped.push(name);
            continue;
        }
        let unique = if exists && mode == MODE_RENAME {
            unique_name(mods_dir, &name)
        } else {
            super::common::UniqueName {
                name: name.clone(),
                path: mods_dir.join(&name),
            }
        };
        write_source(&source, &unique.path).map_err(|err| err.to_string())?;
        result.imported.push(unique.name);
    }
    Ok(result)
}

/// 候选的文件名
fn source_file(source: &ModPackageSource) -> Option<String> {
    match source {
        ModPackageSource::File(path) => {
            let name = file_name(path)?;
            is_mod_jar_name(&name).then_some(name)
        }
        ModPackageSource::ArchiveEntry { entry, .. } => {
            let name = entry.rsplit(['/', '\\']).next().unwrap_or(entry).to_string();
            is_mod_jar_name(&name).then_some(name)
        }
    }
}

/// 把候选 jar 写到落点：磁盘文件复制，压缩包条目先读字节再写出
fn write_source(source: &ModPackageSource, target: &Path) -> CoreResult<()> {
    match source {
        ModPackageSource::File(path) => {
            path_helper::copy_file(path, &target.to_path_buf())
        }
        ModPackageSource::ArchiveEntry { .. } => {
            let bytes = read_mod_package_bytes(source)?;
            path_helper::write_bytes(target, &bytes)
        }
    }
}

/// 扫描拖入的模组包（IPC 版）
///
/// - `uuid`: 实例 uuid
/// - `paths`: 拖入项的绝对路径，可以是 jar、文件夹或压缩包
///
/// # 返回值
///
/// 候选 jar 的简单扫描结果，不读图标、不扫 class / mixin / ASM、不展开内置 jar；
/// 没有可认的 jar 时是空表
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_scan_mods(
    uuid: String,
    paths: Vec<String>,
) -> Result<Vec<ModImportCandidateDto>, String> {
    let _op = crate::windows::resource::model::begin_if_open(&uuid);
    let instance = parse_instance(&uuid)?;
    let game = instance.read().unwrap().clone();
    let mods_dir = dir_of(&game, KIND_MODS)?;
    let owner = uuid.clone();
    tauri::async_runtime::spawn_blocking(move || scan(&owner, &paths, &mods_dir))
        .await
        .map_err(|err| err.to_string())
}

/// 导入扫描阶段勾选的模组
///
/// - `uuid`: 实例 uuid
/// - `keys`: 勾选的候选键，来自 `resource_scan_mods` 的结果
/// - `mode`: 同名冲突的处理方式，取值 `check` / `overwrite` / `skip` / `rename`；
///   `check` 只预检不落盘
///
/// # 返回值
///
/// 本次结果：`imported` / `skipped` / `conflicts`；候选已失效时返回 `err.modScanExpired`
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_import_mods(
    uuid: String,
    keys: Vec<String>,
    mode: String,
) -> Result<ResourceDropDto, String> {
    let _op = crate::windows::resource::model::begin_if_open(&uuid);
    let instance = parse_instance(&uuid)?;
    let game = instance.read().unwrap().clone();
    let mods_dir = dir_of(&game, KIND_MODS)?;
    tauri::async_runtime::spawn_blocking(move || import_mods(&uuid, &keys, &mode, &mods_dir))
        .await
        .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    use super::super::common::{MODE_CHECK, MODE_RENAME, MODE_SKIP};
    use crate::err_keys;
    use crate::test_support::{cleanup, ensure_boot, temp_dir};
    use uuid::Uuid;
    use zip::{ZipWriter, write::SimpleFileOptions};

    /// 仓库里带真实基础元数据的模组 jar
    fn fixture_jar() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../mml-core/mml-game/tests/mods/[forge-1.12.2]AllMusic_Client-3.7.4.jar")
    }

    /// 把一个文件夹、压缩包、单独 jar 都放进同一个临时拖入源
    fn make_sources(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let jar_bytes = std::fs::read(fixture_jar()).unwrap();
        let folder = root.join("drop-folder");
        std::fs::create_dir_all(folder.join("nested")).unwrap();
        std::fs::copy(fixture_jar(), folder.join("direct.jar")).unwrap();
        std::fs::copy(fixture_jar(), folder.join("nested/other.jar")).unwrap();
        std::fs::write(folder.join("readme.txt"), b"text").unwrap();

        let archive = root.join("drop.zip");
        let writer = std::fs::File::create(&archive).unwrap();
        let mut zip = ZipWriter::new(writer);
        let options = SimpleFileOptions::default();
        zip.start_file("mods/packed.jar", options).unwrap();
        zip.write_all(&jar_bytes).unwrap();
        zip.start_file("mods/readme.txt", options).unwrap();
        zip.write_all(b"text").unwrap();
        zip.finish().unwrap();

        let single = root.join("single.jar");
        std::fs::write(&single, &jar_bytes).unwrap();
        (folder, archive, single)
    }

    /// 拖入文件夹、压缩包与单个 jar：都只做简单扫描并预检出同名冲突
    #[test]
    fn scan_collects_candidates_and_conflicts() {
        ensure_boot();
        let root = temp_dir("mod-scan");
        let (folder, archive, single) = make_sources(&root);
        let mods_dir = root.join("mods");
        std::fs::create_dir_all(&mods_dir).unwrap();
        std::fs::write(mods_dir.join("single.jar"), b"old").unwrap();
        let uuid = Uuid::new_v4().to_string();

        let list = scan(
            &uuid,
            &[
                folder.display().to_string(),
                archive.display().to_string(),
                single.display().to_string(),
            ],
            &mods_dir,
        );
        let files: Vec<&str> = list.iter().map(|item| item.file.as_str()).collect();
        assert_eq!(
            files,
            ["direct.jar", "other.jar", "packed.jar", "single.jar"]
        );
        assert!(list.iter().all(|item| !item.broken), "真实 jar 应能简单扫描成功");
        let packed = list.iter().find(|item| item.file == "packed.jar").unwrap();
        assert!(packed.mod_id.eq_ignore_ascii_case("allmusic_client"));
        assert!(packed.name.contains("AllMusic"), "{}", packed.name);
        assert!(packed.loaders.iter().any(|name| name == "forge"));
        assert_eq!(packed.origin, "drop.zip/mods/packed.jar");
        // 只有单个 jar 与目标目录里的同名项冲突
        let conflict: Vec<&str> = list
            .iter()
            .filter(|item| item.conflict)
            .map(|item| item.file.as_str())
            .collect();
        assert_eq!(conflict, ["single.jar"]);
        let other = list.iter().find(|item| item.file == "other.jar").unwrap();
        assert_eq!(other.origin, "nested/other.jar");
        cleanup(&[&root]);
    }

    /// 按勾选键导入：check 只报冲突不落盘，overwrite / rename / skip 分别生效
    #[test]
    fn import_selected_mods_respects_conflict_mode() {
        ensure_boot();
        let root = temp_dir("mod-import");
        let (_folder, archive, single) = make_sources(&root);
        let mods_dir = root.join("mods");
        std::fs::create_dir_all(&mods_dir).unwrap();
        std::fs::write(mods_dir.join("single.jar"), b"old").unwrap();
        let uuid = Uuid::new_v4().to_string();

        let list = scan(
            &uuid,
            &[archive.display().to_string(), single.display().to_string()],
            &mods_dir,
        );
        assert_eq!(list.len(), 2);
        let keys: Vec<String> = list.iter().map(|item| item.key.clone()).collect();
        let all = keys.clone();
        let check = import_mods(&uuid, &all, MODE_CHECK, &mods_dir).unwrap();
        assert_eq!(check.conflicts, ["single.jar"]);
        assert!(check.imported.is_empty());
        assert_eq!(std::fs::read(mods_dir.join("single.jar")).unwrap(), b"old");
        assert!(!mods_dir.join("packed.jar").exists(), "预检不落盘");

        // 压缩包里的条目 + 改名：旧文件保留，新文件名带 (1)
        let renamed = import_mods(&uuid, &keys, MODE_RENAME, &mods_dir).unwrap();
        assert!(renamed.imported.contains(&"packed.jar".to_string()));
        assert!(renamed.imported.contains(&"single (1).jar".to_string()));
        assert!(mods_dir.join("packed.jar").exists());
        assert!(mods_dir.join("single (1).jar").exists());
        assert_eq!(std::fs::read(mods_dir.join("single.jar")).unwrap(), b"old");

        // 对已有同名项跳过
        let skip = import_mods(&uuid, &keys, MODE_SKIP, &mods_dir).unwrap();
        assert_eq!(skip.skipped.len(), 2);
        assert!(skip.imported.is_empty());
        cleanup(&[&root]);
    }

    /// 失效的候选键回明确的错误键，而不是静默丢
    #[test]
    fn import_expired_key_reports_error() {
        ensure_boot();
        let root = temp_dir("mod-expired");
        let mods_dir = root.join("mods");
        let err = import_mods(
            &Uuid::new_v4().to_string(),
            &["missing-key".to_string()],
            MODE_CHECK,
            &mods_dir,
        )
        .unwrap_err();
        assert_eq!(err, err_keys::MOD_SCAN_EXPIRED);
        cleanup(&[&root]);
    }
}
