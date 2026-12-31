//! 服务器包附带启动器：从 GitHub 下载对应系统安装包并重新打包。
//!
//! Windows 走便携 zip；Linux 在官方 deb / rpm / pkg 安装包里追加服务器包；
//! macOS 在官方 .app 包里塞入服务器包后生成 dmg。

use std::{
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};

use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use tar::{Builder, Header};

use crate::err_keys;

/// Linux 安装包里服务器包 zip 的相对路径
pub(super) const LINUX_PACK_PATH: &str = "usr/share/mml-gui/server-pack.zip";
/// macOS .app 包里服务器包 zip 的相对路径
const MAC_PACK_PATH: &str = "Contents/Resources/server-pack.zip";
/// Linux 安装完成后把服务器包直接抄进当前桌面用户的 `~/.mml`
///
/// 系统包的安装脚本以 root 运行：这里优先找 `SUDO_USER` / `logname`，找不到再取
/// `/home` 下第一个普通用户；然后用 `su` 切回该用户写文件，避免在 `.mml` 里留下 root 属主。
/// 没有 unzip、找不到用户或拷贝失败时静默跳过，后续首次启动的自动导入仍可兜底。
const COPY_TO_HOME: &str = r#"copy_bundled_server_pack() {
    user="$1"
    zip="$2"
    [ -n "$user" ] || return 0
    [ "$user" != "root" ] || return 0
    id "$user" >/dev/null 2>&1 || return 0
    home=$(awk -F: -v u="$user" '$1 == u {print $6; exit}' /etc/passwd 2>/dev/null)
    [ -n "$home" ] && [ -d "$home" ] || return 0
    command -v su >/dev/null 2>&1 || return 0
    command -v unzip >/dev/null 2>&1 || return 0
    su -s /bin/sh "$user" -c '
        dest="$2"
        tmp=$(mktemp -d) || exit 0
        unzip -q "$1" "mml/*" -d "$tmp" || { rm -rf "$tmp"; exit 0; }
        mkdir -p "$dest" || { rm -rf "$tmp"; exit 1; }
        cp -a "$tmp/mml/." "$dest/" || { rm -rf "$tmp"; exit 1; }
        : > "$dest/.server-pack-imported"
        rm -rf "$tmp"
    ' _ "$zip" "$home/.mml" || true
}

pack_user="${SUDO_USER:-}"
if [ -z "$pack_user" ] || [ "$pack_user" = "root" ]; then
    pack_user=$(logname 2>/dev/null || true)
fi
if [ -z "$pack_user" ] || [ "$pack_user" = "root" ]; then
    pack_user=$(awk -F: '$3 >= 1000 && $3 < 60000 && $6 ~ /^\/home\// {print $1; exit}' /etc/passwd 2>/dev/null || true)
fi
copy_bundled_server_pack "$pack_user" /usr/share/mml-gui/server-pack.zip
"#;

/// deb 的 postinst 只在 configure 阶段执行；安装完成返回 0 不阻断 dpkg
fn deb_postinst() -> String {
    format!("#!/bin/sh\nif [ \"$1\" = \"configure\" ]; then\n{COPY_TO_HOME}\nfi\nexit 0\n")
}

/// Arch 的 `.INSTALL`：pacman 安装 / 升级后执行同一份拷贝逻辑
fn arch_install() -> String {
    format!("post_install() {{\n{COPY_TO_HOME}\n}}\npost_upgrade() {{\n    post_install\n}}\n")
}

/// RPM 的 post-install scriptlet：写入后切回用户拷贝到 `~/.mml`
fn rpm_postinstall() -> String {
    format!("#!/bin/sh\n{COPY_TO_HOME}\n")
}

/// 这些格式的启动器不在服务器包 zip 里，而是下载官方安装包再包装
///
/// - `format`: 前端选择的启动器打包格式
///
/// # 返回值
///
/// 需要「下载官方包并重打包」时为 `true`
pub(super) fn wraps(format: &str) -> bool {
    matches!(format, "deb" | "rpm" | "pkg" | "dmg")
}

/// 用下载到的官方安装包重新打包服务器包
///
/// - `pack`: 刚写好的服务器包 zip
/// - `out`: 用户选择的输出路径
/// - `format`: `deb` / `rpm` / `pkg` / `dmg`
/// - `cancel`: 取消令牌
///
/// # 返回值
///
/// 成功时写盘返回 `Ok(())`；下载、解包或重打包失败返回错误文案
pub(super) fn wrap(
    pack: &Path,
    out: &Path,
    format: &str,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let work = std::env::temp_dir().join(format!("mml-server-pack-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = (|| {
        if cancel.load(Ordering::Relaxed) {
            return Err(err_keys::CANCELLED.to_string());
        }
        let (os, kind) = match format {
            "deb" => ("linux", "deb"),
            "rpm" => ("linux", "rpm"),
            "pkg" => ("linux", "arch"),
            "dmg" => ("macos", "app"),
            _ => return Err(err_keys::SERVER_PACK_INVALID.to_string()),
        };
        let assets = tauri::async_runtime::block_on(crate::update::target_assets(os, arch_label()))?;
        let asset = assets
            .iter()
            .find(|item| item.kind == kind)
            .ok_or_else(|| err_keys::SERVER_PACK_RELEASE.to_string())?;
        let bytes = tauri::async_runtime::block_on(async {
            mml_net::get_work_client().get_bytes(&asset.url).await
        })
        .map_err(|e| e.to_string())?;
        if cancel.load(Ordering::Relaxed) {
            return Err(err_keys::CANCELLED.to_string());
        }
        let source = work.join(&asset.name);
        fs::write(&source, &bytes).map_err(|e| e.to_string())?;
        match format {
            "deb" => patch_deb(&source, pack, out),
            "rpm" => patch_rpm(&source, pack, out),
            "pkg" => patch_arch(&source, pack, out),
            "dmg" => patch_dmg(&source, pack, out),
            _ => Err(err_keys::SERVER_PACK_INVALID.to_string()),
        }
    })();
    let _ = fs::remove_dir_all(&work);
    result
}

/// 当前架构在发布产物名里的段
fn arch_label() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    }
}

/// 写输出文件：先写临时名，成功后才改名，失败不留半成品
fn write_out(out: &Path, data: &[u8]) -> Result<(), String> {
    let temp = out.with_extension(format!("{}.part", uuid::Uuid::new_v4()));
    fs::write(&temp, data).map_err(|e| e.to_string())?;
    if let Err(error) = fs::rename(&temp, out) {
        let _ = fs::remove_file(&temp);
        return Err(error.to_string());
    }
    Ok(())
}

/// 在 tar 里追加一个服务器包文件，原条目原样带过去
fn append_to_tar<R: Read, W: Write>(
    input: R,
    output: W,
    arc: &str,
    data: &[u8],
    mode: u32,
) -> Result<W, String> {
    let mut archive = tar::Archive::new(input);
    let mut builder = Builder::new(output);
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry
            .path()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if path.trim_start_matches("./") == arc {
            continue;
        }
        let header = entry.header().clone();
        builder.append(&header, &mut entry).map_err(|e| e.to_string())?;
    }
    let mut header = Header::new_gnu();
    header.set_size(data.len() as u64);
    header.set_mode(mode);
    header.set_mtime(0);
    header.set_cksum();
    builder
        .append_data(&mut header, arc, Cursor::new(data))
        .map_err(|e| e.to_string())?;
    builder.into_inner().map_err(|e| e.to_string())
}

/// 在 gzip 压缩的 tar 里追加一个文件
fn append_to_tar_gz_mode(input: &[u8], arc: &str, data: &[u8], mode: u32) -> Result<Vec<u8>, String> {
    let encoder = append_to_tar(
        GzDecoder::new(Cursor::new(input)),
        GzEncoder::new(Vec::new(), Compression::default()),
        arc,
        data,
        mode,
    )?;
    encoder.finish().map_err(|e| e.to_string())
}

/// 在 gzip 压缩的 tar 里追加一个普通文件
fn append_to_tar_gz(input: &[u8], arc: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    append_to_tar_gz_mode(input, arc, data, 0o644)
}

/// 读一个 ar 归档的条目
fn parse_ar(data: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if !data.starts_with(b"!<arch>\n") {
        return Err(err_keys::SERVER_PACK_INVALID.to_string());
    }
    let mut pos = 8usize;
    let mut out = Vec::new();
    while pos + 60 <= data.len() {
        let header = &data[pos..pos + 60];
        let name = std::str::from_utf8(&header[..16])
            .map_err(|_| err_keys::SERVER_PACK_INVALID.to_string())?
            .trim_end_matches(' ')
            .trim_end_matches('/')
            .to_string();
        let size = std::str::from_utf8(&header[48..58])
            .map_err(|_| err_keys::SERVER_PACK_INVALID.to_string())?
            .trim()
            .parse::<usize>()
            .map_err(|_| err_keys::SERVER_PACK_INVALID.to_string())?;
        pos += 60;
        let end = pos
            .checked_add(size)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| err_keys::SERVER_PACK_INVALID.to_string())?;
        out.push((name, data[pos..end].to_vec()));
        pos = end + (size & 1);
    }
    Ok(out)
}

/// 写一个 ar 归档
fn write_ar(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut out = b"!<arch>\n".to_vec();
    for (name, data) in entries {
        let header = format!(
            "{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
            0, 0, 0, 0o100644, data.len()
        );
        if header.len() != 60 {
            return Err(err_keys::SERVER_PACK_INVALID.to_string());
        }
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(b'\n');
        }
    }
    Ok(out)
}

/// 官方 deb 的 data.tar.gz 里追加服务器包，再按原 control 重封 ar
fn patch_deb(source: &Path, pack: &Path, out: &Path) -> Result<(), String> {
    let bytes = fs::read(source).map_err(|e| e.to_string())?;
    let entries = parse_ar(&bytes)?;
    let mut binary = None;
    let mut control = None;
    let mut data_gz = None;
    for (name, data) in entries {
        match name.as_str() {
            "debian-binary" => binary = Some(data),
            "control.tar.gz" => control = Some(data),
            "data.tar.gz" => data_gz = Some(data),
            _ => {}
        }
    }
    let (Some(binary), Some(control), Some(data_gz)) = (binary, control, data_gz) else {
        return Err(err_keys::SERVER_PACK_INVALID.to_string());
    };
    let content = fs::read(pack).map_err(|e| e.to_string())?;
    let data_gz = append_to_tar_gz(&data_gz, LINUX_PACK_PATH, &content)?;
    // 安装脚本让 dpkg 安装完成后切回安装者用户，把 mml/ 内容直接覆盖到其 ~/.mml
    let control = append_to_tar_gz_mode(&control, "postinst", deb_postinst().as_bytes(), 0o755)?;
    let archive = write_ar(&[
        ("debian-binary", binary.as_slice()),
        ("control.tar.gz", control.as_slice()),
        ("data.tar.gz", data_gz.as_slice()),
    ])?;
    write_out(out, &archive)
}

/// 官方 Arch 包（tar.zst）里追加服务器包后重新压缩
fn patch_arch(source: &Path, pack: &Path, out: &Path) -> Result<(), String> {
    let compressed = fs::read(source).map_err(|e| e.to_string())?;
    let plain = zstd::stream::decode_all(Cursor::new(compressed)).map_err(|e| e.to_string())?;
    let content = fs::read(pack).map_err(|e| e.to_string())?;
    let plain = append_to_tar(Cursor::new(plain), Vec::new(), LINUX_PACK_PATH, &content, 0o644)?;
    // Arch 的安装脚本也让 pacman 安装后切回用户写 ~/.mml
    let plain = append_to_tar(Cursor::new(plain), Vec::new(), ".INSTALL", arch_install().as_bytes(), 0o644)?;
    let compressed = zstd::stream::encode_all(Cursor::new(plain), 6).map_err(|e| e.to_string())?;
    write_out(out, &compressed)
}

/// 官方 RPM 里把原文件重新放进 builder，并追加服务器包
fn patch_rpm(source: &Path, pack: &Path, out: &Path) -> Result<(), String> {
    let pkg = rpm::Package::open(source).map_err(|e| e.to_string())?;
    let meta = &pkg.metadata;
    let name = meta.get_name().map_err(|e| e.to_string())?;
    let version = meta.get_version().map_err(|e| e.to_string())?;
    let license = meta.get_license().map_err(|e| e.to_string())?;
    let arch = meta.get_arch().map_err(|e| e.to_string())?;
    let summary = meta.get_summary().map_err(|e| e.to_string())?;
    let mut builder = rpm::PackageBuilder::new(name, version, license, arch, summary);
    builder.epoch(meta.get_epoch().unwrap_or(0));
    if let Ok(release) = meta.get_release() {
        builder.release(release);
    }
    if let Ok(url) = meta.get_url() {
        if !url.is_empty() {
            builder.url(url);
        }
    }
    if let Ok(vendor) = meta.get_vendor() {
        if !vendor.is_empty() {
            builder.vendor(vendor);
        }
    }
    if let Ok(description) = meta.get_description() {
        builder.description(description);
    }
    // RPM 安装完成后的 scriptlet：同样切回普通用户写 ~/.mml
    builder.post_install_script(rpm::Scriptlet::new(rpm_postinstall()));
    for entry in pkg.files().map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.metadata.path().to_string_lossy().to_string();
        let permissions = entry.metadata.permissions();
        match entry.metadata.file_type() {
            rpm::FileType::Regular => {
                let content = entry.content().unwrap_or(&[]).to_vec();
                builder
                    .with_file_contents(content, rpm::FileOptions::new(path).permissions(permissions))
                    .map_err(|e| e.to_string())?;
            }
            rpm::FileType::Dir => {
                builder
                    .with_dir_entry(rpm::FileOptions::dir(path).permissions(permissions))
                    .map_err(|e| e.to_string())?;
            }
            rpm::FileType::SymbolicLink => {
                let target = entry.metadata.linkto().unwrap_or("");
                builder
                    .with_symlink(rpm::FileOptions::symlink(path, target).permissions(permissions))
                    .map_err(|e| e.to_string())?;
            }
            _ => {}
        }
    }
    builder
        .with_dir_entry(rpm::FileOptions::dir("/usr/share/mml-gui").permissions(0o755))
        .map_err(|e| e.to_string())?;
    builder
        .with_file(
            pack,
            rpm::FileOptions::new(format!("/{LINUX_PACK_PATH}")).permissions(0o644),
        )
        .map_err(|e| e.to_string())?;
    let built = builder.build().map_err(|e| e.to_string())?;
    built.write_file(out).map_err(|e| e.to_string())
}

/// 官方 .app zip 解出后塞入服务器包；在 macOS 上用 hdiutil 生成 dmg
fn patch_dmg(source: &Path, pack: &Path, out: &Path) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err(err_keys::SERVER_PACK_INVALID.into());
    }
    let work = std::env::temp_dir().join(format!("mml-dmg-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let status = Command::new("ditto")
            .arg("-x")
            .arg("-k")
            .arg(source)
            .arg(&work)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(err_keys::SERVER_PACK_INVALID.to_string());
        }
        let app = find_app(&work).ok_or_else(|| err_keys::SERVER_PACK_INVALID.to_string())?;
        let target = app.join(MAC_PACK_PATH);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::copy(pack, &target).map_err(|e| e.to_string())?;
        // 改过包内容后原签名失效；按发布脚本同一做法补 ad-hoc 签名
        let signed = Command::new("codesign")
            .arg("--force")
            .arg("--deep")
            .arg("--sign")
            .arg("-")
            .arg(&app)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !signed.success() {
            return Err(err_keys::SERVER_PACK_INVALID.to_string());
        }
        let volname = out
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "M2L Server Pack".to_string());
        let status = Command::new("hdiutil")
            .arg("create")
            .arg("-volname")
            .arg(&volname)
            .arg("-srcfolder")
            .arg(&work)
            .arg("-ov")
            .arg("-format")
            .arg("UDZO")
            .arg(out)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(err_keys::SERVER_PACK_INVALID.to_string());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&work);
    result
}

/// 在解压目录里找第一层 .app
fn find_app(root: &Path) -> Option<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "app") {
                return Some(path);
            }
            if path.is_dir() {
                stack.push(path);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{read::GzDecoder, write::GzEncoder, Compression};
    use std::io::{Cursor, Read};
    use tar::{Builder, Header};

    /// 构造一个只含一个文件的 tar.gz
    fn tar_gz(name: &str, content: &[u8]) -> Vec<u8> {
        let mut builder = Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
        let mut header = Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, content).unwrap();
        builder.into_inner().unwrap().finish().unwrap()
    }

    /// 往 tar.gz 里加服务器包：原条目保留，新文件内容正确
    #[test]
    fn tar_gz_adds_server_pack_and_keeps_existing() {
        let input = tar_gz("usr/bin/mml-gui", b"old");
        let output = append_to_tar_gz(&input, LINUX_PACK_PATH, b"server-pack").unwrap();
        let mut archive = tar::Archive::new(GzDecoder::new(Cursor::new(output)));
        let mut found = Vec::new();
        for entry in archive.entries().unwrap() {
            let mut entry = entry.unwrap();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            found.push((entry.path().unwrap().to_string_lossy().to_string(), data));
        }
        assert!(found.iter().any(|(path, data)| path == "usr/bin/mml-gui" && data == b"old"));
        assert!(
            found
                .iter()
                .any(|(path, data)| path == LINUX_PACK_PATH && data == b"server-pack")
        );
    }

    /// ar 写入后仍能按原名字读回，长度和补齐字节都正确
    #[test]
    fn ar_roundtrips_named_members() {
        let payload = b"abc";
        let bytes = write_ar(&[
            ("debian-binary", b"2.0\n".as_slice()),
            ("data.tar.gz", payload.as_slice()),
        ])
        .unwrap();
        let entries = parse_ar(&bytes).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, "debian-binary");
        assert_eq!(entries[1].0, "data.tar.gz");
        assert_eq!(entries[1].1, payload);
    }

    /// RPM 也能在保留原文件与元数据后追加服务器包
    #[test]
    fn rpm_adds_server_pack_and_keeps_original_file() {
        let dir = crate::test_support::temp_dir("launcher-package-rpm");
        let pack = dir.join("server-pack.zip");
        fs::write(&pack, b"pack").unwrap();
        let mut builder = rpm::PackageBuilder::new("mml-gui", "0.1.18", "Apache-2.0", "x86_64", "M²L");
        builder.release("1");
        builder
            .with_file_contents(
                b"launcher".to_vec(),
                rpm::FileOptions::new("/usr/bin/mml-gui").permissions(0o755),
            )
            .unwrap();
        let original = builder.build().unwrap();
        let source = dir.join("source.rpm");
        original.write_file(&source).unwrap();
        let out = dir.join("out.rpm");
        patch_rpm(&source, &pack, &out).unwrap();
        let pkg = rpm::Package::open(&out).unwrap();
        let names: Vec<String> = pkg
            .files()
            .unwrap()
            .map(|entry| entry.unwrap().metadata.path().to_string_lossy().to_string())
            .collect();
        assert!(names.iter().any(|name| name == "/usr/bin/mml-gui"), "{names:?}");
        assert!(
            names.iter().any(|name| name.ends_with("server-pack.zip")),
            "{names:?}"
        );
        crate::test_support::cleanup(&[&dir]);
    }
}
