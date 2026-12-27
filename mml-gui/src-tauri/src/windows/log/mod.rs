//! 游戏日志窗口：实例运行日志与历史日志文件的查看
//!
//! 实时日志走全局 `game-log` 事件（壳层订阅 mml-core 的 `add_run_log` 转发，前端按实例 uuid
//! 过滤）；历史运行日志复用 `main_get_game_log`；本模块补 logs 与 crash-reports 目录的浏览。
//! **一个实例一个日志窗口**：身份由实例 uuid 派生、打开时锁定，重复打开只聚焦。
//!
//! **日志行转换也归本模块**：`log_line_from_item` 与 `forward_run_log` / `emit_game_log` /
//! `emit_log_line` 都在这里，主窗口只管开窗入口与启动 / 退出时推一行状态。

mod emit;
pub(crate) mod read;
pub(crate) mod setting;

pub(crate) use self::emit::{
    LOG_FLUSH_INTERVAL_MS, emit_log_line, flush_pending_logs, forward_run_log,
};
