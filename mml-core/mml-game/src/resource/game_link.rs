//! 资源映射：下载前接入公共目录，启动前检查并修复硬链接

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use mml_base::file_item::{FileHash, FileItemObj, LaterRun};
use mml_link::LinkPlan;
use mml_link::info::ResourceType;
use mml_names::{
    i18_items::error_type::{CoreResult, ErrorType},
    names,
};
use tokio_util::sync::CancellationToken;

use crate::{
    GameInstance,
    launcher::{ModPackType, file_online_info_obj::OnlineInfoObj},
};

/// 实例是不是服务器实例
///
/// 服务器实例的文件直接落在实例目录，不进 mml-link 的公共目录，也不建映射记录。
///
/// - `game`: 实例句柄
///
/// # 返回值
///
/// `ModPackType::ServerPack` 时为 true
pub fn is_server_pack(game: &GameInstance) -> bool {
    game.read()
        .map(|obj| obj.modpack_type == ModPackType::ServerPack)
        .unwrap_or(false)
}

/// 解析在线信息对应的实例内路径与资源类型
///
/// - `game_path`: 实例的 .minecraft 目录
/// - `mods`: 实例 mods 目录
/// - `resourcepacks`: 实例 resourcepacks 目录
/// - `info`: 在线信息
///
/// # 返回值
///
/// 只处理 mods / resourcepacks；其它路径返回 None
fn target_of(
    game_path: &Path,
    mods: &Path,
    resourcepacks: &Path,
    info: &OnlineInfoObj,
) -> Option<(ResourceType, PathBuf)> {
    if info.file.is_empty() || info.path.is_empty() {
        return None;
    }

    let path = Path::new(&info.path);
    let dir = if path.is_absolute() {
        path.to_path_buf()
    } else {
        game_path.join(path)
    };
    let target = dir.join(&info.file);
    let resource = if target.starts_with(mods) {
        ResourceType::Mod
    } else if target.starts_with(resourcepacks) {
        ResourceType::ResourcePack
    } else {
        return None;
    };

    Some((resource, target))
}

/// 实例里是否有该文件的禁用副本
///
/// - `target`: 正常文件名路径
///
/// # 返回值
///
/// 存在 .disable 或 .disabled 后缀时返回 true
fn disabled_exists(target: &Path) -> bool {
    [names::DISABLE_DOT_EXT, names::DISABLED_DOT_EXT]
        .iter()
        .any(|ext| {
            let path = format!("{}{}", target.to_string_lossy(), ext);
            Path::new(&path).is_file()
        })
}

/// 删除实例内文件后清掉对应映射记录
///
/// 整合包升级移除文件时调用，避免启动检查按旧记录把文件重新链回来。
///
/// - `game`: 实例句柄
/// - `target`: 已删除的实例内文件
pub(crate) fn forget_link(game: &GameInstance, target: &Path) {
    let (uuid, base) = {
        let game = game.read().unwrap();
        (game.uuid, game.get_base_path())
    };
    mml_link::remove_link(uuid, &base, target);
}

/// 把一批模组下载项改到公共目录，并返回下载后要补链的计划
///
/// 公共目录已有同一份文件时直接链接并把这些项从下载列表移除；没有时只改下载目标，
/// 下载完由 finish_downloads 补链。服务器实例与资源映射关闭时不改下载列表。
///
/// - `game`: 实例句柄
/// - `items`: 下载列表，会被原地修改
///
/// # 返回值
///
/// 需要下载完成后补链的计划
pub(crate) fn prepare_downloads(
    game: &GameInstance,
    items: &mut Vec<FileItemObj>,
) -> Vec<LinkPlan> {
    // 服务器实例的下载直接落实例目录，不接入公共目录
    if is_server_pack(game) || !mml_link::is_enabled() {
        return Vec::new();
    }

    let (uuid, base, game_path, mods, resourcepacks, online) = {
        let game = game.read().unwrap();
        (
            game.uuid,
            game.get_base_path(),
            game.get_game_path(),
            game.get_mods_path(),
            game.get_resourcepacks_path(),
            game.read_online_info(),
        )
    };

    let mut by_target: HashMap<PathBuf, (ResourceType, OnlineInfoObj)> = HashMap::new();
    for info in online.values() {
        if let Some((resource, target)) = target_of(&game_path, &mods, &resourcepacks, info) {
            by_target.insert(target, (resource, info.clone()));
        }
    }

    let mut plans = Vec::new();
    let mut kept = Vec::with_capacity(items.len());
    for mut item in items.drain(..) {
        let target = item.file.clone();
        let Some((resource, info)) = by_target.get(&target).cloned() else {
            kept.push(item);
            continue;
        };
        let hash = item
            .hash
            .get_sha1()
            .filter(|hash| !hash.is_empty())
            .unwrap_or_else(|| info.sha1.clone());
        if hash.is_empty() {
            kept.push(item);
            continue;
        }

        match mml_link::plan_download(
            resource,
            uuid,
            &base,
            &target,
            &info.modid,
            &info.fileid,
            &info.name,
            &hash,
            &info.url,
            true,
        ) {
            Some(plan) => {
                item.file = plan.source.clone();
                plans.push(plan);
                kept.push(item);
            }
            // 公共目录已有并链接好，这项不用再下
            None => {
                if !target.exists() {
                    kept.push(item);
                }
            }
        }
    }
    *items = kept;
    plans
}

/// 补完一批下载计划的硬链接
///
/// 下载成功就直接链接；下载失败但实例里已有同哈希文件时，把它复制回公共目录再链接。
///
/// - `plans`: prepare_downloads 返回的计划
pub(crate) fn finish_downloads(plans: Vec<LinkPlan>) {
    for plan in plans {
        let result = if plan.source.is_file() {
            mml_link::finish_plan(&plan)
        } else {
            mml_link::adopt_existing(&plan)
        };
        if let Err(err) = result {
            mml_log::error_type(err);
        }
    }
    // 一批下载补链完统一落盘，别每条索引记录都 fsync
    mml_link::flush_pending();
}

/// 单个实例的批量映射结果
#[derive(Clone, Copy, Debug, Default)]
pub struct MapResourceCount {
    /// 映射成功的文件数
    pub mapped: u32,
    /// 映射失败的文件数
    pub failed: u32,
    /// 没有实例文件、禁用或缺少哈希而跳过的文件数
    pub skipped: u32,
}

/// 统计一个实例里可处理的在线资源条目数
///
/// 与 map_instance_resources_with 的遍历口径一致，供批量处理进度条使用。
/// 服务器实例与资源映射关闭时返回 0。
///
/// - `game`: 实例句柄
///
/// # 返回值
///
/// 该实例里能被 target_of 定位到的条目数
pub fn count_instance_resources(game: &GameInstance) -> u32 {
    if is_server_pack(game) || !mml_link::is_enabled() {
        return 0;
    }

    let (game_path, mods, resourcepacks, online) = {
        let game = game.read().unwrap();
        (
            game.get_game_path(),
            game.get_mods_path(),
            game.get_resourcepacks_path(),
            game.read_online_info(),
        )
    };

    online
        .values()
        .filter(|info| target_of(&game_path, &mods, &resourcepacks, info).is_some())
        .count() as u32
}

/// 把一个实例里所有带在线信息的模组 / 资源包搬进公共目录并补硬链接
///
/// 只处理实例里实际存在的文件；禁用文件、缺少 SHA1 的条目跳过。
/// 服务器实例与资源映射关闭时返回空计数。
///
/// - `game`: 实例句柄
///
/// # 返回值
///
/// 见 MapResourceCount
pub fn map_instance_resources(game: &GameInstance) -> MapResourceCount {
    map_instance_resources_with(game, |_| {})
}

/// 带逐条回调的实例批量映射
///
/// 服务器实例与资源映射关闭时不调用回调，返回空计数。
///
/// - `game`: 实例句柄
/// - `on_item`: 每处理完一个在线资源条目调用一次，供批量命令刷新进度并写日志
///
/// # 返回值
///
/// 见 MapResourceCount
pub fn map_instance_resources_with<F>(game: &GameInstance, mut on_item: F) -> MapResourceCount
where
    F: FnMut(&OnlineInfoObj),
{
    if is_server_pack(game) || !mml_link::is_enabled() {
        return MapResourceCount::default();
    }

    let (uuid, base, game_path, mods, resourcepacks, online) = {
        let game = game.read().unwrap();
        (
            game.uuid,
            game.get_base_path(),
            game.get_game_path(),
            game.get_mods_path(),
            game.get_resourcepacks_path(),
            game.read_online_info(),
        )
    };

    // 已经映射过的文件不用再跑一遍：以前每条都要重算整份 SHA1，40G 的实例重开一次
    // 就是几分钟。实例里的 link_info.json 就记着哪些文件已经链好了
    let linked: HashSet<String> = mml_link::get_instance_link_data(uuid, &base)
        .into_iter()
        .filter(|item| item.is_link)
        .map(|item| item.path.replace('\\', "/"))
        .collect();

    let mut count = MapResourceCount::default();
    for info in online.values() {
        let Some((resource, target)) = target_of(&game_path, &mods, &resourcepacks, info) else {
            continue;
        };
        let relative = target
            .strip_prefix(&base)
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .ok();
        if relative.as_ref().is_some_and(|path| linked.contains(path)) {
            // 中断后重开接着处理：这一条不用再验哈希，直接算过
            count.skipped += 1;
            on_item(info);
            continue;
        }
        if !target.is_file() || disabled_exists(&target) || info.sha1.is_empty() {
            count.skipped += 1;
            on_item(info);
            continue;
        }
        match mml_link::map_existing(
            resource,
            uuid,
            &base,
            &target,
            &info.modid,
            &info.fileid,
            &info.name,
            &info.sha1,
            &info.url,
        ) {
            Ok(()) => count.mapped += 1,
            Err(err) => {
                mml_log::error_type(err);
                count.failed += 1;
            }
        }
        on_item(info);
    }

    // 一个实例处理完把绑定的索引 / 映射记录落一次盘
    mml_link::flush_pending();
    count
}

#[cfg(test)]
mod tests {
    //! 服务器实例不接入 mml-link
    //!
    //! 服务器实例的文件直接落在实例目录，不建公共目录硬链接、不写映射记录。
    //! 这里用真实例句柄覆盖四个入口，并对照普通实例确认开关只对服务器实例生效。
    use std::{
        collections::HashMap,
        sync::{Arc, RwLock},
    };

    use mml_base::file_item::{FileHash, FileItemObj, LaterRun};
    use tokio_util::sync::CancellationToken;
    use uuid::Uuid;

    use super::*;
    use crate::launcher::instance_setting_obj::InstanceSettingObj;
    use crate::test_support::boot;

    /// 起单例并把实例路径指到测试运行目录
    fn boot_paths() {
        let run = boot();
        crate::launcher_path::init(&run).expect("实例路径初始化失败");
    }

    /// 造一个带在线信息的实例：mods 里一个文件，外加一条在线记录
    ///
    /// - `kind`: 实例类型
    ///
    /// # 返回值
    ///
    /// 已落盘的实例句柄
    fn make_instance(kind: ModPackType) -> GameInstance {
        let dir = format!("link-test-{}", Uuid::new_v4().simple());
        let game: GameInstance = Arc::new(RwLock::new(InstanceSettingObj {
            uuid: Uuid::new_v4(),
            name: dir.clone(),
            dir,
            version: "1.21.1".to_string(),
            modpack_type: kind,
            ..Default::default()
        }));
        let game_path = game.read().unwrap().get_game_path();
        std::fs::create_dir_all(game_path.join("mods")).unwrap();
        std::fs::write(game_path.join("mods").join("tiny.jar"), b"jar").unwrap();

        let mut info = HashMap::new();
        info.insert(
            "tiny".to_string(),
            OnlineInfoObj {
                path: "mods".to_string(),
                name: "Tiny".to_string(),
                file: "tiny.jar".to_string(),
                sha1: "0123456789abcdef0123456789abcdef01234567".to_string(),
                url: "https://example.invalid/tiny.jar".to_string(),
                modid: "111".to_string(),
                fileid: "222".to_string(),
            },
        );
        game.read().unwrap().save_online_info_sync(&info).unwrap();
        game
    }

    /// 服务器实例：四个入口都不碰 mml-link
    #[test]
    fn server_pack_skips_link_mapping() {
        boot_paths();
        mml_link::set_enabled(true);
        let game = make_instance(ModPackType::ServerPack);
        assert!(is_server_pack(&game));

        assert_eq!(
            count_instance_resources(&game),
            0,
            "服务器实例没有可映射的资源"
        );
        let count = map_instance_resources(&game);
        assert_eq!(
            (count.mapped, count.failed, count.skipped),
            (0, 0, 0),
            "服务器实例不该执行批量映射"
        );

        let target = game.read().unwrap().get_mods_path().join("tiny.jar");
        let mut items = vec![FileItemObj {
            name: "Tiny".to_string(),
            file: target.clone(),
            url: String::new(),
            hash: FileHash::None,
            later: LaterRun::None,
        }];
        assert!(
            prepare_downloads(&game, &mut items).is_empty(),
            "不该生成补链计划"
        );
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].file, target,
            "服务器实例的下载目标不该被改到公共目录"
        );

        let base = game.read().unwrap().get_base_path();
        assert!(
            !base.join(mml_names::names::LINK_INFO_FILE).exists(),
            "服务器实例不该写出 link_info.json"
        );
    }

    /// 服务器实例：启动前的补链检查直接跳过
    #[tokio::test]
    async fn server_pack_skips_link_check() {
        boot_paths();
        mml_link::set_enabled(true);
        let game = make_instance(ModPackType::ServerPack);
        check_instance_links(&game, CancellationToken::new())
            .await
            .expect("服务器实例的补链检查应当直接返回");

        let base = game.read().unwrap().get_base_path();
        assert!(
            !base.join(mml_names::names::LINK_INFO_FILE).exists(),
            "启动前的补链检查不该给服务器实例写记录"
        );
    }

    /// 普通实例保持原行为：开启映射后照样统计可处理资源
    #[test]
    fn normal_instance_still_counts_resources() {
        boot_paths();
        mml_link::set_enabled(true);
        let game = make_instance(ModPackType::None);
        assert!(!is_server_pack(&game));
        assert_eq!(
            count_instance_resources(&game),
            1,
            "普通实例仍按在线信息统计，开关只对服务器实例生效"
        );
    }
}

/// 启动前检查实例资源的硬链接
///
/// 在线信息里的模组 / 资源包逐个检查：公共目录有文件就补链接，没有就按记录的下载地址
/// 重新下载；下载失败时若实例里已有同哈希文件，复制回公共目录兜底。
/// 服务器实例与资源映射关闭时直接返回成功。
///
/// - `game`: 实例句柄
/// - `cancel`: 启动取消令牌
///
/// # 返回值
///
/// 取消返回 TaskCancel；缺失文件无法下载且实例里也没有时返回 DownloadFileFail
pub async fn check_instance_links(
    game: &GameInstance,
    cancel: CancellationToken,
) -> CoreResult<()> {
    // 服务器实例不补链、不修复，启动时也不去碰公共目录
    if is_server_pack(game) || !mml_link::is_enabled() {
        return Ok(());
    }

    let (uuid, base, game_path, mods, resourcepacks, online) = {
        let game = game.read().unwrap();
        (
            game.uuid,
            game.get_base_path(),
            game.get_game_path(),
            game.get_mods_path(),
            game.get_resourcepacks_path(),
            game.read_online_info(),
        )
    };

    let links = mml_link::get_instance_link_data(uuid, &base);
    let mut by_target: HashMap<PathBuf, OnlineInfoObj> = HashMap::new();
    for info in online.values() {
        if let Some((_, target)) = target_of(&game_path, &mods, &resourcepacks, info) {
            by_target.insert(target, info.clone());
        }
    }

    // 启动前只修复**已经映射过**的条目：没映射过的文件留给设置里「处理现有实例」，
    // 那是用户明确点的动作，不能变成每次启动都自动搬一遍整个实例
    let mut plans = Vec::new();
    let mut items = Vec::new();
    let mut failed = false;
    for link in links {
        if cancel.is_cancelled() {
            return Err(ErrorType::TaskCancel);
        }
        if link.path.is_empty() {
            continue;
        }
        let target = base.join(&link.path);
        let resource = if target.starts_with(&mods) {
            ResourceType::Mod
        } else if target.starts_with(&resourcepacks) {
            ResourceType::ResourcePack
        } else {
            continue;
        };
        if !target.is_file() && disabled_exists(&target) {
            continue;
        }

        // 在线信息按项目 ID 找；项目号变了就按实例内路径兜底，再不行查公共索引
        let meta = if let Some(info) = online
            .get(&link.pid)
            .cloned()
            .or_else(|| by_target.get(&target).cloned())
        {
            (
                link.pid.clone(),
                info.fileid.clone(),
                info.name.clone(),
                info.sha1.clone(),
                info.url.clone(),
            )
        } else if let Some(info) = mml_link::get_download_info(resource, &link.pid) {
            (
                info.pid.clone(),
                link.fid.clone(),
                info.name,
                info.hash,
                info.url,
            )
        } else {
            continue;
        };
        let (pid, fid, name, hash, url) = meta;
        if hash.is_empty() {
            continue;
        }

        let Some(plan) = mml_link::plan_download(
            resource, uuid, &base, &target, &pid, &fid, &name, &hash, &url, false,
        ) else {
            if !target.is_file() {
                failed = true;
            }
            continue;
        };

        // 公共目录已有文件、只是实例里没有或内容不对：直接补链，不需要再下载
        if plan.source.is_file() {
            if let Err(err) = mml_link::finish_plan(&plan) {
                mml_log::error_type(err);
                if !target.is_file() {
                    failed = true;
                }
            }
            continue;
        }

        // 公共目录没有、实例里却有：搬回公共目录再补链，不要为了它重新下一遍
        if target.is_file() {
            match mml_link::adopt_existing(&plan) {
                Ok(()) => continue,
                Err(err) => mml_log::error_type(err),
            }
        }

        if url.is_empty() {
            // 没有下载地址：只能拿实例里现有的同哈希文件兜底
            if let Err(err) = mml_link::adopt_existing(&plan) {
                mml_log::error_type(err);
                if !target.is_file() {
                    failed = true;
                }
            }
            continue;
        }

        items.push(FileItemObj {
            url: url.clone(),
            name: name.clone(),
            file: plan.source.clone(),
            hash: FileHash::Sha1(hash.clone()),
            later: LaterRun::None,
        });
        plans.push(plan);
    }

    if !items.is_empty() {
        let outcome = mml_downloader::start_download_task_cancellable(items, cancel).await;
        if outcome.is_cancelled() {
            return Err(ErrorType::TaskCancel);
        }
    }

    for plan in plans {
        let result = if plan.source.is_file() {
            mml_link::finish_plan(&plan)
        } else {
            mml_link::adopt_existing(&plan)
        };
        if let Err(err) = result {
            mml_log::error_type(err);
            if !plan.target.is_file() {
                failed = true;
            }
        }
    }

    if failed {
        return Err(ErrorType::DownloadFileFail);
    }

    Ok(())
}
