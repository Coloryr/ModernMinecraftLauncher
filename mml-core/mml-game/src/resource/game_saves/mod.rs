//! 游戏实例存档相关
//! 包括存档里面的数据包

pub(crate) use std::{
    collections::HashMap,
    io::{Read, Seek},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(crate) use chrono::{Datelike, Local, Timelike};
pub(crate) use mml_base::{
    archives::{ArchiveType, BaseArchive, BaseArchiveGui},
    serialize_tools::{self, MiniJsonObj},
};
pub(crate) use mml_config::config_save;
pub(crate) use mml_names::{
    i18_items::error_type::{CoreResult, DataNotFoundData, ErrorType, FileSystemErrorData},
    names, uuids,
};
pub(crate) use mml_nbt::{
    nbt_file::NbtFile,
    nbt_types::{NbtByte, NbtCompound, NbtInt, NbtList, NbtLong, NbtString},
};
pub(crate) use mml_net::chunkbase_api;
pub(crate) use mml_nbt::NbtType;
pub(crate) use mml_sys::path_helper;
pub(crate) use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use zip::ZipArchive;

pub(crate) use crate::error::{archive_read_err, serializer_err};
pub(crate) use crate::launcher::instance_setting_obj::InstanceSettingObj;

mod datapack;
mod instance;
mod read;
mod save;

pub(crate) use self::read::{read_pack, read_save};

/// 存档备份信息
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct SaveBackupObj {
    /// 存档目录名，相对实例的 saves 目录
    pub dir: String,
    /// 该存档的备份文件名列表，按加入顺序排列
    pub back: Vec<String>,
    /// 备份文件名 → 备注；旧索引没有这项时为空表
    pub notes: HashMap<String, String>,
}

/// 游戏存档，由 level.dat 解析而来
#[derive(Default)]
pub struct SaveObj {
    /// 地图种子
    pub random_seed: i64,
    /// 上次游玩时间，单位毫秒的 Unix 时间戳
    pub last_played: i64,
    /// 游戏模式：0 生存 / 1 创造 / 2 冒险 / 3 旁观
    pub game_type: i32,
    /// 是否极限模式，非 0 即开启
    pub hard_core: u8,
    /// 存档名字，界面上显示它
    pub level_name: String,
    /// 难度：0 和平 / 1 简单 / 2 普通 / 3 困难
    pub difficulty: u8,
    /// 生成器名字，如 `minecraft:large_biomes`
    pub generator_name: String,
    /// 存档目录的完整路径
    pub path: PathBuf,
    /// 存档图标文件路径，没有 icon.png 时为 `None`
    pub icon: Option<PathBuf>,
    /// level.dat 缺少必要字段时为 `true`，此时其余字段全是缺省值
    pub broken: bool,
    /// 解析出的原始 NBT，写回时以它为准
    pub nbt: NbtFile,
}

/// 存档内的数据包信息
pub struct SaveDataPackObj {
    /// 数据包名，形如 `file/<包名>`
    pub name: String,
    /// 数据包文件或目录的完整路径
    pub path: PathBuf,
    /// 来自 pack.mcmeta 的描述文本
    pub description: String,
    /// 数据包格式版本号，元数据缺失时为 -1
    pub pack_format: i64,
    /// 是否启用；`None` 表示 level.dat 的启用与禁用列表里都没有它
    pub enable: Option<bool>,
}

/// 存档可编辑的那几项，由资源管理窗口的「编辑存档」提交
pub struct SaveEditObj {
    /// 游戏模式：0 生存 / 1 创造 / 2 冒险 / 3 旁观
    pub game_type: i32,
    /// 难度：0 和平 / 1 简单 / 2 普通 / 3 困难
    pub difficulty: u8,
    /// 是否极限模式
    pub hard_core: bool,
    /// 存档名字，界面上显示它
    pub level_name: String,
    /// 地图种子
    pub seed: i64,
}

#[cfg(test)]
mod tests {
    use std::fs;

    use mml_names::names;
    use mml_nbt::{
        nbt_file::{CompressType, NbtFile},
        nbt_types::{NbtByte, NbtCompound, NbtInt, NbtLong, NbtString},
    };
    use mml_sys::path_helper;
    use uuid::Uuid;

    use super::{SaveBackupObj, SaveEditObj, SaveObj};

    /// 改模式 / 难度 / 极限 / 名字 / 种子都要落到 level.dat 上：写回的文件重新读出来是改后的值
    #[test]
    fn set_info_writes_back_to_level_dat() {
        let dir = mml_testutil::temp_dir().join(format!("mml-save-setinfo-{}", Uuid::new_v4()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(names::LEVEL_FILE);

        // 造一个最小 level.dat：待改的五个字段先给旧值，另一个字段用来验证"其余原样写回"
        let mut world_gen = NbtCompound::new();
        world_gen
            .data
            .insert(String::from("seed"), NbtLong::new(1).to_nbt());
        let mut data = NbtCompound::new();
        data.data
            .insert(String::from("GameType"), NbtInt::new(0).to_nbt());
        data.data
            .insert(String::from("Difficulty"), NbtByte::new(0).to_nbt());
        data.data
            .insert(String::from("hardcore"), NbtByte::new(0).to_nbt());
        data.data.insert(
            String::from("LevelName"),
            NbtString::new(String::from("旧名字")).to_nbt(),
        );
        data.data
            .insert(String::from("RandomSeed"), NbtLong::new(1).to_nbt());
        data.data
            .insert(String::from("WorldGenSettings"), world_gen.to_nbt());
        data.data
            .insert(String::from("keep"), NbtInt::new(7).to_nbt());
        let mut root = NbtCompound::new();
        root.data.insert(String::from("Data"), data.to_nbt());
        let mut stream = path_helper::open_write(&file).unwrap();
        NbtFile::new(root.to_nbt(), CompressType::GZip)
            .write(&mut stream)
            .unwrap();
        drop(stream);

        // 种子取一个超过 2^53 的值：它在 level.dat 里是 i64，前端跨 IPC 走字符串就是为了它
        let seed = -4172144997902289642_i64;
        // 按真实链路走：SaveObj 持原始 NBT，改完以它为准写回
        let mut save = SaveObj {
            path: dir.clone(),
            nbt: NbtFile::read(&mut path_helper::open_read(&file).unwrap()).unwrap(),
            ..Default::default()
        };
        save.set_info(&SaveEditObj {
            game_type: 1,
            difficulty: 3,
            hard_core: true,
            level_name: String::from("新名字"),
            seed,
        })
        .unwrap();
        assert_eq!(save.game_type, 1);
        assert_eq!(save.difficulty, 3);
        assert_eq!(save.hard_core, 1);
        assert_eq!(save.level_name, "新名字");
        assert_eq!(save.random_seed, seed);

        // 重新读盘：字段真的写进去了
        let back = NbtFile::read(&mut path_helper::open_read(&file).unwrap()).unwrap();
        let data = back
            .nbt
            .as_compound()
            .and_then(|nbt| nbt.get_compound("Data"))
            .unwrap();
        assert_eq!(data.get_int("GameType"), Some(1));
        assert_eq!(data.get_byte("Difficulty"), Some(3));
        assert_eq!(data.get_byte("hardcore"), Some(1));
        assert_eq!(data.get_string("LevelName").as_deref(), Some("新名字"));
        assert_eq!(data.get_long("RandomSeed"), Some(seed));
        // 新版格式的种子也要跟着改，否则 1.16 起读的还是旧值
        assert_eq!(
            data.get_compound("WorldGenSettings")
                .and_then(|world_gen| world_gen.get_long("seed")),
            Some(seed)
        );
        assert_eq!(data.get_int("keep"), Some(7));

        let _ = fs::remove_dir_all(&dir);
    }

    /// 本地备份的备注跟着备份文件名进索引；旧索引没有 Notes 字段时按空备注读
    #[test]
    fn backup_note_is_persisted_with_the_backup_file() {
        let run = crate::test_support::boot();
        crate::launcher_path::instance_path::init(&run).unwrap();

        let instance = crate::launcher::instance_setting_obj::InstanceSettingObj {
            uuid: Uuid::new_v4(),
            dir: format!("save-backup-note-{}", Uuid::new_v4()),
            ..Default::default()
        };
        let world = instance.get_saves_path().join("NoteWorld");
        fs::create_dir_all(&world).unwrap();
        fs::write(world.join(names::LEVEL_FILE), b"level").unwrap();

        let save = SaveObj {
            path: world,
            level_name: String::from("NoteWorld"),
            ..Default::default()
        };
        let file = save.backup(&instance, None, "打Boss前").unwrap();

        // config_save 是后台落盘：轮询索引文件，等这次写入完成
        let mut read_back = None;
        for _ in 0..100 {
            if let Ok(info) = instance.get_backups() {
                if let Some(entry) = info.get("NoteWorld") {
                    if entry.notes.get(&file).is_some() {
                        read_back = Some(entry.clone());
                        break;
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let entry = read_back.expect("备份索引应写出备注");
        assert_eq!(entry.back, vec![file.clone()]);
        assert_eq!(entry.notes.get(&file).map(String::as_str), Some("打Boss前"));

        let old: SaveBackupObj =
            serde_json::from_str(r#"{"Dir":"NoteWorld","Back":["old.zip"]}"#).unwrap();
        assert!(old.notes.is_empty(), "旧版索引没有备注字段时按无备注读");

        let _ = fs::remove_dir_all(instance.get_base_path());
    }
}
