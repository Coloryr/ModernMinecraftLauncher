# TASK

## 贴靠热区只覆盖最大化按钮下半（Windows 10 桌面）

- 环境：这台电脑是 **Windows 10 桌面**。
- 现象：鼠标放在最大化按钮**下半部分**时，系统的贴靠悬浮会出现并跟随鼠标；鼠标在按钮**上半部分**时不会触发，像上半被切掉了一块。
- 相关代码：
  - `mml-vue/src/lib/decoration.ts` 的 `measure()`：上报最大化按钮矩形（物理像素）。
  - `build/vendor/tauri-plugin-decoration/patches/`：插件放原生 `WS_CHILD` 热区子窗口，由它的 `WM_NCHITTEST` 返回 `HTMAXBUTTON`。
  - `mml-gui/src-tauri/src/windows/common/shell/chrome/mod.rs` 的 `window_activate_decoration`：激活装饰。
- 待确认：Win10 没有 Win11 的 Snap Layouts，需要确认实际出现的“贴靠悬浮”是什么（系统功能 / 第三方工具 / 其他），以及 `HTMAXBUTTON` 在 Win10 上到底触发了什么。

### 当前进度

- 已加 TEMP 诊断日志（定位后删除）：
  - 前端 `[TEMP] snap measure {...}`：按钮 CSS 矩形、标题栏高、DPR、视口、上报几何。
  - 后端 `[TEMP] snap overlay client=(x, y) WxH visible=... client=WxH`：热区子窗口的真实矩形。
- 已过 `cargo check -p mml-gui` 与 `decoration.ts` 的 eslint。

### 下一步

- [ ] 在本机 Win10 上复现，取 `logs.log` 中两条 `[TEMP]` 行。
- [ ] 对比上报的 `geometry.x/y/width/height` 与原生子窗口 client 矩形：
  - 不一致 → 几何/刷新/DPI 问题，直接修位置；
  - 一致 → Windows 对该子窗口的命中行为，需换路线（Win10 上考虑是否还需要这套贴靠热区；真锚定需改 WebView2 composition 或原生 caption）。
- [ ] 按结论修复并重验（只跑相关 crate / 前端检查）。
- [ ] 删掉所有 TEMP 日志与临时验证代码。
