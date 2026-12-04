//! 云同步窗口正在跑的请求登记表。
//!
//! 取消令牌不能挂资源窗口的模型：那个模型属于资源管理窗口，关它会掐断云同步，
//! 而关云窗口反倒取消不了。

use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio_util::sync::CancellationToken;

/// 云同步窗口里正在跑的请求，关窗时统一取消
///
/// 取消令牌**不能**挂资源窗口的模型：那个模型属于资源管理窗口，关它会把云同步掐断，
/// 而关云窗口反倒取消不了。
static CLOUD_OPS: LazyLock<Mutex<HashMap<u64, CancellationToken>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 下一个请求的序号
static NEXT_OP: AtomicU64 = AtomicU64::new(0);

/// 一次云同步请求的守卫，Drop 时把令牌摘掉
pub(super) struct OpGuard {
    /// 本请求的序号
    id: u64,
    /// 本请求的取消令牌
    token: CancellationToken,
}

impl OpGuard {
    /// 本请求的取消令牌，交给 tokio::select! 用
    ///
    /// # 返回值
    ///
    /// 与本请求共享取消状态的一份令牌
    pub(super) fn token(&self) -> CancellationToken {
        self.token.clone()
    }
}

impl Drop for OpGuard {
    /// 请求结束或被打断时把令牌从表里摘掉
    fn drop(&mut self) {
        CLOUD_OPS.lock().unwrap().remove(&self.id);
    }
}

/// 登记一个在跑的请求
///
/// # 返回值
///
/// 见 [`OpGuard`]
pub(super) fn begin_op() -> OpGuard {
    let id = NEXT_OP.fetch_add(1, Ordering::Relaxed);
    let token = CancellationToken::new();
    CLOUD_OPS.lock().unwrap().insert(id, token.clone());
    OpGuard { id, token }
}

/// 取消云同步窗口里正在跑的上传 / 下载
///
/// 上传没有断点续传，取消后已传完的文件留在云端，清单最后才写，不会写成半份。
#[gui_macros::ipc_group("cloud")]
#[gui_macros::command]
pub fn resource_cloud_cancel() {
    cancel_ops();
}

/// 取消云同步窗口里全部在跑的请求，关窗前调用
pub(crate) fn cancel_ops() {
    for (_, token) in CLOUD_OPS.lock().unwrap().iter() {
        token.cancel();
    }
}
