//! 自更新：查 GitHub 最新发布，按平台下载并替换当前安装
//!
//! Windows 优先替换 exe（预发布产物），没有时下载 msi 交给安装程序；
//! macOS 下载 .app 包，换掉 .app 里的可执行文件再重启；Linux 只把选中的
//! deb / rpm / AppImage 存到用户挑的位置，装不装由用户决定。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use mml_base::hash_helper::{HashType, gen_hash_from_file};
use tauri::{AppHandle, Emitter};

use crate::dtos::{UpdateAssetDto, UpdateInfoDto, UpdateTaskDto};
use crate::listens;
use crate::log_text::LogText;

/// 发布列表接口：项目 0.1.x 的发布都是 prerelease，`releases/latest` 拿不到，
/// 要按列表（GitHub 已按发布时间倒序）取第一条草稿以外的发布
const RELEASES_URL: &str =
    "https://api.github.com/repos/Coloryr/ModernMinecraftLauncher/releases?per_page=20";

/// GitHub 发布响应里用到的字段
#[derive(serde::Deserialize)]
struct Release {
    /// 标签名，形如 v0.1.19
    tag_name: String,
    /// 是不是草稿
    #[serde(default)]
    draft: bool,
    /// 发布说明
    #[serde(default)]
    body: String,
    /// 产物列表
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

/// GitHub 产物条目
#[derive(serde::Deserialize)]
struct ReleaseAsset {
    /// 文件名
    name: String,
    /// 字节数
    #[serde(default)]
    size: u64,
    /// 下载地址
    browser_download_url: String,
    /// 发布 JSON 自带的可选包 SHA1（虚假服务器用）
    #[serde(default)]
    sha1: Option<String>,
    /// 发布 JSON 自带的解压后可执行文件 SHA1（虚假服务器用）
    #[serde(default)]
    exe_sha1: Option<String>,
}

/// 从 GitHub 发布说明的 SHA1 校验和表里取出某个产物的 SHA1
///
/// 表行形如 `| `文件名` | `40 位 sha1` | `sha256` |`；找不到或格式不对返回 None
fn sha1_from_notes(body: &str, name: &str) -> Option<String> {
    for line in body.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let mut cells = line
            .trim_matches('|')
            .split('|')
            .map(|cell| cell.trim().trim_matches('`'));
        if cells.next() != Some(name) {
            continue;
        }
        let Some(value) = cells.next() else {
            continue;
        };
        let value = value.to_ascii_lowercase();
        if value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Some(value);
        }
    }
    None
}

/// 当前版本号，与 app_build_info 走同一份清单版本
fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// 去掉 v 前缀与预发布后缀
fn trim_version(text: &str) -> String {
    let text = text.trim().trim_start_matches(['v', 'V']);
    text.split(['-', '+']).next().unwrap_or(text).to_string()
}

/// 版本号比较，按数字段逐段比
///
/// - a: 当前版本
/// - b: 远端版本
///
/// # 返回值
///
/// b 比 a 新返回 true；段数不同按缺少的段为 0 处理
fn is_newer(a: &str, b: &str) -> bool {
    let parse = |text: &str| -> Vec<u64> {
        trim_version(text)
            .split('.')
            .map(|seg| seg.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let left = parse(a);
    let right = parse(b);
    let len = left.len().max(right.len());
    for index in 0..len {
        let l = left.get(index).copied().unwrap_or(0);
        let r = right.get(index).copied().unwrap_or(0);
        if r != l {
            return r > l;
        }
    }
    false
}

/// 当前平台在产物名里的段：windows / macos / linux
fn os_key() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// 当前架构在产物名里的段
fn arch_key() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    }
}

/// 产物按扩展名归到哪种处理方式
///
/// - name: 产物文件名
///
/// # 返回值
///
/// exe / msi / app / appimage / deb / rpm；其它返回 None
fn kind_of(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    // 前端调试版不能当更新包用（正式发布页也会带这几个调试产物）
    if lower.contains("frontend-debug") {
        return None;
    }
    if lower.ends_with(".msi") {
        Some("msi")
    } else if lower.ends_with("-setup.exe") {
        Some("setup")
    } else if lower.ends_with(".exe") {
        Some("exe")
    } else if lower.ends_with(".app.zip") || lower.ends_with(".app.tar.gz") {
        Some("app")
    } else if lower.ends_with(".appimage") {
        Some("appimage")
    } else if lower.ends_with(".deb") {
        Some("deb")
    } else if lower.ends_with(".rpm") {
        Some("rpm")
    } else if lower.ends_with(".flatpak") {
        Some("flatpak")
    } else if lower.ends_with(".pkg.tar.zst") {
        Some("arch")
    } else {
        None
    }
}

/// 产物的推荐顺序：Windows 先 exe 后 msi，Linux AppImage 优先
fn rank(kind: &str) -> u8 {
    match kind {
        "exe" => 0,
        "app" => 0,
        "appimage" => 0,
        "msi" => 1,
        "deb" => 1,
        "flatpak" => 2,
        "setup" => 2,
        "rpm" => 3,
        "arch" => 4,
        _ => 9,
    }
}

/// 查 GitHub 最新发布并与当前版本比较
///
/// 只保留本机平台与架构的产物；请求失败或没有可用产物时返回错误文案。
///
/// # 返回值
///
/// 见 UpdateInfoDto
pub async fn check() -> Result<UpdateInfoDto, String> {
    // 测试时可把接口指到本地虚假服务器；不设就用 GitHub 发布列表
    let url = std::env::var("MML_UPDATE_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| RELEASES_URL.to_string());
    check_releases(&url).await
}

/// 按指定的平台段与架构段取最新发布里的可用产物，跨系统服务器包打包用
///
/// - `os`: windows / macos / linux
/// - `arch`: x64 / arm64
///
/// # 返回值
///
/// 首个非草稿发布里匹配该系统与架构的资产，按内置推荐顺序排列
pub async fn target_assets(os: &str, arch: &str) -> Result<Vec<UpdateAssetDto>, String> {
    let url = std::env::var("MML_UPDATE_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| RELEASES_URL.to_string());
    let client = mml_net::get_work_client();
    let bytes = client
        .get_bytes(&url)
        .await
        .map_err(|err| err.to_string())?;
    let releases: Vec<Release> = serde_json::from_slice(&bytes).map_err(|err| err.to_string())?;
    let release = releases
        .into_iter()
        .find(|item| !item.draft)
        .ok_or_else(|| String::from("err.updateNoRelease"))?;
    Ok(select_assets(&release, os, arch))
}
/// 从指定发布接口查最新版本，测试用本地服务也能走同一条路径
///
/// - `url`: 返回 GitHub Release 数组的接口地址
///
/// # 返回值
///
/// 见 UpdateInfoDto
async fn check_releases(url: &str) -> Result<UpdateInfoDto, String> {
    let client = mml_net::get_work_client();
    let bytes = client
        .get_bytes(url)
        .await
        .map_err(|err| err.to_string())?;
    let releases: Vec<Release> = serde_json::from_slice(&bytes).map_err(|err| err.to_string())?;
    let release = releases
        .into_iter()
        .find(|item| !item.draft)
        .ok_or_else(|| String::from("err.updateNoRelease"))?;

    let current = current_version();
    let latest = trim_version(&release.tag_name);
    let assets = select_assets(&release, os_key(), arch_key());

    Ok(UpdateInfoDto {
        available: is_newer(&current, &latest) && !assets.is_empty(),
        latest,
        notes: release.body,
        assets,
        current,
    })
}

/// 从一条发布里挑本平台可用的产物并排序
///
/// - `release`: 单条 GitHub 发布
/// - `os`: 平台段（windows / macos / linux）
/// - `arch`: 架构段（x64 / arm64）
///
/// # 返回值
///
/// 本平台可用的产物，按内置推荐顺序排列；调试版与不认识的扩展名被丢掉
fn select_assets(release: &Release, os: &str, arch: &str) -> Vec<UpdateAssetDto> {
    let prefix = format!("mml-{os}-{arch}-");
    // Arch 包的产物名是 `mml-arch-<arch>-<version>.pkg.tar.zst`，和 deb / rpm 的 linux 前缀不同
    let arch_prefix = format!("mml-arch-{arch}-");
    let mut assets: Vec<UpdateAssetDto> = release
        .assets
        .iter()
        .filter(|item| item.name.starts_with(&prefix) || (os == "linux" && item.name.starts_with(&arch_prefix)))
        .filter_map(|item| {
            let kind = kind_of(&item.name)?;
            let sha1 = item
                .sha1
                .clone()
                .or_else(|| sha1_from_notes(&release.body, &item.name))
                .unwrap_or_default();
            Some(UpdateAssetDto {
                name: item.name.clone(),
                size: item.size,
                url: item.browser_download_url.clone(),
                kind: kind.to_string(),
                sha1,
                exe_sha1: item.exe_sha1.clone().unwrap_or_default(),
            })
        })
        .collect();
    assets.sort_by(|a, b| {
        rank(&a.kind)
            .cmp(&rank(&b.kind))
            .then_with(|| a.name.cmp(&b.name))
    });
    assets
}

/** 自更新下载包的缓存目录 */
///
/// 不能放基础目录下的 `temp`：它在普通运行目录里是保存 IPC 端口号的文件（IPC_PORT_FILE），
/// 不是目录，`create_dir_all` 会报 File exists。
///
/// # 返回值
///
/// 基础目录 / cache / update
fn update_download_dir() -> PathBuf {
    mml_base::get_base_dir()
        .join(mml_names::names::CACHE_DIR)
        .join("update")
}

/// 一个文件的 SHA1，小写十六进制
fn file_sha1(path: &Path) -> Result<String, String> {
    gen_hash_from_file(HashType::Sha1, path).map_err(|err| err.to_string())
}

/// 当前启动器可执行文件的 SHA1
fn current_exe_sha1() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    file_sha1(&exe)
}

/// 最近一次成功更新的 SHA1 对照记录；更新重启后界面读一次就删
fn verify_result_file() -> PathBuf {
    update_download_dir().join("last-result.json")
}

/// 记下更新前 exe 与服务器最新版本下载包的 SHA1（日志 + 文件），重启后的界面还能看到
fn record_update_verify(before: String, latest: String) {
    let report = UpdateTaskDto::verify(before.clone(), latest.clone());
    if let Ok(text) = serde_json::to_string(&report) {
        let _ = std::fs::create_dir_all(update_download_dir());
        let _ = std::fs::write(verify_result_file(), text);
    }
    mml_log::info(LogText::UpdateSha1 { before, latest }.text());
}

/// 取出一次最近更新的 SHA1 记录
fn take_update_verify() -> Option<UpdateTaskDto> {
    let path = verify_result_file();
    let text = std::fs::read_to_string(&path).ok()?;
    let report: UpdateTaskDto = serde_json::from_str(&text).ok()?;
    let _ = std::fs::remove_file(&path);
    Some(report)
}

/// 自更新下载进度事件：更新弹窗的进度条读取
///
/// - `app`: 应用句柄，事件的发送方
/// - `dto`: 已下载字节数与响应总字节数
#[gui_macros::emit]
pub fn emit_update_progress(app: &AppHandle, dto: UpdateTaskDto) {
    let _ = app.emit(listens::UPDATE_PROGRESS, dto);
}

/// 单次下载：响应体逐块写盘，每约 100ms 发一次进度事件
async fn download_one(app: &AppHandle, url: &str, file: &Path) -> Result<(), String> {
    let client = mml_net::get_work_client();
    let mut resp = client.get(url).await.map_err(|err| err.to_string())?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut out = std::fs::File::create(file).map_err(|err| err.to_string())?;
    let mut downloaded = 0u64;
    let mut reported = 0u64;
    let mut last_emit = Instant::now();
    emit_update_progress(app, UpdateTaskDto::progress(downloaded, total));
    while let Some(chunk) = resp.chunk().await.map_err(|err| err.to_string())? {
        out.write_all(&chunk).map_err(|err| err.to_string())?;
        downloaded += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(100) {
            emit_update_progress(app, UpdateTaskDto::progress(downloaded, total));
            reported = downloaded;
            last_emit = Instant::now();
        }
    }
    out.flush().map_err(|err| err.to_string())?;
    if reported != downloaded {
        emit_update_progress(app, UpdateTaskDto::progress(downloaded, total));
    }
    Ok(())
}

/// 下载一个产物到 `cache/update` 临时目录
///
/// - app: 应用句柄，进度事件发给它
/// - url: 下载地址
/// - name: 文件名，用作落地文件名
///
/// # 返回值
///
/// 落地后的绝对路径；网络或写盘失败返回错误文案
async fn download(app: &AppHandle, url: &str, name: &str) -> Result<PathBuf, String> {
    // 直连 GitHub 发布包在国内常会超时，与大厅的 GitHub 下载一样先测速并留镜像回退；
    // 本地虚假服务器（http 或内网地址）直接走它给的地址，不套 GitHub 镜像
    let urls = if url.starts_with("https://github.com/") {
        mml_net::github::ordered_urls(url).await
    } else {
        vec![url.to_string()]
    };
    let dir = update_download_dir();
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let file = dir.join(name);
    let mut failure = String::new();
    for candidate in urls {
        match download_one(app, &candidate, &file).await {
            Ok(()) => return Ok(file),
            Err(err) => failure = err,
        }
    }
    Err(failure)
}

/// 下载并应用更新
///
/// target 只在 Linux 用得上：用户挑好的保存位置。Windows / macOS 由程序自己
/// 替换当前安装并重启，成功后进程会退出。
///
/// - app: 应用句柄，退出进程用
/// - url: 产物下载地址
/// - name: 产物文件名
/// - target: Linux 的保存路径；其它平台忽略
///
/// # 返回值
///
/// 更新前 exe 与服务器最新版本下载包的 SHA1 对照；Linux 保存成功返回，Windows / macOS 也会在退出前返回
pub async fn apply(
    app: AppHandle,
    url: String,
    name: String,
    target: Option<String>,
) -> Result<UpdateTaskDto, String> {
    let file = download(&app, &url, &name).await?;
    let kind = kind_of(&name).ok_or_else(|| String::from("err.updateKind"))?;
    let before = current_exe_sha1()?;
    // 刚下载的服务器产物本身就是「服务器最新版本」，按系统所选的包里算实际 SHA1
    let latest = file_sha1(&file)?;
    match kind {
        "exe" => replace_exe(&app, &file, before, latest),
        "msi" => run_installer(&app, "msiexec", &["/i"], &file, before, latest),
        "setup" => run_setup(&app, &file, before, latest),
        "app" => replace_app(&app, &file, before),
        _ => save_linux(&file, kind, target.as_deref(), before, latest),
    }
}

/// Windows：等本进程退出后覆盖 exe 并重新启动
fn replace_exe(
    app: &AppHandle,
    file: &Path,
    before: String,
    latest: String,
) -> Result<UpdateTaskDto, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    spawn_exe_replace(std::process::id(), file, &exe)?;
    record_update_verify(before.clone(), latest.clone());
    app.exit(0);
    Ok(UpdateTaskDto::verify(before, latest))
}

/// 启动替换脚本：等 `pid` 的进程退出后把 `source` 覆盖到 `target` 并重新启动它
///
/// - `pid`: 要等退出的进程，正常流程就是当前启动器进程
/// - `source`: 新下载的 exe
/// - `target`: 当前安装的 exe
///
/// # 返回值
///
/// 返回后台 PowerShell 进程；脚本起不来时返回错误文案
fn spawn_exe_replace(
    pid: u32,
    source: &Path,
    target: &Path,
) -> Result<std::process::Child, String> {
    let script = source.with_extension("ps1");
    let body = [
        "param([int]$ProcessId,[string]$Source,[string]$Target)",
        "for ($i = 0; $i -lt 240; $i++) {",
        "  if (-not (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue)) { break }",
        "  Start-Sleep -Milliseconds 250",
        "}",
        "Copy-Item -LiteralPath $Source -Destination $Target -Force",
        "Start-Process -FilePath $Target -WindowStyle Hidden",
        "",
    ]
    .join("\r\n");
    std::fs::write(&script, body).map_err(|err| err.to_string())?;
    Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script)
        .arg("-ProcessId")
        .arg(pid.to_string())
        .arg("-Source")
        .arg(source)
        .arg("-Target")
        .arg(target)
        .spawn()
        .map_err(|err| err.to_string())
}

/// Windows：把 msi 交给 msiexec
///
/// - app: 应用句柄，启动安装后退出进程让安装程序接管
/// - program: 要启动的程序（msiexec）
/// - args: 程序参数（/i）
/// - file: 安装包路径
fn run_installer(
    app: &AppHandle,
    program: &str,
    args: &[&str],
    file: &Path,
    before: String,
    latest: String,
) -> Result<UpdateTaskDto, String> {
    let mut command = Command::new(program);
    for item in args {
        command.arg(item);
    }
    command.arg(file).spawn().map_err(|err| err.to_string())?;
    record_update_verify(before.clone(), latest.clone());
    app.exit(0);
    Ok(UpdateTaskDto::verify(before, latest))
}

/// Windows：启动 setup 安装包（不加参数，安装程序会自己引导）
fn run_setup(
    app: &AppHandle,
    file: &Path,
    before: String,
    latest: String,
) -> Result<UpdateTaskDto, String> {
    Command::new(file).spawn().map_err(|err| err.to_string())?;
    record_update_verify(before.clone(), latest.clone());
    app.exit(0);
    Ok(UpdateTaskDto::verify(before, latest))
}

/// macOS：解开 .app 包，换掉 .app 里的可执行文件并重签
///
/// - `exe`: 当前启动器的可执行文件路径（`.app/Contents/MacOS/...`）
/// - `file`: 下载的 .app.zip / .app.tar.gz
///
/// # 返回值
///
/// 被更新的 .app 路径与重签后实际 exe 的 SHA1；解包或目录不对返回错误文案
fn install_app_archive(exe: &Path, file: &Path) -> Result<(PathBuf, String), String> {
    let macos_dir = exe.parent().ok_or_else(|| String::from("err.updateLayout"))?;
    let bundle = macos_dir
        .parent()
        .and_then(|dir| dir.parent())
        .ok_or_else(|| String::from("err.updateLayout"))?
        .to_path_buf();
    let unpack = file.with_extension("");
    std::fs::create_dir_all(&unpack).map_err(|err| err.to_string())?;
    let status = if file.to_string_lossy().ends_with(".zip") {
        Command::new("ditto")
            .arg("-x")
            .arg("-k")
            .arg(file)
            .arg(&unpack)
            .status()
    } else {
        Command::new("tar")
            .arg("-xzf")
            .arg(file)
            .arg("-C")
            .arg(&unpack)
            .status()
    }
    .map_err(|err| err.to_string())?;
    if !status.success() {
        return Err(String::from("err.updateUnpack"));
    }
    let new_app = std::fs::read_dir(&unpack)
        .map_err(|err| err.to_string())?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .ok_or_else(|| String::from("err.updateLayout"))?;
    let new_exe = new_app
        .join("Contents")
        .join("MacOS")
        .join(exe.file_name().unwrap_or_default());
    if !new_exe.is_file() {
        return Err(String::from("err.updateLayout"));
    }
    // 旧备份不能留在 .app 里：codesign 会把包内文件算进签名，每次更新 .old 内容一变，
    // 重签后的 exe SHA1 就跟着变；备份改放 cache/update，并清掉旧版本留在 .app 里的残留
    let mut backup_name = exe.file_name().unwrap_or_default().to_os_string();
    backup_name.push(".old");
    let old = update_download_dir().join(backup_name);
    std::fs::copy(exe, &old).map_err(|err| err.to_string())?;
    let _ = std::fs::remove_file(macos_dir.join("mml-gui.old"));
    std::fs::copy(&new_exe, exe).map_err(|err| err.to_string())?;
    // 换了二进制，原 .app 的签名必然失效；与发版脚本一致补一道 ad-hoc 签名
    let _ = Command::new("codesign")
        .args(["--force", "--deep", "--sign", "-"])
        .arg(&bundle)
        .status();
    // 重签之后 exe 的签名变了，按实际落盘结果作为「服务器最新版本 SHA1」
    let after = file_sha1(exe)?;
    Ok((bundle, after))
}

/// macOS：解开 .app 包，换掉 .app 里的可执行文件后重启
fn replace_app(
    app: &AppHandle,
    file: &Path,
    before: String,
) -> Result<UpdateTaskDto, String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let (bundle, actual) = install_app_archive(&exe, file)?;
    record_update_verify(before.clone(), actual.clone());
    spawn_app_relaunch(std::process::id(), &bundle, &mml_base::get_base_dir())?;
    app.exit(0);
    Ok(UpdateTaskDto::verify(before, actual))
}

/// 等旧进程退出后再 `open` 新的 .app，并带同一运行目录
///
/// 先 open 的话新实例可能被单开检查当成唤回旧窗口直接退出；还要把当前运行目录
/// 带过去，免得更新后换了一处数据（开发和已安装两版都走同一条路径）。
///
/// - `pid`: 旧启动器进程号，等它退出之后再启动新包
/// - `bundle`: 更新后的 .app 路径
/// - `run_dir`: 当前运行目录，透传 `--run-dir`
fn spawn_app_relaunch(pid: u32, bundle: &Path, run_dir: &Path) -> Result<(), String> {
    let script = [
        "pid=$0; bundle=$1; run_dir=$2",
        "while kill -0 \"$pid\" 2>/dev/null; do sleep 0.2; done",
        "if [ -n \"${MML_UPDATE_URL:-}\" ]; then",
        "  exec open -n \"$bundle\" --env \"MML_UPDATE_URL=$MML_UPDATE_URL\" --args --run-dir \"$run_dir\"",
        "fi",
        "exec open -n \"$bundle\" --args --run-dir \"$run_dir\"",
    ]
    .join("\n");
    Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg(pid.to_string())
        .arg(bundle)
        .arg(run_dir)
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

/// Linux：把选中的产物存到用户挑的位置
fn save_linux(
    file: &Path,
    kind: &str,
    target: Option<&str>,
    before: String,
    latest: String,
) -> Result<UpdateTaskDto, String> {
    let target = target
        .map(PathBuf::from)
        .ok_or_else(|| String::from("err.updateTarget"))?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    std::fs::copy(file, &target).map_err(|err| err.to_string())?;
    if kind == "appimage" {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
        }
    }
    record_update_verify(before.clone(), latest.clone());
    Ok(UpdateTaskDto::verify(before, latest))
}

/// 查最新版本
///
/// # 返回值
///
/// 见 UpdateInfoDto；网络不可用或没有本平台产物时返回错误文案
#[gui_macros::ipc_group("update")]
#[gui_macros::command]
pub async fn update_check() -> Result<UpdateInfoDto, String> {
    check().await
}

/// 下载并应用更新
///
/// - app: 应用句柄，替换安装后由它退出进程
/// - url: 产物下载地址
/// - name: 产物文件名
/// - target: Linux 保存路径；其它平台忽略
///
/// # 返回值
///
/// Linux 保存成功返回空结果；Windows / macOS 会退出进程
#[gui_macros::ipc_group("update")]
#[gui_macros::command]
pub async fn update_apply(
    app: AppHandle,
    url: String,
    name: String,
    target: Option<String>,
) -> Result<UpdateTaskDto, String> {
    apply(app, url, name, target).await
}

/// 取走最近一次更新记下的前后 SHA1（重启后界面调用一次）
///
/// # 返回值
///
/// 最近一次更新的校验结果；没有记录时返回 `None`
#[gui_macros::ipc_group("update")]
#[gui_macros::command]
pub fn update_take_result() -> Option<UpdateTaskDto> {
    take_update_verify()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare_accepts_release_tags() {
        assert!(is_newer("0.1.18", "v0.1.19-pre"));
        assert!(!is_newer("0.1.18", "0.1.18-pre"));
        assert!(!is_newer("0.1.18", "v0.1.17-pre"));
        assert_eq!(trim_version("v0.1.19-pre"), "0.1.19");
    }

    #[test]
    fn select_assets_keeps_release_exe_before_installers() {
        let tons = |name: &str| ReleaseAsset {
            name: name.to_string(),
            size: 1,
            browser_download_url: String::new(),
            sha1: None,
            exe_sha1: None,
        };
        let release = Release {
            tag_name: "0.1.19-pre".to_string(),
            draft: false,
            body: String::new(),
            assets: vec![
                tons("mml-windows-x64-0.1.19-pre-frontend-debug.exe"),
                tons("mml-windows-x64-0.1.19-pre-setup.exe"),
                tons("mml-windows-x64-0.1.19-pre.msi"),
                tons("mml-windows-x64-0.1.19-pre.exe"),
                tons("mml-windows-arm64-0.1.19-pre.exe"),
            ],
        };
        let names: Vec<_> = select_assets(&release, "windows", "x64")
            .into_iter()
            .map(|item| item.name)
            .collect();
        assert_eq!(
            names,
            vec![
                "mml-windows-x64-0.1.19-pre.exe",
                "mml-windows-x64-0.1.19-pre.msi",
                "mml-windows-x64-0.1.19-pre-setup.exe",
            ]
        );
    }

    #[test]
    fn select_assets_covers_macos_and_all_linux_packages() {
        let tons = |name: &str| ReleaseAsset {
            name: name.to_string(),
            size: 1,
            browser_download_url: String::new(),
            sha1: None,
            exe_sha1: None,
        };
        let release = Release {
            tag_name: "0.1.17-pre".to_string(),
            draft: false,
            body: String::new(),
            assets: [
                "mml-linux-x64-0.1.17-pre-frontend-debug.tar.gz",
                "mml-linux-x64-0.1.17-pre.AppImage",
                "mml-linux-x64-0.1.17-pre.deb",
                "mml-linux-x64-0.1.17-pre.flatpak",
                "mml-linux-x64-0.1.17-pre.rpm",
                "mml-arch-x64-0.1.17-pre.pkg.tar.zst",
                "mml-macos-x64-0.1.17-pre-frontend-debug.tar.gz",
                "mml-macos-x64-0.1.17-pre.app.zip",
            ]
            .into_iter()
            .map(tons)
            .collect(),
        };
        let mac: Vec<_> = select_assets(&release, "macos", "x64")
            .into_iter()
            .map(|item| item.name)
            .collect();
        assert_eq!(mac, vec!["mml-macos-x64-0.1.17-pre.app.zip"]);
        let linux: Vec<_> = select_assets(&release, "linux", "x64")
            .into_iter()
            .map(|item| item.name)
            .collect();
        assert_eq!(
            linux,
            vec![
                "mml-linux-x64-0.1.17-pre.AppImage",
                "mml-linux-x64-0.1.17-pre.deb",
                "mml-linux-x64-0.1.17-pre.flatpak",
                "mml-linux-x64-0.1.17-pre.rpm",
                "mml-arch-x64-0.1.17-pre.pkg.tar.zst",
            ]
        );
    }

    #[test]
    fn update_download_dir_is_not_the_ipc_port_file() {
        crate::test_support::ensure_boot();
        let dir = update_download_dir();
        let port_file = mml_base::get_base_dir().join(mml_names::names::IPC_PORT_FILE);
        assert_ne!(dir, port_file);
        assert!(dir.ends_with(Path::new(mml_names::names::CACHE_DIR).join("update")));
    }

    #[test]
    fn update_verify_report_roundtrip() {
        crate::test_support::ensure_boot();
        record_update_verify("aaaa".to_string(), "bbbb".to_string());
        let got = take_update_verify().expect("verify report");
        assert_eq!(got.before_sha1, "aaaa");
        assert_eq!(got.latest_sha1, "bbbb");
        assert!(take_update_verify().is_none());
    }

    #[test]
    fn sha1_from_release_notes_picks_the_asset_row() {
        let body = "## 校验和\n\n| 文件 | SHA1 | SHA256 |\n| --- | --- | --- |\n| `mml-windows-x64-0.1.17-pre.exe` | `a0077bcd16ce95ce64b5378498da782cbe6db5d3` | `1f77c061` |\n";
        assert_eq!(
            sha1_from_notes(body, "mml-windows-x64-0.1.17-pre.exe"),
            Some(String::from("a0077bcd16ce95ce64b5378498da782cbe6db5d3"))
        );
        assert_eq!(sha1_from_notes(body, "mml-linux-x64-0.1.17-pre.deb"), None);
    }
}
