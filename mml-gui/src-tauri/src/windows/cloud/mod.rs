//! 云同步窗口与命令
//!
//! 命令都带 `ipc_group("cloud")`，前端是 `commands.cloud.*`。
//!
//! 存档同步只在实例停止时运行，窗口关闭时取消网络请求；取消令牌登记在 ops，不挂资源窗口的模型。

pub(crate) mod auto;
pub(crate) mod config_sync;
pub(crate) mod emit;
pub(crate) mod files;
pub(crate) mod links;
pub(crate) mod ops;
pub(crate) mod saves;
pub(crate) mod storage;

pub(crate) use ops::cancel_ops;
