//! 兼容模式实例迁回正常模式
//!
//! 兼容模式下实例的游戏数据留在外部 `.minecraft` 里（`GameDir` 指向它）。这里把它们
//! 搬回实例目录自己的 `.minecraft`，再清掉 `GameDir` 并关闭兼容开关，之后就是普通实例。

use std::path::{Path, PathBuf};

use tauri::AppHandle;

use mml_names::names;

use crate::dtos::CompatMigrateDto;

use super::import::{copy_game_data, wait_core_ready};

/// 把兼容模式下的实例全部迁回正常模式
///
/// 逐个实例：把外部游戏目录里的游戏数据复制进实例目录的 `.minecraft`（同名文件覆盖），
/// 再把 `GameDir` 清空；全部搬完才关掉兼容开关，中途失败不会留下半套配置。
///
/// - `app`: 应用句柄，用于发复制进度
///
/// # 返回值
///
/// 迁移统计；核心未就绪返回错误文案
pub(super) fn migrate_all(app: &AppHandle) -> Result<CompatMigrateDto, String> {
    wait_core_ready()?;

    let mut report = CompatMigrateDto::default();
    // 迁移后实例回到正常模式：目录在运行目录的 `minecraft/instances/<dir>`，
    // 不能再用兼容模式那份 `.minecraft/versions/<dir>`
    let normal_instances = mml_base::get_base_dir()
        .join(names::MINECRAFT_DIR)
        .join(names::INSTANCE_DIR);
    for game in mml_game::get_instances() {
        let (name, dir, external, src_base) = {
            let inst = game.read().unwrap();
            let Some(external) = inst.game_dir.clone() else {
                continue;
            };
            (
                inst.name.clone(),
                inst.dir.clone(),
                PathBuf::from(external),
                inst.get_base_path(),
            )
        };
        if !external.is_dir() {
            // 只记实例名与路径，给人看的说明由界面按数量给（见 `compatMode.failed`）
            report.failed.push(format!("{name}: {}", external.display()));
            continue;
        }

        let dest_base = normal_instances.join(&dir);
        let entries = game_entries(&external);
        match copy_game_data(app, &external, &entries, &dest_base.join(names::GAME_DIR)) {
            Ok((files, failed)) => {
                report.files += files;
                report
                    .failed
                    .extend(failed.into_iter().map(|item| format!("{name}/{item}")));
            }
            Err(err) => {
                report.failed.push(format!("{name}/{err}"));
                continue;
            }
        }

        // 实例目录里的其它文件（gui_setting.json、backup 等）一并搬过去；game.json 最后重写
        copy_instance_files(&src_base, &dest_base, &name, &mut report);

        let mut inst = game.write().unwrap();
        inst.game_dir = None;
        let file = dest_base.join(names::GAME_FILE);
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(err) = mml_base::serialize_tools::json_to_file(&*inst, &file) {
            report.failed.push(format!("{name}/{err}"));
            continue;
        }
        drop(inst);
        // 版本目录里的 MML 配置搬走后删掉，别留在 .minecraft/versions 里当垃圾
        let _ = std::fs::remove_file(src_base.join(names::GAME_FILE));
        let _ = std::fs::remove_file(src_base.join(names::GUI_SETTING_FILE));
        report.moved += 1;
    }    if report.moved > 0 {
        crate::windows::main::emit_instance_change(app, "edit");
    }

    Ok(report)
}

/// 外部游戏目录里要搬的条目
///
/// `.minecraft` 根目录按官方启动器的布局挑顶层游戏数据（`versions` / `libraries` /
/// `assets` 这些启动器自己的东西不搬）；版本目录（HMCL / PCL 的版本隔离）则整份搬，
/// 只排掉它自己的版本 json 与 jar。
///
/// - `external`: 实例当前的 `GameDir`
///
/// # 返回值
///
/// 要复制的条目绝对路径
fn game_entries(external: &Path) -> Vec<PathBuf> {
    if external.join(names::VERSION_DIR).is_dir() {
        return mml_legacy::game_entries(external);
    }
    let id = external
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    mml_legacy::version_entries(external, &id)
}

/// 把实例目录里除 `game.json` 之外的文件复制到新位置
///
/// - `src`: 兼容模式下的实例目录（`.minecraft/versions/<id>`）
/// - `dest`: 正常模式的实例目录
/// - `name`: 实例名，失败条目带上它方便定位
/// - `report`: 迁移统计，失败条目写进 `failed`
fn copy_instance_files(src: &Path, dest: &Path, name: &str, report: &mut CompatMigrateDto) {
    let Ok(reader) = std::fs::read_dir(src) else {
        return;
    };
    for entry in reader.flatten() {
        let file_name = entry.file_name();
        if file_name == names::GAME_FILE {
            continue;
        }
        let from = entry.path();
        let to = dest.join(&file_name);
        let copied = if from.is_dir() {
            copy_dir(&from, &to)
        } else {
            std::fs::create_dir_all(dest).and_then(|()| std::fs::copy(&from, &to).map(|_| ()))
        };
        if copied.is_err() {
            report.failed.push(format!("{name}/{}", file_name.to_string_lossy()));
        }
    }
}

/// 递归复制目录，已存在的文件跳过（游戏数据那边已经搬过的不要重复覆盖）
///
/// - `from`: 源目录
/// - `to`: 目标目录
///
/// # 返回值
///
/// 复制失败返回对应 IO 错误
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)?.flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if !target.exists() {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
