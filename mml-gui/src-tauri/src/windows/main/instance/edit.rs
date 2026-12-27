//! 实例的创建与编辑
//!
//! 核心实例的改名 / 复制 / 更新都走 mml-game，改名会连实例目录一起挪；
//! 找不到核心实例时按遗留数据只改本地存储。改前都先确认实例空闲。

use tauri::{AppHandle, WebviewWindow};
use uuid::Uuid;

use mml_game::launcher::{LogEncoding, ModPackType};
use mml_game::loader::LoaderType;
use mml_game::mojang::VersionType;
use mml_sys::open_helper;

use crate::dtos::{
    InstanceArgsDto, InstanceInfoDto, InstancePatch, ServerPackSourceTestDto, ServerPackSourcesDto,
};
use crate::err_keys;
use crate::windows_manager;

use super::group::{ensure_idle, uuid_short};
use super::{RENDERER_KEY, renderer_of};
use crate::windows::main::{emit_instance_change, model};

/// 创建遗留实例记录：只写进窗口模型，核心实例由 mml-game 管理
///
/// - `app`: 应用句柄，用于发变更事件
/// - `window`: 调用方窗口，用于取本窗口模型存实例
/// - `name`: 实例名，同时作为实例目录名；这里只记录，不建目录
/// - `version`: 游戏版本号
/// - `loader`: 加载器 ID，缺省为 `normal`
/// - `loader_version`: 加载器版本，缺省为无
/// - `group`: 分组 uuid，原样存下不做解析；缺省为无分组
/// - `modpack_type`: 整合包类型 ID，缺省为非整合包
/// - `source`: 下载源标识，缺省为无
///
/// # 返回值
///
/// 新建实例的 DTO；模型缺失时返回 `Err`
#[allow(clippy::too_many_arguments)]
#[gui_macros::ipc_group("main")]
#[gui_macros::command]
pub fn main_create_instance(
    app: AppHandle,
    window: WebviewWindow,
    name: String,
    version: String,
    loader: Option<String>,
    loader_version: Option<String>,
    group: Option<String>,
    modpack_type: Option<String>,
    source: Option<String>,
) -> Result<InstanceInfoDto, String> {
    let uuid = format!("mml-{}", uuid_short());
    let dir = name.clone();
    let quick_play = mml_base::version_parse::is_game_version_120(&version);
    let inst = InstanceInfoDto {
        uuid: uuid.clone(),
        name,
        group,
        version,
        version_type: Some("release".into()),
        quick_play,
        auto_save: None,
        loader: loader.unwrap_or_else(|| "normal".into()),
        loader_version,
        dir,
        running: false,
        launching: false,
        modpack_type,
        pid: None,
        fid: None,
        server_url: None,
        server_sources: Vec::new(),
        lang: None,
        renderer: None,
        log_encoding: None,
        source,
        // 新建的实例排到组末：给一个足够大的值，下次整组重编号时会被压回正常区间
        order: i32::MAX,
        // 还没登记进内核，没有任务能占着它
        busy: false,
        preparing: None,
        block_icon: false,
        custom_icon: false,
    };
    let store = model(&window)?;
    let mut store = store.lock().unwrap();
    store.instances.insert(0, inst.clone());
    store.args.insert(uuid, InstanceArgsDto::default());
    drop(store);
    emit_instance_change(&app, "add");
    Ok(inst)
}

/// 重命名实例，核心实例走 mml-game：重名报错、实例目录跟随改名
///
/// - `app`: 应用句柄，用于发变更事件
/// - `window`: 调用方窗口，用于取本窗口模型改遗留数据
/// - `uuid`: 实例 uuid；命中核心实例时走 mml-game，否则只改本地存储
/// - `name`: 新实例名，前后空白会被去掉
///
/// # 返回值
///
/// 改成功返回 `true`；名字为空或实例不存在返回 `false`；核心侧重名返回 `Err`
#[gui_macros::ipc_group("main")]
#[gui_macros::command]
pub fn main_rename_instance(
    app: AppHandle,
    window: WebviewWindow,
    uuid: String,
    name: String,
) -> Result<bool, String> {
    let n = name.trim().to_string();
    if n.is_empty() {
        return Ok(false);
    }
    mml_game::check_name(&n).map_err(|e| e.to_string())?;
    // 改名就是改实例目录名，正忙时同样不许，见 ensure_idle
    if let Ok(id) = Uuid::parse_str(&uuid) {
        ensure_idle(&id)?;
    }
    // 核心实例：mml-game 重命名，重名返回 Err 由前端提示
    if let Ok(id) = Uuid::parse_str(&uuid)
        && mml_game::get_instance(&id).is_some()
    {
        mml_game::rename_instance(&id, &n).map_err(|e| e.to_string())?;
        emit_instance_change(&app, "edit");
        return Ok(true);
    }
    // 遗留数据即假 uuid 的实例：只改本地存储
    let store = model(&window)?;
    let mut store = store.lock().unwrap();
    let Some(inst) = store.instances.iter_mut().find(|i| i.uuid == uuid) else {
        return Ok(false);
    };
    inst.name = n.clone();
    inst.dir = n;
    emit_instance_change(&app, "edit");
    Ok(true)
}

/// 复制实例：整份实例目录复制到新名字下，再登记成新实例
///
/// - `app`: 应用句柄，用于发变更事件
/// - `uuid`: 源实例 uuid
/// - `name`: 新实例名，前后空白会被去掉
///
/// # 返回值
///
/// 复制成功返回 `true`；名字为空返回 `false`；名字不合法 / 重名、实例不存在或复制失败返回 `Err`
#[gui_macros::ipc_group("main")]
#[gui_macros::command]
pub async fn main_copy_instance(
    app: AppHandle,
    uuid: String,
    name: String,
) -> Result<bool, String> {
    let n = name.trim().to_string();
    if n.is_empty() {
        return Ok(false);
    }
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    if mml_game::get_instance(&id).is_none() {
        return Err(err_keys::GAME_NOT_FOUND.to_string());
    }
    // 复制要读整份实例目录，游戏在跑 / 有任务时会复制到写了一半的文件，见 ensure_idle
    ensure_idle(&id)?;
    mml_game::check_name(&n).map_err(|e| e.to_string())?;

    // 目录可能很大，放阻塞线程里复制，别占着异步运行时
    tauri::async_runtime::spawn_blocking(move || mml_game::copy_instance(&id, &n).map(|_| ()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    emit_instance_change(&app, "add");
    Ok(true)
}

/// 更新实例元信息，补丁式；核心实例直接写配置并保存，遗留数据只改本地存储
///
/// - `app`: 应用句柄，用于发变更事件
/// - `window`: 调用方窗口，用于取本窗口模型改遗留数据
/// - `uuid`: 实例 uuid；命中核心实例时走 mml-game，否则只改本地存储
/// - `patch`: 要改的字段，缺失即不改；`lang` 与 `renderer` 写进实例的 options.txt
///
/// # 返回值
///
/// 处理完成返回 `true`；模型缺失或核心侧改名失败返回 `Err`
#[gui_macros::ipc_group("main")]
#[gui_macros::command]
pub fn main_update_instance(
    app: AppHandle,
    window: WebviewWindow,
    uuid: String,
    patch: InstancePatch,
) -> Result<bool, String> {
    // 核心实例：写真实配置
    let core = Uuid::parse_str(&uuid)
        .ok()
        .and_then(|id| mml_game::get_instance(&id).map(|inst| (id, inst)));
    if let Some((id, instance)) = core {
        // 启动准备中（含服务器包同步）不能改实例：改名会挪目录，改版本会和本次启动打架
        if crate::windows::main::launch_gate::is_launching(id) {
            return Err(err_keys::INSTANCE_BUSY.to_string());
        }
        // 兼容模式：版本与加载器由外部 `.minecraft/versions` 决定，界面也不能改，
        // 这里兜底忽略这几项，免得将来别处调用悄悄把实例指到另一个版本
        let compat = mml_game::launcher_path::legacy_game_root().is_some();
        // 名字改动走 rename：实例目录跟随改名，重名报错
        if let Some(v) = &patch.name {
            let n = v.trim();
            if !n.is_empty() && instance.read().unwrap().name != *n {
                mml_game::rename_instance(&id, n).map_err(|e| e.to_string())?;
            }
        }
        // 分组切换走 mml-game 的分组表，追加到目标组末尾并发事件
        if let Some(v) = patch.group.clone() {
            // 前端传的是分组 uuid；空 / 非法 = 默认分组
            mml_game::move_group(vec![id], windows_manager::parse_group_id(v));
        }
        let mut obj = instance.write().unwrap();
        if let (false, Some(v)) = (compat, &patch.version) {
            obj.version = v.clone();
        }
        if let Some(v) = &patch.version_type {
            obj.game_type = VersionType::from_id(v);
        }
        if let (false, Some(v)) = (compat, &patch.loader)
            && let Some(l) = LoaderType::from_string(v)
        {
            obj.loader = l;
        }
        if let (false, Some(v)) = (compat, patch.loader_version.clone()) {
            obj.loader_version = v;
        }
        if let (false, Some(v)) = (compat, patch.modpack_type.clone()) {
            obj.modpack_type = ModPackType::from_string(v.as_deref().unwrap_or("none"));
            obj.is_modpack = obj.modpack_type != ModPackType::None;
        }
        if let Some(v) = patch.pid.clone() {
            obj.pid = v;
        }
        if let Some(v) = patch.fid.clone() {
            obj.fid = v;
        }
        if let Some(v) = patch.server_url.clone() {
            obj.server_url = v;
        }
        if let Some(v) = patch.server_sources.clone() {
            obj.server_sources = v;
        }
        if let Some(v) = patch.auto_save.clone() {
            // 空串 / 只有空白都按取消处理，别把空目录名当成有效配置
            obj.auto_save = v.filter(|dir| !dir.trim().is_empty());
        }
        if let Some(v) = &patch.log_encoding {
            obj.encoding = match v.as_str() {
                "gbk" => LogEncoding::GBK,
                _ => LogEncoding::UTF8,
            };
        }
        obj.save();

        // 游戏内语言落在 options.txt：游戏读的就是它，下次打开设置也按它回显。
        // 只改 lang 这一行，别整表重写把别的选项（资源包名里可能带 #）弄坏
        if let Some(v) = &patch.lang {
            let value = v.trim();
            let value = (!value.is_empty()).then_some(value);
            obj.set_minecraft_option("lang", value)
                .map_err(|e| e.to_string())?;
        }
        // 渲染器同样落在 options.txt；26.2 之前游戏没有这个选项，前端也不给下拉
        if let Some(v) = &patch.renderer {
            obj.set_minecraft_option(RENDERER_KEY, Some(renderer_of(v)))
                .map_err(|e| e.to_string())?;
        }

        drop(obj);
    }
    let store = model(&window)?;
    let mut store = store.lock().unwrap();
    if let Some(inst) = store.instances.iter_mut().find(|i| i.uuid == uuid) {
        if let Some(v) = patch.group {
            inst.group = v;
        }
        if let Some(v) = patch.name {
            inst.name = v;
        }
        if let Some(v) = patch.version {
            inst.version = v;
        }
        if let Some(v) = patch.version_type {
            inst.version_type = Some(v);
        }
        if let Some(v) = patch.loader {
            inst.loader = v;
        }
        if let Some(v) = patch.loader_version {
            inst.loader_version = v;
        }
        if let Some(v) = patch.modpack_type {
            inst.modpack_type = v;
        }
        if let Some(v) = patch.pid {
            inst.pid = v;
        }
        if let Some(v) = patch.fid {
            inst.fid = v;
        }
        if let Some(v) = patch.server_url {
            inst.server_url = v;
        }
        if let Some(v) = patch.server_sources {
            inst.server_sources = v;
        }
        if let Some(v) = patch.auto_save {
            inst.auto_save = v.filter(|dir| !dir.trim().is_empty());
        }
        if let Some(v) = patch.lang {
            inst.lang = Some(v);
        }
        if let Some(v) = patch.renderer {
            inst.renderer = Some(renderer_of(&v).to_string());
        }
        if let Some(v) = patch.log_encoding {
            inst.log_encoding = Some(v);
        }
    }
    drop(store);
    emit_instance_change(&app, "edit");
    Ok(true)
}

/// 在文件管理器里打开这个实例的目录
///
/// 落点是**实例目录**（`instances/<实例名>/`，里面有 game.json 等实例文件），
/// 不是游戏目录 `.minecraft` —— 要开游戏目录用资源管理窗口的「打开文件夹」。
///
/// 打开的是目录**本身**：进到里面直接看到那些文件，不是在上层 `instances/` 里选中它。
///
/// - `uuid`: 实例 uuid
///
/// # 返回值
///
/// uuid 非法返回 `err.uuid`，实例不存在或目录已不在返回 `err.gameNotFound`
#[gui_macros::ipc_group("main")]
#[gui_macros::command]
pub fn main_open_instance_dir(uuid: String) -> Result<(), String> {
    let Ok(id) = Uuid::parse_str(&uuid) else {
        return Err(err_keys::UUID.to_string());
    };
    let Some(instance) = mml_game::get_instance(&id) else {
        return Err(err_keys::GAME_NOT_FOUND.to_string());
    };

    // 目录建实例时就建好了，这里兜一次：实例目录被手动删掉后别点下去毫无反应
    let dir = instance.read().unwrap().get_base_path();
    if !dir.exists() {
        return Err(err_keys::GAME_NOT_FOUND.to_string());
    }

    open_helper::open_dir(&dir);
    Ok(())
}

/// 读取实例的清单来源：实例网址、本地清单自带的来源、手动追加的来源
///
/// - `uuid`: 实例 uuid
///
/// # 返回值
///
/// 见 [`ServerPackSourcesDto`]；实例不存在时返回 `err.gameNotFound`
#[gui_macros::ipc_group("main")]
#[gui_macros::command]
pub fn main_get_server_pack_sources(uuid: String) -> Result<ServerPackSourcesDto, String> {
    let id = Uuid::parse_str(&uuid).map_err(|_| err_keys::UUID.to_string())?;
    let instance = mml_game::get_instance(&id).ok_or_else(|| err_keys::GAME_NOT_FOUND.to_string())?;
    let game = instance.read().unwrap();

    let mut manifest: Vec<String> = Vec::new();
    for file in [
        game.get_server_pack_file(),
        game.get_server_pack_old_file(),
    ] {
        for item in read_manifest_sources(&file) {
            if !manifest.contains(&item) {
                manifest.push(item);
            }
        }
    }

    Ok(ServerPackSourcesDto {
        entry: game.server_url.clone().unwrap_or_default(),
        manifest,
        manual: game.server_sources.clone(),
    })
}

/// 测试一个清单来源：拉一次清单，带回包名与版本
///
/// - `url`: 清单地址或发布目录
///
/// # 返回值
///
/// 见 [`ServerPackSourceTestDto`]；地址不可用时返回错误文案
#[gui_macros::ipc_group("main")]
#[gui_macros::command]
pub async fn main_test_server_pack_source(url: String) -> Result<ServerPackSourceTestDto, String> {
    let fetched = mml_game::add_game::fetch_server_pack(&url)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ServerPackSourceTestDto {
        name: fetched.pack.display_name(fetched.info.as_ref()),
        version: fetched.pack.display_version(fetched.info.as_ref()),
    })
}

/// 读一份本地清单里的候选来源
///
/// - `file`: 清单路径
///
/// # 返回值
///
/// 来源地址；文件不存在或读不懂时为空表
fn read_manifest_sources(file: &std::path::Path) -> Vec<String> {
    mml_base::serialize_tools::json_from_file::<
        mml_game::serverpack::serverpack_obj::ServerPackObj,
    >(file)
    .map(|pack| pack.sync_sources().to_vec())
    .unwrap_or_default()
}
