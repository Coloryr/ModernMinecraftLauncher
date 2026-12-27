//! 发布模式下关掉 WebView2 自带的浏览器快捷键与 DevTools
//!
//! F5 / Ctrl+R 会**重新加载页面**，界面状态全丢；F12 / Ctrl+Shift+C 会开 DevTools，
//! 都不是启动器该有的功能键。
//!
//! 用 WebView2 两个官方设置项：`AreBrowserAcceleratorKeysEnabled = false` 关浏览器专有键
//! （查找 / 打印 / 重载 / 缩放 / DevTools 热键 / 后退前进），不影响 Home / End / PgUp / PgDn
//! 与 Ctrl+X / C / V、Ctrl+A、Ctrl+Z；`AreDevToolsEnabled = false` 连 DevTools 一起关。
//! debug 全留；预发布版与前端调试版只关快捷键，留 DevTools 供 F12 开控制台；正式版两项都关。
//!
//! 时机：`on_webview_ready` 拿到 `ICoreWebView2` 后设一次，设置项是 per-webview 的。

use crate::log_text::LogText;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2Settings3};
use windows::core::Interface;

/// 关掉浏览器快捷键与 DevTools；debug 原样保留，预发布版与前端调试版只关快捷键
///
/// - `core`: WebView2 的 `ICoreWebView2`，设置项是 per-webview 的
pub fn disable_browser_keys(core: &ICoreWebView2) {
    if cfg!(debug_assertions) {
        return;
    }

    let Ok(settings) = (unsafe { core.Settings() }) else {
        mml_log::error(LogText::WebviewSettingsFailed.text());
        return;
    };

    // DevTools：正式发布一并关掉；预发布版与前端调试版留着，F12 才能开控制台
    if !cfg!(feature = "prerelease")
        && !cfg!(feature = "frontend-debug")
        && let Err(err) = unsafe { settings.SetAreDevToolsEnabled(false) }
    {
        mml_log::error(
            LogText::DevtoolsDisableFailed {
                error: err.to_string(),
            }
            .text(),
        );
    }

    // 浏览器快捷键：老版本 WebView2 没有 Settings3，拿不到就只关 DevTools，不报错
    match settings.cast::<ICoreWebView2Settings3>() {
        Ok(settings3) => {
            if let Err(err) = unsafe { settings3.SetAreBrowserAcceleratorKeysEnabled(false) } {
                mml_log::error(
                    LogText::AcceleratorKeysDisableFailed {
                        error: err.to_string(),
                    }
                    .text(),
                );
            }
        }
        Err(_) => {
            mml_log::info(LogText::AcceleratorKeysUnsupported.text());
        }
    }
}
