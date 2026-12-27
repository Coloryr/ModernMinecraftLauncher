//! 旧版/官方启动器 `.minecraft` 文件夹兼容。
//!
//! 兼容目标是把一个现有 `.minecraft` 直接当作游戏管理文件夹：PCL / HMCL 的
//! `versions/<id>/` 对应 M²L 的实例，版本隔离时游戏数据在版本目录里，否则在
//! `.minecraft` 根目录。这里只读检查目录布局，不修改文件，也不负责实例配置写入与启动。

use std::fs;
use std::path::{Path, PathBuf};

use mml_game::other_launcher::official_obj::OfficialObj;
use mml_game::launcher::instance_setting_obj::InstanceSettingObj;
use mml_game::loader::LoaderType;
use mml_base::serialize_tools;
use mml_names::names;
use uuid::Uuid;

/// 不搬、也不当作游戏数据的 `.minecraft` 顶层条目。
///
/// 官方启动器的版本清单与运行产物由 M²L 自行补齐；HMCL / PCL 的私有文件不算游戏数据。
pub const SKIP_ENTRIES: &[&str] = &[
    "versions",
    "libraries",
    "assets",
    "logs",
    "crash-reports",
    "launcher_profiles.json",
    "launcher_accounts.json",
    "launcher_msa_credentials.bin",
    "launcher_settings.json",
    "usercache.json",
    ".cache",
    "hmcl.json",
    ".hmcl.json",
    "PCL",
    "PCL.ini",
    "LatestLaunch.bat",
];

/// MML 自己写进实例目录的文件与子目录，判断版本隔离时要当成不存在
///
/// 兼容模式下实例目录就是 `.minecraft/versions/<id>`，`game.json` 这类元数据会跟着
/// 落到版本目录里；不排掉它们，只有版本 json 的原版版本会被误判成「版本隔离」。
const INSTANCE_OWN_ENTRIES: &[&str] = &[
    names::GAME_FILE,
    names::GUI_SETTING_FILE,
    names::BACKUP_DIR,
    names::CACHE_DIR,
    names::TEMP_DIR,
    names::JSON_DIR,
    names::LIBRARIES_DIR,
];

/// 一个可从 `.minecraft` 目录识别的版本。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyVersion {
    /// 版本 id，即 `versions/<id>` 的目录名与 `<id>.json` 的主名
    pub id: String,
    /// 版本号是否被当前内核收录；false 表示自定义或无法识别的版本
    pub known: bool,
    /// 加载器 id：forge / fabric / quilt / neoforge / normal 等；未知时为 `custom`
    pub loader: String,
    /// 版本自身目录，即 `.minecraft/versions/<id>`
    pub version_dir: PathBuf,
    /// 游戏数据目录：版本隔离时为版本目录，否则为 `.minecraft` 根目录
    pub game_data_root: PathBuf,
    /// 是否采用版本隔离（游戏数据在 `versions/<id>/` 内）
    pub isolated: bool,
}

/// 把用户选择的路径规范成 `.minecraft` 根目录。
///
/// 支持直接选 `.minecraft`、选包含 `.minecraft` 的 HMCL / PCL 文件夹，
/// 或者选本身就是游戏根目录（里面直接有 `versions/`）的文件夹。
///
/// - `folder`: 设置里保存的路径；空串返回 None，由调用方继续自动探测
///
/// # 返回值
///
/// 存在的 `.minecraft` 根目录；路径为空、不存在或认不出布局时返回 None
pub fn resolve_root(folder: &str) -> Option<PathBuf> {
    let folder = folder.trim();
    if folder.is_empty() {
        return None;
    }
    let path = PathBuf::from(folder);
    if !path.is_dir() {
        return None;
    }
    if path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(names::GAME_DIR))
    {
        return Some(path);
    }
    let child = path.join(names::GAME_DIR);
    if child.is_dir() {
        return Some(child);
    }
    if path.join(names::VERSION_DIR).is_dir() || path.join(names::GAME_ASSETS_DIR).is_dir() {
        return Some(path);
    }
    None
}

/// 把一个旧版 `.minecraft` 版本转成 MML 实例配置（仅内存，不落盘）。
///
/// 兼容模式按 `.minecraft` 原布局运行：`game_dir` 就是原游戏目录（版本隔离的版本是
/// `.minecraft/versions/<id>`，否则是 `.minecraft` 根目录），与官方启动器 / HMCL 共用
/// mods、saves、config，游戏数据不复制也不搬动，MML 只在内部实例目录存 `game.json`。
/// 只接管 `OfficialObj` 能识别的版本，未收录的自定义加载器版本返回错误。
///
/// - `root`: `.minecraft` 根目录
/// - `version`: [`list_versions`] 返回的版本
///
/// # 返回值
///
/// 填好稳定 uuid、游戏版本 / 加载器与外部游戏目录的实例配置；版本 json 读取失败、
/// 版本未被当前内核收录或版本目录不对时返回错误原文
pub fn build_instance(root: &Path, version: &LegacyVersion) -> Result<InstanceSettingObj, String> {
    let json = version
        .version_dir
        .join(format!("{}{}", version.id, names::JSON_DOT_EXT));
    if !json.is_file() {
        return Err(format!("legacy version json missing: {}", json.display()));
    }
    let official = OfficialObj::read_from_file(&json).map_err(|err| err.to_string())?;
    let mut instance = official.to_instance();
    if instance.version.is_empty() {
        // 版本清单尚未加载时 have_version 一律为 false，不能把 PCL / HMCL 的版本全判成未知；
        // 这里直接从版本 json 的 id / inheritsFrom 与常见加载器库推导
        let official = OfficialObj::read_from_file(&json).map_err(|err| err.to_string())?;
        instance.version = if official.inherits_from.is_empty() {
            official.id.clone()
        } else {
            official.inherits_from.clone()
        };
        if instance.version.is_empty() {
            return Err(format!("legacy version id missing: {}", json.display()));
        }
        for item in &official.libraries {
            let parts: Vec<&str> = item.name.split(':').collect();
            if item.name.contains(names::MINECRAFT_FORGE_KEY)
                && parts.len() >= 3
                && (parts[1] == names::FORGE_KEY || parts[1] == names::FML_KEY)
            {
                let ver: Vec<&str> = parts[2].split('-').collect();
                if ver.len() >= 2 {
                    instance.loader = LoaderType::Forge;
                    instance.loader_version = Some(ver[1].to_string());
                    break;
                }
            } else if item.name.contains(names::FABRIC_MC_KEY)
                && parts.len() >= 3
                && parts[1] == names::FABRIC_LOADER_KEY
            {
                instance.loader = LoaderType::Fabric;
                instance.loader_version = Some(parts[2].to_string());
                break;
            } else if item.name.contains(names::QUILT_MC_KEY)
                && parts.len() >= 3
                && parts[1] == names::QUILT_LOADER_KEY
            {
                instance.loader = LoaderType::Quilt;
                instance.loader_version = Some(parts[2].to_string());
                break;
            }
        }
        if instance.loader == LoaderType::Normal {
            let args = &official.arguments.game;
            for index in 0..args.len() {
                if let Some(data) = args[index].as_string()
                    && (data == "--fml.neoForgeVersion" || data == "--fml.forgeVersion")
                    && let Some(version) = args.get(index + 1).and_then(|item| item.as_string())
                {
                    instance.loader = LoaderType::NeoForge;
                    instance.loader_version = Some(version);
                    break;
                }
            }
        }
    }
    let identity = format!("mml-legacy://{}/{}", root.display(), version.id);
    let uuid = Uuid::new_v5(&Uuid::NAMESPACE_URL, identity.as_bytes());
    instance.uuid = uuid;
    instance.name = version.id.clone();
    // 兼容模式下实例目录就是 `.minecraft/versions/<id>`：配置与游戏数据同处一处，
    // 不再另建 MML 的实例文件夹
    instance.dir = version.id.clone();
    // 游戏目录按 `.minecraft` 原布局给：版本目录里本来就有游戏数据（HMCL / PCL 的版本隔离）
    // 才用 `versions/<id>`，否则直接用 `.minecraft` 根目录，与官方启动器 / 关闭隔离时共用
    // mods、saves、config，不做强制隔离
    instance.game_dir = Some(version.game_data_root.to_string_lossy().into_owned());
    Ok(instance)
}

/// 兼容模式同步结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// 新建了 MML 元数据的版本 id
    pub added: Vec<String>,
    /// 已有 MML 元数据、原样保留的版本 id
    pub existing: Vec<String>,
    /// 版本无法被当前内核识别、未接入的版本 id
    pub skipped: Vec<String>,
}

/// 把外部 `.minecraft/versions` 同步成 MML 实例元数据。
///
/// 元数据写进 MML 的 `instances/<legacy-uuid>/game.json`，`GameDir` 按 `.minecraft`
/// 原布局指向原游戏目录，见 [`build_instance`]；不向外部版本目录写 MML 配置，也不改
/// 已存在的 MML 实例配置。
///
/// - `root`: 外部 `.minecraft` 根目录
/// - `instances_dir`: MML 的实例根目录，即 `instance_path::get_instance_dir()` 的返回值
///
/// # 返回值
///
/// 同步统计；实例根目录创建或写入失败返回错误原文
pub fn sync_instances(root: &Path, instances_dir: &Path) -> Result<SyncReport, String> {
    let mut report = SyncReport::default();
    if !root.is_dir() {
        return Err(format!("legacy minecraft root missing: {}", root.display()));
    }
    fs::create_dir_all(instances_dir).map_err(|err| err.to_string())?;
    for version in list_versions(root) {
        let instance = match build_instance(root, &version) {
            Ok(instance) => instance,
            Err(_) => {
                report.skipped.push(version.id);
                continue;
            }
        };
        let dir = instances_dir.join(&instance.dir);
        let file = dir.join(names::GAME_FILE);
        if file.is_file() {
            report.existing.push(version.id);
            continue;
        }
        fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
        serialize_tools::json_to_file(&instance, &file).map_err(|err| err.to_string())?;
        report.added.push(version.id);
    }
    Ok(report)
}

/// 便携版目录：可执行文件所在目录与当前工作目录，重复的只留一份
///
/// 程序被直接放进 HMCL / PCL 的启动器文件夹时，`.minecraft` 就在它旁边；
/// 只按用户数据目录找会漏掉这种运行方式。
///
/// # 返回值
///
/// 可执行文件所在目录在前，当前工作目录在后
fn portable_dirs() -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        list.push(dir);
    }
    if let Ok(dir) = std::env::current_dir() {
        push_unique(&mut list, dir);
    }
    list
}

/// 追加候选目录，已经在列表里的不再重复
///
/// - `list`: 候选目录表
/// - `path`: 待追加的目录
fn push_unique(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !list.contains(&path) {
        list.push(path);
    }
}

/// 按可信度排列的 `.minecraft` 候选目录。
///
/// 先看程序自己所在的位置：便携版常被直接放进 HMCL / PCL 的启动器文件夹，旁边那份
/// `.minecraft` 才是用户要的，见 [`portable_dirs`]。再看平台默认位置：Windows 在
/// `%APPDATA%\\.minecraft`（微软商店版在 `Packages` 下的私有目录），Linux 在用户主目录，
/// macOS 在 `~/Library/Application Support/minecraft`。只列路径，不检查是否存在。
///
/// # 返回值
///
/// 当前平台可能使用的 `.minecraft` 目录，按默认优先级排列
pub fn candidate_roots() -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = Vec::new();
    for dir in portable_dirs() {
        // 启动器文件夹：.minecraft 在它下面
        push_unique(&mut list, dir.join(names::GAME_DIR));
        // 程序本身就放在 .minecraft 里
        push_unique(&mut list, dir);
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = dirs::config_dir() {
            list.push(dir.join(names::GAME_DIR));
        }
        if let Some(dir) = dirs::data_local_dir() {
            list.push(
                dir.join("Packages")
                    .join("Microsoft.4297127D64EC6_8wekyb3d8bbwe")
                    .join("LocalCache")
                    .join("Local")
                    .join(names::GAME_DIR),
            );
        }
    }
    #[cfg(target_os = "linux")]
    if let Some(dir) = dirs::home_dir() {
        list.push(dir.join(names::GAME_DIR));
    }
    #[cfg(target_os = "macos")]
    if let Some(dir) = dirs::home_dir() {
        list.push(
            dir.join("Library")
                .join("Application Support")
                .join(names::GAME_DIR.trim_start_matches('.')),
        );
    }
    list
}

/// 探测本机默认的 `.minecraft`：取第一个存在且有可识别版本的候选目录。
///
/// # 返回值
///
/// 命中的目录；一个都没命中返回 `None`
pub fn detect_root() -> Option<PathBuf> {
    candidate_roots()
        .into_iter()
        .find(|dir| dir.is_dir() && !list_versions(dir).is_empty())
}

/// 列出一个 `.minecraft` 目录里的版本，按版本 id 排序。
///
/// 版本目录里没有同名 `.json` 的不算：这种目录其他启动器也无法识别。
///
/// - `root`: `.minecraft` 根目录
///
/// # 返回值
///
/// 可识别的版本列表；`versions` 目录读不到时为空
pub fn list_versions(root: &Path) -> Vec<LegacyVersion> {
    let Ok(reader) = fs::read_dir(root.join(names::VERSION_DIR)) else {
        return Vec::new();
    };
    let mut list: Vec<LegacyVersion> = reader
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            let id = entry.file_name().to_string_lossy().to_string();
            let json = entry
                .path()
                .join(format!("{id}{}", names::JSON_DOT_EXT));
            if !json.is_file() {
                return None;
            }
            let (known, loader) = probe_version(&json);
            let version_dir = entry.path();
            let (game_data_root, _) = game_data_root(root, &id);
            let isolated = game_data_root != root;
            Some(LegacyVersion {
                id,
                known,
                loader,
                version_dir,
                game_data_root,
                isolated,
            })
        })
        .collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

/// 读版本 json 判断内核是否认识它、使用哪个加载器。
///
/// - `json`: 版本 json 路径
///
/// # 返回值
///
/// `(是否收录, 加载器 id)`；解析失败按未收录的自定义版本处理
fn probe_version(json: &Path) -> (bool, String) {
    let Ok(obj) = OfficialObj::read_from_file(json) else {
        return (false, "custom".to_string());
    };
    let instance = obj.to_instance();
    // to_instance 只在版本号被内核收录时才填 version，空的即自定义版本
    if instance.version.is_empty() {
        return (false, "custom".to_string());
    }
    (true, instance.loader.id().to_string())
}

/// 这个版本的「游戏数据根目录」在哪里，以及要接管的条目。
///
/// HMCL / PCL 默认开启版本隔离，`mods`、`saves`、`config` 放在 `versions/<id>/` 里；
/// 版本目录里有游戏数据就按版本隔离处理，否则按官方启动器的布局用 `.minecraft` 根目录。
///
/// - `root`: `.minecraft` 根目录
/// - `version`: 版本 id
///
/// # 返回值
///
/// `(游戏数据目录, 该目录下参与兼容的条目绝对路径)`；条目已排序
pub fn game_data_root(root: &Path, version: &str) -> (PathBuf, Vec<PathBuf>) {
    let dir = root.join(names::VERSION_DIR).join(version);
    if dir.is_dir() {
        let entries = version_entries(&dir, version);
        if !entries.is_empty() {
            return (dir, entries);
        }
    }
    (root.to_path_buf(), game_entries(root))
}

/// 版本隔离目录里的游戏数据条目，已排序。
///
/// 版本 json 与客户端 jar 是启动文件，不算游戏数据。
///
/// - `dir`: `versions/<id>` 目录
/// - `version`: 版本 id，用于排除同名 json / jar
///
/// # 返回值
///
/// 条目的绝对路径，不含 [`SKIP_ENTRIES`] 与 `<id>.json` / `<id>.jar`
pub fn version_entries(dir: &Path, version: &str) -> Vec<PathBuf> {
    let json = format!("{version}{}", names::JSON_DOT_EXT);
    let jar = format!("{version}{}", names::JAR_DOT_EXT);
    let Ok(reader) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list: Vec<PathBuf> = reader
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            !is_skipped(&name)
                && !name.eq_ignore_ascii_case(&json)
                && !name.eq_ignore_ascii_case(&jar)
        })
        .collect();
    list.sort();
    list
}

/// `.minecraft` 根目录下属于游戏数据的顶层条目，已排序。
///
/// - `root`: `.minecraft` 根目录
///
/// # 返回值
///
/// 顶层条目的绝对路径，不含 [`SKIP_ENTRIES`] 里的启动器文件
pub fn game_entries(root: &Path) -> Vec<PathBuf> {
    let Ok(reader) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut list: Vec<PathBuf> = reader
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            !is_skipped(&name)
        })
        .collect();
    list.sort();
    list
}

/// 条目名是不是启动器自身文件，不计入游戏数据。
///
/// - `name`: 条目名
///
/// # 返回值
///
/// 命中 [`SKIP_ENTRIES`] 或 [`INSTANCE_OWN_ENTRIES`] 时为 `true`
fn is_skipped(name: &str) -> bool {
    SKIP_ENTRIES
        .iter()
        .chain(INSTANCE_OWN_ENTRIES)
        .any(|skip| skip.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 官方启动器布局：游戏数据在根目录
    #[test]
    fn game_data_root_uses_root_when_not_isolated() {
        let dir = mml_testutil::temp_path(format!("legacy-root-{}", uuid::Uuid::new_v4()));
        let version = dir.join(names::VERSION_DIR).join("1.21.4");
        std::fs::create_dir_all(&version).unwrap();
        std::fs::write(version.join("1.21.4.json"), "{}").unwrap();
        std::fs::create_dir_all(dir.join("mods")).unwrap();

        let (root, entries) = game_data_root(&dir, "1.21.4");
        assert_eq!(root, dir);
        assert_eq!(entries, vec![dir.join("mods")]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HMCL / PCL 的版本隔离：游戏数据在 versions/<id>/ 里，版本 json 与 jar 不算
    #[test]
    fn game_data_root_uses_version_dir_when_isolated() {
        let dir = mml_testutil::temp_path(format!("legacy-iso-{}", uuid::Uuid::new_v4()));
        let version = dir.join(names::VERSION_DIR).join("1.20.1");
        std::fs::create_dir_all(version.join("mods")).unwrap();
        std::fs::create_dir_all(version.join("PCL")).unwrap();
        std::fs::write(version.join("1.20.1.json"), "{}").unwrap();
        std::fs::write(version.join("1.20.1.jar"), "").unwrap();

        let (root, entries) = game_data_root(&dir, "1.20.1");
        assert_eq!(root, version);
        assert_eq!(entries, vec![version.join("mods")]);

        let _ = std::fs::remove_dir_all(&dir);
    }


    /// 只有版本 json 与 MML 自己写的 `game.json` 时，仍算未隔离（元数据不能改变布局判定）
    #[test]
    fn instance_metadata_does_not_mark_isolation() {
        let dir = mml_testutil::temp_path(format!("legacy-meta-{}", uuid::Uuid::new_v4()));
        let version = dir.join(names::VERSION_DIR).join("1.21.4");
        std::fs::create_dir_all(&version).unwrap();
        std::fs::write(version.join("1.21.4.json"), r#"{"id":"1.21.4"}"#).unwrap();
        std::fs::write(version.join(names::GAME_FILE), "{}").unwrap();
        std::fs::create_dir_all(version.join(names::BACKUP_DIR)).unwrap();

        let (root, _) = game_data_root(&dir, "1.21.4");
        assert_eq!(root, dir);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 兼容模式的游戏目录跟着 `.minecraft` 原布局走，不强制隔离
    #[test]
    fn build_instance_uses_layout_game_dir() {
        let dir = mml_testutil::temp_path(format!("legacy-layout-{}", uuid::Uuid::new_v4()));
        // 官方启动器布局：游戏数据在 .minecraft 根目录，版本目录里只有版本 json
        let plain = dir.join(names::VERSION_DIR).join("1.21.4");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::write(plain.join("1.21.4.json"), r#"{"id":"1.21.4"}"#).unwrap();
        // HMCL 版本隔离：版本目录里有 mods
        let isolated = dir.join(names::VERSION_DIR).join("1.20.1");
        std::fs::create_dir_all(isolated.join(names::GAME_MODS_DIR)).unwrap();
        std::fs::write(isolated.join("1.20.1.json"), r#"{"id":"1.20.1"}"#).unwrap();

        let versions = list_versions(&dir);
        let plain_version = versions.iter().find(|item| item.id == "1.21.4").unwrap();
        let plain_instance = build_instance(&dir, plain_version).unwrap();
        assert_eq!(
            plain_instance.game_dir.as_deref(),
            Some(dir.to_string_lossy().as_ref())
        );

        let iso_version = versions.iter().find(|item| item.id == "1.20.1").unwrap();
        let iso_instance = build_instance(&dir, iso_version).unwrap();
        assert_eq!(
            iso_instance.game_dir.as_deref(),
            Some(isolated.to_string_lossy().as_ref())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 实例配置了外部游戏目录后，所有游戏数据路径都跟着落到 versions/<id>，元数据仍在实例目录
    #[test]
    fn external_game_dir_redirects_game_data_paths() {
        let game = std::path::PathBuf::from("C:/games/.minecraft/versions/1.21.4");
        let instance = InstanceSettingObj {
            dir: "legacy-test".to_string(),
            game_dir: Some(game.display().to_string()),
            ..Default::default()
        };
        assert_eq!(instance.get_game_path(), game);
        assert_eq!(instance.get_mods_path(), game.join(names::GAME_MODS_DIR));
        assert_eq!(instance.get_saves_path(), game.join(names::GAME_SAVES_DIR));
        assert_eq!(
            instance.get_resourcepacks_path(),
            game.join(names::GAME_RESOURCEPACKS_DIR)
        );
        assert_eq!(instance.get_option_file(), game.join(names::OPTION_FILE));
        assert_eq!(
            instance.get_servers_file(),
            game.join(names::GAME_SERVER_FILE)
        );
    }

    /// 无版本清单缓存时也能从版本 json 推出基础实例，游戏目录按原布局给
    #[test]
    fn build_instance_falls_back_without_manifest_cache() {
        let dir = mml_testutil::temp_path(format!("legacy-build-{}", uuid::Uuid::new_v4()));
        let version_dir = dir.join(names::VERSION_DIR).join("1.20.1");
        std::fs::create_dir_all(&version_dir).unwrap();
        let json = r#"{"id":"1.20.1","libraries":[]}"#;
        std::fs::write(version_dir.join("1.20.1.json"), json).unwrap();

        let versions = list_versions(&dir);
        assert_eq!(versions.len(), 1);
        let instance = build_instance(&dir, &versions[0]).unwrap();
        assert_eq!(instance.version, "1.20.1");
        assert_eq!(instance.name, "1.20.1");
        assert_eq!(
            instance.game_dir.as_deref(),
            Some(dir.to_string_lossy().as_ref())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 便携版：候选目录要含可执行文件旁边那份 `.minecraft`，程序自己所在目录也算
    #[test]
    fn candidate_roots_include_portable_dir() {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().to_path_buf();
        let roots = candidate_roots();
        assert!(roots.contains(&dir.join(names::GAME_DIR)));
        assert!(roots.contains(&dir));
    }
}
