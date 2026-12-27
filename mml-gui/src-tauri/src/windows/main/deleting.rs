//! 正在删除的实例
//!
//! 删除挪回收站要几秒到几十秒，这期间内核列表里还有它；在 `main_get_instances` 这张表上
//! 挡掉，各窗口的下拉就都同步。删除失败时标记随守卫撤销，再发变更把列表放回来。

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use uuid::Uuid;

/// 正在删除的实例；进程级一份，与窗口无关
static DELETING: LazyLock<Mutex<HashSet<Uuid>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// 「删除中」的标记，丢弃即撤销
pub(crate) struct Deleting(
    /// 被标记的实例 uuid
    Uuid,
);

impl Drop for Deleting {
    fn drop(&mut self) {
        if let Ok(mut set) = DELETING.lock() {
            set.remove(&self.0);
        }
    }
}

/// 标记一个实例开始删除
///
/// - `instance`: 实例 uuid
///
/// # 返回值
///
/// 标记成功返回守卫，丢弃后标记撤销；同一实例已经在删时返回 `None`
pub(crate) fn begin(instance: Uuid) -> Option<Deleting> {
    let mut set = DELETING.lock().unwrap();
    if !set.insert(instance) {
        return None;
    }

    drop(set);
    // 守卫必须在锁释放之后才造出来：丢弃它会去拿同一把锁，边持锁边丢就是自死锁
    Some(Deleting(instance))
}

/// 这个实例是不是正在删除
///
/// - `instance`: 实例 uuid
///
/// # 返回值
///
/// 正在删返回 `true`，删除结束或被撤销后返回 `false`
pub(crate) fn is_deleting(instance: &Uuid) -> bool {
    DELETING
        .lock()
        .map(|set| set.contains(instance))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_only_while_guarded() {
        let id = Uuid::new_v4();
        assert!(!is_deleting(&id));
        let guard = begin(id).expect("首次标记");
        assert!(is_deleting(&id));
        drop(guard);
        assert!(!is_deleting(&id));
    }

    #[test]
    fn second_begin_is_rejected() {
        let id = Uuid::new_v4();
        let guard = begin(id).expect("首次标记");
        assert!(begin(id).is_none());
        drop(guard);
        assert!(begin(id).is_some());
    }

    #[test]
    fn other_instances_are_not_affected() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let guard = begin(a).expect("首次标记");
        assert!(!is_deleting(&b));
        drop(guard);
        assert!(!is_deleting(&a));
    }
}
