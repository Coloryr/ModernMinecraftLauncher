//! 实例导出为整合包

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use mml_base::{
    archives::{ArchiveType, BaseArchiveGui},
    file_item::FileHash,
};
use mml_names::i18_items::error_type::{CoreResult, ErrorType};

use mml_net::curseforge_api::list_obj::AuthorsObj;

use crate::launcher::{
    file_online_info_obj::OnlineInfoObj, instance_setting_obj::InstanceSettingObj,
};

mod archive;
mod curseforge;
mod custom_loader;
mod hmcl;
mod mmc;
mod modrinth;

use self::archive::{colormc, zip_pack};
use self::curseforge::curseforge;
use self::hmcl::hmcl;
use self::mmc::mmc;
pub use self::custom_loader::{CustomLoaderPatch, CUSTOM_LOADER_UID, custom_loader_patch};
pub use self::mmc::{mmc_instance_cfg, mmc_vars};
use self::modrinth::modrinth;

/// 导出压缩包类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportPackType {
    /// MML 格式
    MML,
    /// CurseForge 格式
    CurseForge,
    /// Modrinth 格式
    Modrinth,
    /// MMC 格式，整包实例，供 MultiMC / Prism 导入
    MMC,
    /// HMCL 格式，整包实例，供 HMCL 导入
    HMCL,
    /// 纯压缩包，只打包文件不带整合包清单
    Zip,
}

/// 导出的在线文件
pub struct OnlineFileExport {
    /// 文件路径
    pub file: PathBuf,
    /// 文件大小，单位字节
    pub size: usize,
    /// 导出方式
    pub pack: ExportPackType,
    /// 下载地址
    pub url: String,
    /// 文件校验值
    pub hash: FileHash,
    /// 文件在线信息，非线上来源时为 `None`
    pub info: Option<OnlineInfoObj>,
}

/// 导出需要的参数
pub struct ExportArg {
    /// 导出保存的位置
    pub file: PathBuf,
    /// 打包类型
    pub pack: ExportPackType,
    /// 压缩类型
    pub archive: ArchiveType,
    /// 在线模组信息
    pub mods: Vec<OnlineFileExport>,
    /// 在线文件信息
    pub files: Vec<OnlineFileExport>,
    /// 不打包的文件
    pub unselect: Vec<PathBuf>,
    /// 一起打包的文件
    pub select: Vec<PathBuf>,
    /// 取消令牌，置位后在写下一个文件前收手；`None` 表示不中途取消
    pub cancel: Option<Arc<AtomicBool>>,
    /// 整合包名字
    pub name: String,
    /// 整合包作者
    pub author: String,
    /// 整合包版本号
    pub version: String,
    /// 整合包简介
    pub summary: String,
    /// 压缩进度条
    pub gui: BaseArchiveGui,
}

impl InstanceSettingObj {
    /// 导出整合包
    ///
    /// - `arg`: 导出参数
    ///
    /// # 返回值
    ///
    /// 成功返回 `Ok(())`；打包失败返回对应错误
    pub async fn export(&self, arg: ExportArg) -> CoreResult<()> {
        match arg.pack {
            ExportPackType::MML => colormc(self, arg),
            ExportPackType::CurseForge => curseforge(self, arg).await,
            ExportPackType::Modrinth => modrinth(self, arg).await,
            ExportPackType::MMC => mmc(self, arg),
            ExportPackType::HMCL => hmcl(self, arg),
            ExportPackType::Zip => zip_pack(self, arg),
        }
    }
}

/// 导出是否已被取消
///
/// - `cancel`: 取消令牌，`None` 表示不中途取消
///
/// # 返回值
///
/// 已置位时返回任务取消错误，调用方据此停下
fn check_cancel(cancel: &Option<Arc<AtomicBool>>) -> CoreResult<()> {
    if cancel
        .as_ref()
        .is_some_and(|flag| flag.load(Ordering::Relaxed))
    {
        return Err(ErrorType::TaskCancel);
    }
    Ok(())
}

/// 将作者列表拼接为字符串
///
/// - `author`: 作者列表
///
/// # 返回值
///
/// 返回拼接后的作者名；空列表返回空串
fn get_author_string(author: &Vec<AuthorsObj>) -> String {
    if author.is_empty() {
        String::new()
    } else {
        let mut data = String::new();

        for item in author.iter() {
            data.push_str(&item.name);
        }

        data
    }
}

#[cfg(test)]
mod tests {
    //! 直接读取实际生成的整合包，验证清单路径与内容。

    use super::*;
    use std::{fs, io::Read};

    use mml_names::names;

    use crate::game_export::mmc::{mmc_instance_cfg, mmc_jvm_args};

    #[tokio::test]
    async fn modrinth_archive_uses_portable_paths_for_both_download_sources() {
        let run = crate::test_support::boot();
        crate::launcher_path::instance_path::init(&run).unwrap();
        let game: InstanceSettingObj = serde_json::from_value(serde_json::json!({
        "Name": "导出测试", "DirName": format!("export-{}", uuid::Uuid::new_v4()), "Version": "1.21.1"
    })).unwrap();
        let root = game.get_base_path();
        let base = game.get_game_path();
        fs::create_dir_all(base.join("config")).unwrap();
        let config = base.join("config/中文.toml");
        fs::write(&config, "enabled=true").unwrap();
        let online = |relative: &str, info| OnlineFileExport {
            file: base.join(relative),
            size: 3,
            pack: ExportPackType::Modrinth,
            url: "https://example.invalid/mod.jar".into(),
            hash: FileHash::Sha1Sha512("sha1".into(), "sha512".into()),
            info,
        };
        let output =
            mml_testutil::temp_path(format!("modrinth-export-{}.mrpack", uuid::Uuid::new_v4()));
        game.export(ExportArg {
            file: output.clone(),
            pack: ExportPackType::Modrinth,
            archive: ArchiveType::Zip,
            mods: vec![online(
                "mods/线上.jar",
                Some(OnlineInfoObj {
                    modid: "project".into(),
                    fileid: "version".into(),
                    ..Default::default()
                }),
            )],
            files: vec![online("mods/本地.jar", None)],
            select: vec![config],
            unselect: vec![],
            cancel: None,
            name: "整合包".into(),
            version: "1".into(),
            author: "author".into(),
            summary: "summary".into(),
            gui: None,
        })
        .await
        .unwrap();
        let mut zip = zip::ZipArchive::new(fs::File::open(&output).unwrap()).unwrap();
        let index: serde_json::Value =
            serde_json::from_reader(zip.by_name(names::MODRINTH_FILE).unwrap()).unwrap();
        // Modrinth 规范要求有 game 字段，缺了导入方会拒绝
        assert_eq!(index["game"], "minecraft");
        assert_eq!(index["formatVersion"], 1);
        assert_eq!(index["files"][0]["path"], "mods/线上.jar");
        assert_eq!(index["files"][1]["path"], "mods/本地.jar");
        assert_eq!(index["files"][0]["hashes"]["sha1"], "sha1");
        assert_eq!(
            index["files"][0]["downloads"][0],
            "https://example.invalid/mod.jar"
        );
        assert_eq!(index["dependencies"]["minecraft"], "1.21.1");
        let mut text = String::new();
        zip.by_name("overrides/config/中文.toml")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "enabled=true");
        drop(zip);
        fs::remove_file(output).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
    /// MMC 的 instance.cfg 要把自定义 JVM 参数写进去，占位符换成 MMC 变量
    #[test]
    fn mmc_instance_cfg_converts_jvm_placeholders() {
        let game = InstanceSettingObj {
            name: "mmc-args".into(),
            version: "1.20.1".into(),
            jvm_arg: Some(mml_config::config_obj::RunArgObj {
                max_memory: Some(4096),
                min_memory: Some(1024),
                jvm_args: Some(
                    "-Dfoo=1\n-javaagent:%GAME_BASE_DIR%/mml-server-sync.jar=https://a/server.json"
                        .into(),
                ),
                ..Default::default()
            }),
            ..Default::default()
        };

        let args = mmc_jvm_args(game.jvm_arg.as_ref());
        let text = mmc_instance_cfg(&game.name, Some("gtnh_icon"), game.jvm_arg.as_ref(), &args);
        assert!(text.contains("[General]"), "{text}");
        assert!(text.contains("ConfigVersion=1.2"), "{text}");
        assert!(text.contains("OverrideJavaArgs=true"), "{text}");
        assert!(text.contains("OverrideMemory=true"), "{text}");
        assert!(text.contains("iconKey=gtnh_icon"), "{text}");
        assert!(text.contains("MaxMemAlloc=4096"), "{text}");
        assert!(text.contains("MinMemAlloc=1024"), "{text}");
        assert!(
            text.contains(
                "JvmArgs=-Dfoo=1 -javaagent:$INST_DIR/mml-server-sync.jar=https://a/server.json"
            ),
            "{text}"
        );
        assert!(!text.contains("%GAME_BASE_DIR%"), "{text}");
    }
}
