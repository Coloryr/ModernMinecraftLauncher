//! 正版账户验证、陶瓦联机操作与本机局域网检测。

mod custom;
mod frp;
mod install;
mod keys;
mod local;
mod openfrp_login;
pub(crate) mod model;
mod room;
mod runtime;

use crate::{
    dtos::{
        LobbyBackgroundDto, LobbyCustomFrpDto, LobbyFrpAccountDto, LobbyFrpCreateDto,
        LobbyFrpKeysDto, LobbyFrpNodeDto, LobbyTunnelDto, LobbyViewDto,
    },
    err_keys,
};
use model::LobbyModel;
use std::{sync::Arc, time::Duration};
use tauri::AppHandle;

/// 验证并锁定当前正版账户，成功后才允许显示大厅
///
/// - `app`: 应用句柄，账户锁状态变更经它广播
///
/// # 返回值
///
/// 已验证的大厅视图；未登录、不是正版账户、取消、超时或刷新失败时
/// 释放本次账户锁并返回错误
#[gui_macros::command]
pub async fn lobby_prepare(app: AppHandle) -> Result<LobbyViewDto, String> {
    let id = crate::windows_manager::registry::uuid_for_kind("lobby").unwrap();
    let model =
        crate::windows_manager::lifecycle::window_model_or_insert(&id, || LobbyModel::new(app.clone()))
            .ok_or(err_keys::MODEL_MISSING)?;
    let _operation = model.gate.lock().await;
    if model.cancel.is_cancelled() {
        return Err(err_keys::LOBBY_CLOSED.into());
    }
    let mut view = model.view.lock().unwrap().clone();
    if !view.account_uuid.is_empty() {
        view.installed = install::installed();
        view.local_games = model.local_games();
        view.local_scanning = model.local_scanning();
        view.frp = frp::dto(&model);
        return Ok(view);
    }
    let lease = mml_auth::auths::lock_current().ok_or(err_keys::LOBBY_ACCOUNT)?;
    if lease.key.auth_type != mml_auth::AuthType::OAuth {
        return Err(err_keys::LOBBY_ACCOUNT.into());
    }
    let mut account = mml_auth::auths::get(&lease.key.uuid, lease.key.auth_type)
        .ok_or(err_keys::LOBBY_ACCOUNT)?;
    let key = lease.key.clone();
    *model.lease.lock().unwrap() = Some(lease);
    crate::windows::account::emit_account_change(&app);
    let verified = tokio::select! {
        _ = model.cancel.cancelled() => Err(err_keys::LOBBY_CLOSED.to_string()),
        result = tokio::time::timeout(Duration::from_secs(60), account.refresh(model.cancel.clone())) =>
            result.map_err(|_| err_keys::LOBBY_ACCOUNT.to_string()).and_then(|r| r.map_err(|e| e.to_string())),
    };
    if let Err(error) = verified {
        model.lease.lock().unwrap().take();
        crate::windows::account::emit_account_change(&app);
        return Err(error);
    }
    if model.cancel.is_cancelled() || account.get_key() != key {
        model.lease.lock().unwrap().take();
        crate::windows::account::emit_account_change(&app);
        return Err(err_keys::LOBBY_ACCOUNT.into());
    }
    account.save();
    // 账户验证成功后才开实时扫描，验证失败 / 关窗不会留下监听线程
    let _ = model.set_local_scan(true);
    let mut view = model.view.lock().unwrap();
    view.account = account.user_name;
    view.account_uuid = key.uuid;
    view.state.state = "stopped".into();
    view.installed = install::installed();
    view.local_games = model.local_games();
    view.local_scanning = model.local_scanning();
    view.frp = frp::dto(&model);
    Ok(view.clone())
}

/// 获取大厅快照，顺带把当前会话的最新状态合进去
///
/// # 返回值
///
/// 当前账户、房间、成员、节点与下载进度；窗口已关闭或请求本机陶瓦失败返回错误
#[gui_macros::command]
pub async fn lobby_status() -> Result<LobbyViewDto, String> {
    let model = model::get()?;
    model.check()?;
    let session = model.session.lock().unwrap().clone();
    if let Some(session) = session {
        let state = tokio::select! {
            _ = model.cancel.cancelled() => return Err(err_keys::LOBBY_CLOSED.into()),
            state = session.state() => state?,
        };
        let current = model.session.lock().unwrap();
        let mut view = model.view.lock().unwrap();
        model::accept_state(current.as_ref(), &session, &mut view, state);
    }
    let mut view = model.view.lock().unwrap();
    view.installed = install::installed();
    view.local_games = model.local_games();
    view.local_scanning = model.local_scanning();
    view.frp = frp::dto(&model);
    Ok(view.clone())
}

/// 下载并启动陶瓦，取版本与公共节点
///
/// # 返回值
///
/// 陶瓦就绪后的大厅视图；下载、解包或启动失败返回错误
#[gui_macros::command]
pub async fn lobby_start() -> Result<LobbyViewDto, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    let current = model.session.lock().unwrap().clone();
    if let Some(current) = current {
        let status = tokio::select! {
            _ = model.cancel.cancelled() => return Err(err_keys::LOBBY_CLOSED.into()),
            state = current.state() => state,
        };
        if status.is_err() {
            model.session.lock().unwrap().take();
        }
    }
    if model.session.lock().unwrap().is_none() {
        model::reset_view(&mut model.view.lock().unwrap());
        let (session, version) = runtime::Session::start(&model).await?;
        {
            let mut current = model.session.lock().unwrap();
            model.check()?;
            *current = Some(session);
        }
        let mut view = model.view.lock().unwrap();
        view.version = version;
        view.ready = true;
        view.state.index = 0;
    }
    let nodes = tokio::select! {
        _ = model.cancel.cancelled() => return Err(err_keys::LOBBY_CLOSED.into()),
        nodes = runtime::nodes() => nodes,
    };
    model.view.lock().unwrap().nodes = nodes;
    lobby_status().await
}

/// 下载并校验陶瓦，先不启动
///
/// # 返回值
///
/// 安装完成后的视图；平台不支持、下载或校验失败返回错误
#[gui_macros::command]
pub async fn lobby_install() -> Result<LobbyViewDto, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    runtime::install(&model).await?;
    lobby_status().await
}

/// 开 / 关本机局域网实时扫描
///
/// - `enable`: true 打开监听，false 停止；已检测到的列表保留到超时
///
/// # 返回值
///
/// 切换成功返回 `Ok(())`；窗口已关闭或监听启动失败返回错误
#[gui_macros::command]
pub fn lobby_local_scan(enable: bool) -> Result<(), String> {
    let model = model::get()?;
    model.check()?;
    model.set_local_scan(enable)
}

/// 下载 frpc（NATFRP / OpenFRP / 自定义），已就位就跳过
///
/// - `kind`: 启动来源
///
/// # 返回值
///
/// 下载完成后的视图；平台不支持、下载、校验或解包失败返回错误
#[gui_macros::command]
pub async fn lobby_frp_download(kind: String) -> Result<LobbyViewDto, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::ensure(&model, &kind).await?;
    lobby_status().await
}

/// 获取某个平台的隧道列表
///
/// - `kind`: natfrp / openfrp
/// - `credential`: NATFRP 访问密钥或 OpenFRP 登录凭据
///
/// # 返回值
///
/// 该账户下的隧道；凭据为空或接口失败返回错误
#[gui_macros::command]
pub async fn lobby_frp_tunnels(
    kind: String,
    credential: String,
) -> Result<Vec<LobbyTunnelDto>, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::tunnels(&kind, &credential).await
}

/// 映射一条隧道：自动下载 frpc 并启动
///
/// - `kind`: natfrp / openfrp
/// - `credential`: NATFRP 访问密钥或 OpenFRP 登录凭据
/// - `tunnel`: 隧道 id
/// - `local_port`: 本地游戏端口；NATFRP 会把生成的配置指到这个端口，OpenFRP 忽略
///
/// # 返回值
///
/// 启动后的视图；已有进程、凭据或 id 非法、平台拒绝时返回错误
#[gui_macros::command]
pub async fn lobby_frp_map(
    kind: String,
    credential: String,
    tunnel: String,
    local_port: Option<u16>,
) -> Result<LobbyViewDto, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::map(&model, &kind, &credential, &tunnel, local_port).await?;
    lobby_status().await
}

/// 删除一条隧道
///
/// - `kind`: natfrp / openfrp
/// - `credential`: 平台凭据
/// - `tunnel`: 隧道 id
///
/// # 返回值
///
/// 删除后重新拉到的隧道列表；凭据或 id 非法、平台拒绝时返回错误
#[gui_macros::command]
pub async fn lobby_frp_delete(
    kind: String,
    credential: String,
    tunnel: String,
) -> Result<Vec<LobbyTunnelDto>, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::delete(&kind, &credential, &tunnel).await
}

/// 获取节点列表
///
/// - `kind`: natfrp / openfrp
/// - `credential`: 平台凭据
///
/// # 返回值
///
/// 节点列表；凭据为空或接口失败返回错误
#[gui_macros::command]
pub async fn lobby_frp_nodes(
    kind: String,
    credential: String,
) -> Result<Vec<LobbyFrpNodeDto>, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::nodes(&kind, &credential).await
}

/// 获取账户信息
///
/// - `kind`: natfrp / openfrp
/// - `credential`: 平台凭据
///
/// # 返回值
///
/// 用户名、用户组等级与隧道数上限；凭据为空或接口失败返回错误
#[gui_macros::command]
pub async fn lobby_frp_account(
    kind: String,
    credential: String,
) -> Result<LobbyFrpAccountDto, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::account(&kind, &credential).await
}

/// OpenFrp 远程登录：打开浏览器授权，拿到 Authorization 后返回
///
/// # 返回值
///
/// 登录后的 Authorization；等待超时或平台失败返回错误
#[gui_macros::command]
pub async fn lobby_frp_login() -> Result<String, String> {
    let login = openfrp_login::request().await?;
    mml_sys::open_helper::open_url(&login.url);
    for _ in 0..(openfrp_login::TIMEOUT_SECS / 2) {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if let Some(authorization) = openfrp_login::poll(&login).await? {
            return Ok(authorization);
        }
    }
    Err(err_keys::LOBBY_FRP_LOGIN_TIMEOUT.into())
}

/// 检测节点延迟
///
/// - `hosts`: 节点地址列表，顺序与返回值一一对应
///
/// # 返回值
///
/// 每个地址的延迟，单位毫秒；0 表示超时或连不上
#[gui_macros::command]
pub async fn lobby_frp_ping(hosts: Vec<String>) -> Vec<u32> {
    frp::ping(&hosts).await
}

/// 创建一条隧道
///
/// - `kind`: natfrp / openfrp
/// - `credential`: 平台凭据
/// - `tunnel`: 隧道参数
///
/// # 返回值
///
/// 创建后重新拉到的隧道列表；凭据为空、参数不合法或平台拒绝时返回错误
#[gui_macros::command]
pub async fn lobby_frp_create(
    kind: String,
    credential: String,
    tunnel: LobbyFrpCreateDto,
) -> Result<Vec<LobbyTunnelDto>, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::create(&kind, &credential, &tunnel).await
}

/// 读取本地保存的 FRP 凭据
///
/// # 返回值
///
/// NATFRP 访问密钥与 OpenFRP 登录凭据；还没保存过时都是空串
#[gui_macros::command]
pub fn lobby_frp_keys() -> LobbyFrpKeysDto {
    keys::get()
}

/// 保存 FRP 凭据到本地，与账户数据库同目录
///
/// - `natfrp`: NATFRP 访问密钥
/// - `openfrp`: OpenFRP 登录凭据
///
/// # 返回值
///
/// 保存成功返回 `Ok(())`；写盘失败返回错误
#[gui_macros::command]
pub fn lobby_frp_keys_save(natfrp: String, openfrp: String) -> Result<(), String> {
    keys::set(natfrp, openfrp)
}

/// 读取自定义 FRP 条目
///
/// # 返回值
///
/// 保存过的全部条目；还没保存过时为空列表
#[gui_macros::command]
pub fn lobby_frp_custom_list() -> Vec<LobbyCustomFrpDto> {
    custom::list()
}

/// 新增或更新一条自定义 FRP 条目
///
/// - `entry`: 条目内容；id 为空表示新增
///
/// # 返回值
///
/// 保存后的全部条目；地址为空、端口为 0 或 id 不存在时返回错误
#[gui_macros::command]
pub fn lobby_frp_custom_save(entry: LobbyCustomFrpDto) -> Result<Vec<LobbyCustomFrpDto>, String> {
    custom::upsert(entry)
}

/// 删除一条自定义 FRP 条目
///
/// - `id`: 条目 id
///
/// # 返回值
///
/// 删除后的全部条目；id 不存在时返回错误
#[gui_macros::command]
pub fn lobby_frp_custom_remove(id: String) -> Result<Vec<LobbyCustomFrpDto>, String> {
    custom::remove(&id)
}

/// 按自定义条目生成 frpc 配置并启动
///
/// - `id`: 条目 id
/// - `local_port`: 本地游戏端口；不传用条目自己的
///
/// # 返回值
///
/// 启动后的视图；条目不存在、已有进程在跑或启动失败返回错误
#[gui_macros::command]
pub async fn lobby_frp_custom_map(
    id: String,
    local_port: Option<u16>,
) -> Result<LobbyViewDto, String> {
    let config = custom::config(&id, local_port)?;
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::start(&model, "custom", &config).await?;
    lobby_status().await
}

/// 启动 frpc
///
/// 自定义来源用配置文本拉起；NATFRP / OpenFRP 走隧道映射。
///
/// - `kind`: 启动来源
/// - `config`: 自定义来源的 frpc 配置文本
///
/// # 返回值
///
/// 启动后的视图；已有进程、配置为空、来源未接入或启动失败返回错误
#[gui_macros::command]
pub async fn lobby_frp_start(kind: String, config: String) -> Result<LobbyViewDto, String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    model.check()?;
    frp::start(&model, &kind, &config).await?;
    lobby_status().await
}

/// 停止 frpc
///
/// # 返回值
///
/// 停止后的视图
#[gui_macros::command]
pub async fn lobby_frp_stop() -> Result<LobbyViewDto, String> {
    let model = model::get()?;
    model.check()?;
    frp::stop(&model);
    lobby_status().await
}

/// 取当前陶瓦会话
///
/// - `model`: 大厅模型
///
/// # 返回值
///
/// 会话句柄；窗口已关闭或还没启动陶瓦返回 `err.lobbyStart`
fn session(model: &Arc<LobbyModel>) -> Result<Arc<runtime::Session>, String> {
    model.check()?;
    model
        .session
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| err_keys::LOBBY_START.into())
}

/// 创建或加入陶瓦房间
///
/// - `action`: `host` 创建、`join` 加入、`leave` 退出
/// - `room`: 加入房间的邀请码
/// - `nodes`: 从当前节点列表选择的附加节点
///
/// # 返回值
///
/// 控制请求成功返回 `Ok(())`；参数或当前房间状态不允许返回 `err.lobbyState`
#[gui_macros::command]
pub async fn lobby_room_action(
    action: String,
    room: String,
    nodes: Vec<String>,
) -> Result<(), String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    let session = session(&model)?;
    let view = model.view.lock().unwrap().clone();
    tokio::select! {
        _ = model.cancel.cancelled() => Err(err_keys::LOBBY_CLOSED.into()),
        result = room::perform(&session, &view, &action, &room, &nodes) => result,
    }
}

/// 用大厅锁定的账户启动所选实例，加入方自动连接本机转发端口
///
/// - `app`: 应用句柄，游戏启动事件经它广播
/// - `uuid`: 用户选择的实例
///
/// # 返回值
///
/// 启动已提交返回 `Ok(())`；房间地址或状态不允许、窗口已关闭返回错误
#[gui_macros::command]
pub async fn lobby_launch_game(app: AppHandle, uuid: String) -> Result<(), String> {
    let model = model::get()?;
    let _operation = model.gate.lock().await;
    let session = session(&model)?;
    let state = tokio::select! {
        _ = model.cancel.cancelled() => return Err(err_keys::LOBBY_CLOSED.into()),
        result = session.state() => result?,
    };
    let auto = match state.state.as_str() {
        "guest-ok" => mml_game::game_launch::AutoJoinType::Server(Arc::new(runtime::join_server(
            state.address.as_deref().ok_or(err_keys::LOBBY_STATE)?,
        )?)),
        "waiting" | "host-scanning" | "host-starting" | "host-ok" => {
            mml_game::game_launch::AutoJoinType::None
        }
        _ => return Err(err_keys::LOBBY_STATE.into()),
    };
    model.check()?;
    let key = model
        .lease
        .lock()
        .unwrap()
        .as_ref()
        .ok_or(err_keys::LOBBY_CLOSED)?
        .key
        .clone();
    crate::windows::main::launch::launch_game(
        app,
        uuid,
        None,
        None,
        Some(false),
        None,
        // 大厅没有更新确认弹窗，同步时按清单全部更新
        Vec::new(),
        // 大厅不弹启动命令确认，按实例配置直接执行
        None,
        // 大厅不是图形调试器的入口，也不开 JVM 调试
        mml_game::game_launch::LaunchDebugger::None,
        None,
        Some((key, auto)),
    )
    .await
}

/// 释放大厅会话，单窗口页面离开时调用
///
/// 联机进行中不释放，页面切回时接回同一个会话。
#[gui_macros::command]
pub fn lobby_close() {
    let _ = crate::windows_manager::lifecycle::drop_model_for_kind("lobby");
}

/// 后台联机会话：大厅窗口关着、房间还在时给主窗口标题栏显示状态按钮
///
/// 窗口关着时没人轮询，这里顺带刷新一次陶瓦状态，房间结束后按钮跟着消失。
///
/// # 返回值
///
/// 房间码、状态与人数；窗口还开着、没有会话或陶瓦已连不上时返回 `None`
#[gui_macros::command]
pub async fn lobby_background() -> Option<LobbyBackgroundDto> {
    let model = model::get().ok()?;
    if crate::windows_manager::lifecycle::app_has_window("mml-lobby") {
        return None;
    }
    if model.session.lock().unwrap().is_none() {
        return None;
    }
    // 状态拉不到说明陶瓦已经没了，别再挂一个过期的按钮
    lobby_status().await.ok()?;
    if !model.in_room() {
        return None;
    }
    let view = model.view.lock().unwrap();
    Some(LobbyBackgroundDto {
        room: view.state.room.clone().unwrap_or_default(),
        state: view.state.state.clone(),
        members: view.state.profiles.len() as i32,
    })
}

/// 关闭真实窗口前的收尾：联机进行中只收起界面
///
/// 房间已就绪时模型留在窗口模型表里，陶瓦会话与账户锁一起留到退出房间或退出应用；
/// 否则照常取消任务、释放账户。
pub(crate) fn cancel() {
    if let Ok(model) = model::get() {
        if model.in_room() {
            return;
        }
        model.close();
    }
}

/// 应用退出前收掉大厅：后台保留的会话也在这里结束
pub(crate) fn shutdown() {
    if let Ok(model) = model::get() {
        model.close();
    }
}
