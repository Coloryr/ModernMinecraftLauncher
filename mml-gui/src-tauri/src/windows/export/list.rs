//! 导出信息与目录浏览
//!
//! 导出前先看这一份：整合包元信息、要打包的文件与在线文件映射；
//! 目录浏览只读，给前端的文件选择用。

use std::{collections::HashMap, path::Path, sync::atomic::AtomicBool};

use crate::err_keys;

use mml_base::{file_item::FileHash, hash_helper};
use mml_game::launcher::file_online_info_obj::OnlineInfoObj;
use mml_names::names;
use mml_game::launcher::instance_setting_obj::InstanceSettingObj;
use mml_game::loader::LoaderType;
use tauri::{AppHandle, Emitter};

use crate::{
    dtos::export_dto::{ExportEntryDto, ExportInfoDto, ExportProgressDto},
    dtos::java_dto::JavaInfoDto,
    dtos::log_dto::LogFocusDto,
    listens,
};

use crate::windows::config::resolve_under;
use crate::windows_manager::instance_snapshot;

/// 导出任务进行中，同时只允许一个导出任务
pub(crate) static EXPORT_RUNNING: AtomicBool = AtomicBool::new(false);

/// 给没有平台编号的文件生成稳定的自定义编号
///
/// 编号只由相对游戏目录的路径决定，同一路径在生成窗口与表格里得到同一组值；
/// 前缀保证不会被当成 CurseForge / Modrinth 编号。
///
/// - `wire`: 相对游戏目录的正斜杠路径
///
/// # 返回值
///
/// 项目编号与文件编号
pub(crate) fn custom_ids(wire: &str) -> (String, String) {
    let hash = hash_helper::gen_hash(hash_helper::HashType::Sha1, wire.as_bytes());
    (
        format!("custom-p-{}", &hash[..16]),
        format!("custom-f-{}", &hash[..16]),
    )
}

/// 切换目标实例事件：窗口已存在时再次打开会推送，前端据此切换实例
///
/// - `app`: 应用句柄，广播用它
/// - `event`: 目标实例 uuid
#[gui_macros::emit]
pub fn emit_export_focus(app: &AppHandle, event: LogFocusDto) {
    let _ = app.emit(listens::EXPORT_FOCUS, event);
}

/// 导出进度事件：打包各文件时推进，结束时发 done / failed
///
/// - `app`: 应用句柄，广播用它
/// - `event`: 当前进度快照
#[gui_macros::emit]
pub(super) fn emit_export_progress(app: &AppHandle, event: ExportProgressDto) {
    let _ = app.emit(listens::EXPORT_PROGRESS, event);
}

/// 读 mod_info.json 里带在线来源的那些，键是相对路径（另留文件名键兜底）
///
/// 判据是 modid 与 fileid 都非空：只有一个的话拼不出清单项。
///
/// - `game`: 实例设置快照
///
/// # 返回值
///
/// 相对路径 / 文件名 → 来源信息
pub(crate) fn online_of(game: &InstanceSettingObj) -> HashMap<String, OnlineInfoObj> {
    let mut map = HashMap::new();
    let base = game.get_game_path();
    for info in game.read_online_info().into_values() {
        if !info.modid.is_empty() && !info.fileid.is_empty() {
            // 按相对路径登记，模组 / 资源包 / 光影包里同名文件才不会串用来源
            let dir = Path::new(&info.path);
            let rel_dir = if dir.is_absolute() {
                dir.strip_prefix(&base).ok()
            } else {
                Some(dir)
            };
            if let Some(rel_dir) = rel_dir
                && !rel_dir.as_os_str().is_empty()
                && !info.file.is_empty()
            {
                let rel = rel_dir.join(&info.file).to_string_lossy().replace('\\', "/");
                map.insert(rel, info.clone());
            }
            map.entry(info.file.clone()).or_insert(info);
        }
    }
    map
}

/// 递归累加目录里所有文件的大小
///
/// - `path`: 目录
///
/// # 返回值
///
/// 字节数；读不到的条目略过，链接不跟进，免得绕圈或算进别的目录
fn dir_size(path: &Path) -> u64 {
    let Ok(items) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0;
    for item in items.flatten() {
        let Ok(kind) = item.file_type() else { continue };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            total += dir_size(&item.path());
        } else if kind.is_file() {
            total += item.metadata().map(|meta| meta.len()).unwrap_or(0);
        }
    }
    total
}

/// 列一个目录的直接子项，路径转成相对游戏目录，顺带补上在线来源
///
/// - `dir`: 待列的目录
/// - `base`: 游戏目录，即 `.minecraft`
/// - `online`: 在线来源表，见 [`online_of`]
/// - `deep_size`: 是否递归统计目录大小；根目录传 `false`，避免打开文件树时扫遍整个实例
/// - `with_hash`: 是否给本地文件算 SHA1；模组 / 资源包表需要显示哈希
///
/// # 返回值
///
/// 见 [`ExportEntryDto`]；目录在前、同类按路径排序，读不到目录返回内核错误串
pub(super) fn list_entries(
    dir: &Path,
    base: &Path,
    online: &HashMap<String, OnlineInfoObj>,
    deep_size: bool,
    with_hash: bool,
) -> Result<Vec<ExportEntryDto>, String> {
    let mut list = Vec::new();

    for item in std::fs::read_dir(dir).map_err(|err| err.to_string())? {
        let Ok(item) = item else {
            continue;
        };
        let path = item.path();
        let Ok(rel) = path.strip_prefix(base) else {
            continue;
        };
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if super::archive::is_link(&meta) {
            continue;
        }
        let is_dir = meta.is_dir();
        let wire = rel.to_string_lossy().replace('\\', "/");
        let name = item.file_name().to_string_lossy().to_string();
        let mut info = online.get(&wire).or_else(|| online.get(&name));
        let recorded_sha1 = info
            .map(|item| item.sha1.trim().to_string())
            .filter(|item| !item.is_empty());
        let sha1 = if with_hash && !is_dir {
            hash_helper::gen_hash_from_file(hash_helper::HashType::Sha1, &path)
                .ok()
                .or(recorded_sha1)
                .unwrap_or_default()
        } else {
            recorded_sha1.unwrap_or_default()
        };
        // 用户可能改过模组文件名：名字对不上时按内容 SHA1 找回原来的在线来源
        if info.is_none() && !is_dir && !sha1.is_empty() {
            info = online
                .values()
                .find(|item| !item.sha1.is_empty() && item.sha1.eq_ignore_ascii_case(&sha1));
        }
        let no_ids = info.map_or(true, |x| {
            x.modid.trim().is_empty() && x.fileid.trim().is_empty()
        });
        let (custom_project_id, custom_file_id) = if !is_dir && no_ids {
            let (pid, fid) = custom_ids(&wire);
            (Some(pid), Some(fid))
        } else {
            (None, None)
        };
        let custom_id = custom_project_id.is_some();

        list.push(ExportEntryDto {
            path: wire,
            dir: is_dir,
            // 根目录不递归统计大小：大实例上这一趟会扫全部文件，导出窗口打开就卡住
            size: if is_dir {
                if deep_size { dir_size(&path) } else { 0 }
            } else {
                item.metadata().map(|meta| meta.len()).unwrap_or(0)
            },
            url: info.map(|x| x.url.clone()).unwrap_or_default(),
            mod_id: info.map(|x| x.modid.clone()),
            file_id: info.map(|x| x.fileid.clone()),
            custom_project_id,
            custom_file_id,
            custom_id,
            sha1,
        });
    }

    list.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.path.cmp(&b.path)));
    Ok(list)
}

/// 服务器包「内置 Java」可选的运行时：只取启动器 `java/` 目录里的 Java
///
/// 系统扫描和手动添加的外部 Java 不列出来，免得把任意位置的运行时打进包里。
///
/// # 返回值
///
/// 由启动器下载或导入的 Java 列表；没有时为空
#[gui_macros::ipc_group("export")]
#[gui_macros::command]
pub fn export_get_java_list() -> Vec<JavaInfoDto> {
    crate::windows::main::query::instance::java_list()
        .into_iter()
        .filter(|j| super::is_downloaded_java(Path::new(&j.path)))
        .collect()
}

/// 获取实例导出信息：实例元数据加 `mods` 目录下的模组
///
/// - `uuid`: 实例 uuid
///
/// # 返回值
///
/// 见 [`ExportInfoDto`]；uuid 非法或实例不存在返回错误文案
#[gui_macros::ipc_group("export")]
#[gui_macros::command]
pub async fn export_get_info(uuid: String) -> Result<ExportInfoDto, String> {
    // 这一趟要扫整个 mods 目录、给在线模组算哈希，跑完之前不许删实例
    let _task = crate::windows_manager::instance_task::begin(&uuid)?;
    tokio::task::spawn_blocking(move || {
        let game = instance_snapshot(&uuid)?;
        let online = online_of(&game);
        let mods_path = game.get_mods_path();
        let mods = if mods_path.exists() {
            list_entries(&mods_path, &game.get_game_path(), &online, true, true)?
        } else {
            Vec::new()
        };
        let base = game.get_game_path();
        let resource_packs_path = game.get_resourcepacks_path();
        let resource_packs = if resource_packs_path.exists() {
            list_entries(&resource_packs_path, &base, &online, true, false)?
        } else {
            Vec::new()
        };
        let shader_packs_path = game.get_shaderpacks_path();
        let shader_packs = if shader_packs_path.exists() {
            list_entries(&shader_packs_path, &base, &online, true, false)?
        } else {
            Vec::new()
        };

        Ok(ExportInfoDto {
            can_bundle_launcher: true,
            name: game.name.clone(),
            custom_loader: game.loader == LoaderType::Custom,
            mods,
            resource_packs,
            shader_packs,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 浏览游戏目录下的一个目录，给"文件选择"当懒加载的树用
///
/// - `uuid`: 实例 uuid
/// - `dir`: 相对游戏目录的路径；空串表示游戏目录本身
///
/// # 返回值
///
/// 该目录的直接子项；路径非法返回 `err.fileName`，目录不存在返回 `err.fileNotFound`
#[gui_macros::ipc_group("export")]
#[gui_macros::command]
pub async fn export_list_dir(uuid: String, dir: String) -> Result<Vec<ExportEntryDto>, String> {
    tokio::task::spawn_blocking(move || {
        let game = instance_snapshot(&uuid)?;
        let base = game.get_game_path();

        // 根目录不走路径守卫：那里允许空串
        let path = if dir.trim().is_empty() {
            base.clone()
        } else {
            resolve_under(&base, &dir)?
        };
        if !path.is_dir() {
            return Err(err_keys::FILE_NOT_FOUND.to_string());
        }

        let online = online_of(&game);
        list_entries(
            &path,
            &base,
            &online,
            !dir.trim().is_empty(),
            dir.trim() == names::GAME_RESOURCEPACKS_DIR,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 浏览游戏目录下的一个目录，目录大小递归统计
///
/// 与 [`export_list_dir`] 的区别只在 `size`：顶层目录也递归统计，给需要显示文件夹大小的树用。
///
/// - `uuid`: 实例 uuid
/// - `dir`: 相对游戏目录的路径；空串表示游戏目录本身
///
/// # 返回值
///
/// 该目录的直接子项，目录的 `size` 是整棵子树的大小；路径非法或目录不存在返回错误
#[gui_macros::ipc_group("export")]
#[gui_macros::command]
pub async fn export_list_dir_sized(
    uuid: String,
    dir: String,
) -> Result<Vec<ExportEntryDto>, String> {
    tokio::task::spawn_blocking(move || {
        let game = instance_snapshot(&uuid)?;
        let base = game.get_game_path();
        let path = if dir.trim().is_empty() {
            base.clone()
        } else {
            resolve_under(&base, &dir)?
        };
        if !path.is_dir() {
            return Err(err_keys::FILE_NOT_FOUND.to_string());
        }

        let online = online_of(&game);
        list_entries(&path, &base, &online, true, false)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 浏览实例目录下的一个目录，给「直接压缩」的文件树用
///
/// 与 [`export_list_dir`] 的区别只在根：这里从实例目录（含 `.minecraft`、`game.json`）起，返回的路径也相对实例目录，导出时按同一口径解回绝对路径。
///
/// - `uuid`: 实例 uuid
/// - `dir`: 相对实例目录的路径；空串表示实例目录本身
///
/// # 返回值
///
/// 该目录的直接子项；路径非法返回 `err.fileName`，目录不存在返回 `err.fileNotFound`
#[gui_macros::ipc_group("export")]
#[gui_macros::command]
pub async fn export_list_instance_dir(
    uuid: String,
    dir: String,
) -> Result<Vec<ExportEntryDto>, String> {
    tokio::task::spawn_blocking(move || {
        let game = instance_snapshot(&uuid)?;
        let base = game.get_base_path();
        let path = if dir.trim().is_empty() {
            base.clone()
        } else {
            resolve_under(&base, &dir)?
        };
        if !path.is_dir() {
            return Err(err_keys::FILE_NOT_FOUND.to_string());
        }

        let online = online_of(&game);
        list_entries(
            &path,
            &base,
            &online,
            !dir.trim().is_empty(),
            dir.trim() == names::GAME_RESOURCEPACKS_DIR,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 导出条目的文件元数据
pub(super) struct ExportMeta {
    /// 文件大小，单位字节
    pub(super) size: usize,
    /// 文件哈希
    pub(super) hash: FileHash,
}

/// 算导出条目要用的大小与校验值
///
/// - `file`: 文件路径
///
/// # 返回值
///
/// 见 [`ExportMeta`]；元数据或哈希读取失败时返回错误。
pub(super) fn export_meta(file: &Path) -> Result<ExportMeta, String> {
    let meta = std::fs::metadata(file).map_err(|e| e.to_string())?;
    // 两种校验合在一次读里：分开算要把整份文件读两遍，几百个模组就是几分钟
    let hash = hash_helper::gen_sha1_sha512_from_file(file).map_err(|e| e.to_string())?;

    Ok(ExportMeta {
        size: meta.len() as usize,
        hash,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_entries_get_stable_custom_ids() {
        let dir = crate::test_support::temp_dir("export-custom-ids");
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        std::fs::write(dir.join("mods/local.jar"), b"jar").unwrap();

        let entries = list_entries(
            &dir.join("mods"),
            &dir,
            &std::collections::HashMap::new(),
            false,
            true,
        )
        .unwrap();
        let entry = &entries[0];
        assert!(entry.custom_id);
        assert!(!entry.sha1.is_empty(), "本地文件也要算哈希");
        let (expected, _) = custom_ids(&entry.path);
        assert_eq!(entry.custom_project_id.as_deref(), Some(expected.as_str()));
        assert!(
            entry
                .custom_project_id
                .as_deref()
                .is_some_and(|id| id.starts_with("custom-p-"))
        );

        crate::test_support::cleanup(&[&dir]);
    }

    /// 改过文件名的模组，按内容 SHA1 仍能找回在线来源
    #[test]
    fn renamed_mod_finds_online_source_by_sha1() {
        let dir = crate::test_support::temp_dir("export-renamed-online");
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        let path = dir.join("mods/renamed.jar");
        std::fs::write(&path, b"jar").unwrap();
        let sha1 = hash_helper::gen_hash_from_file(hash_helper::HashType::Sha1, &path).unwrap();
        let online = HashMap::from([(
            "old-name.jar".to_string(),
            OnlineInfoObj {
                file: "old-name.jar".into(),
                sha1,
                modid: "143".into(),
                fileid: "9001".into(),
                ..Default::default()
            },
        )]);
        let entries = list_entries(&dir.join("mods"), &dir, &online, false, true).unwrap();
        let entry = &entries[0];
        assert_eq!(entry.mod_id.as_deref(), Some("143"));
        assert_eq!(entry.file_id.as_deref(), Some("9001"));
        assert!(!entry.custom_id);
        crate::test_support::cleanup(&[&dir]);
    }

    /// 同名文件按相对路径认来源，不让别的目录的条目串进来
    #[test]
    fn online_source_prefers_relative_path_over_filename() {
        let dir = crate::test_support::temp_dir("export-online-by-path");
        std::fs::create_dir_all(dir.join("resourcepacks")).unwrap();
        std::fs::write(dir.join("resourcepacks/same.zip"), b"pack").unwrap();
        let first = |modid: &str| OnlineInfoObj {
            modid: modid.into(),
            fileid: "1".into(),
            ..Default::default()
        };
        let online = HashMap::from([
            ("resourcepacks/same.zip".to_string(), first("32")),
            ("same.zip".to_string(), first("99")),
        ]);
        let entries = list_entries(&dir.join("resourcepacks"), &dir, &online, false, false).unwrap();
        assert_eq!(entries[0].mod_id.as_deref(), Some("32"));
        crate::test_support::cleanup(&[&dir]);
    }

    #[test]
    fn directory_size_sums_nested_files() {
        let dir = crate::test_support::temp_dir("export-dir-size");
        std::fs::create_dir_all(dir.join("config/nested")).unwrap();
        std::fs::write(dir.join("config/a.txt"), b"abc").unwrap();
        std::fs::write(dir.join("config/nested/b.txt"), b"defgh").unwrap();
        assert_eq!(dir_size(&dir.join("config")), 8);
        assert_eq!(dir_size(&dir.join("missing")), 0);
        crate::test_support::cleanup(&[&dir]);
    }
}
