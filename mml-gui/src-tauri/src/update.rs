//! 自更新：查 GitHub 最新发布，按平台下载并替换当前安装
//!
//! Windows 优先替换 exe（预发布产物），没有时下载 msi 交给安装程序；
//! macOS 下载 .app 包，换掉 .app 里的可执行文件再重启；Linux 只把选中的
//! deb / rpm / AppImage 存到用户挑的位置，装不装由用户决定。

use std::path::{Path, PathBuf};
use std::process::Command;

use tauri::AppHandle;

use crate::dtos::UpdateAssetDto;
use crate::dtos::UpdateInfoDto;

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
    let client = mml_net::get_work_client();
    let bytes = client
        .get_bytes(RELEASES_URL)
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
            Some(UpdateAssetDto {
                name: item.name.clone(),
                size: item.size,
                url: item.browser_download_url.clone(),
                kind: kind.to_string(),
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

/// 下载一个产物到本地临时目录
///
/// - url: 下载地址
/// - name: 文件名，用作落地文件名
///
/// # 返回值
///
/// 落地后的绝对路径；网络或写盘失败返回错误文案
async fn download(url: &str, name: &str) -> Result<PathBuf, String> {
    let client = mml_net::get_work_client();
    let bytes = client.get_bytes(url).await.map_err(|err| err.to_string())?;
    let dir = mml_base::get_base_dir().join(mml_names::names::TEMP_DIR);
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let file = dir.join(name);
    std::fs::write(&file, &bytes).map_err(|err| err.to_string())?;
    Ok(file)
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
/// Linux 保存成功返回空结果；替换脚本起不来时返回错误文案
pub async fn apply(
    app: AppHandle,
    url: String,
    name: String,
    target: Option<String>,
) -> Result<(), String> {
    let file = download(&url, &name).await?;
    let kind = kind_of(&name).ok_or_else(|| String::from("err.updateKind"))?;
    match kind {
        "exe" => replace_exe(&app, &file),
        "msi" => run_installer(&app, "msiexec", &["/i"], &file),
        "setup" => run_setup(&app, &file),
        "app" => replace_app(&app, &file),
        _ => save_linux(&file, kind, target.as_deref()),
    }
}

/// Windows：等本进程退出后覆盖 exe 并重新启动
fn replace_exe(app: &AppHandle, file: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let script = file.with_extension("ps1");
    let body = [
        "param([int]$ProcessId,[string]$Source,[string]$Target)",
        "for ($i = 0; $i -lt 240; $i++) {",
        "  if (-not (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue)) { break }",
        "  Start-Sleep -Milliseconds 250",
        "}",
        "Copy-Item -LiteralPath $Source -Destination $Target -Force",
        "Start-Process -FilePath $Target",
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
        .arg(std::process::id().to_string())
        .arg("-Source")
        .arg(file)
        .arg("-Target")
        .arg(&exe)
        .spawn()
        .map_err(|err| err.to_string())?;
    app.exit(0);
    Ok(())
}

/// Windows：把 msi 交给 msiexec
///
/// - app: 应用句柄，启动安装后退出进程让安装程序接管
/// - program: 要启动的程序（msiexec）
/// - args: 程序参数（/i）
/// - file: 安装包路径
fn run_installer(app: &AppHandle, program: &str, args: &[&str], file: &Path) -> Result<(), String> {
    let mut command = Command::new(program);
    for item in args {
        command.arg(item);
    }
    command.arg(file).spawn().map_err(|err| err.to_string())?;
    app.exit(0);
    Ok(())
}

/// Windows：启动 setup 安装包（不加参数，安装程序会自己引导）
fn run_setup(app: &AppHandle, file: &Path) -> Result<(), String> {
    Command::new(file).spawn().map_err(|err| err.to_string())?;
    app.exit(0);
    Ok(())
}

/// macOS：解开 .app 包，换掉 .app 里的可执行文件后重启
fn replace_app(app: &AppHandle, file: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let macos_dir = exe.parent().ok_or_else(|| String::from("err.updateLayout"))?;
    let bundle = macos_dir
        .parent()
        .and_then(|dir| dir.parent())
        .ok_or_else(|| String::from("err.updateLayout"))?;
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
    let old = macos_dir.join("mml-gui.old");
    std::fs::copy(&exe, &old).map_err(|err| err.to_string())?;
    std::fs::copy(&new_exe, &exe).map_err(|err| err.to_string())?;
    // 换了二进制，原 .app 的签名必然失效；与发版脚本一致补一道 ad-hoc 签名
    let _ = Command::new("codesign")
        .args(["--force", "--deep", "--sign", "-"])
        .arg(bundle)
        .status();
    Command::new("open")
        .arg("-n")
        .arg(bundle)
        .spawn()
        .map_err(|err| err.to_string())?;
    app.exit(0);
    Ok(())
}

/// Linux：把选中的产物存到用户挑的位置
fn save_linux(file: &Path, kind: &str, target: Option<&str>) -> Result<(), String> {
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
    Ok(())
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
) -> Result<(), String> {
    apply(app, url, name, target).await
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
}
