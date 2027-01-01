//! M²L 启动器 Tauri 壳
//!
//! | 模块 | 说明 |
//! | --- | --- |
//! | [`config`] | 配置与用户数据：GUI 配置、实例设置、收藏、客户端锁、跨电脑绑定 |
//! | [`image_manager`] | 图片资源加载，走 `mml-image://` 协议 |
//! | [`sys`] | 系统集成：托盘、通知、单开、启动参数、菜单、错误弹窗、音乐协议 |
//! | [`dtos`] | 跨 IPC DTO，Rust 结构转 camelCase |
//! | [`err_keys`] | 命令返回给前端的错误键，与语言表对账 |
//! | [`log_text`] | 界面侧日志文案，中英两套，不进内核 i18n |
//! | [`windows`] | 各窗口的规格 / IPC 命令 / 事件 |
//! | [`windows_manager`] | 窗口管理的共享实现：注册表、几何、生命周期、壳层命令与窗口显示 |
//!
//! 各模块的细分见下方 `config` 与 `sys` 的模块文档。
//!
//! 自定义主页面走 `mml-home://` 协议，其压缩包在运行根目录常驻，
//! 启动时打开成常驻句柄、请求时按条目现读，**全程不落盘解压**，见 [`windows::custom_home`]。
//! 自定义界面的 CSS 与整页包走 `mml-ui://`，整页包同一套现读口径，见 [`windows::custom_ui`]。

use mml_names::i18;
#[cfg(windows)]
use tauri::Manager;

use crate::windows::{block, download, main};

pub mod config {
    //! 配置与用户数据
    //!
    //! 这些文件都落在运行根目录，由 Rust 读写：GUI 配置、实例 GUI 设置、客户端设置锁、
    //! 收藏、方块分组与跨电脑绑定。统一口径是内存一份 + `config_save` 异步落盘，
    //! 前端只经 IPC 整份读写，不把永久数据放进 localStorage。

    pub mod block_groups;
    pub mod cloud;
    pub(crate) mod client_lock;
    pub mod collect_utils;
    pub mod gui_config;
    pub mod gui_setting;
    pub mod integrations;
    pub mod mcp;
}
pub mod dtos;
pub mod err_keys;
pub mod image_manager;
pub mod log_text;
pub mod sys {
    //! 系统集成
    //!
    //! 托盘、通知、单开与唤回、启动参数、macOS 菜单、致命错误弹窗，以及音乐自定义协议。
    //! 这些模块直接碰操作系统或 webview 运行时，不持有业务数据。

    pub mod build_info;
    pub mod bundled_pack;
    pub mod err_box;
    // 菜单只在 macOS 上真正挂出去：其余平台的构建照样编译它，只是这些条目没有调用点
    #[cfg_attr(not(target_os = "macos"), allow(dead_code, unused_imports))]
    pub(crate) mod menu;
    pub mod music;
    pub mod notify;
    pub mod single_instance;
    pub mod start_arg;
    pub mod tray;
}
pub mod update;
// 内嵌的本地 MCP 服务：协议与传输在 mml_mcp crate，工具集合在本 crate 的 mcp 模块
pub mod mcp;
pub mod windows;
pub mod windows_manager;

// 旧路径兼容：模块已按 config / sys 分组，业务代码仍按 crate::<模块> 引用
pub use self::config::{block_groups, cloud, collect_utils, gui_config, gui_setting, integrations};
pub(crate) use self::config::client_lock;
pub use self::sys::{
    build_info, err_box, music, notify, single_instance, start_arg, tray,
};
#[cfg_attr(not(target_os = "macos"), allow(dead_code, unused_imports))]
pub(crate) use self::sys::menu;

/// 单元测试的共用启动，内核单例每进程只 boot 一次，见 AGENTS.md §6.1
#[cfg(test)]
#[path = "../tests/unit/lib_test_support.rs"]
mod test_support;

include!(concat!(env!("OUT_DIR"), "/invokes_gen.rs"));

/// 给进程钉一个任务栏身份
///
/// 不设的话 Windows 会按"从哪个快捷方式启动"来猜任务栏图标：桌面快捷方式带的是实例图标
/// （见 `windows::main::instance::shortcut`），从它启动时任务栏就跟着显示实例图标。
/// 具体身份见 `notify::app_user_model_id`：同一份安装每次启动都一样，两份安装互不相同，
/// 否则任务栏会把它们并成一个按钮。
#[cfg(windows)]
fn set_app_user_model_id() {
    // 这里必须写绝对路径：本 crate 自己也有一个叫 `windows` 的模块
    use ::windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use ::windows::core::HSTRING;

    // 失败也只是任务栏图标退回到旧行为，不影响启动，忽略即可
    let id = crate::notify::app_user_model_id();
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id)) };
}

#[cfg(not(windows))]
fn set_app_user_model_id() {}

/// 启动 Tauri 应用
///
/// 挂接图片 / 主页 / 界面 / 音乐四个自定义协议、窗口事件、Java 列表变更与下载器回调，
/// 注册全部 IPC 命令后进入事件循环。
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 命令行 / 协议带来的启动请求先记下来，前端初始化完成后取走执行
    start_arg::collect(std::env::args());

    // 进程身份要在建窗口之前钉好，见 [`set_app_user_model_id`]
    set_app_user_model_id();

    let app = tauri::Builder::default()
        // webview 就绪后的统一装配，都在 on_webview_ready 里拿 ICoreWebView2 做一次：
        // ① 文件拖放的"路径桥"，见 windows/file_drop.rs 头部说明
        // ② 发布模式下关掉浏览器快捷键与 DevTools，如 F5 / F12，见 windows/webview_keys.rs
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("mml-webview")
                .on_webview_ready(|webview| {
                    #[cfg(windows)]
                    {
                        let app = webview.app_handle().clone();
                        let label = webview.label().to_string();
                        let _ = webview.with_webview(move |platform| {
                            if let Ok(core) = unsafe { platform.controller().CoreWebView2() } {
                                windows_manager::file_drop::install(&app, label, &core);
                                windows_manager::webview_keys::disable_browser_keys(&core);
                            }
                        });
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = webview;
                    }
                })
                .build(),
        )
        // 必须在任何 webview 创建之前注册：插件要拿到窗口的原生句柄才能替换装饰。
        // 只服务主窗口这一试点，其余窗口不调 activate_decoration，自然无影响
        .plugin(tauri_plugin_decoration::init())
        .register_asynchronous_uri_scheme_protocol("mml-image", move |_app, request, responder| {
            tauri::async_runtime::spawn(async move {
                image_manager::url_image(request, responder).await;
            });
        })
        .register_asynchronous_uri_scheme_protocol("mml-home", move |_app, request, responder| {
            tauri::async_runtime::spawn(async move {
                windows::custom_home::url_custom_home(request, responder).await;
            });
        })
        // 自定义界面：读 CSS 与解压包内条目都是阻塞 IO，丢到阻塞线程，别占住协议回调
        .register_asynchronous_uri_scheme_protocol("mml-ui", move |_app, request, responder| {
            tauri::async_runtime::spawn_blocking(move || {
                windows::custom_ui::url_custom_ui(request, responder);
            });
        })
        // 自定义音乐：读文件是阻塞 IO，丢到阻塞线程，别占住协议回调
        .register_asynchronous_uri_scheme_protocol(
            music::MUSIC_SCHEME,
            move |_app, request, responder| {
                tauri::async_runtime::spawn_blocking(move || music::url_music(request, responder));
            },
        )
        .plugin(tauri_plugin_dialog::init())
        // 系统通知：启动器不在前台时把下载 / 安装结果推给系统，见 notify.rs
        .plugin(tauri_plugin_notification::init())
        .on_window_event(windows_manager::on_window_event)
        // macOS 的菜单栏是应用级的：关掉 Tauri 的默认菜单，改成按焦点窗口重建，见 menu.rs；
        // 其它平台不设原生菜单，窗口操作都在各自标题栏上
        .enable_macos_default_menu(false)
        .on_menu_event(|app, event| menu::on_event(app, event.id.as_ref()))
        .setup(|app| {
            // Linux 任务栏按 app_id / WM_CLASS 找 desktop 文件；GTK 已经起来，这里补 WM_CLASS
            #[cfg(target_os = "linux")]
            gtk::gdk::set_program_class("com.coloryr.mml");

            // 托盘不在这里建：只有实例在运行时才出现，见 tray::sync

            // macOS 首次要问用户要通知权限；Windows 与 Linux 上直接就是已授权
            notify::request_permission(app.handle());

            // 单开与唤回：起 IPC 服务并记下端口，之后启动的实例会把请求交给本进程
            single_instance::start(app.handle());

            if let Err(e) = windows_manager::show_main_window(app.handle()) {
                err_box::fatal_error_text(&mml_base::get_base_dir(), &e);
            }

            // macOS 的菜单栏先在主窗口上挂好，别只等焦点事件：窗口被系统抢走焦点时那一条不一定来
            menu::sync(app.handle(), windows_manager::main_window_label());

            // Java 列表变更：mml_jvms 添加 / 删除 / 配置加载完成 → 通知前端刷新
            let handle = app.handle().clone();
            mml_jvms::add_jvm_change(move || {
                main::emit_java_change(&handle);
            });

            // 云同步自动上传：退游戏、改实例设置后按窗口把配置差异推上云端
            windows::cloud::auto::start();

            // 游戏运行日志：mml-core `add_run_log` 推送 → 转发为前端 `game-log` 事件
            let handle = app.handle().clone();
            mml_game::add_run_log(move |log| {
                // 注意用全路径：闭包参数也叫 log，会遮住模块名
                windows::log::forward_run_log(&handle, log);
            });

            // 日志攒批：内核逐行推来，这里按固定周期成批发给前端。
            // 单起一条线程，只在到点时看一眼缓冲，空的时候几乎不花什么
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("Mml Log Flush".to_string())
                .spawn(move || {
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(
                            windows::log::LOG_FLUSH_INTERVAL_MS,
                        ));
                        windows::log::flush_pending_logs(&handle);
                    }
                })
                .ok();

            // 游戏退出：内核退出轮询线程发的事件 → 转发为前端 `game-exit` 事件
            let handle = app.handle().clone();
            mml_game::add_exit(move |event| {
                windows::main::launch::forward_game_exit(&handle, event);
            });

            // 实例目录被外部增删：内核监视线程更新列表后，广播 `instance-change`
            let handle = app.handle().clone();
            mml_game::add_watch_change(move |change| {
                let r#type = match change {
                    mml_game::InstanceWatchChange::Add(_) => "add",
                    mml_game::InstanceWatchChange::Remove(_) => "remove",
                };
                main::emit_instance_change(&handle, r#type);
            });

            // 下载器：挂接 UI 回调并转发为前端事件，随后启动下载线程池
            let handle = app.handle().clone();
            mml_downloader::set_gui_handel(Box::new(download::DownloadGuiHook::new(handle)));
            mml_downloader::start();
            // 线程池只在启动时与改「下载并发数」时重建，把实际线程数写进日志，方便对账
            mml_log::info(
                log_text::LogText::DownloadThreadPool {
                    count: mml_downloader::thread_count(),
                }
                .text(),
            );

            // 方块渲染：内核 `load()` 里的启动自动补渲染经此回调上报界面
            block::set_gui_handel(app.handle());

            // 这几份用户数据与核心无关，但必须等 `mml_core::init` 里的日志系统起来后再读，
            // 否则解析失败会没有输出、看起来像没加载
            if let Err(err) = block_groups::load() {
                mml_log::error_type(err);
            }

            if let Err(err) = collect_utils::load() {
                mml_log::error_type(err);
            }
            if let Err(err) = integrations::load() {
                mml_log::error_type(err);
            }
            if let Err(err) = cloud::load() {
                mml_log::error_type(err);
            }
            if let Err(err) = config::mcp::load() {
                mml_log::error_type(err);
            }

            // 自定义主页面：把压缩包打开成常驻句柄，不落盘解压，请求时按条目现读
            windows::custom_home::reload();

            // 自定义界面的整页包同理；CSS 是普通文件，协议按请求现读
            windows::custom_ui::reload();

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                // 旧数据升级：核心加载之前跑完，界面靠 UPGRADE_PROGRESS 画进度
                if windows_manager::upgrade::pending() {
                    // 升级完成要发系统通知；先登记通知身份，否则吐司会被系统丢掉
                    let identity = handle.clone();
                    std::thread::spawn(move || notify::register_notification_identity(&identity));
                    windows_manager::upgrade::run(handle.clone()).await;
                }
                // 兼容模式：把外部 .minecraft/versions 同步成 MML 实例元数据，
                // 游戏数据通过 GameDir 直接落到各自 versions/<id>，不复制也不迁移
                let cfg = gui_config::get();
                if cfg.experimental.minecraft_folder_compat {
                    let root = mml_legacy::resolve_root(&cfg.mc_folder)
                        .or_else(mml_legacy::detect_root)
                        .unwrap_or_else(|| {
                            mml_base::get_base_dir().join(mml_names::names::GAME_DIR)
                        });
                    let instances = mml_game::launcher_path::instance_path::get_instance_dir();
                    let _ = mml_legacy::sync_instances(&root, &instances);
                }
                match mml_core::load_with_progress(|stage| {
                    main::emit_load_progress(&handle, stage.to_string())
                }) {
                    Ok(()) => {
                        // 统计要在实例表加载完之后读：read() 会拿当前实例刷新名字快照
                        mml_game::game_count::init(mml_base::get_base_dir());
                        // 贴图数据只是读回上次渲染的缓存，读盘慢：丢后台线程，不挡启动页。
                        // 读完广播一次方块状态（已开的方块窗口刷新列表），再启动地形背景预渲染
                        let block_handle = handle.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            if let Err(err) = mml_tex_draw::load() {
                                mml_log::error_type(err);
                            }
                            windows::block::notify_texture_data_loaded(&block_handle);
                            windows_manager::terrain::prefetch_if_enabled();
                        });
                        // Windows：未打包的程序要先把通知身份登记进注册表，系统才认它发的吐司。
                        // 放这里而不是 setup：写盘与日志都要等内核（日志系统）起来，见 notify.rs
                        let identity = handle.clone();
                        std::thread::spawn(move || notify::register_notification_identity(&identity));
                        main::emit_load_done(&handle, None);
                    }
                    Err(err) => {
                        mml_log::error_type(err.clone());
                        main::emit_load_done(&handle, Some(i18::get_error(err)));
                    }
                }
            });

            // 本地 MCP 服务：配置启用时在后台开始监听，不阻塞窗口初始化
            mcp::start(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri_commands!())
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|_app, event| {
        // 还有实例在跑时，关掉所有窗口只是退回后台：托盘可见，后台还要继续给游戏计时。
        // 没有实例在跑就照常退出 —— 那时既没有托盘，也没有要留在后台干的事。
        // code 为 Some 的是 app.exit() 发起的真退出，不拦。
        if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
            // 还有实例在跑就留在托盘；code 有值是 app.exit() 的真退出
            if code.is_none() && tray::has_running_instance() {
                api.prevent_exit();
                return;
            }
            // 状态页的 MCP 监听任务与房间里的联机会话一起在退出前收掉
            mcp::stop();
            windows::lobby::shutdown();
            if code.is_none() && mml_core::get_state() {
                // 兜底：关窗时实例恰好在退出，那条路径可能没来得及停核心
                mml_core::stop();
                mml_game::game_count::stop();
            }
        }
    });
}
