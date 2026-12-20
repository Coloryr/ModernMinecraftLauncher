// 界面外观增强：
// - 动画开关：全局禁用 CSS 过渡 / 动画（前端自持，本地存储）
// - 背景图：来源与显示参数存 gui_config.json（Rust 侧持久化），处理后的图片
//   由后端落盘并经 IPC 下发 dataURL，改动经 bg-change 事件同步到所有窗口；
//   浏览器环境回退本地存储，仅 dataURL 直显，无缩放处理
import { computed, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "./util";
import { commands } from "./bindings";
import type { ClientConfigDto } from "./bindings";
import { loadGuiConfig, saveGuiConfig, type BgMode } from "./guiConfig";
import { KEYS, readFlag, readNumber, readString, writeFlag, writeString } from "./storage";
import { BgChange, ClientConfigChange } from "./listens";
import { t } from "./i18n";
import { showError } from "./errorDialog";
import { resolvedTheme, theme } from "./theme";


// ---------------- 动画 ----------------

export const animations = ref(readFlag(KEYS.animations, true));

/**
 * 开关全局动画
 *
 * 真值落 `gui_config.client.animations`：多窗口模式下各窗口是独立 webview、localStorage
 * 不跨窗口，只有走配置广播才能让已经开着的窗口跟着改。localStorage 留一份给浏览器预览。
 *
 * - `v`: 是否启用动画
 */
export function setAnimations(v: boolean) {
  applyAnimations(v);
  writeFlag(KEYS.animations, v);
  void saveGuiConfig({ client: { animations: v } });
}

/**
 * 把动画开关落到 DOM
 *
 * - `v`: 是否启用动画；缺省沿用当前值，启动恢复用
 */
export function applyAnimations(v: boolean = animations.value) {
  animations.value = v;
  document.documentElement.classList.toggle("no-anim", !v);
}

// ---------------- 背景图 ----------------

/** 显示用背景图 dataURL；Tauri 下是后端处理落盘的图 */
export const bgImage = ref(readString(KEYS.bgImage));

/** 背景图来源：文件路径或网址，空串 = 无；与 gui_config.json 的 bgSource 一致 */
export const bgSource = ref("");

/** 窗口背景来源：None / Terrain / Custom，由 gui_config.json 的 bgMode 持久化 */
export const bgMode = ref<BgMode>("None");

/** 背景图层不透明度，单位 %：默认 100 即完整显示，越高图越显 */
export const bgOpacity = ref(readNumber(KEYS.bgOpacity, 100));

/** 背景模糊，单位 px */
export const bgBlur = ref(readNumber(KEYS.bgBlur, 0));

/** 透明高斯模糊：叠在背景图上的表面用背景模糊代替单纯的半透明 */
export const bgFrosted = ref(readFlag(KEYS.bgFrosted, true));

/** 原始分辨率，单位 %，范围 10–100：后端把源图缩放到源图的百分之多少 */
export const bgNativeSize = ref(100);

/** 窗口底色不透明度，单位 %：背景图模式下内容区垫的那层底，100 完全盖住图、0 不垫 */
export const bgBaseOpacity = ref(readNumber(KEYS.bgBaseOpacity, 100));

/** 亮色主题的默认窗口底色：亮灰，与之前用主题背景色时的亮色外观一致 */
export const DEFAULT_BG_BASE_COLOR = "#eef1f5";

/** 暗色主题的默认窗口底色：暗灰 */
const DARK_BG_BASE_COLOR = "#22262e";

/**
 * 亮灰 / 暗灰自带的不透明度
 *
 * 两种灰是"垫在图上的一层底"，不是实色：滑杆拉到 100% 也留一点透，
 * 否则一拉满就把背景图整块盖掉。黑 / 白与自定义仍是实色。
 */
const GRAY_BASE_ALPHA = 0.9;

/** 窗口底色的一个预设色块 */
export interface BaseColorPreset {
  /** 预设 id，也是 i18n 键的后缀 */
  id: "lightGray" | "darkGray" | "black" | "white";
  /** 色块用的 `#rrggbb` */
  color: string;
  /** 颜色自带的不透明度，1 表示实色；与滑杆值相乘 */
  alpha: number;
  /** 选中对勾的颜色：深色块配浅色对勾 */
  check: string;
}

/** 窗口底色预设：亮灰 / 暗灰 / 黑 / 白，自定义另走取色器 */
export const BASE_COLORS: BaseColorPreset[] = [
  { id: "lightGray", color: DEFAULT_BG_BASE_COLOR, alpha: GRAY_BASE_ALPHA, check: "#1d2229" },
  { id: "darkGray", color: DARK_BG_BASE_COLOR, alpha: GRAY_BASE_ALPHA, check: "#fff" },
  { id: "black", color: "#000000", alpha: 1, check: "#fff" },
  { id: "white", color: "#ffffff", alpha: 1, check: "#1d2229" },
];

/**
 * 是否为合法的 `#rrggbb` 显式窗口底色
 *
 * - `v`: 配置或控件给的原值
 *
 * # 返回值
 *
 * 合法色值的小写形态；空串、非法值返回空串，表示跟随主题默认
 */
function normalizeExplicitBaseColor(v: string): string {
  return /^#[0-9a-fA-F]{6}$/.test(v) ? v.toLowerCase() : "";
}

/** 亮灰 / 暗灰是随主题自动切换的一对默认底色，不记为手动选色 */
function isThemeGray(color: string): boolean {
  return color === DEFAULT_BG_BASE_COLOR || color === DARK_BG_BASE_COLOR;
}

/** 解析配置存储的选色：灰度预设（含旧版本存下的）统一归为跟随主题，黑 / 白 / 自定义保持手动固定 */
function normalizeBaseColorPreference(v: string): string {
  const color = normalizeExplicitBaseColor(v);
  return isThemeGray(color) ? "" : color;
}

/** 当前主题下的默认窗口底色：亮色亮灰、暗色暗灰 */
function defaultBaseColor(): string {
  return resolvedTheme() === "Dark" ? DARK_BG_BASE_COLOR : DEFAULT_BG_BASE_COLOR;
}

/** 把配置原值解析成实际底色：显式选色优先，空串 / 非法值跟随主题默认 */
function resolveBaseColor(v: string): string {
  return normalizeBaseColorPreference(v) || defaultBaseColor();
}

/** 用户手动固定为黑 / 白 / 自定义的窗口底色；空串表示跟随主题自动切换灰度 */
const explicitBaseColor = ref(normalizeBaseColorPreference(readString(KEYS.bgBaseColor)));

/** 当前实际生效的窗口底色 `#rrggbb`；界面用它高亮选中的色块 */
export const bgBaseColor = ref(resolveBaseColor(explicitBaseColor.value));

/** 后端正在加载 / 处理背景图（加载提示与按钮禁用用） */
export const bgLoading = ref(false);

/** 后端返回的背景图状态 */
interface BgInfo {
  /** 当前背景来源：None / Terrain / Custom */
  mode: BgMode;
  /** 来源：文件路径或网址，空串表示无 */
  source: string;
  /** 处理后的 dataURL，空串表示无 */
  dataUrl: string;
  /** 图层不透明度，单位 % */
  opacity: number;
  /** 模糊半径，单位 px */
  blur: number;
  /** 是否使用透明高斯模糊 */
  frosted: boolean;
  /** 原始分辨率，单位 % */
  nativeSize: number;
  /** 窗口底色不透明度，单位 % */
  baseOpacity: number;
  /** 窗口底色的颜色，`#rrggbb`；空串表示没设过，按当前主题默认 */
  baseColor: string;
}

/** 用后端返回的信息更新本地状态，restoreBg 与 bg-change 共用 */
function applyBgInfo(info: BgInfo) {
  bgMode.value = normalizeBgMode(info.mode);
  bgSource.value = info.source;
  bgImage.value = info.dataUrl;
  bgOpacity.value = info.opacity;
  bgBlur.value = info.blur;
  bgFrosted.value = info.frosted;
  bgNativeSize.value = info.nativeSize;
  // 旧后端没有这个字段：缺省按全不透明，与加入它之前的外观一致
  bgBaseOpacity.value = Number.isFinite(info.baseOpacity) ? info.baseOpacity : 100;
  applyBgBaseOpacity(bgBaseOpacity.value);
  // 旧后端没有这个字段：缺省空串，按当前主题默认色
  applyBgBaseColor(typeof info.baseColor === "string" ? info.baseColor : "");
  // 缓存一份 dataURL：下次启动挂载时立即有背景，不闪底色。
  // dataURL 很大，配额写满时会静默失败，仅当次会话生效，见 storage.writeRaw
  writeString(KEYS.bgImage, info.dataUrl);
}

/** 清掉本窗口的背景状态（不影响后端配置） */
function clearLocalBg() {
  bgSource.value = "";
  bgImage.value = "";
  writeString(KEYS.bgImage, "");
}

/** 启动恢复 / bg-change 刷新：Tauri 下背景图以后端配置为准 */
export async function restoreBg() {
  if (!isTauri()) return;
  try {
    const info = await commands.settings.getBg();
    if (info) applyBgInfo(info);
    else clearLocalBg();
  } catch {
    /* 后端未就绪：保持现状 */
  }
}

/**
 * 设置背景图
 *
 * - `v`: 直接给 dataURL 的浏览器回退路径；空串表示清除，Tauri 下同时删掉后端落盘的图与配置里的来源
 */
export async function setBgImage(v: string) {
  if (v) {
    // 直接给 dataURL（浏览器回退路径）
    bgImage.value = v;
    bgMode.value = "Custom";
    writeString(KEYS.bgImage, v);
    return;
  }
  bgMode.value = "None";
  clearLocalBg();
  if (isTauri()) {
    try {
      await commands.settings.clearBg();
    } catch {
      /* 忽略 */
    }
  }
}

/**
 * 设置背景图来源
 *
 * Tauri 下由后端加载、按当前原始分辨率缩放、落盘并记入配置；
 * 浏览器模式下把 `source` 当 dataURL 直接显示。
 *
 * - `source`: 文件路径或网址
 *
 * # 返回值
 *
 * 加载成功返回 `true`；失败时已提示，返回 `false`
 */
export async function setBgImageFromOriginal(source: string): Promise<boolean> {
  if (!isTauri()) {
    bgImage.value = source;
    writeString(KEYS.bgImage, source);
    return true;
  }
  bgLoading.value = true;
  try {
    const dataUrl = await commands.settings.setBg(source, bgNativeSize.value);
    bgSource.value = source;
    bgImage.value = dataUrl;
    bgMode.value = "Custom";
    // 与 applyBgInfo 一样缓存一份：下次启动首帧就有背景，不用等后端
    writeString(KEYS.bgImage, dataUrl);
    return true;
  } catch (err) {
    // 带上后端的具体错误，方便定位加载失败的原因
    showError(`${t("winSettings.bgLoadFailed")}${t("common.detailSep")}${String(err)}`);
    return false;
  } finally {
    bgLoading.value = false;
  }
}

/**
 * 调整背景图的原始分辨率，点「应用」后调用
 *
 * 后端用缓存的原图重新缩放，不重新下载，随机图网址不会换图。
 * 只改图片分辨率，不改变图在窗口里的显示，显示始终铺满居中。
 *
 * - `percent`: 原始分辨率百分比，会夹到 10–100
 */
export async function resizeBg(percent: number) {
  bgNativeSize.value = Math.min(Math.max(Math.round(percent), 10), 100);
  if (!isTauri() || !bgSource.value) return;
  bgLoading.value = true;
  try {
    const dataUrl = await commands.settings.resizeBg(bgNativeSize.value);
    bgImage.value = dataUrl;
    writeString(KEYS.bgImage, dataUrl);
  } catch (err) {
    showError(`${t("winSettings.bgResizeFailed")}${t("common.detailSep")}${String(err)}`);
  } finally {
    bgLoading.value = false;
  }
}

/**
 * 把选中的源图复制进启动器目录
 *
 * 只落文件、不写配置：调用方拿到相对路径（`bg/bg_source.png`）后再加载生效，
 * 这样原图删掉、整个启动器目录搬走都还能用。
 *
 * - `source`: 刚选中的本地路径或网址
 *
 * # 返回值
 *
 * 副本相对运行目录的路径
 */
export async function copyBgSource(source: string): Promise<string> {
  return commands.settings.bgCopySource(source);
}

/**
 * 设置背景图层不透明度
 *
 * - `v`: 不透明度，单位 %
 */
export function setBgOpacity(v: number) {
  bgOpacity.value = v;
  writeString(KEYS.bgOpacity, String(v));
  void saveGuiConfig({ bgOpacity: v });
}

/**
 * 设置背景模糊
 *
 * - `v`: 模糊半径，单位 px
 */
export function setBgBlur(v: number) {
  bgBlur.value = v;
  writeString(KEYS.bgBlur, String(v));
  void saveGuiConfig({ bgBlur: v });
}

/**
 * 把窗口底色不透明度落到 CSS 变量上，不改配置
 *
 * 滑杆拖动时即时预览用；落盘走 `setBgBaseOpacity`。
 *
 * - `v`: 不透明度，单位 %，超出 0–100 的按边界算
 */
export function applyBgBaseOpacity(v: number) {
  const value = Math.min(Math.max(Math.round(v), 0), 100);
  document.documentElement.style.setProperty("--bg-base-alpha", `${value}%`);
}

/**
 * 设置窗口底色不透明度
 *
 * - `v`: 不透明度，单位 %，取值 0–100
 */
export function setBgBaseOpacity(v: number) {
  const value = Math.min(Math.max(Math.round(v), 0), 100);
  bgBaseOpacity.value = value;
  applyBgBaseOpacity(value);
  writeString(KEYS.bgBaseOpacity, String(value));
  void saveGuiConfig({ bgBaseOpacity: value });
}

/**
 * 把窗口底色落到 CSS 变量与界面状态上
 *
 * - `v`: 手动固定色（黑 / 白 / 自定义）；空串、非法值或亮灰 / 暗灰都按当前主题自动（亮色亮灰 / 暗色暗灰）
 */
export function applyBgBaseColor(v: string) {
  const explicit = normalizeBaseColorPreference(v);
  explicitBaseColor.value = explicit;
  const color = explicit || defaultBaseColor();
  bgBaseColor.value = color;
  // 灰底色自带一点透：交给 color-mix 与滑杆值相乘，滑杆拉满也还是半透
  const preset = BASE_COLORS.find((c) => c.color === color);
  document.documentElement.style.setProperty(
    "--bg-base-color",
    preset && preset.alpha < 1 ? rgbaOf(color, preset.alpha) : color,
  );
}

/**
 * `#rrggbb` + 不透明度 → `rgba(...)`
 *
 * - `hex`: `#rrggbb`
 * - `alpha`: 不透明度，0–1
 *
 * # 返回值
 *
 * 可直接写进 CSS 的颜色
 */
function rgbaOf(hex: string, alpha: number): string {
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${(n >> 16) & 0xff}, ${(n >> 8) & 0xff}, ${n & 0xff}, ${alpha})`;
}

/**
 * 设置窗口底色的颜色
 *
 * - `v`: 黑 / 白 / 自定义记为手动固定；空串、非法值或亮灰 / 暗灰恢复跟随主题
 */
export function setBgBaseColor(v: string) {
  const value = normalizeBaseColorPreference(v);
  applyBgBaseColor(value);
  writeString(KEYS.bgBaseColor, value);
  void saveGuiConfig({ bgBaseColor: value });
}

/**
 * 设置透明高斯模糊
 *
 * - `v`: 是否启用
 */
export function setBgFrosted(v: boolean) {
  bgFrosted.value = v;
  writeFlag(KEYS.bgFrosted, v);
  void saveGuiConfig({ bgFrosted: v });
}

/** 实验性：本窗口从预渲染池取到的地形背景图（dataURL）；空串表示未选地形、还没取到或失败 */
export const terrainBg = ref("");

/** 地形背景是否正在准备：下载客户端 jar、补齐缺失贴图或等待预渲染池出货 */
export const terrainBgLoading = ref(false);

/** 地形背景请求代号：连续切页 / 开关时只认最新一次，晚到的旧结果不落到界面上 */
let terrainBgRequest = 0;

/**
 * 规范化背景来源，未知值回落「无」
 *
 * - `v`: 配置或后端事件里的模式值
 *
 * # 返回值
 *
 * `None` / `Terrain` / `Custom`
 */
function normalizeBgMode(v: unknown): BgMode {
  return v === "Terrain" || v === "Custom" ? v : "None";
}

/** 把背景来源落到界面状态；普通背景图与地形图各自保留，切换模式不丢来源与缓存 */
export function applyBgMode(v: BgMode | string | null | undefined) {
  bgMode.value = normalizeBgMode(v);
}

/**
 * 切换窗口背景来源并落盘
 *
 * - `mode`: None / Terrain / Custom
 */
export function setBgMode(mode: BgMode) {
  const next = normalizeBgMode(mode);
  bgMode.value = next;
  void saveGuiConfig({ bgMode: next });
}

/** 真正铺的那张：按所选来源取自定义背景图或地形背景图，无背景时为空 */
export const activeBgImage = computed(() => {
  if (bgMode.value === "Custom") return bgImage.value;
  if (bgMode.value === "Terrain") return terrainBg.value;
  return "";
});

/**
 * 按窗口 kind 取一张地形背景图（实验性功能）
 *
 * 后端在预渲染池里备好一批图，每次请求按队列取一张，库存不够会在后台补渲染；
 * 背景来源为地形时后端会先补齐客户端 jar 与缺失的方块贴图；背景来源不是地形时清空本地地形图。
 *
 * - `kind`: 窗口 kind，与窗口注册表一致
 */
export async function loadTerrainBg(kind: string) {
  if (!isTauri()) return;
  const request = ++terrainBgRequest;
  const cfg = await loadGuiConfig();
  if (request !== terrainBgRequest) return;
  if (cfg?.bgMode !== "Terrain") {
    terrainBg.value = "";
    terrainBgLoading.value = false;
    return;
  }
  terrainBgLoading.value = true;
  try {
    const url = await commands.settings.terrainBg(kind);
    if (request === terrainBgRequest) terrainBg.value = url;
  } catch {
    if (request === terrainBgRequest) terrainBg.value = "";
  } finally {
    if (request === terrainBgRequest) terrainBgLoading.value = false;
  }
}

/**
 * 背景图层的内联样式，App.vue 的 .app-bg 绑定用
 *
 * 始终铺满窗口并居中；标题栏与各表面一样半透明透出这层，见 themes.css 的 has-bg。
 */
export const bgLayerStyle = computed(() => {
  if (!activeBgImage.value) return undefined;
  return {
    backgroundImage: `url("${activeBgImage.value}")`,
    opacity: String(bgOpacity.value / 100),
    filter: `blur(${bgBlur.value}px)`,
  };
});

// 有背景图时给 <html> 挂 has-bg（themes.css 里的半透明表面变量生效）；
// 透明高斯模糊按开关挂 bg-frosted，**不要求有背景图**：粘滞分组头这类
// "背后是页面内容"的表面没有图也能糊，有图时再叠加 has-bg 的半透明表
function applyBgClasses() {
  const has = !!activeBgImage.value;
  document.documentElement.classList.toggle("has-bg", has);
  document.documentElement.classList.toggle("has-terrain-bg", bgMode.value === "Terrain" && !!terrainBg.value);
  document.documentElement.classList.toggle("bg-frosted", bgFrosted.value);
}

watch([bgImage, terrainBg, bgFrosted, bgMode], applyBgClasses, { immediate: true });

// 主题切换时，未显式选色的窗口底色跟着在亮灰 / 暗灰之间自动切换
watch(
  theme,
  () => {
    if (!explicitBaseColor.value) applyBgBaseColor("");
  },
  { flush: "sync" },
);
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (!explicitBaseColor.value && theme.value === "System") applyBgBaseColor("");
});

// 底色不透明度与颜色先按本地缓存落一次：后端返回前首帧就按上次的值画，不闪一帧全不透明
applyBgBaseOpacity(bgBaseOpacity.value);
applyBgBaseColor(explicitBaseColor.value);

// 背景图变更（设置窗口改动 / 清除）时所有窗口统一向后端取最新状态
if (isTauri()) {
  void listen(BgChange, () => {
    void restoreBg();
  });
}

// ---------------- 窗口透明度 ----------------

/**
 * 窗口透明度写进 CSS 变量
 *
 * 材质是系统在窗口背后合成的，底色越不透明越看不见它，见 base.css 的 body。
 *
 * - `v`: 不透明度百分比，60–100
 */
export function applyWindowAlpha(v: number) {
  document.documentElement.style.setProperty("--window-alpha", `${v}%`);
}

// 材质由壳层就地重铺所有窗口（见 windows/effects.rs），透明度与"表面透不透"是各窗口自己的
// 样式：不跟着广播换，就只有设置窗口会变，主窗口要等下次启动
if (isTauri()) {
  void listen<ClientConfigDto>(ClientConfigChange, (e) => {
    applyWindowAlpha(e.payload.windowOpacity);
    applyWindowMaterial(e.payload.windowEffect);
    // 动画开关也在客户端设置里：别的窗口改了这边要跟着停 / 恢复
    applyAnimations(e.payload.animations);
  });
}

// ---------------- 窗口材质 ----------------

// 材质由系统在窗口背后合成：Linux 上没人给它做模糊（见 Rust 侧 windows/effects.rs），
// 表面调半透明只会变成"透出桌面"，那就保持不透明
// 只要不是 Linux 就按有系统材质处理：Windows / macOS 都支持，UA 缺失时也按支持算；
// Linux 上没人给窗口做模糊，保持不透明，见 Rust 侧 windows/effects.rs
const MATERIAL_PLATFORM = !/Linux|X11/.test(navigator.userAgent);

/**
 * 窗口材质开关写进 `<html class="has-material">`
 *
 * 材质躲在窗口背后，表面不透明就只在卡片之间的缝里透出来，看着像没生效，
 * 所以材质开着时各表面转半透明，见 themes.css。
 *
 * - `effect`: 窗口材质，`none` / `auto` / `mica` / `acrylic` / `blur`
 */
export function applyWindowMaterial(effect: string) {
  document.documentElement.classList.toggle("has-material", MATERIAL_PLATFORM && effect !== "none");
}
