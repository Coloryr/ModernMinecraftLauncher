//! 自定义主页面的网络升级：更新清单、SHA1 校验、带进度的下载与替换
//!
//! 从 `custom_home/mod.rs` 拆出来的。服务器把一份更新清单放在固定地址上，清单里给出
//! 新包 zip 地址、SHA1 与更新说明；**先比 SHA1 再决定下不下**，下载完再校验一次，
//! 两次都对上才替换 `home`。命令仍属 `custom_home` 组（`ipc_group` 显式指定），
//! 前端的方法名是 `customHome.check` / `customHome.update`。
//!
//! 只换启动器主页面：下载的包必须声明成 `home` 类型，整页主题 / 样式包会被类型校验拒绝。

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use mml_base::hash_helper::{self, HashType};
use mml_net::get_work_client;
use serde::Deserialize;
use tauri::{Emitter, Manager, WebviewWindow};
use tokio::io::AsyncWriteExt;

use crate::dtos::{CustomHomeUpdateCheckDto, CustomHomeUpdateDto, CustomHomeUpdateProgressDto};
use crate::err_keys;
use crate::listens;
use crate::log_text::LogText;
use crate::windows_manager::theme::{self, ThemeInfo, ThemeKind};
use crate::windows_manager::web_assets::{MAX_ARCHIVE_BYTES, replace_atomic};

use super::{archive, current_info, emit_custom_home_change, reload, zip_path};

/// 同一时刻只跑一次网络升级；自动升级与手动点击撞上时后到的直接报错
static UPDATING: AtomicBool = AtomicBool::new(false);

/// 进度事件的最小间隔，单位毫秒；128 MiB 的包也不会把 IPC 打满
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// 升级期间一直拿着的标记，离开作用域时自动放开
struct UpdateGuard;

impl Drop for UpdateGuard {
    /// 清掉升级标记，后续请求可以重新开始
    fn drop(&mut self) {
        UPDATING.store(false, Ordering::SeqCst);
    }
}

/// 是否有网络升级正在跑
///
/// # 返回值
///
/// 有升级在下载或替换时返回 `true`
pub(super) fn is_updating() -> bool {
    UPDATING.load(Ordering::SeqCst)
}

/// 尝试开始一次网络升级
///
/// # 返回值
///
/// 拿到标记时返回守卫；已有升级在跑时返回 `err.customHomeUpdating`
fn begin_update() -> Result<UpdateGuard, String> {
    if UPDATING.swap(true, Ordering::SeqCst) {
        return Err(err_keys::CUSTOM_HOME_UPDATING.to_string());
    }
    Ok(UpdateGuard)
}

/// 更新清单：服务器放在更新地址上的 JSON
///
/// 字段名以小写为准，同时接受 PascalCase；`notes` 可以是字符串或字符串数组。
#[derive(Debug, Deserialize)]
struct UpdateManifest {
    /// 新包版本号，可缺省
    #[serde(default, alias = "Version")]
    version: String,
    /// 新包 zip 直链，必须是 http / https
    #[serde(alias = "Url", alias = "URL")]
    url: String,
    /// 新包 SHA1，40 位十六进制；判断要不要更新、校验下载结果都用它
    #[serde(alias = "Sha1", alias = "SHA1")]
    sha1: String,
    /// 更新说明，字符串或字符串数组
    #[serde(default, alias = "Notes")]
    notes: Option<ManifestNotes>,
    /// 新包大小，单位字节；可缺省，进度优先用响应头
    #[serde(default, alias = "Size")]
    size: u64,
}

/// 清单里的更新说明：允许一段文字或一组条目
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ManifestNotes {
    /// 一段文字，按行拆成条目
    One(String),
    /// 已经分好的条目
    Many(Vec<String>),
}

impl UpdateManifest {
    /// 把更新说明规整成待显示的条目
    ///
    /// # 返回值
    ///
    /// 去掉空白行后的条目；没写说明时为空表
    fn notes(&self) -> Vec<String> {
        match &self.notes {
            Some(ManifestNotes::One(text)) => text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(String::from)
                .collect(),
            Some(ManifestNotes::Many(list)) => list
                .iter()
                .map(|line| line.trim())
                .filter(|line| !line.is_empty())
                .map(String::from)
                .collect(),
            None => Vec::new(),
        }
    }

    /// 校验并归一化清单字段
    ///
    /// zip 地址必须是 http / https 直链，SHA1 统一成小写。
    ///
    /// # 返回值
    ///
    /// 校验通过返回 `()`；地址或 SHA1 不合法时返回对应错误键
    fn validate(&mut self) -> Result<(), String> {
        self.url = remote_url(&self.url).map_err(|_| err_keys::CUSTOM_HOME_MANIFEST.to_string())?;
        self.sha1 = normalize_sha1(&self.sha1)?;
        Ok(())
    }
}

/// 校验并规整网络地址
///
/// 只收 http / https 直链：`file:` 之类会让"网络升级"变成任意文件读取入口。
///
/// - `raw`: 设置里填的地址，允许首尾空白
///
/// # 返回值
///
/// 去掉首尾空白后的地址；为空或协议不对时返回对应错误键
fn remote_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err(err_keys::CUSTOM_HOME_URL_EMPTY.to_string());
    }
    let parsed =
        reqwest::Url::parse(url).map_err(|_| err_keys::CUSTOM_HOME_URL_INVALID.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(err_keys::CUSTOM_HOME_URL_INVALID.to_string());
    }
    Ok(url.to_string())
}

/// 校验 SHA1：40 位十六进制，统一成小写
///
/// - `raw`: 清单里写的 SHA1
///
/// # 返回值
///
/// 小写 SHA1；长度或字符不对时返回 `err.customHomeSha1`
fn normalize_sha1(raw: &str) -> Result<String, String> {
    let sha1 = raw.trim().to_ascii_lowercase();
    if sha1.len() != 40 || !sha1.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(err_keys::CUSTOM_HOME_SHA1.to_string());
    }
    Ok(sha1)
}

/// 本地压缩包的 SHA1
///
/// # 返回值
///
/// 小写 SHA1；包不存在或读不出来时返回 `None`
fn local_sha1() -> Option<String> {
    hash_helper::gen_hash_from_file(HashType::Sha1, zip_path()).ok()
}

/// 拉取并解析更新清单
///
/// - `raw`: 设置里填的清单地址
///
/// # 返回值
///
/// 校验过的清单；地址非法、请求失败或 JSON 不合法时返回对应错误键
async fn fetch_manifest(raw: &str) -> Result<UpdateManifest, String> {
    let url = remote_url(raw).inspect_err(|_| {
        mml_log::warn(
            LogText::CustomHomeUrlInvalid {
                url: raw.trim().to_string(),
            }
            .text(),
        );
    })?;
    let text = get_work_client()
        .get_text_success(&url)
        .await
        .map_err(|error| {
            mml_log::warn(
                LogText::CustomHomeManifestFailed {
                    error: error.to_string(),
                }
                .text(),
            );
            err_keys::CUSTOM_HOME_MANIFEST_FETCH.to_string()
        })?;
    // PowerShell 5.1 写的 UTF-8 文件会带 BOM，serde_json 认不出，先剥掉
    let text = text.trim_start_matches('\u{feff}');
    let mut manifest: UpdateManifest = serde_json::from_str(text).map_err(|error| {
        mml_log::warn(
            LogText::CustomHomeManifestInvalid {
                error: error.to_string(),
            }
            .text(),
        );
        err_keys::CUSTOM_HOME_MANIFEST.to_string()
    })?;
    manifest.validate()?;
    Ok(manifest)
}

/// 检查清单里的 SHA1 与本地是否不同
///
/// # 返回值
///
/// 是否有更新、本地已导入情况、版本、更新说明与新包大小
fn check_manifest(manifest: &UpdateManifest) -> CustomHomeUpdateCheckDto {
    let installed = current_info().installed;
    let local = if installed { local_sha1() } else { None };
    CustomHomeUpdateCheckDto {
        available: local.as_deref() != Some(manifest.sha1.as_str()),
        installed,
        version: manifest.version.clone(),
        notes: manifest.notes(),
        size: manifest.size,
    }
}

/// 下载中的临时文件，离开作用域时删掉
///
/// 网络中断、SHA1 不符、用户退出都走 Drop，不会在运行目录留下半截 zip。
struct TempFile(PathBuf);

impl Drop for TempFile {
    /// 删除临时文件；删不掉只留一个隐藏文件，不影响本次结果
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// 把临时 zip 校验后原子替换进 `home` 并重开句柄
///
/// 只认 `Home` 类型的包：整页主题、样式包即使入口相同也会被类型校验拒绝。
/// 校验必须发生在替换之前：没有入口、带加密条目或路径越界的包不能把原来能用的主页顶掉。
///
/// - `path`: 已下载并校验过 SHA1 的临时 zip
///
/// # 返回值
///
/// 新包的清单信息；校验或替换失败时返回对应错误
fn apply_downloaded(path: &Path) -> Result<ThemeInfo, String> {
    let info = theme::detect_theme(path, Some(ThemeKind::Home))?;
    // 与本地导入共用同一道写锁：两者都走 `home.tmp`，撞上会互相删临时文件
    let _guard = archive::WRITE
        .lock()
        .map_err(|_| err_keys::CUSTOM_HOME_UPDATING.to_string())?;
    replace_atomic(path, &zip_path())?;
    reload();
    Ok(info)
}

/// 下载进度事件，只发给发起升级的那个窗口
///
/// - `window`: 目标窗口
/// - `progress`: 已下载 / 总字节数
#[gui_macros::emit]
pub(super) fn emit_custom_home_update_progress(
    window: &WebviewWindow,
    progress: CustomHomeUpdateProgressDto,
) {
    let _ = window.emit_to(
        window.label(),
        listens::CUSTOM_HOME_UPDATE_PROGRESS,
        progress,
    );
}

/// 按清单下载 zip，校验 SHA1 后原子替换并重开句柄
///
/// 进度经 `custom-home-update-progress` 发给调用窗口，最多 100ms 一次。
///
/// - `window`: 发起升级的窗口，进度只发给它
/// - `manifest`: 已校验的更新清单
///
/// # 返回值
///
/// 升级结果；下载、SHA1 或包校验失败时返回对应错误键
async fn download_and_replace(
    window: &WebviewWindow,
    manifest: &UpdateManifest,
) -> Result<CustomHomeUpdateDto, String> {
    mml_log::info(
        LogText::CustomHomeUpdateStart {
            version: manifest.version.clone(),
        }
        .text(),
    );

    let mut response = get_work_client()
        .get(&manifest.url)
        .await
        .map_err(|error| {
            mml_log::warn(
                LogText::CustomHomeUpdateFailed {
                    error: error.to_string(),
                }
                .text(),
            );
            err_keys::CUSTOM_HOME_DOWNLOAD.to_string()
        })?;
    if !response.status().is_success() {
        let error = format!("HTTP {}", response.status().as_u16());
        mml_log::warn(LogText::CustomHomeUpdateFailed { error }.text());
        return Err(err_keys::CUSTOM_HOME_DOWNLOAD.to_string());
    }

    let total = response.content_length().unwrap_or(manifest.size);
    let dir = mml_base::get_base_dir();
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let temp = TempFile(dir.join(format!(".home-{}.zip", uuid::Uuid::new_v4())));
    let mut file = tokio::fs::File::create(&temp.0)
        .await
        .map_err(|error| error.to_string())?;

    emit_custom_home_update_progress(
        window,
        CustomHomeUpdateProgressDto {
            downloaded: 0,
            total,
        },
    );
    let mut downloaded = 0u64;
    let mut last_emit = std::time::Instant::now();
    loop {
        let chunk = response.chunk().await.map_err(|error| {
            mml_log::warn(
                LogText::CustomHomeUpdateFailed {
                    error: error.to_string(),
                }
                .text(),
            );
            err_keys::CUSTOM_HOME_DOWNLOAD.to_string()
        })?;
        let Some(chunk) = chunk else {
            break;
        };
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_ARCHIVE_BYTES {
            mml_log::warn(LogText::CustomHomeUpdateTooLarge { bytes: downloaded }.text());
            return Err(err_keys::PAGE_ARCHIVE_LIMIT.to_string());
        }
        file.write_all(&chunk)
            .await
            .map_err(|error| error.to_string())?;
        if last_emit.elapsed() >= PROGRESS_INTERVAL {
            emit_custom_home_update_progress(
                window,
                CustomHomeUpdateProgressDto { downloaded, total },
            );
            last_emit = std::time::Instant::now();
        }
    }
    file.flush().await.map_err(|error| error.to_string())?;
    drop(file);

    if downloaded == 0 {
        mml_log::warn(LogText::CustomHomeUpdateEmpty.text());
        return Err(err_keys::CUSTOM_HOME_DOWNLOAD.to_string());
    }
    emit_custom_home_update_progress(
        window,
        CustomHomeUpdateProgressDto {
            downloaded,
            total: total.max(downloaded),
        },
    );

    let temp_path = temp.0.clone();
    let actual = tauri::async_runtime::spawn_blocking(move || {
        hash_helper::gen_hash_from_file(HashType::Sha1, temp_path)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;
    if actual != manifest.sha1 {
        mml_log::warn(
            LogText::CustomHomeSha1Mismatch {
                expected: manifest.sha1.clone(),
                actual,
            }
            .text(),
        );
        return Err(err_keys::CUSTOM_HOME_VERIFY.to_string());
    }

    let path = temp.0.clone();
    let info = tauri::async_runtime::spawn_blocking(move || apply_downloaded(&path))
        .await
        .map_err(|error| error.to_string())??;
    emit_custom_home_change(window.app_handle());
    mml_log::info(
        LogText::CustomHomeUpdateSuccess {
            version: info.version.clone(),
        }
        .text(),
    );
    Ok(CustomHomeUpdateDto {
        info: current_info(),
        updated: true,
    })
}

/// 检查自定义主页面是否有网络更新
///
/// 只拉清单、比 SHA1，不下载 zip。
///
/// # 返回值
///
/// 是否有更新、版本、更新说明与新包大小；清单或地址不合法时返回对应错误键
#[gui_macros::ipc_group("custom_home")]
#[gui_macros::command]
pub async fn custom_home_check() -> Result<CustomHomeUpdateCheckDto, String> {
    let url = crate::gui_config::get().client.custom_home_url;
    let manifest = fetch_manifest(&url).await?;
    Ok(check_manifest(&manifest))
}

/// 按更新清单下载并替换自定义主页面
///
/// 清单 SHA1 与本地一致时什么都不做。进度只发给调用窗口，界面用弹窗显示。
///
/// - `window`: 发起升级的窗口，进度事件的目标
///
/// # 返回值
///
/// 升级结果；地址、清单、下载、SHA1 或包校验失败时返回对应错误键
#[gui_macros::ipc_group("custom_home")]
#[gui_macros::command]
pub async fn custom_home_update(window: WebviewWindow) -> Result<CustomHomeUpdateDto, String> {
    let url = crate::gui_config::get().client.custom_home_url;
    let manifest = fetch_manifest(&url).await?;
    if !check_manifest(&manifest).available {
        return Ok(CustomHomeUpdateDto {
            info: current_info(),
            updated: false,
        });
    }
    let _guard = begin_update()?;
    download_and_replace(&window, &manifest).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 只收 http / https 直链：空串、其它协议与解析不了的地址各自报对应错误键
    #[test]
    fn validates_remote_urls() {
        assert_eq!(
            remote_url(" https://example.com/home.json ").expect("https 直链"),
            "https://example.com/home.json"
        );
        assert_eq!(
            remote_url("http://example.com/home.json").expect("http 直链"),
            "http://example.com/home.json"
        );
        assert_eq!(
            remote_url("").expect_err("空地址"),
            err_keys::CUSTOM_HOME_URL_EMPTY
        );
        assert_eq!(
            remote_url("   ").expect_err("空白地址"),
            err_keys::CUSTOM_HOME_URL_EMPTY
        );
        assert_eq!(
            remote_url("file:///C:/home.json").expect_err("本地文件协议"),
            err_keys::CUSTOM_HOME_URL_INVALID
        );
        assert_eq!(
            remote_url("ftp://example.com/home.json").expect_err("其它协议"),
            err_keys::CUSTOM_HOME_URL_INVALID
        );
        assert_eq!(
            remote_url("not a url").expect_err("解析不了"),
            err_keys::CUSTOM_HOME_URL_INVALID
        );
    }

    /// SHA1 只认 40 位十六进制，大小写统一成小写
    #[test]
    fn normalizes_sha1() {
        let lower = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(normalize_sha1(lower).expect("合法 SHA1"), lower);
        assert_eq!(
            normalize_sha1(&lower.to_ascii_uppercase()).expect("大写也收"),
            lower
        );
        assert!(normalize_sha1("").is_err());
        assert!(normalize_sha1("0123456789abcdef").is_err());
        assert!(normalize_sha1(&"g".repeat(40)).is_err());
    }

    /// 清单同时认小写与 PascalCase；说明既可以是字符串也可以是数组
    #[test]
    fn parses_manifest_aliases_and_notes() {
        let lower = "0123456789abcdef0123456789abcdef01234567";
        let mut manifest: UpdateManifest = serde_json::from_str(&format!(
            r##"{{
            "Version": "1.2.0",
            "Url": " https://example.com/home.zip ",
            "Sha1": "{}",
            "Notes": "第一行\n\n第二行",
            "Size": 1024
        }}"##,
            lower.to_ascii_uppercase()
        ))
        .expect("PascalCase 清单");
        assert_eq!(manifest.version, "1.2.0");
        assert_eq!(manifest.notes(), vec!["第一行", "第二行"]);
        assert_eq!(manifest.size, 1024);
        manifest.validate().expect("字段合法");
        assert_eq!(manifest.url, "https://example.com/home.zip");
        assert_eq!(manifest.sha1, lower);

        let array: UpdateManifest = serde_json::from_str(&format!(
            r##"{{
            "url": "https://example.com/home.zip",
            "sha1": "{lower}",
            "notes": ["甲", " ", "乙"]
        }}"##
        ))
        .expect("小写清单");
        assert_eq!(array.notes(), vec!["甲", "乙"]);
    }

    /// 清单缺 url / sha1，或 URL 不是 http(s) 时都要拒绝
    #[test]
    fn rejects_invalid_manifests() {
        assert!(
            serde_json::from_str::<UpdateManifest>(
                r#"{"sha1":"0123456789abcdef0123456789abcdef01234567"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<UpdateManifest>(r#"{"url":"https://example.com/home.zip"}"#)
                .is_err()
        );

        let mut manifest: UpdateManifest = serde_json::from_str(
            r#"{"url":"file:///C:/home.zip","sha1":"0123456789abcdef0123456789abcdef01234567"}"#,
        )
        .expect("先能解析");
        assert_eq!(
            manifest.validate().expect_err("本地文件协议"),
            err_keys::CUSTOM_HOME_MANIFEST
        );
    }
}
