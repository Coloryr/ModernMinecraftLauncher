//! 大厅会话随窗口释放，下载、HTTP 请求和账户锁同寿命。

use super::frp;
use super::local::{self, LocalScan, SeenGames};
use super::runtime::Session;
use crate::{
    dtos::{LobbyLocalGameDto, LobbyStateDto, LobbyViewDto},
    err_keys,
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

/// 大厅窗口的模型：账户锁、陶瓦会话与最近一次视图快照
pub(crate) struct LobbyModel {
    /// 应用句柄，账户锁状态变更经它广播
    pub app: AppHandle,
    /// 窗口关闭时取消，下载与 HTTP 请求都靠它收手
    pub cancel: CancellationToken,
    /// 串行化窗口内的操作，准备账户、启动陶瓦、房间操作与启动游戏互斥
    pub gate: tokio::sync::Mutex<()>,
    /// 本次窗口持有的账户锁，窗口关闭或验证失败时释放
    pub lease: Mutex<Option<mml_auth::auths::CurrentUserGuard>>,
    /// 最近一次视图快照，命令与轮询都读写它
    pub view: Mutex<LobbyViewDto>,
    /// 当前陶瓦会话，未启动时为 `None`
    pub(super) session: Mutex<Option<Arc<Session>>>,
    /// 本机局域网游戏检测结果，停止监听后仍保留
    pub(super) local_games: SeenGames,
    /// 常驻局域网监听，关闭开关时为 `None`
    pub(super) local: Mutex<Option<LocalScan>>,
    /// 正在运行的 frpc，未启动时为 `None`
    pub(super) frp: Mutex<Option<frp::FrpProcess>>,
    /// frpc 最近日志，进程退出后仍保留给界面看
    pub(super) frp_log: Arc<Mutex<VecDeque<String>>>,
    /// frpc 识别到的外网地址，每次启动清空
    pub(super) frp_address: Arc<Mutex<String>>,
    /// frpc 下载状态：是否在下载，以及百分比
    pub(super) frp_download: Mutex<(bool, u32)>,
}

impl LobbyModel {
    /// 建一个还没验证账户、也没启动陶瓦的模型
    ///
    /// - `app`: 应用句柄
    ///
    /// # 返回值
    ///
    /// 空会话、空账户锁的模型
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            cancel: CancellationToken::new(),
            gate: tokio::sync::Mutex::new(()),
            lease: Mutex::new(None),
            view: Mutex::new(LobbyViewDto::default()),
            session: Mutex::new(None),
            local_games: local::new_games(),
            local: Mutex::new(None),
            frp: Mutex::new(None),
            frp_log: Arc::new(Mutex::new(VecDeque::new())),
            frp_address: Arc::new(Mutex::new(String::new())),
            frp_download: Mutex::new((false, 0)),
        }
    }

    /// 当前是否正在实时扫描本机局域网
    ///
    /// # 返回值
    ///
    /// 正在监听时返回 `true`
    pub fn local_scanning(&self) -> bool {
        self.local.lock().unwrap().is_some()
    }

    /// 取当前仍有效的局域网游戏
    ///
    /// # 返回值
    ///
    /// 仍有效的局域网游戏；没有时为空表
    pub fn local_games(&self) -> Vec<LobbyLocalGameDto> {
        local::snapshot(&self.local_games)
    }

    /// 开 / 关实时扫描
    ///
    /// - `enable`: true 启动监听，false 停止监听；已有的游戏列表保留到超时
    ///
    /// # 返回值
    ///
    /// 启动监听失败返回 `err.lobbyScan`
    pub fn set_local_scan(&self, enable: bool) -> Result<(), String> {
        let mut guard = self.local.lock().unwrap();
        if enable {
            if guard.is_none() {
                *guard = LocalScan::start(self.local_games.clone());
                if guard.is_none() {
                    return Err(err_keys::LOBBY_SCAN.into());
                }
            }
        } else {
            guard.take();
        }
        Ok(())
    }

    /// 是否正在进行联机：房间已就绪或正在加入
    ///
    /// 关窗时据此决定模型要不要留到后台；等待建房与已停止都不算联机。
    pub(crate) fn in_room(&self) -> bool {
        if self.session.lock().unwrap().is_none() {
            return false;
        }
        let state = self.view.lock().unwrap().state.state.clone();
        matches!(state.as_str(), "host-ok" | "guest-starting" | "guest-ok")
    }

    /// 窗口是否还能用：已取消或还没验证账户都算关闭
    ///
    /// # 返回值
    ///
    /// 可用返回 `Ok(())`，否则返回 `err.lobbyClosed`
    pub fn check(&self) -> Result<(), String> {
        if self.cancel.is_cancelled() || self.view.lock().unwrap().account_uuid.is_empty() {
            Err(err_keys::LOBBY_CLOSED.into())
        } else {
            Ok(())
        }
    }

    /// 取消窗口任务、释放账户锁并丢掉会话，可重复调用
    ///
    /// 联机进行中关窗不走到这里：模型留在窗口模型表里接着跑，见大厅的 `cancel`
    /// 与窗口模型的释放逻辑。
    pub fn close(&self) {
        if self.cancel.is_cancelled() {
            return;
        }
        self.cancel.cancel();
        self.lease.lock().unwrap().take();
        crate::windows::account::emit_account_change(&self.app);
        self.session.lock().unwrap().take();
        self.local.lock().unwrap().take();
        frp::stop(self);
    }
}

impl Drop for LobbyModel {
    /// 模型释放时按关窗处理，别把账户锁和陶瓦进程漏出去
    fn drop(&mut self) {
        self.close();
    }
}

/// 取大厅窗口的模型
///
/// # 返回值
///
/// 模型句柄；窗口还没建或不在了返回 `err.lobbyClosed`
pub(super) fn get() -> Result<Arc<LobbyModel>, String> {
    crate::windows_manager::lifecycle::model_for_kind("lobby").ok_or_else(|| err_keys::LOBBY_CLOSED.into())
}

/// 只接受当前连接的状态，旧轮询不能更新刚重建的会话
///
/// - `current`: 模型当前持有的会话，可能是换过的那一个
/// - `source`: 本次状态来自哪个会话
/// - `view`: 待更新的视图
/// - `state`: 本次拉到的状态
pub(super) fn accept_state(
    current: Option<&Arc<Session>>,
    source: &Arc<Session>,
    view: &mut LobbyViewDto,
    state: LobbyStateDto,
) {
    if current.is_some_and(|current| Arc::ptr_eq(current, source))
        && state.index >= view.state.index
    {
        view.state = state;
    }
}

/// 新工作进程的状态序号从零开始，连同前端世代一起重置
///
/// - `view`: 待重置的视图
pub(super) fn reset_view(view: &mut LobbyViewDto) {
    view.session_generation += 1;
    view.ready = false;
    view.version.clear();
    view.state = LobbyStateDto {
        state: "stopped".into(),
        ..Default::default()
    };
}
