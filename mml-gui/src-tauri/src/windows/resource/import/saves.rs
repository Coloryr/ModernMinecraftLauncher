//! 存档目录的导入
//!
//! 存档按「一个目录一个存档」搬，落点由存档名决定。

use std::path::PathBuf;

use mml_game::launcher::instance_setting_obj::InstanceSettingObj;
use mml_sys::path_helper;

use crate::dtos::ResourceDropDto;

use super::common::{MODE_CHECK, MODE_RENAME, MODE_SKIP, save_dir_name, unique_name};

/// 存档导入：压缩包解压成一个存档目录，口径与内核 `import_save` 一致
///
/// - `game`: 实例设置本体
/// - `files`: 待导入的存档压缩包或存档文件夹
/// - `mode`: 同名冲突的处理方式
///
/// # 返回值
///
/// 本次结果：`imported` / `skipped` / `conflicts` 三个名单
///
/// 目录名由压缩包内结构决定，`import_save` 不接受指定名字，所以「重命名」在这里是**把已存在的存档目录先挪成 ` (1)`** 再把新存档解压到原名：老的没丢、新的用原名。
pub(super) fn import_saves(
    game: &InstanceSettingObj,
    files: &[PathBuf],
    mode: &str,
) -> Result<ResourceDropDto, String> {
    let dir = game.get_saves_path();
    let mut result = ResourceDropDto::default();

    for file in files {
        let is_dir = file.is_dir();
        let name = if is_dir {
            file.file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            save_dir_name(file)
        };
        if name.is_empty() {
            continue;
        }
        let target = dir.join(&name);
        if mode == MODE_CHECK {
            if target.exists() {
                result.conflicts.push(name);
            }
            continue;
        }
        if target.exists() {
            match mode {
                MODE_SKIP => {
                    result.skipped.push(name);
                    continue;
                }
                MODE_RENAME => {
                    let unique = unique_name(&dir, &name);
                    std::fs::rename(&target, &unique.path).map_err(|err| err.to_string())?;
                }
                _ => {}
            }
        }
        if is_dir {
            // 存档文件夹按「一个目录一个存档」整棵复制：覆盖时先移走旧存档目录，深处文件不混在一起
            if target.exists() {
                path_helper::move_to_trash(&target).map_err(|err| err.to_string())?;
            }
            path_helper::copy_dir(file.as_path(), target.as_path()).map_err(|err| err.to_string())?;
        } else {
            game.import_save(file).map_err(|err| err.to_string())?;
        }
        result.imported.push(name);
    }
    Ok(result)
}
