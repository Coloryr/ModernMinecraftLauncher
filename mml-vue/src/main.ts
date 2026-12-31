// 应用入口：禁用默认右键菜单，加载 GUI 配置后挂载根组件
import { createApp, watch } from "vue";
import * as Vue from "vue";
import { commands } from "./lib/bindings";
import "./styles/index.css";
import App from "./App.vue";
import { loadGuiConfig } from "./lib/guiConfig";
import { initCustomUi, startCustomCss } from "./lib/customUi";
import { initCustomHome } from "./lib/customHomeUi";
import { applyTheme, restoreAccent, restoreGradientMode, theme } from "./lib/theme";
import { applyLocale, locale } from "./lib/i18n";
import { applyMonacoNls } from "./lib/monacoNls";
import { loadAccounts } from "./lib/accountStore";
import {
  restoreCapeConfig,
  restoreHeadConfig,
  restoreSelectedInstance,
  restoreSkinConfig,
  restoreStartupPage,
  sidebarCollapsed,
  sidebarSide,
  viewMode,
} from "./lib/settings";
import {
  applyAnimations,
  applyBgMode,
  applyBgBaseColor,
  applyBgBaseOpacity,
  applyWindowAlpha,
  applyWindowMaterial,
  restoreBg,
} from "./lib/appearance";
import { restoreMultiWindow } from "./windows/windowManager";
import { restoreFontFamily } from "./lib/fonts";
import { installImageFallback } from "./lib/imageFallback";
import { installFrontendErrorLog } from "./lib/frontendLog";
import { buildChannel, loadBuildInfo } from "./lib/buildInfo";
import { vTip } from "./lib/tip";
import { initSelectDirection } from "./lib/selectDirection";
import { installI18nVariableHighlight } from "./lib/i18nVariableHighlight";

// 自定义 CSS 包的入口脚本按 IIFE 打包，Vue 从页面全局取，避免包里再打一份
(window as Window & { __mmlVue?: typeof Vue }).__mmlVue = Vue;

// 图片加载失败的统一兜底：装上要趁早，免得启动过程中先加载的那批图漏掉
installImageFallback();

// 前端错误转发进 logs.log：装上要趁早，启动阶段的错误也要能记上
installFrontendErrorLog();

// 下拉方向：窗口底部的 <select> 打开前改成向上，避免弹层被截掉
initSelectDirection();

// 禁用右键默认菜单，包括 WebView2 / 浏览器自带的“刷新、返回、打印”等。
// 文本输入框 input / textarea / contenteditable 保留原生菜单，方便复制粘贴。
document.addEventListener("contextmenu", (e) => {
  const target = e.target as HTMLElement | null;
  if (
    target &&
    (target.closest("input") ||
      target.closest("textarea") ||
      target.closest("[contenteditable]"))
  ) {
    return;
  }
  e.preventDefault();
});

// 原生文本框的编辑快捷键；Monaco 自行处理编辑器内的按键。
const EDIT_KEYS = new Set(["a", "c", "v", "x", "z", "y"]);
const NON_SHORTCUT_KEYS = new Set(["Shift", "Control", "Alt", "Meta", "CapsLock", "Tab"]);
function editableTarget(target: EventTarget | null): HTMLElement | null {
  const el = target as HTMLElement | null;
  if (!el) return null;
  return el.isContentEditable || el.tagName === "INPUT" || el.tagName === "TEXTAREA" ? el : null;
}

/** 是否是开 DevTools 的组合键：F12 与 macOS 的 ⌘⌥I */
function isInspectKey(e: KeyboardEvent): boolean {
  return e.key === "F12" || (e.metaKey && e.altKey && e.key.toLowerCase() === "i");
}

/** 这个按键要不要拦
 *
 * Monaco 的输入节点可能是原生 EditContext 的 div，也可能是 textarea。
 * 整个编辑器接收自己的快捷键，普通文本框保留常用编辑键，其余位置只留 Tab 与修饰键。
 */
function shouldBlockKey(e: KeyboardEvent): boolean {
  // 测试版与预发布版要能开控制台；正式发布的 F12 仍然拦掉
  if (isInspectKey(e)) return !devtoolsAllowed();
  // Monaco 自己处理编辑器内的按键（含取消补全的那一下 Esc），不在这里拦
  if (e.target instanceof Element && e.target.closest(".monaco-editor")) return false;
  // Esc 一律吞掉：启动器里它不关窗、不关弹窗、也不收浮层
  if (e.key === "Escape") return true;
  if (e.target instanceof Element) {
    if (!e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) {
      const shortcuts = e.target.closest("[aria-keyshortcuts]")?.getAttribute("aria-keyshortcuts");
      if (shortcuts?.split(" ").includes(e.key === " " ? "Space" : e.key)) return false;
    }
  }
  const editable = editableTarget(e.target);
  if (editable) {
    if (e.ctrlKey || e.metaKey) return !EDIT_KEYS.has(e.key.toLowerCase());
    if (e.key === "F5") return true;
    // 单行输入框的 Enter 是它自己的提交快捷键（搜索 / 新建分组 / 重命名都靠它），
    // 不能拦：这条拦截在 window 的捕获阶段 stopImmediatePropagation，
    // 拦了输入框上的 @keydown.enter 就永远收不到。textarea 的 Enter 是换行，同样放行
    return false;
  }
  return !NON_SHORTCUT_KEYS.has(e.key);
}

for (const type of ["keydown", "keyup"] as const) {
  window.addEventListener(type, (e) => {
    if (!shouldBlockKey(e)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  }, true);
}

// 构建通道：预发布版要按 channel 判断能不能开 DevTools，尽早拉一次
void loadBuildInfo();

/** 当前这份构建能不能开 DevTools：测试版与预发布版可以，正式发布没有编进去 */
function devtoolsAllowed(): boolean {
  return import.meta.env.DEV || buildChannel.value !== "release";
}

// 测试版与预发布版：F12 / ⌘⌥I 打开 Web Inspector。
// 三个平台都是独立窗口（Windows 的 DevTools 窗口 / macOS 的 Web Inspector /
// Linux 的 WebKitGTK inspector）。正式发布那条命令会直接返回错误，所以先挡一层
window.addEventListener("keydown", (e) => {
  const inspect =
    e.key === "F12" ||
    (e.metaKey && e.altKey && (e.key === "i" || e.key === "I"));
  if (!inspect || !devtoolsAllowed()) return;
  e.preventDefault();
  commands.windows.openDevtools().catch(() => { });
});

// 发布构建：兜底拦掉 WebView2 的浏览器功能键（F5 / Ctrl+R、F12 / Ctrl+Shift+C、
// Ctrl+P、Ctrl+F 页内查找）。正经做法是 WebView2 设置项，见
// src-tauri/src/windows/webview_keys.rs；老版本没有 Settings3 时，页面这层还能挡。
// 只拦浏览器专有键，Ctrl+C / Ctrl+V / Ctrl+A / Ctrl+Z 这些编辑键一概不动。
if (import.meta.env.PROD) {
  window.addEventListener("keydown", (e) => {
    const ctrl = e.ctrlKey || e.metaKey;
    const blocked =
      e.key === "F5" ||
      // 预发布版要留 F12 开控制台，正式发布照旧拦掉
      (e.key === "F12" && !devtoolsAllowed()) ||
      (ctrl && ["r", "R", "p", "P"].includes(e.key)) ||
      // 页内查找也归启动器自己：日志窗口的 Ctrl+F 走 Monaco 的查找框
      (ctrl && !e.shiftKey && (e.key === "f" || e.key === "F")) ||
      (ctrl && e.shiftKey && ["c", "C", "r", "R"].includes(e.key));
    if (blocked) {
      e.preventDefault();
    }
  });
}

/** 启动引导：GUI 状态由 Rust 的 gui_config.json 提供，浏览器回退本地存储 */
async function bootstrap() {
  // 先读一次配置把"首次启动"钉住：下面的初始化有的会写盘（窗口模式、自定义界面兜底），
  // 写完之后后端就不再认为这是首次启动，首启向导会整段不显示
  await loadGuiConfig();
  // 自定义界面先就位：模式与整页地址都来自后端，必须在挂载前拿到，
  // 否则整页模式会先闪一下内置界面
  await initCustomUi();
  // 自定义主页的组件入口也要在挂载前加载，否则主页会先渲染 iframe / 内置页
  await initCustomHome();

  const cfg = await loadGuiConfig();
  if (cfg) {
    theme.value = cfg.theme;
    restoreGradientMode(cfg.gradient);
    applyWindowAlpha(cfg.client.windowOpacity);
    applyWindowMaterial(cfg.client.windowEffect);
    // 窗口底色也先从配置落一次：背景图 dataURL 要等 IPC，等 restoreBg 再设会先闪一帧全不透明
    applyBgBaseOpacity(cfg.bgBaseOpacity);
    applyBgBaseColor(cfg.bgBaseColor);
    applyBgMode(cfg.bgMode);
    restoreAccent(cfg.accent, cfg.customAccent);
    locale.value = cfg.locale;
    sidebarSide.value = cfg.mainWindow.sidebarSide;
    sidebarCollapsed.value = cfg.mainWindow.sidebarCollapsed;
    viewMode.value = cfg.mainWindow.viewMode;
    restoreSelectedInstance(cfg.mainWindow.selectedInstance);
    restoreStartupPage(cfg.mainWindow.startupPage);
    // 恢复模式不写配置：写一次就会把"首次启动"标记用掉，见 restoreMultiWindow
    restoreMultiWindow(cfg.windowMode !== "Single");
    // 字体 / 皮肤与头像显示模式：只同步内存状态，不回写配置
    restoreFontFamily(cfg.font);
    restoreSkinConfig(cfg.skin.display, cfg.skin.pitch, cfg.skin.yaw);
    restoreCapeConfig(cfg.cape.display, cfg.cape.pitch, cfg.cape.yaw);
    restoreHeadConfig(cfg.head.headType, cfg.head.x, cfg.head.y);
    // 动画开关同样以配置为准：localStorage 只是浏览器预览的兜底
    applyAnimations(cfg.client.animations);
  }

  // 背景图：不阻塞挂载 —— 大图走 base64 IPC 很慢，挂着等它 = 黑屏一阵。
  // 正常启动时背景 dataURL 已从本地存储秒取，无闪底色；
  // 只有首次设置背景的那一次会先出界面、背景随后淡入
  void restoreBg();

  applyTheme();
  applyLocale();
  // 没读到配置（浏览器预览）时退回本地存储里的开关
  if (!cfg) applyAnimations();
  // Monaco 的界面文案（查找框等）跟着界面语言走：包内没有语言包，表由我们自己挂。
  // watch 是为了在设置里改语言时立刻跟上，不用重开窗口
  applyMonacoNls(locale.value);
  watch(locale, (now) => applyMonacoNls(now));
  // 账户列表由 Rust 提供（浏览器环境静默跳过），不挡首屏
  void loadAccounts();
  createApp(App).directive("tip", vTip).mount("#app");
  installI18nVariableHighlight();
  // 入口函数要查挂载后的控件，必须等 mount 完成再放行
  startCustomCss();
}

void bootstrap();
