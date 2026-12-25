//! 游戏启动统计
//! 统计启动器的启动次数、成功/失败次数、总游戏时长以及每次启动的时间段

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, LazyLock, Mutex, OnceLock, RwLock, atomic::AtomicBool},
    time::SystemTime,
};

use chrono::{DateTime, Local, TimeDelta};
use uuid::Uuid;

mod events;
mod file;
mod lifecycle;
mod save;
mod time;

/// 统计数据共享句柄
pub type GameCountObj = Arc<RwLock<CountObj>>;

/// 统计数据文件路径
pub(super) static COUNT_FILE: OnceLock<PathBuf> = OnceLock::new();
/// 统计线程运行标志
pub(super) static IS_RUN: AtomicBool = AtomicBool::new(false);
/// 是否正在保存数据
pub(super) static IS_SAVE: AtomicBool = AtomicBool::new(false);

/// 统计数据
pub(super) static COUNT: LazyLock<GameCountObj> =
    LazyLock::new(|| Arc::new(RwLock::new(CountObj::default())));

/// 上次读 / 写统计文件时的指纹：修改时间 + 长度
///
/// 用户可能在启动器运行期间手动替换 `count.dat`；落盘前对一下指纹，
/// 变了就不写，免得把人家的文件盖掉。
pub(super) static FILE_STAMP: LazyLock<Mutex<Option<(SystemTime, u64)>>> =
    LazyLock::new(|| Mutex::new(None));

/// 启动时统计文件是否读成功
///
/// 读不出来时（文件坏了、或者正被别的程序替换）这次运行**不落盘**，
/// 否则退出时的保存会把用户原来的文件盖掉。
pub(super) static READ_OK: AtomicBool = AtomicBool::new(true);

/// 正在运行的游戏及其上次统计时间
pub(super) static TIME_LIST: LazyLock<Mutex<HashMap<Uuid, DateTime<Local>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 落盘到 COUNT_DATA_FILE 的统计总表
#[derive(Clone, Debug)]
pub struct CountObj {
    /// 累计启动次数，含成功与失败
    pub launch_count: i64,
    /// 启动成功次数
    pub launch_done_count: i64,
    /// 启动失败次数
    pub launch_error_count: i64,
    /// 所有实例累计的游戏时长
    pub all_time: TimeDelta,
    /// 每个实例的运行时间段，按 uuid 分组
    pub game_runs: HashMap<Uuid, Vec<GameTimeData>>,
    /// 每个实例的启动记录，按 uuid 分组
    pub launch_logs: HashMap<Uuid, Vec<LaunchLogData>>,
    /// 实例名快照，按 uuid 分组；实例删掉后仍能显示名字
    pub game_names: HashMap<Uuid, String>,
    /// 实例的版本快照，按 uuid 分组；按游戏版本 / 加载器统计时用它
    pub game_meta: HashMap<Uuid, GameMetaData>,
}

impl Default for CountObj {
    /// 全字段取默认值
    fn default() -> Self {
        Self {
            launch_count: 0,
            launch_done_count: 0,
            launch_error_count: 0,
            all_time: TimeDelta::zero(),
            game_runs: HashMap::new(),
            launch_logs: HashMap::new(),
            game_names: HashMap::new(),
            game_meta: HashMap::new(),
        }
    }
}

/// 实例的版本快照
///
/// 统计窗口按游戏版本 / 加载器分组时用；实例删掉后仍保留最后一次记下的值。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameMetaData {
    /// 游戏版本号，如 1.21.1
    pub version: String,
    /// 加载器 ID，取 LoaderType::id，如 fabric；空串表示还没记过
    pub loader: String,
    /// 加载器版本号，原版为空串
    pub loader_version: String,
}

/// 一次游戏运行的时间段
#[derive(Clone, Debug)]
pub struct GameTimeData {
    /// 是否仍在运行，关闭后置 `false`
    pub now: bool,
    /// 开始时间，本地时区
    pub start_time: DateTime<Local>,
    /// 结束时间，本地时区；仍在运行时等于开始时间
    pub stop_time: DateTime<Local>,
}

/// 一条启动记录
#[derive(Clone, Debug)]
pub struct LaunchLogData {
    /// 记录时间，本地时区
    pub time: DateTime<Local>,
    /// 是否为错误日志；当前与原版一致，失败也记 `false`
    pub error: bool,
}

pub use self::events::{game_close, launch_done, launch_error};
pub use self::file::merge_file;
pub(crate) use self::lifecycle::{remember_meta, remember_name};
pub use self::lifecycle::{get_count, init, stop};
pub use self::save::save_async;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    use chrono::{Local, TimeZone};
    use mml_names::names;
    use mml_nbt::nbt_file::NbtFile;

    use crate::game_count::file::parse_file;
    use crate::game_count::lifecycle::disk_more_than;
    use crate::game_count::time::{date_to_ticks, ticks_to_date};

    /// 跨零点的刻度往返：日期与时刻都不能被时区换算挪走
    #[test]
    fn ticks_round_trip_across_midnight() {
        let before = Local
            .with_ymd_and_hms(2026, 9, 19, 23, 59, 58)
            .single()
            .unwrap();
        let after = Local
            .with_ymd_and_hms(2026, 9, 20, 0, 0, 3)
            .single()
            .unwrap();

        let back_before = ticks_to_date(date_to_ticks(before));
        let back_after = ticks_to_date(date_to_ticks(after));

        assert_eq!(back_before.naive_local(), before.naive_local());
        assert_eq!(back_after.naive_local(), after.naive_local());
        assert_eq!((back_after - back_before).num_seconds(), 5);
    }

    /// 读 ColorMC 生成的 count.dat：里面有一条 09-19 13:45 → 09-20 00:35 的记录，
    /// 按时区换算成 UTC 再转回来会整体偏一天，必须按本地墙上时间原样还原
    #[test]
    fn reads_color_mc_count_across_midnight() {
        let bytes = include_bytes!("../../tests/count/count.dat");
        let file = NbtFile::read(&mut Cursor::new(bytes.as_slice())).unwrap();
        let nbt = file.nbt.as_compound().unwrap();

        assert_eq!(nbt.get_long("LaunchCount"), Some(1533));

        let runs = nbt.get_list("GameRuns").unwrap();
        let mut cross = None;
        for item in runs.iter() {
            let Some(com) = item.as_compound() else {
                continue;
            };
            if com.get_string("Key").as_deref() != Some("03962c67-c32d-40e8-81f3-42640ca062d4") {
                continue;
            }
            let Some(list) = com.get_list("List") else {
                continue;
            };
            for run in list.iter() {
                let Some(com1) = run.as_compound() else {
                    continue;
                };
                let start = ticks_to_date(com1.get_long("StartTime").unwrap_or(0));
                let stop = ticks_to_date(com1.get_long("StopTime").unwrap_or(0));
                if start.date_naive() != stop.date_naive() {
                    cross = Some((start, stop));
                }
            }
        }

        let (start, stop) = cross.expect("fixture 应有一条跨天记录");
        assert_eq!(
            start.naive_local().format("%Y-%m-%d %H:%M:%S").to_string(),
            "2026-09-19 13:45:58"
        );
        assert_eq!(
            stop.naive_local().format("%Y-%m-%d %H:%M:%S").to_string(),
            "2026-09-20 00:35:16"
        );
        assert!(stop > start);
    }

    /// 磁盘上那份统计比内存里多时不能落盘
    ///
    /// 统计只增不减：内存里这份要是比磁盘上的少，说明读到的是空的 / 旧的那一份
    /// （文件在启动器读它的时候被换掉了），写回去就把用户的统计盖没了。
    #[test]
    fn disk_with_more_data_blocks_save() {
        let dir = mml_testutil::temp_path(format!("count-guard-{}", Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(names::COUNT_DATA_FILE);
        std::fs::write(&file, include_bytes!("../../tests/count/count.dat")).unwrap();

        // 内存里是空的：磁盘上那份（1533 次启动）更多，必须拦住
        let empty = CountObj::default();
        let (disk, mem) = disk_more_than(&file, &empty).expect("磁盘上那份更多时应当拦住");
        assert_eq!(mem, 0);
        assert!(disk > 0);

        // 内存里就是这份文件读出来的：不拦
        let same = parse_file(&file).unwrap();
        assert!(disk_more_than(&file, &same).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 读不出来的统计文件不能被空统计覆盖
    ///
    /// 用户手动替换 `count.dat` 时，读到的可能是一半的文件；以前这里会退回空统计，
    /// 退出时再把空统计写回去，把用户原来的数据毁掉。
    #[test]
    fn unreadable_count_is_not_overwritten() {
        // 读失败要写日志，日志系统是单例，得先起来
        crate::test_support::boot();
        let dir = mml_testutil::temp_path(format!("count-broken-{}", Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(names::COUNT_DATA_FILE);
        // 半截 gzip：模拟复制到一半的文件
        std::fs::write(&file, [0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00]).unwrap();

        init(&dir);
        stop();

        assert_eq!(
            std::fs::read(&file).unwrap().len(),
            8,
            "读不出来的文件不该被覆盖"
        );
        assert!(dir.join(format!("{}.bak", names::COUNT_DATA_FILE)).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
