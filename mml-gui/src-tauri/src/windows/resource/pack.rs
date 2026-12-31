//! 资源管理窗口的整合包更新：查平台上的新版本，把实例升上去
//!
//! 升级本体在内核 `upgrade_modpack`（下载、覆盖、算差异、写回 manifest 与 `pid` / `fid`）；
//! 这里只比对实例记着的版本与平台最新版，并把升级挂到共享的整合包任务表上。
//!
//! 查更新时同时看两份：当前游戏版本 / 加载器下最新的文件，以及不限游戏版本的全平台
//! 最新文件。前者不会改游戏版本，后者可能随整合包一起换游戏版本；确认窗让用户选要升到哪份。

use std::collections::HashMap;
use std::path::Path;

use mml_base::serialize_tools;
use mml_game::GameInstance;
use mml_game::gui_hook::AddModPackGui;
use mml_game::launcher::ModPackType;
use mml_game::launcher::instance_setting_obj::InstanceSettingObj;
use mml_game::serverpack::serverpack_obj::{ServerItemObj, ServerPackObj};
use mml_net::curseforge_api::{self, CurseFogreArg};
use mml_net::modrinth_api;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::dtos::{ModPackUpdateDto, ModPackUpdateTargetDto, ServerPackModDto};
use crate::err_keys;
use crate::windows::add_resource::SourceInfo;
use crate::windows_manager::modpack_task::{RegisteredTask, finish_task, register_task};

use super::parse_instance;
use super::update::{LatestFile, latest_curseforge, latest_modrinth, newest_curseforge, newest_modrinth};

/// 查整合包有没有新版本
///
/// 实例里记着装的是哪一份（`pid` / `fid`），拿它与平台上发布时间最晚的那份比，文件号不一样就算有新版本。
///
/// - `uuid`: 实例 uuid
///
/// # 返回值
///
/// 见 [`ModPackUpdateDto`]；实例不是从平台安装的整合包（本地压缩包导入、手动建的）或实例里没记项目 / 文件编号时返回 `err.notOnlineModpack`
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_modpack_check(uuid: String) -> Result<ModPackUpdateDto, String> {
    let instance = parse_instance(&uuid)?;
    // 快照先拿出来：在线服务器包不查平台，只看发布地址上的清单
    let snapshot = instance.read().unwrap().clone();
    if snapshot.modpack_type == ModPackType::ServerPack {
        return check_server_pack(&snapshot).await;
    }
    let id = modpack_of(&instance)?;

    let latest = match id.platform {
        "curseforge" => latest_of_curseforge(&id.pid).await?,
        _ => latest_of_modrinth(&id.pid).await?,
    };
    // 当前游戏版本与加载器下最新的文件：选它不会变更游戏版本
    let same_game_version = match id.platform {
        "curseforge" => latest_curseforge(&id.pid, &snapshot.version, snapshot.loader).await?,
        _ => latest_modrinth(&id.pid, &snapshot.version, snapshot.loader).await?,
    };
    let same_game_version = same_game_version.map(|file| ModPackUpdateTargetDto {
        file_id: file.id,
        version: file.version,
        file: file.file,
        date: file.date,
        game_versions: file.game_versions,
    });

    let empty = LatestFile {
        id: String::new(),
        version: String::new(),
        file: String::new(),
        date: String::new(),
        game_versions: Vec::new(),
    };
    let latest = latest.unwrap_or(empty);
    let has_update = (!latest.id.is_empty() && latest.id != id.fid)
        || same_game_version
            .as_ref()
            .is_some_and(|file| file.file_id != id.fid);
    Ok(ModPackUpdateDto {
        has_update,
        source: id.platform.to_string(),
        project_id: id.pid,
        file_id: id.fid,
        current_game_version: snapshot.version.clone(),
        same_game_version,
        new_file_id: latest.id,
        new_version: latest.version,
        new_file: latest.file,
        date: latest.date,
        new_game_versions: latest.game_versions,
        instance_name: snapshot.name.clone(),
        // 平台整合包的差异要下完新版才能算，这里给 0，界面也就不会显示这一行
        added_files: 0,
        removed_files: 0,
        changed_files: 0,
        // 可选模组只对服务器包有意义，平台整合包整包替换
        mods: Vec::new(),
    })
}

/// 按平台上的新版本升级整合包
///
/// 升级挂在共享的整合包任务表上：命令登记完就返回，进度走 `add-modpack-status` 事件（与「下载整合包」窗口同一套指示器与取消入口），终态会让主窗口刷新并选中这个实例。
///
/// - `app`: 应用句柄，登记任务与广播事件用
/// - `uuid`: 实例 uuid
/// - `file_id`: 要升到的那份文件编号，取确认窗里选中的候选（同游戏版本最新版或全平台最新版）
/// - `skip`: 在线服务器包里这次先不更新的文件，取清单里的相对路径；平台整合包忽略
///
/// # 返回值
///
/// 任务登记成功即返回 `Ok(())`；实例不是从平台安装的整合包、项目 / 文件编号缺失、同项目同文件的任务已在跑时返回错误串
#[gui_macros::ipc_group("resource")]
#[gui_macros::command]
pub async fn resource_modpack_update(
    app: AppHandle,
    uuid: String,
    file_id: String,
    skip: Option<Vec<String>>,
) -> Result<(), String> {
    // 读的过程中删实例会被拦住，见 resource::instance_busy
    let _op = super::model::begin_if_open(&uuid);
    let instance = parse_instance(&uuid)?;
    let snapshot = instance.read().unwrap().clone();
    if snapshot.modpack_type == ModPackType::ServerPack {
        return update_server_pack(app, uuid, snapshot, skip.unwrap_or_default());
    }
    let id = modpack_of(&instance)?;
    let (name, instance_uuid) = {
        let game = instance.read().unwrap();
        (game.name.clone(), game.uuid)
    };

    let key = SourceInfo {
        pid: id.pid.clone(),
        fid: file_id.clone(),
    };
    let token = CancellationToken::new();
    let RegisteredTask {
        task,
        gui: pack_gui,
    } = register_task(
        &app,
        key,
        id.platform,
        name,
        String::new(),
        "upgrade",
        token.clone(),
    )?;
    // 升级的是已有实例，目标从开始就记上：任务列表里点它要能回到那个实例
    *task.instance_uuid.lock().unwrap() = Some(uuid.clone());

    let app_task = app.clone();
    let update_token = token.clone();
    tauri::async_runtime::spawn(async move {
        // 升级 future 非 Send，放阻塞线程上 block_on，与「下载整合包」窗口同一做法
        let res = tauri::async_runtime::spawn_blocking(move || {
            tauri::async_runtime::block_on(upgrade_one(
                instance,
                id.platform,
                &id.pid,
                &file_id,
                pack_gui,
                update_token,
            ))
        })
        .await
        .unwrap_or_else(|err| Err(err.to_string()));

        finish_task(&app_task, &task, &token, res.map(|_| instance_uuid));
    });

    Ok(())
}

/// 查在线服务器包有没有新版
///
/// 清单里的内容换了就算有新版：本地 `server.json` 与发布地址上的那份按字段比一遍，不比 `PackVersion` 单字段 —— 发布方忘了改版本号时也得能察觉。
///
/// - `game`: 实例设置快照
///
/// # 返回值
///
/// 见 [`ModPackUpdateDto`]；实例没填发布地址时返回 `err.notOnlineModpack`
async fn check_server_pack(game: &InstanceSettingObj) -> Result<ModPackUpdateDto, String> {
    // 没有入口地址时仍可能靠本地清单的 Sources 同步，但按钮只在填了网址后给；没填就当作不是在线整合包
    if game
        .server_url
        .as_deref()
        .is_none_or(|item| item.trim().is_empty())
    {
        return Err(err_keys::NOT_ONLINE_MODPACK.to_string());
    }

    // 检查按钮是显式动作：强制刷新，不受 server_info 的快速判断影响
    let fetched = game
        .fetch_sync_pack(true)
        .await
        .map_err(|err| err.to_string())?;
    let remote = fetched.pack;
    // 上一次同步半途失败时本地清单可能只剩 `.old`：先读它，别把这种情况当成"从没同步过"
    let local = read_pack_file(&game.get_server_pack_file())
        .or_else(|| read_pack_file(&game.get_server_pack_old_file()));

    // 包版本换了也算有更新：一次更新要按版本重新生效一次
    let version_changed = fetched
        .info
        .as_ref()
        .map(|info| info.pack_version.trim())
        .filter(|version| !version.is_empty())
        .is_some_and(|version| !version.eq_ignore_ascii_case(game.applied_pack_version().trim()));
    let has_update = version_changed
        || match &local {
            Some(local) => !same_pack(local, &remote),
            // 本地没有清单，说明上次没同步成：按有新版处理，升一次就好了
            None => true,
        };
    // 清单差异就是这次升级要做的事，确认窗里直接摆出来
    let plan = match &local {
        Some(local) => pack_diff(local, &remote),
        None => PackDiff::default(),
    };

    // 可选模组清单要在把 local / remote 的字段搬进 DTO 之前算好
    let mods = changed_optional_mods(local.as_ref(), &remote, &game.get_game_path());

    Ok(ModPackUpdateDto {
        has_update,
        source: "serverpack".to_string(),
        project_id: String::new(),
        file_id: local
            .as_ref()
            .map(|pack| pack.display_version(None))
            .unwrap_or_default(),
        current_game_version: game.version.clone(),
        same_game_version: None,
        new_file_id: String::new(),
        new_version: remote.display_version(fetched.info.as_ref()),
        new_file: mml_names::names::SERVER_FILE.to_string(),
        date: String::new(),
        new_game_versions: Vec::new(),
        instance_name: game.name.clone(),
        added_files: plan.added,
        removed_files: plan.removed,
        changed_files: plan.changed,
        mods,
    })
}

/// 读一份本地清单
///
/// - `file`: 清单文件路径
///
/// # 返回值
///
/// 文件存在且能解析时返回清单，否则返回 `None`
fn read_pack_file(file: &Path) -> Option<ServerPackObj> {
    serialize_tools::json_from_file::<ServerPackObj>(file).ok()
}

/// 两份清单的差异统计
#[derive(Debug, Default)]
struct PackDiff {
    /// 新清单里多出来的文件与压缩包
    added: u32,
    /// 旧清单里有、新清单里没有的
    removed: u32,
    /// 路径没变但内容换了：按 SHA1 判断
    changed: u32,
}

/// 统计两份清单的差异，路径都按游戏目录下的相对路径比
///
/// - `old`: 本地清单
/// - `new`: 发布地址上的清单
///
/// # 返回值
///
/// 见 [`PackDiff`]
fn pack_diff(old: &ServerPackObj, new: &ServerPackObj) -> PackDiff {
    let mut diff = PackDiff::default();

    let hash_of = |items: &[ServerItemObj]| -> HashMap<String, String> {
        items
            .iter()
            .map(|item| (item.file.clone(), item.sha1.clone().unwrap_or_default()))
            .collect()
    };
    let old_files = hash_of(&old.online_list);
    let new_files = hash_of(&new.online_list);
    for (file, sha1) in &new_files {
        match old_files.get(file) {
            None => diff.added += 1,
            Some(old_sha1) if old_sha1 != sha1 => diff.changed += 1,
            _ => {}
        }
    }
    diff.removed += old_files
        .keys()
        .filter(|file| !new_files.contains_key(*file))
        .count() as u32;

    // 配置目录整包下发：包换了就算一次内容变化
    let old_archives: HashMap<&str, &str> = old
        .archive_list
        .iter()
        .map(|item| (item.file.as_str(), item.sha1.as_deref().unwrap_or_default()))
        .collect();
    let new_archives: HashMap<&str, &str> = new
        .archive_list
        .iter()
        .map(|item| (item.file.as_str(), item.sha1.as_deref().unwrap_or_default()))
        .collect();
    for (file, sha1) in &new_archives {
        match old_archives.get(file) {
            None => diff.added += 1,
            Some(old_sha1) if old_sha1 != sha1 => diff.changed += 1,
            _ => {}
        }
    }
    diff.removed += old_archives
        .keys()
        .filter(|file| !new_archives.contains_key(*file))
        .count() as u32;

    diff
}

/// 这次会变的可选模组
///
/// 只收清单里标了可选的条目：必装模组没有可选项，必须跟着清单走。内容没变的条目不再列出来，免得每次查更新都问一遍同一件事。
///
/// - `old`: 本地清单，没有时传 `None`
/// - `new`: 发布地址上的清单
/// - `game_path`: 游戏目录，用来判断本地那份是不是启用着
///
/// # 返回值
///
/// 见 [`ServerPackModDto`]，顺序与清单一致
fn changed_optional_mods(
    old: Option<&ServerPackObj>,
    new: &ServerPackObj,
    game_path: &Path,
) -> Vec<ServerPackModDto> {
    let mut out = Vec::new();
    for item in new.online_list.iter().filter(|item| item.optional) {
        let unchanged = old.is_some_and(|old| {
            old.online_list
                .iter()
                .find(|row| mod_key(row) == mod_key(item))
                .is_some_and(|row| same_content(row, item))
        });
        if unchanged {
            continue;
        }
        // 换文件名时本地那份还在旧路径下，按身份找它现在叫什么
        let previous = old.and_then(|old| old.online_list.iter().find(|row| mod_key(row) == mod_key(item)));
        let local = previous.map_or(item.file.as_str(), |row| row.file.as_str());
        let enabled = local_enabled(game_path, local);
        out.push(ServerPackModDto {
            path: item.file.clone(),
            name: item
                .file
                .rsplit('/')
                .next()
                .unwrap_or(item.file.as_str())
                .to_string(),
            text: item.text.clone(),
            // 旧清单里没有这条才是"新加进来的"，换了文件名不算
            added: previous.is_none(),
            enabled,
        });
    }
    out
}

/// 模组身份：优先项目编号，没有时退回路径
///
/// - `item`: 清单条目
///
/// # 返回值
///
/// 同一模组换了文件名时仍然相同
fn mod_key(item: &ServerItemObj) -> String {
    item.pid.clone().unwrap_or_else(|| item.file.clone())
}

/// 两条清单条目的内容是否一致：先比 SHA1，没有就比 SHA256
///
/// - `left`: 一条清单条目
/// - `right`: 另一条清单条目
///
/// # 返回值
///
/// 两边都有校验值且相同返回 `true`；都缺校验值时按内容不同处理
fn same_content(left: &ServerItemObj, right: &ServerItemObj) -> bool {
    for (a, b) in [
        (left.sha1.as_deref(), right.sha1.as_deref()),
        (left.sha256.as_deref(), right.sha256.as_deref()),
    ] {
        if let (Some(a), Some(b)) = (a, b) {
            return a.trim().eq_ignore_ascii_case(b.trim());
        }
    }
    false
}

/// 本地这份是不是启用着
///
/// 禁用后会追加后缀，只看原始路径会把停用的模组当成没装。
///
/// - `game_path`: 游戏目录
/// - `rel`: 清单里的相对路径
///
/// # 返回值
///
/// 原始路径上就是启用着的返回 `true`；只有禁用后缀的那份、或本地没有时为 `false`
fn local_enabled(game_path: &Path, rel: &str) -> bool {
    game_path.join(rel).is_file()
}

/// 两份服务器包清单内容是否一致
///
/// 按序列化后的 JSON 比：同一类型的字段顺序固定，等价于逐字段比较，又不用给清单类型挂 `PartialEq`。
///
/// - `left`: 本地清单
/// - `right`: 发布地址上的清单
///
/// # 返回值
///
/// 内容一致返回 `true`；序列化失败按不一致处理
fn same_pack(left: &ServerPackObj, right: &ServerPackObj) -> bool {
    match (
        serialize_tools::json_to_string(left),
        serialize_tools::json_to_string(right),
    ) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// 把在线服务器包的升级挂到共享任务表上
///
/// 与平台整合包那条路径同一套：命令登记完就返回，进度与取消走整合包任务，终态让主窗口刷新并选中这个实例。
///
/// - `app`: 应用句柄
/// - `uuid`: 实例 uuid
/// - `game`: 实例设置快照
/// - `skip`: 这次先不更新的文件，取清单里的相对路径
///
/// # 返回值
///
/// 任务登记成功即返回 `Ok(())`；同地址的任务已在跑时返回错误串
fn update_server_pack(
    app: AppHandle,
    uuid: String,
    game: InstanceSettingObj,
    skip: Vec<String>,
) -> Result<(), String> {
    let url = game.server_url.clone().unwrap_or_default();
    let key = SourceInfo {
        pid: url.clone(),
        fid: String::new(),
    };
    let token = CancellationToken::new();
    let RegisteredTask {
        task,
        gui: pack_gui,
    } = register_task(
        &app,
        key,
        "serverpack",
        game.name.clone(),
        String::new(),
        "upgrade",
        token.clone(),
    )?;
    // 升级的是已有实例，目标从开始就记上：任务列表里点它要能回到那个实例
    *task.instance_uuid.lock().unwrap() = Some(uuid.clone());

    let app_task = app.clone();
    let update_token = token.clone();
    let instance_uuid = game.uuid;
    tauri::async_runtime::spawn(async move {
        // 同步 future 非 Send，放阻塞线程上 block_on，与平台整合包那条路径同一做法
        let res = tauri::async_runtime::spawn_blocking(move || {
            tauri::async_runtime::block_on(mml_game::add_game::upgrade_server_pack(
                &game,
                pack_gui,
                update_token,
                &skip,
            ))
            .map_err(|err| err.to_string())
        })
        .await
        .unwrap_or_else(|err| Err(err.to_string()));

        finish_task(&app_task, &task, &token, res.map(|_| instance_uuid));
    });

    Ok(())
}

/// 实例记着的整合包身份
struct ModpackId {
    /// 来源平台，取值 `curseforge` / `modrinth`
    platform: &'static str,
    /// 平台上的项目编号
    pid: String,
    /// 当前装着的文件编号
    fid: String,
}

/// 读出实例的整合包身份
///
/// - `instance`: 目标实例
///
/// # 返回值
///
/// 见 [`ModpackId`]；实例不是从平台安装的整合包、或项目 / 文件编号缺一项时返回`err.notOnlineModpack`
fn modpack_of(instance: &GameInstance) -> Result<ModpackId, String> {
    let game = instance.read().unwrap();
    if !game.is_modpack {
        return Err(err_keys::NOT_ONLINE_MODPACK.to_string());
    }
    let pid = game.pid.clone().filter(|id| !id.is_empty());
    let fid = game.fid.clone().filter(|id| !id.is_empty());
    match (game.modpack_type, pid, fid) {
        (ModPackType::CurseForge, Some(pid), Some(fid)) => Ok(ModpackId {
            platform: "curseforge",
            pid,
            fid,
        }),
        (ModPackType::Modrinth, Some(pid), Some(fid)) => Ok(ModpackId {
            platform: "modrinth",
            pid,
            fid,
        }),
        // 本地压缩包导入的实例也是整合包，但没有项目 / 文件编号，问不了平台
        _ => Err(err_keys::NOT_ONLINE_MODPACK.to_string()),
    }
}

/// 取 CurseForge 上项目下发布时间最晚的那份文件
///
/// 不带游戏版本与加载器过滤，理由见文件头。
///
/// - `pid`: 整合包项目编号
///
/// # 返回值
///
/// 见 [`LatestFile`]；接口一个文件都没返回时是 `None`
async fn latest_of_curseforge(pid: &str) -> Result<Option<LatestFile>, String> {
    let list = curseforge_api::get_files_page(CurseFogreArg {
        id: Some(pid.to_string()),
        ..Default::default()
    })
    .await
    .map_err(|err| err.to_string())?;

    Ok(newest_curseforge(list.data))
}

/// 取 Modrinth 上项目下发布时间最晚的那个版本
///
/// 不带游戏版本与加载器过滤，理由见文件头。
///
/// - `pid`: 整合包项目编号
///
/// # 返回值
///
/// 见 [`LatestFile`]；接口一个版本都没返回时是 `None`
async fn latest_of_modrinth(pid: &str) -> Result<Option<LatestFile>, String> {
    let list = modrinth_api::get_file_versions(pid, None, None)
        .await
        .map_err(|err| err.to_string())?;

    Ok(newest_modrinth(list))
}

/// 升级一个整合包实例：问平台要新版本的文件信息，交给内核升级
///
/// - `instance`: 目标实例
/// - `source`: 下载源，取值 `curseforge` / `modrinth`
/// - `pid`: 整合包项目编号
/// - `fid`: 要升到的那份文件编号
/// - `pack_gui`: 升级进度回调
/// - `token`: 取消令牌
///
/// # 返回值
///
/// 成功返回 `Ok(())`；平台查不到文件、下载 / 解包 / 写清单失败返回错误串
async fn upgrade_one(
    instance: GameInstance,
    source: &str,
    pid: &str,
    fid: &str,
    pack_gui: AddModPackGui,
    token: CancellationToken,
) -> Result<(), String> {
    match source {
        "curseforge" => {
            let id: u64 = fid.parse().map_err(|_| err_keys::BAD_FILE_ID.to_string())?;
            let list = curseforge_api::get_files(vec![id])
                .await
                .map_err(|err| err.to_string())?;
            let mut data = list
                .into_iter()
                .next()
                .ok_or_else(|| err_keys::FILE_NOT_FOUND.to_string())?;
            mml_game::curseforge::upgrade_modpack(&instance, &mut data, pack_gui, None, token)
                .await
                .map_err(|err| err.to_string())
        }
        "modrinth" => {
            let mut data = modrinth_api::get_version(pid, fid)
                .await
                .map_err(|err| err.to_string())?;
            mml_game::modrinth::upgrade_modpack(&instance, &mut data, pack_gui, None, token)
                .await
                .map_err(|err| err.to_string())
        }
        _ => Err(err_keys::SOURCE_TYPE.to_string()),
    }
}
