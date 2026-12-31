// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mml_core::CoreInitObj;
use mml_gui_lib::{block_groups, collect_utils, err_box, gui_config, image_manager, log_text::LogText, windows_manager};
use mml_names::names;
use mml_sys::path_helper;

// 构建时由 build.rs 从 .mml-keys.json 或环境变量生成，不在 Git 里。
include!(concat!(env!("OUT_DIR"), "/extra_keys_gen.rs"));

/// 程序入口：确定运行路径，处理提权与单开，初始化各单例后进入 Tauri 事件循环
fn main() {
    // Linux 的 Wayland app_id 取自 GLib 程序名，缺省是二进制名 mml-gui；
    // 与安装的 com.coloryr.mml.desktop 对不上时，任务栏只能显示通用图标。
    // GDK 还没初始化，WM_CLASS 留到 setup 里再设
    #[cfg(target_os = "linux")]
    gtk::glib::set_prgname(Some("com.coloryr.mml"));

    let oauth_key = MML_OAUTH_KEY.to_string();
    if !oauth_key.is_empty() {
        mml_cloud::onedrive::set_client_id(&oauth_key);
    }
    let mut obj = CoreInitObj {
        path: Default::default(),
        curseforge_key: MML_CURSEFORGE_KEY.to_string(),
        oauth_key,
    };

    let path =
        mml_gui_lib::start_arg::run_dir(std::env::args().skip(1)).unwrap_or_else(get_run_path);

    println!("Run path: {}", path.display());

    // 先试写一次探测目录可写性，不可写就退回系统数据目录
    let temp = path.join("test");
    let res = path_helper::write_text(temp, "test write");
    obj.path = if res.is_err() { get_save_path() } else { path };

    // 提权前固定数据目录，避免 Linux 的 HOME 变化后读到另一套配置。
    let elevated = std::fs::read(obj.path.join(names::GUI_CONFIG_FILE))
        .ok()
        .and_then(|data| serde_json::from_slice::<gui_config::GuiConfig>(&data).ok())
        .is_some_and(|config| config.experimental.launcher_admin);
    if elevated && !mml_sys::process_helper::is_run_as_admin() {
        let mut args = vec![
            "--run-dir".to_string(),
            obj.path.to_string_lossy().into_owned(),
        ];
        args.extend(std::env::args().skip(1));
        if let Err(error) = mml_sys::process_helper::launch_admin(&args) {
            err_box::fatal_error_text(&obj.path, &format!("Administrator startup failed: {error}"));
        }
        return;
    }

    // 唤起已经运行的启动器
    let port_file = obj.path.join(names::IPC_PORT_FILE);
    let restart = std::env::args().any(|arg| arg == names::COMMAND_RESTART);
    let mut lock = lock_port_file(&port_file, restart);
    if lock.is_none() && !restart {
        match mml_gui_lib::single_instance::read_port(&port_file) {
            Some(port) => {
                let args: Vec<String> = std::env::args().skip(1).collect();
                if mml_ipc::notify_existing(port, args) {
                    return;
                }
                // 端口过期：上一个实例已经不在了，再锁一次，接着当第一个实例启动
                lock = lock_port_file(&port_file, false);
            }
            // 占着却没有端口：另一个实例正在启动，本进程退出
            None => return,
        }
    }
    let Some(file) = lock else {
        // 异常情况直接退出
        return;
    };
    
    // 开始启动互斥锁
    mml_gui_lib::single_instance::keep_port_file(file);

    // 安装包装进来的服务器包：全新运行目录第一次启动时导入，之后再按正常流程启动
    let bundled_java = match std::env::current_exe() {
        Ok(exe) => match mml_gui_lib::sys::bundled_pack::import_if_needed(&obj.path, &exe) {
            Ok(java) => java,
            Err(error) => {
                println!("Bundled server pack import failed: {error}");
                Vec::new()
            }
        },
        Err(_) => Vec::new(),
    };

    // 窗口状态 / GUI 配置与核心共用同一运行路径
    windows_manager::init(&obj.path);
    gui_config::init(&obj.path);
    collect_utils::init(&obj.path);
    block_groups::init(&obj.path);
    mml_gui_lib::integrations::init(&obj.path);
    mml_gui_lib::config::mcp::init(&obj.path);

    // .minecraft 文件夹兼容：游戏文件（libraries / assets / versions）与实例游戏数据
    // 全部指向同一份 .minecraft，PCL / HMCL 切回来仍使用相同的运行库与隔离目录
    let gui_cfg = gui_config::get();
    if gui_cfg.experimental.minecraft_folder_compat {
        let root = mml_legacy::resolve_root(&gui_cfg.mc_folder)
            .or_else(mml_legacy::detect_root)
            .unwrap_or_else(|| obj.path.join(names::GAME_DIR));
        mml_game::launcher_path::set_legacy_game_root(Some(root));
    }

    let run_path = obj.path.clone();
    if let Err(e) = mml_core::init(obj) {
        err_box::fatal_error(&run_path, e);
    }
    // 随安装包带来的 Java 也已经解到运行目录：按正常服务器包导入的口径登记进 Java 列表
    for name in bundled_java {
        let dir = run_path.join(names::JAVA_DIR).join(&name);
        if let Some(exe) = mml_jvms::find_java_from_path(&dir) {
            mml_jvms::add_item(Some(name), exe.to_string_lossy().to_string());
        }
    }

    install_panic_log();

    // 手柄：内核 crate 负责读映射、监听手柄并把输入转发给运行中的游戏实例
    mml_gamepad::init(&run_path);

    // 内核日志语言跟随界面语言：没有 lang.txt 时内核按系统语言走，可能与 GUI 配置不一致
    gui_config::sync_core_lang(gui_config::get().locale);

    image_manager::init();

    mml_gui_lib::run()
}

/// 把 panic 记进日志
///
/// 默认 panic handler 只往 stderr 打：正式包没有控制台，tokio 工作线程里的一次
/// `unwrap` 到 `None` 就只剩"功能没反应"，日志里一个字都没有。
/// 这里在默认 handler 之前补一条 Error 日志（线程 / 消息 / 文件:行:列），再照常交给它。
fn install_panic_log() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let thread = thread.name().unwrap_or("unnamed").to_string();
        let message = panic_message(info);
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_default();
        // 日志系统万一已经关掉，写日志本身会 panic；钩子里不能再往外展开
        let _ = std::panic::catch_unwind(|| {
            mml_log::error(LogText::Panic { thread, message, location }.text());
        });
        default_hook(info);
    }));
}

/// 取 panic 载荷里的文本
///
/// - `info`: panic 钩子给的上下文
///
/// # 返回值
///
/// 载荷是 `&str` / `String` 时取其内容，其它类型给一句占位说明
fn panic_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    if let Some(text) = payload.downcast_ref::<&'static str>() {
        return (*text).to_string();
    }
    if let Some(text) = payload.downcast_ref::<String>() {
        return text.clone();
    }
    String::from("non-string panic payload")
}

/// 占住端口文件
///
/// - `path`: 端口文件路径
/// - `wait`: 占不到时要不要等一会儿；重启拉起的新进程用，旧进程要过几百毫秒才让出文件
///
/// # 返回值
///
/// 占住的句柄；占不到返回 `None`
fn lock_port_file(path: &Path, wait: bool) -> Option<File> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(file) = mml_gui_lib::single_instance::lock_port_file(path) {
            return Some(file);
        }
        if !wait || Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// 获取兜底运行路径：系统数据目录下的 M²L 目录
///
/// # 返回值
///
/// 返回运行路径
fn get_save_path() -> PathBuf {
    let dir = dirs::data_dir()
        .or(dirs::data_local_dir())
        .or(dirs::home_dir())
        .unwrap();

    dir.join(names::MML_DIR)
}

/// 调试构建：取 exe 同目录下的 M²L 目录
///
/// # 返回值
///
/// 返回运行路径
#[cfg(debug_assertions)]
fn get_run_path() -> PathBuf {
    use mml_names::names;
    use std::env;

    let exe_path = env::current_exe().expect("Failed to get exe path");
    let exe_dir = exe_path.parent().expect("Failed to get exe directory");

    exe_dir.join(names::MML_DIR)
}

/// 发布构建：读数据目录下 `run` 文件里记录的运行路径，路径需存在才有效
///
/// # 返回值
///
/// 返回记录的运行路径；文件缺失或路径无效返回 `None`
#[cfg(not(debug_assertions))]
fn get_config_path() -> Option<PathBuf> {
    let dir = dirs::data_local_dir()?;
    let file = dir.join(names::MML_DIR).join("run");

    if file.exists() && file.is_file() {
        if let Ok(text) = path_helper::read_text(file) {
            let path = Path::new(&text);
            if path.exists() && path.is_dir() {
                return Some(path.to_path_buf());
            }
        }
    }

    None
}

/// 发布构建 Windows：取 `run` 文件记录的路径，取不到用 exe 同目录
///
/// # 返回值
///
/// 返回运行路径
#[cfg(not(debug_assertions))]
#[cfg(target_os = "windows")]
fn get_run_path() -> PathBuf {
    use mml_names::names;
    use std::env;

    get_config_path().unwrap_or({
        let exe_path = env::current_exe().expect("Failed to get exe path");
        let exe_dir = exe_path.parent().expect("Failed to get exe directory");

        exe_dir.join(names::MML_DIR)
    })
}

/// 发布构建 Linux：取 `run` 文件记录的路径，取不到用家目录下的安装目录
///
/// # 返回值
///
/// 返回运行路径
#[cfg(not(debug_assertions))]
#[cfg(target_os = "linux")]
fn get_run_path() -> PathBuf {
    use mml_names::names;

    get_config_path().unwrap_or({
        let dir = dirs::home_dir().unwrap();
        dir.join(names::MML_INNER_DIR)
    })
}

/// 发布构建 macOS：取 `run` 文件记录的路径，取不到用家目录下的 `.mml`
///
/// 与 Linux 同一口径：数据落在当前账户的家目录，不写 `/Users/shared`。
///
/// # 返回值
///
/// 返回运行路径
#[cfg(not(debug_assertions))]
#[cfg(target_os = "macos")]
fn get_run_path() -> PathBuf {
    use mml_names::names;

    get_config_path().unwrap_or({
        let dir = dirs::home_dir().unwrap();
        dir.join(names::MML_INNER_DIR)
    })
}
