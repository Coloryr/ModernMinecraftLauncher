//! 整合包装完后的重复模组清理
//!
//! 整合包偶尔会自相矛盾：清单里列着一份模组，`overrides/` 里又放了一份同项目的新版本
//! （ATM10 的 cc-tweaked 就是这样）。两份都落进 `mods/` 之后游戏会同时加载它们，
//! 所以装完按 modid 去重，只留版本高的那份。

use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::PathBuf;

use mml_base::range_checker::compare_versions;
use mml_names::i18_items::error_type::CoreResult;
use mml_names::names;

use crate::GameInstance;
use crate::resource::game_mods::{ModObj, mods_duplicate_test};

/// 同一个 modid 有多份文件时删掉版本低的那几份
///
/// 判定与界面的「modid 重复」提示同一套（见 `mods_duplicate_test`）：只看启用的顶层文件。
/// 组里有一条没写版本、或者最大版本有两份并列，就整组不动 —— 宁可留着也不误删。
///
/// - `game`: 刚装完整合包的实例
///
/// # 返回值
///
/// 扫描失败返回错误；单个文件删不掉只记日志，不影响其余
pub async fn dedupe_pack_mods(game: &GameInstance) -> CoreResult<()> {
    let snapshot = { game.read().unwrap().clone() };
    let mods = snapshot.read_mod(false, None).await;
    let groups = mods_duplicate_test(&mods);
    if groups.is_empty() {
        return Ok(());
    }
    let dir = { game.read().unwrap().get_mods_path() };

    let mut removed: Vec<PathBuf> = Vec::new();
    for group in groups {
        // 版本号缺一个就没法比新旧，整组留着
        if group.files.iter().any(|file| file.version.trim().is_empty()) {
            continue;
        }
        let mut keep = &group.files[0];
        for file in &group.files[1..] {
            if compare_versions(&file.version, &keep.version) == Ordering::Greater {
                keep = file;
            }
        }
        // 最大的那份也必须唯一：两份并列时不知道该留谁
        let ties = group
            .files
            .iter()
            .filter(|file| compare_versions(&file.version, &keep.version) == Ordering::Equal)
            .count();
        if ties != 1 {
            continue;
        }
        for file in &group.files {
            if file.file == keep.file {
                continue;
            }
            let path = dir.join(&file.file);
            let obj = ModObj {
                file: path.clone(),
                ..Default::default()
            };
            match obj.delete() {
                Ok(()) => removed.push(path),
                Err(err) => mml_log::error_type(err),
            }
        }
    }
    if removed.is_empty() {
        return Ok(());
    }

    // 在线信息里指向被删文件的条目一并摘掉，否则更新检查还会按旧文件去比
    {
        let game_read = game.read().unwrap();
        let names: HashSet<String> = removed
            .iter()
            .filter_map(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
            })
            .collect();
        let mut online = game_read.read_online_info();
        let before = online.len();
        online.retain(|_, info| !names.contains(&info.file));
        if online.len() != before {
            game_read.save_online_info(&online);
        }
    }

    // 资源映射记录：留着的话下次启动的补链检查会按旧路径把文件补回来
    if mml_link::is_enabled() {
        let (uuid, base) = {
            let game_read = game.read().unwrap();
            (game_read.uuid, game_read.get_base_path())
        };
        for path in &removed {
            let mut target = path.clone();
            let text = target.to_string_lossy().to_string();
            for ext in [names::DISABLE_DOT_EXT, names::DISABLED_DOT_EXT] {
                if let Some(stripped) = text.strip_suffix(ext) {
                    target = PathBuf::from(stripped);
                    break;
                }
            }
            mml_link::remove_link(uuid, &base, &target);
        }
    }

    Ok(())
}
