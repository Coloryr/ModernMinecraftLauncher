//! 实例启动、服务器包导入、实例云同步三者的进程级互斥
//!
//! 粒度不同：启动与同步按实例，导入是全局的 —— 导入要整份覆盖实例文件，
//! 任何在跑的启动都可能读到写了一半的目录。导入成功后由重启的新进程接管，
//! 那一次会一直占着导入位，旧进程不再允许启动。

use crate::err_keys;
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
};
use uuid::Uuid;

/// 进程级互斥状态，所有窗口的命令共用这一份
static GATE: LazyLock<Gate> = LazyLock::new(Gate::default);

/// 启动、导入与同步共用的互斥状态。
#[derive(Default)]
struct State {
    /// 从读取快照到启动线程收工的实例，文件占用按它算。
    launching: HashSet<Uuid>,
    /// 已经拉起进程的实例：启动后命令可能还在跑，但界面不该再显示"启动中"。
    started: HashSet<Uuid>,
    /// 正在同步存档，阻止启动与第二次同步。
    syncing: HashSet<Uuid>,
    /// 正在导入或等待重启。
    importing: bool,
}

/// 保护进程内所有实例的启动、导入与同步操作。
#[derive(Default)]
struct Gate {
    /// 启动与导入共用的短时状态锁。
    state: Mutex<State>,
}

/// 覆盖读取配置到完成启动的预约，任何退出路径都会释放。
pub(super) struct LaunchGuard<'a> {
    /// 本次登记所属的状态锁。
    gate: &'a Gate,
    /// 本次启动的实例。
    uuid: Uuid,
}

/// 同步期间持有的实例文件预约。
pub(crate) struct SyncGuard<'a> {
    /// 本次同步所属的状态锁。
    gate: &'a Gate,
    /// 本次同步的实例。
    uuid: Uuid,
}

impl Drop for SyncGuard<'_> {
    fn drop(&mut self) {
        self.gate.state.lock().unwrap().syncing.remove(&self.uuid);
    }
}

impl Drop for LaunchGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.gate.state.lock().unwrap();
        state.launching.remove(&self.uuid);
        state.started.remove(&self.uuid);
    }
}

/// 导入失败时释放预约，成功后保持到进程重启。
pub(crate) struct ImportGuard<'a> {
    /// 本次导入所属的状态锁。
    gate: &'a Gate,
    /// 成功后保持禁止启动，直到进程重启。
    committed: bool,
}

impl ImportGuard<'_> {
    /// 标记配置已导入，禁止旧进程继续启动实例。
    pub(crate) fn commit(&mut self) {
        self.committed = true;
    }
}

impl Drop for ImportGuard<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.gate.state.lock().unwrap().importing = false;
        }
    }
}

impl Gate {
    /// 预约实例文件同步：导入、运行、同实例启动或同步中时拒绝
    fn sync(&self, uuid: Uuid) -> Result<SyncGuard<'_>, String> {
        let mut state = self.state.lock().unwrap();
        if state.importing || state.launching.contains(&uuid) || state.syncing.contains(&uuid) {
            return Err(err_keys::INSTANCE_BUSY.into());
        }
        if mml_game::is_running(&uuid) {
            return Err(err_keys::INSTANCE_RUNNING.into());
        }
        state.syncing.insert(uuid);
        Ok(SyncGuard { gate: self, uuid })
    }

    /// 预约实例启动：导入、同实例同步、已在运行或已在启动中时拒绝
    fn launch(&self, uuid: Uuid) -> Result<LaunchGuard<'_>, String> {
        let mut state = self.state.lock().unwrap();
        if state.importing {
            return Err(err_keys::SERVER_PACK_BUSY.into());
        }
        if state.syncing.contains(&uuid) {
            return Err(err_keys::INSTANCE_BUSY.into());
        }
        if mml_game::is_running(&uuid) || !state.launching.insert(uuid) {
            return Err(err_keys::INSTANCE_RUNNING.into());
        }
        state.started.remove(&uuid);
        Ok(LaunchGuard { gate: self, uuid })
    }

    /// 实例是否还占着启动线程
    fn launching(&self, uuid: Uuid) -> bool {
        self.state.lock().unwrap().launching.contains(&uuid)
    }

    /// 实例是否还在进程没起来的启动阶段
    fn starting(&self, uuid: Uuid) -> bool {
        if mml_game::is_running(&uuid) {
            return false;
        }
        let state = self.state.lock().unwrap();
        state.launching.contains(&uuid) && !state.started.contains(&uuid)
    }

    /// 标记进程已经拉起；只对还在启动线程里的实例生效
    fn mark_started(&self, uuid: Uuid) {
        let mut state = self.state.lock().unwrap();
        if state.launching.contains(&uuid) {
            state.started.insert(uuid);
        }
    }

    /// 预约全局导入：已有导入、启动、同步或运行中的实例时拒绝
    fn import(&self) -> Result<ImportGuard<'_>, String> {
        let mut state = self.state.lock().unwrap();
        if state.importing
            || !state.launching.is_empty()
            || !state.syncing.is_empty()
            || !mml_game::get_running_instances().is_empty()
        {
            return Err(err_keys::SERVER_PACK_BUSY.into());
        }
        state.importing = true;
        Ok(ImportGuard {
            gate: self,
            committed: false,
        })
    }
}

/// 预约实例启动
///
/// - `uuid`: 待启动的实例
///
/// # 返回值
///
/// 启动预约；正在导入、同实例同步或实例已在运行时返回错误
pub(super) fn begin_launch(uuid: Uuid) -> Result<LaunchGuard<'static>, String> {
    GATE.launch(uuid)
}

/// 实例是否处于启动准备中
///
/// - `uuid`: 实例 uuid
///
/// # 返回值
///
/// 实例是否仍占着启动线程，包括进程起来后的启动后命令
///
/// 文件操作按它判断占用；界面显示用 is_starting，进程起来后就不再显示启动中。
///
/// - `uuid`: 实例 uuid
///
/// # 返回值
///
/// 启动线程还没收工时返回 true
pub(crate) fn is_launching(uuid: Uuid) -> bool {
    GATE.launching(uuid)
}

/// 实例是否还在"进程没起来"的启动阶段
///
/// 进程已经拉起，或启动线程已经跑了 End / Post 时返回 false。
/// 界面按钮、实例列表用它，避免启动后命令还没跑完时一直卡在启动中。
///
/// - `uuid`: 实例 uuid
///
/// # 返回值
///
/// 进程还没起来且启动线程还没跑到 End 时返回 true
pub(crate) fn is_starting(uuid: Uuid) -> bool {
    GATE.starting(uuid)
}

/// 标记实例进程已经拉起
///
/// 启动线程还要继续跑启动后命令，文件占用不释放，但界面可以切到"运行中"。
///
/// - `uuid`: 实例 uuid
pub(crate) fn mark_started(uuid: Uuid) {
    GATE.mark_started(uuid);
}

/// 预约服务器包导入
///
/// # 返回值
///
/// 导入预约；已有导入、启动、同步或运行中的实例时返回错误
pub(crate) fn import_guard() -> Result<ImportGuard<'static>, String> {
    GATE.import()
}

/// 同步存档时阻止启动和同实例的重叠同步。
///
/// - `uuid`: 本地实例 UUID
///
/// # 返回值
///
/// 任务结束自动释放的预约；运行、启动或导入中返回占用错误。
pub(crate) fn begin_sync(uuid: Uuid) -> Result<SyncGuard<'static>, String> {
    GATE.sync(uuid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_blocks_launch_import_and_second_sync_until_released() {
        let gate = Gate::default();
        let uuid = Uuid::new_v4();
        let sync = gate.sync(uuid).unwrap();
        assert!(gate.launch(uuid).is_err());
        assert!(gate.sync(uuid).is_err());
        assert!(gate.import().is_err());
        assert!(gate.launch(Uuid::new_v4()).is_ok());
        drop(sync);
        let launch = gate.launch(uuid).unwrap();
        assert!(gate.sync(uuid).is_err());
        drop(launch);
        let import = gate.import().unwrap();
        assert!(gate.sync(uuid).is_err());
        drop(import);
        assert!(gate.sync(uuid).is_ok());
    }

    #[test]
    fn import_and_launch_reservations_are_exclusive() {
        let gate = Gate::default();
        let uuid = Uuid::new_v4();
        let launch = gate.launch(uuid).unwrap();
        assert!(gate.launch(uuid).is_err());
        assert!(gate.import().is_err());
        drop(launch);
        let import = gate.import().unwrap();
        assert!(gate.launch(uuid).is_err());
        assert!(gate.import().is_err());
        drop(import);
        assert!(gate.launch(uuid).is_ok());
    }

    #[test]
    fn started_hides_starting_but_keeps_file_gate() {
        let gate = Gate::default();
        let uuid = Uuid::new_v4();
        let launch = gate.launch(uuid).unwrap();
        assert!(gate.starting(uuid), "进程没起来时应显示启动中");
        assert!(gate.launching(uuid), "启动线程还在跑时文件占用应保留");

        gate.mark_started(uuid);
        assert!(!gate.starting(uuid), "进程起来后界面不应再显示启动中");
        assert!(gate.launching(uuid), "启动后命令还没跑完时文件占用应保留");
        assert!(gate.launch(uuid).is_err(), "启动线程没结束前不能重复启动");

        drop(launch);
        assert!(!gate.launching(uuid));
        assert!(!gate.starting(uuid));
    }

    #[test]
    fn successful_import_rejects_launches_until_restart() {
        let gate = Gate::default();
        let mut import = gate.import().unwrap();
        import.commit();
        drop(import);
        std::thread::scope(|scope| {
            scope
                .spawn(|| assert!(gate.launch(Uuid::new_v4()).is_err()))
                .join()
                .unwrap();
        });
        assert!(gate.import().is_err());
    }
}
