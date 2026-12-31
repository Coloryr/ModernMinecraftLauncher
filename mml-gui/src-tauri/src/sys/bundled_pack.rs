//! 随安装包附带的服务器包：第一次启动时导入到运行目录。
//!
//! Linux 安装包把它放在 `/usr/share/mml-gui/server-pack.zip`，macOS 的 dmg 把它放在
//! `.app/Contents/Resources/server-pack.zip`。只在运行目录还是全新的时候导入一次，
//! 不覆盖用户已有的配置。

use std::{fs, path::{Path, PathBuf}};

use mml_names::names;

/// 随包服务器包的 zip 文件名
const ZIP_NAME: &str = "server-pack.zip";
/// 已经导入过的标记；有它就绝不再次覆盖运行目录
const MARKER: &str = ".server-pack-imported";

/// 找到安装包装进来的服务器包
///
/// - `exe`: 当前启动器可执行文件
///
/// # 返回值
///
/// 存在随包服务器包时返回它的路径
fn bundled_zip(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let direct = dir.join(ZIP_NAME);
    if direct.is_file() {
        return Some(direct);
    }
    #[cfg(target_os = "macos")]
    {
        let app = exe.ancestors().find(|path| path.extension().is_some_and(|ext| ext == "app"))?;
        let file = app.join("Contents/Resources").join(ZIP_NAME);
        if file.is_file() {
            return Some(file);
        }
    }
    #[cfg(target_os = "linux")]
    {
        for root in exe.ancestors().skip(1) {
            let file = root.join("share/mml-gui").join(ZIP_NAME);
            if file.is_file() {
                return Some(file);
            }
        }
    }
    None
}

/// 全新运行目录遇到随包服务器包时导入一次
///
/// - `run`: 运行目录
/// - `exe`: 当前启动器可执行文件
///
/// # 返回值
///
/// 真的导入了返回包自带 Java 的名称；没带服务器包、已经导入过或已有配置返回空表；
/// 导入失败返回错误文案（下次启动会重试）
pub fn import_if_needed(run: &Path, exe: &Path) -> Result<Vec<String>, String> {
    let Some(zip) = bundled_zip(exe) else {
        return Ok(Vec::new());
    };
    let marker = run.join(MARKER);
    if marker.exists() || run.join(names::GUI_CONFIG_FILE).exists() || run.join("config.json").exists() {
        return Ok(Vec::new());
    }
    fs::create_dir_all(run).map_err(|e| e.to_string())?;
    let java = crate::windows::export::server_pack::import_from_bundle(&zip, run)?;
    fs::write(&marker, b"1").map_err(|e| e.to_string())?;
    Ok(java)
}