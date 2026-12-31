//! 把外部文件／目录整体拷进实例
//!
//! 支持目录与压缩包，冲突按公共口径改名或跳过。

use std::path::{Path, PathBuf};

use mml_game::GameInstance;
use mml_sys::path_helper;

use crate::dtos::ResourceDropDto;
use crate::err_keys;

use super::common::{MODE_CHECK, MODE_RENAME, MODE_SKIP, file_name, unique_name};
use super::saves::import_saves;
use crate::windows::resource::{
    KIND_DATAPACKS, KIND_RESOURCEPACKS, KIND_SAVES, KIND_SHADERPACKS, datapack_dir, dir_of,
    parse_instance,
};

/// 可以直接把整个文件夹拖进来的分类：资源包、光影包、数据包与存档本身就是目录形态的资源
fn accepts_directory(kind: &str) -> bool {
    matches!(
        kind,
        KIND_SAVES | KIND_DATAPACKS | KIND_RESOURCEPACKS | KIND_SHADERPACKS
    )
}

/// 导入实现，同步执行，在阻塞线程里跑
///
/// - `instance`: 实例句柄
/// - `kind`: 分类
/// - `paths`: 拖入项的绝对路径
/// - `mode`: 同名冲突的处理方式
/// - `parent`: 数据包页的存档目录名
///
/// # 返回值
///
/// 与 [`resource_import_files`] 同一份结果；没有可用文件时返回 `err.dropNoFile`
pub(super) fn import(
    instance: GameInstance,
    kind: &str,
    paths: &[String],
    mode: &str,
    parent: Option<String>,
) -> Result<ResourceDropDto, String> {
    // 资源包 / 光影包 / 数据包 / 存档可按目录导入；其余分类仍只认文件，后端也兜底过滤
    let files: Vec<PathBuf> = paths
        .iter()
        .map(PathBuf::from)
        .filter(|item| item.is_file() || (accepts_directory(kind) && item.is_dir()))
        .collect();
    if files.is_empty() {
        return Err(String::from(err_keys::DROP_NO_FILE));
    }

    // 取一份设置快照后**立刻放锁**，与 mod.rs 的 block_on_instance 同一口径
    let game = instance.read().unwrap().clone();
    match kind {
        KIND_SAVES => import_saves(&game, &files, mode),
        // 数据包挂在某个存档下：落点要配合 parent 这个存档目录名，没传就报错
        KIND_DATAPACKS => {
            let dir = datapack_dir(&game, parent.as_deref().unwrap_or_default())?;
            copy_into(&dir, &files, mode)
        }
        // 其余分类按目录名取，不认识的在 dir_of 里报错
        _ => {
            let dir = dir_of(&game, kind)?;
            copy_into(&dir, &files, mode)
        }
    }
}

/// 把文件复制进指定目录，与实例无关，便于单测
///
/// - `dir`: 目标目录，不存在时会创建
/// - `files`: 待复制的文件路径
/// - `mode`: 同名冲突的处理方式
///
/// # 返回值
///
/// 本次结果：`imported` / `skipped` / `conflicts` 三个名单
///
/// 文件按文件名复制，目录整棵复制：调用方已经按分类筛过能收目录的才传进来。
pub(super) fn copy_into(
    dir: &Path,
    files: &[PathBuf],
    mode: &str,
) -> Result<ResourceDropDto, String> {
    let mut result = ResourceDropDto::default();
    if mode != MODE_CHECK {
        path_helper::create_dir_all(dir).map_err(|err| err.to_string())?;
    }

    for file in files.iter().filter(|item| item.is_file() || item.is_dir()) {
        let is_dir = file.is_dir();
        let Some(name) = file_name(file) else {
            continue;
        };
        let target = dir.join(&name);
        let exists = target.exists();
        if mode == MODE_CHECK {
            if exists {
                result.conflicts.push(name);
            }
            continue;
        }
        if exists {
            match mode {
                MODE_SKIP => {
                    result.skipped.push(name);
                    continue;
                }
                MODE_RENAME => {
                    let unique = unique_name(dir, &name);
                    copy_item(file, &unique.path, is_dir)?;
                    result.imported.push(unique.name);
                    continue;
                }
                // 剩下的都直接覆盖：目录或目标类型变了时先移走旧项，免得把旧文件混进新目录
                _ => {
                    if is_dir || target.is_dir() {
                        path_helper::move_to_trash(&target).map_err(|err| err.to_string())?;
                    }
                }
            }
        }
        copy_item(file, &target, is_dir)?;
        result.imported.push(name);
    }
    Ok(result)
}

/// 按来源类型复制一个文件或整个目录
fn copy_item(file: &Path, target: &Path, is_dir: bool) -> Result<(), String> {
    if is_dir {
        path_helper::copy_dir(file, target).map_err(|err| err.to_string())
    } else {
        path_helper::copy_file(file, target).map_err(|err| err.to_string())
    }
}

/// 拖拽导入：把拖入的文件放进当前分类对应的目录
///
/// - `uuid`: 实例 uuid
/// - `kind`: 分类，与窗口左侧分类对应的后端 kind 串一致，如 `shaders` 页传 `shaderpacks`
/// - `paths`: 拖入项的绝对路径，目录会被跳过
/// - `mode`: 同名冲突的处理方式，取值 `check` / `overwrite` / `skip` / `rename`；
///   `check` 只预检不落盘
/// - `parent`: 只有数据包那一页要传，即存档目录名，落点 `saves/<parent>/datapacks`
///
/// # 返回值
///
/// 本次结果：`imported` / `skipped` / `conflicts` 三个名单，`check` 模式下只有
/// `conflicts`；拖入项全是目录时返回 `err.dropNoFile`
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_import_files(
    uuid: String,
    kind: String,
    paths: Vec<String>,
    mode: String,
    parent: Option<String>,
) -> Result<ResourceDropDto, String> {
    // 读的过程中删实例会被拦住，见 resource::instance_busy
    let _op = crate::windows::resource::model::begin_if_open(&uuid);
    let instance = parse_instance(&uuid)?;
    // 复制 / 解压都是磁盘活：放阻塞线程，别占住主线程，与 add_import_* 同一条路子
    tauri::async_runtime::spawn_blocking(move || import(instance, &kind, &paths, &mode, parent))
        .await
        .map_err(|err| err.to_string())?
}
