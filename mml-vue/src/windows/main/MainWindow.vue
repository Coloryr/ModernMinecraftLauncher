<script setup lang="ts">
// 主窗口：实例列表（分组 / 搜索）、实例详情与设置、启动流程与日志、启动器主页
// 子组件在 topbar / sidebar / ctxmenu/；拖拽、多选、文件拖放逻辑在 composables/
// 显示模式的切换入口不在这里，在设置窗口「界面 → 主窗口」
import { computed, nextTick, onActivated, onMounted, onUnmounted, ref, watch } from "vue";
import {
  api,
  blockClearCustomIcon,
  blockClearIcon,
  createShortcut,
  getBlockStatus,
  getLoadState,
  onClientConfigChange,
  onCloudServerChange,
  onCustomHomeChange,
  onGameExit,
  onGuiSidebarSideChange,
  onGuiViewModeChange,
  onInstanceChange,
  onJavaChange,
  onJavaMissing,
  onLaunchError,
  onLaunchState,
  onMenuAction,
  onPrepareError,
  onStartArg,
  openInstanceDir,
} from "../../lib/api";
import { commands } from "../../lib/bindings";
import { autoCheckCustomHomeUpdate } from "../../lib/customHomeUpdate";
import { resolveTopbar } from "../../lib/topbar";
import { loadGuiConfig, saveGuiConfig, startupIsFresh, type ClientConfig } from "../../lib/guiConfig";
import { locale, t, tErr } from "../../lib/i18n";
import { ISSUES_URL } from "../../lib/links";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";
import { formatSize } from "../../lib/format";

import { isArchivePath } from "../../lib/archiveFile";
import { isServerPackStage, stateText } from "../../lib/launchState";
import { askLaunchCancel } from "../../lib/launchCancelAsk";
import { useDownloadProgress } from "../../composables/useDownloadProgress";
import { useStaggerEnter } from "../../composables/useStaggerEnter";
import { useRefreshKey } from "../../composables/useRefreshKey";
import { KEYS, onStorageChange, readJson, writeJson } from "../../lib/storage";
import { currentKind, multiWindow, openWindow } from "../windowManager";
import { latestCrash } from "../../lib/crash";
import { launchGame } from "../../lib/launch";
import {
  selectedInstance,
  setSelectedInstance,
  sidebarCollapsed,
  sidebarSide,
  setSidebarCollapsed,
  setViewMode,
  startupPage,
  viewMode,
} from "../../lib/settings";
import type { AccountStoreDto, ColorMcInfoDto, CustomHomeInfoDto, GroupDto, InstanceInfoDto, JavaInfoDto, LoadState, MinecraftInfoDto, NewsItem, NsightInstallDto, StartArgDto, StateEvent, UpdateInfoDto, UpdateTaskDto, VersionInfoDto, ViewMode } from "../../lib/bindings";
import InstanceIcon from "../../components/InstanceIcon.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import DropOverlay from "../../components/ui/DropOverlay.vue";
import InstanceSelect from "../../components/InstanceSelect.vue";
import InstanceMetaPanel from "../../components/InstanceMetaPanel.vue";
import LaunchArgsPanel from "../../components/LaunchArgsPanel.vue";
import CustomJsonPanel from "../../components/CustomJsonPanel.vue";
import HomePage from "../../components/HomePage.vue";
import MotdCard from "../../components/MotdCard.vue";
import CustomHomePage from "../../components/CustomHomePage.vue";
import CustomExecPanel from "../../components/CustomExecPanel.vue";
import ProxyPanel from "../../components/ProxyPanel.vue";
import { useModpackStatus } from "../../lib/modpackTasks";
import SplashScreen from "../../components/ui/SplashScreen.vue";
import MainTopbar from "./topbar/MainTopbar.vue";
import MainBrand from "./topbar/MainBrand.vue";
import MainSidebar from "./sidebar/MainSidebar.vue";
import MainCtxMenu from "./ctxmenu/MainCtxMenu.vue";
import LaunchProgress from "../../components/LaunchProgress.vue";
import IconPickModal from "./IconPickModal.vue";
import DebuggerLaunchModal from "./DebuggerLaunchModal.vue";
import { buildGlobalSearchCommands, type GlobalSearchActionId } from "./globalSearchCommands";
import OldDataModal from "./OldDataModal.vue";
import FirstRunSetup from "./FirstRunSetup.vue";
import FirstRunLanguage from "./FirstRunLanguage.vue";
import FirstRunApplyModal from "./FirstRunApplyModal.vue";
import type { FirstRunOldDataPlan } from "./firstRunPlan";
import { useInstanceDrag } from "../../composables/useInstanceDrag";
import { useMultiSelect } from "../../composables/useMultiSelect";
import { useFileDrop } from "../../composables/useFileDrop";
import type { FileDropPayload } from "../../composables/useFileDrop";
import { useMotd } from "./composables/useMotd";
import { useInstanceArgs } from "./composables/useInstanceArgs";
import { useInstanceStats } from "./composables/useInstanceStats";
import type { CtxMenuState, FeatureId, GroupView, InstMenuAction } from "./types";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import RowMenu from "../../components/ui/RowMenu.vue";
import type { RowMenuItem } from "../../components/ui/RowMenu.vue";
import WindowControls from "../../components/ui/WindowControls.vue";
import CollapsePanel from "../../components/ui/CollapsePanel.vue";
import { detectOs, titleBarStyle, onTitleBarPointerDown, useWindowTitle } from "../../lib/titlebar";
import { useWindowDecoration } from "../../lib/useWindowDecoration";
import { useWindowFullscreen } from "../../lib/useWindowFullscreen";
import { closeSplash, setSplashStage, splashError, splashStage, splashVisible } from "../../lib/splash";
import {
  accounts as storeAccounts,
  currentAccount as storeCurrentAccount,
  loadAccounts,
  setCurrentAccount,
  setCurrentAccountByUuid,
  accountTypeLabel,
  clearCurrentAccount,
} from "../../lib/accountStore";
import { listen } from "@tauri-apps/api/event";
import { LoadDone, LoadProgress, UpdateProgress } from "../../lib/listens.ts";

// 注意：不能用顶层 await —— 会让 <script setup> 变成 async setup，
// App.vue 没有 <Suspense> 包裹，Vue 将不渲染该组件（窗口白屏）
// 系统窗口标题（任务栏 / Alt+Tab）走自定义命令 window_set_title：
// JS API setTitle 需要 core:window:allow-set-title 权限，capabilities 未放行。
// 必须用 useWindowTitle 而不是在这里直接设一次：单窗口模式下本页被 KeepAlive 缓存，
// 从子窗口切回来不重新挂载，只设一次的话任务栏上会一直挂着子窗口的标题
useWindowTitle(() => t("winTitle.main"));

// ================= 数据 =================

const instances = ref<InstanceInfoDto[]>([]);
const javas = ref<JavaInfoDto[]>([]);
const selected = ref<InstanceInfoDto | null>(null);

// ================= 实例搜索 =================

const searchText = ref("");
const searching = computed(() => searchText.value.trim().length > 0);

function matchInst(inst: InstanceInfoDto, q: string): boolean {
  return [
    inst.name,
    inst.version,
    inst.versionType ?? "",
    inst.loader,
    inst.loaderVersion ?? "",
    groupNameOf(groupIdOf(inst)),
  ].some((s) => s.toLowerCase().includes(q));
}

const filteredInstances = computed(() => {
  const q = searchText.value.trim().toLowerCase();
  if (!q) return instances.value;
  return instances.value.filter((i) => matchInst(i, q));
});

const filteredGroups = computed(() => {
  const q = searchText.value.trim().toLowerCase();
  if (!q) return groups.value;
  return groups.value
    .map((g) => ({
      ...g,
      items: g.name.toLowerCase().includes(q)
        ? g.items
        : g.items.filter((i) => matchInst(i, q)),
    }))
    .filter((g) => g.items.length > 0);
});

/** 换实例时整页滑动的方向：目标在列表里更靠上就是往回翻，方向反过来 */
const swapBackward = ref(false);

/**
 * 这次换实例是不是往回翻
 *
 * - `from`: 原来选中的实例 uuid
 * - `to`: 新的实例 uuid
 *
 * # 返回值
 *
 * 目标在实例列表里更靠上时为 true
 */
function movedBackward(from: string | undefined, to: string): boolean {
  if (!from || from === to) return false;
  // 用侧栏上真正的显示顺序：分组模式按分组排，列表模式按实例排
  const order = filteredGroups.value.length
    ? filteredGroups.value.flatMap((group) => group.items.map((item) => item.uuid))
    : instances.value.map((item) => item.uuid);
  const before = order.indexOf(from);
  const after = order.indexOf(to);
  return before >= 0 && after >= 0 && after < before;
}

// 选中项变了就记下方向：切换动画在下一帧按它选进出方向
watch(
  () => selected.value?.uuid,
  (next, prev) => {
    if (next && prev && next !== prev) swapBackward.value = movedBackward(prev, next);
  },
);

function select(inst: InstanceInfoDto) {
  // 实例锁定：只能使用锁定列表内的实例；对玩家静默拦截，不暴露"被锁定"这件事
  if (lockActive.value && !lockSet.value.has(inst.uuid)) return;
  selected.value = inst;
  // 持久化当前选中实例到 gui_config.json；uuid 未变时内部跳过，不会重复写盘
  setSelectedInstance(inst.uuid);
  newsActive.value = false;
  // 切到正在启动的实例时补一次阶段，避免停在别的页面期间错过事件
  void syncLaunchState(inst.uuid);
  // 分组模式下展开所在分组
  if (mode.value === "group") {
    const key = groupIdOf(inst);
    if (collapsedGroups.value[key]) {
      collapsedGroups.value = { ...collapsedGroups.value, [key]: false };
    }
  }
}

// ================= 游戏列表模式 =================

// 显示模式：共享状态，默认「列表」，改它的入口在设置窗口（界面 → 主窗口），
// 那边改完由后端广播 gui-view-mode-change，见 subscribeEvents
const mode = viewMode;

/**
 * 分组注册表，含空分组；顺序即显示顺序
 *
 * 分组以 **uuid 为身份**、组名只是显示数据，见 mml-game 的 `game_group`，
 * 所以界面上一律按 uuid 认组：改名、重复显示名都不会混淆，也不怕组名留白。
 */
const groupList = ref<GroupDto[]>([]);

/**
 * 默认分组的 uuid；对不上时回退到"名字为空"那个
 *
 * 默认分组由后端保证恒存在、名字留白；它**只是初始排在首位**，用户能拖到别处，
 * 所以这里**按名字找**，不能取"表里的第一个"（那会取到恰好排在最前的那一组）。
 */
const defaultGroupId = computed(
  () => groupList.value.find((g) => !g.name.trim())?.uuid ?? "",
);

/**
 * 实例所在分组的 uuid
 *
 * 归属为空说明实例在默认分组，指向一个已经不在表里的组说明界面上是过期数据，
 * 两种都一律算默认分组 —— 宁可归错组，也不能让实例从界面上消失。
 */
function groupIdOf(inst: InstanceInfoDto): string {
  const id = inst.group;
  if (id && groupList.value.some((g) => g.uuid === id)) return id;
  return defaultGroupId.value;
}

/** 分组 uuid → 显示名（默认分组按界面语言翻译） */
function groupNameOf(id: string): string {
  const g = groupList.value.find((x) => x.uuid === id);
  return g && g.name.trim() ? g.name : t("group.default");
}

const groups = computed<GroupView[]>(() => {
  const map = new Map<string, InstanceInfoDto[]>();
  for (const inst of instances.value) {
    const key = groupIdOf(inst);
    if (!map.has(key)) map.set(key, []);
    map.get(key)!.push(inst);
  }
  // 分组表拿不到时（命令失败）退回"只有一个默认分组"，别让实例从界面上消失
  const list: GroupDto[] = groupList.value.length
    ? groupList.value
    : [{ uuid: "", name: "" }];
  // 顺序就是内核表给的顺序：默认分组在前，其余按用户排定的先后
  return list.map((g) => {
    // 组内次序由后端下发，见分组表 group_save.json 的 order；
    // 同值时按名字兜底，保证顺序确定而不是随 HashMap 抖动
    const items = [...(map.get(g.uuid) ?? [])].sort(
      (a, b) =>
        a.order - b.order ||
        a.name.localeCompare(b.name) ||
        a.uuid.localeCompare(b.uuid),
    );
    return {
      id: g.uuid,
      name: g.name.trim() ? g.name : t("group.default"),
      isDefault: !g.name.trim(),
      items,
    };
  });
});

/**
 * 分组收起状态，键是分组 uuid
 *
 * 存 localStorage（浏览上下文一档，见 lib/storage.ts 的 KEYS.groupCollapsed）：
 * 重开窗口时按上次的样子铺开。分组删掉后留下的旧 uuid 只是永远匹配不上，不影响显示。
 */
const collapsedGroups = ref<Record<string, boolean>>({});
// 只认 true：缺的 / 脏的值一律当"展开"
for (const [id, collapsed] of Object.entries(
  readJson<Record<string, boolean>>(KEYS.groupCollapsed),
)) {
  if (collapsed === true) collapsedGroups.value[id] = true;
}

/** 收起 / 展开后落盘；只写 true 的那些，展开的分组不占地方 */
watch(
  collapsedGroups,
  (v) => {
    writeJson(
      KEYS.groupCollapsed,
      Object.fromEntries(Object.entries(v).filter(([, collapsed]) => collapsed)),
    );
  },
  { deep: true },
);

function isCollapsed(id: string): boolean {
  return collapsedGroups.value[id] ?? false;
}

function toggleGroup(id: string) {
  collapsedGroups.value = { ...collapsedGroups.value, [id]: !isCollapsed(id) };
}

// ================= 侧栏：收起 / 展开 =================

/**
 * 是否启用侧栏过渡
 *
 * 默认关闭，只在用户主动收起 / 展开之后的这段时间里打开；常开的话，启动时按配置恢复
 * 侧栏宽度也会被播成一次滑动动画。
 */
const sidebarAnim = ref(false);
let sidebarAnimTimer: number | undefined;

/** 占满 / 收回期间把右侧详情钉在原来的宽度上，只做淡入淡出，避免控件跟着缩放宽窄 */
const paneAbsolute = ref(false);
let paneAbsoluteTimer: number | undefined;
function lockPaneGeometry(keep: boolean) {
  paneAbsolute.value = true;
  window.clearTimeout(paneAbsoluteTimer);
  // 占满后详情一直钉在右侧外面；收回时等侧栏完全回到 300px 再解除，
  // 早一帧解除都会让 flex 重新按"还在变窄的侧栏"算一次宽度
  if (!keep) {
    paneAbsoluteTimer = window.setTimeout(() => {
      paneAbsolute.value = false;
    }, 600);
  }
}



/** 收起 / 展开后保持过渡开关的时间，单位 ms；须长于 .sidebar-slot 的宽度过渡 */
const SIDEBAR_ANIM_MS = 300;

/** 打开一次侧栏 / 详情区的过渡，到时自动关掉 */
function animateSidebar() {
  sidebarAnim.value = true;
  window.clearTimeout(sidebarAnimTimer);
  sidebarAnimTimer = window.setTimeout(() => {
    sidebarAnim.value = false;
  }, SIDEBAR_ANIM_MS);
}

/** 列表 ↔ 分组换排布时的短暂动画开关：侧栏从 0 宽展开、内容淡入 */
const modeSwapping = ref(false);
let modeSwapTimer: number | undefined;

/** 重新挂一次换排布的动画类，播完自动摘掉 */
function playModeSwap() {
  modeSwapping.value = false;
  requestAnimationFrame(() => {
    modeSwapping.value = true;
    window.clearTimeout(modeSwapTimer);
    modeSwapTimer = window.setTimeout(() => {
      modeSwapping.value = false;
    }, 300);
  });
}


/** 用户主动收起 / 展开侧栏（唯一会播放动画的入口） */
function collapseSidebar(collapsed: boolean) {
  // 收起时一定先收回占满：占满态下槽位吃掉整行，收起按钮就没意义了
  if (collapsed) paneMaximized.value = false;
  sidebarAnim.value = true;
  setSidebarCollapsed(collapsed);
  window.clearTimeout(sidebarAnimTimer);
  sidebarAnimTimer = window.setTimeout(() => {
    sidebarAnim.value = false;
  }, SIDEBAR_ANIM_MS);
}

// ================= 侧栏向右占满 =================

/**
 * 侧栏是否向右占满：占满时右侧的实例详情收起，分组里的实例按多列排开
 *
 * 只是这一屏的显示状态，不进配置：换个界面回来按原样展开没有意义。
 */
const paneMaximized = ref(false);
/** 进多选之前是不是占满的，退出多选时还原 */
let maximizedBeforeMulti = false;

/** 占满 / 收回；多选期间锁死在这一档，不许缩小 */
function togglePaneMaximize() {
  if (multiSelect.value) return;
  paneMaximized.value = !paneMaximized.value;
  // 占满时侧栏必须是展开的，否则只剩一条窄槽
  if (paneMaximized.value && sidebarCollapsed.value) {
    lockPaneGeometry(true);
    collapseSidebar(false);
    return;
  }
  // 占满 / 收回的宽度过渡只在用户主动切换时打开，启动恢复不播
  animateSidebar();
  lockPaneGeometry(paneMaximized.value);
}

// ================= 启动器主页 =================

// 启动时先落到主页还是项目列表，由设置窗口「主窗口 → 启动页」决定；
// main.ts 的 bootstrap 在挂载前已把 gui_config 恢复进 startupPage，这里读到的就是最终值
const newsActive = ref(startupPage.value === "Home");

/** 启动器主页 / 实例列表切换：与设置页同一套标题渐变 + 内容错峰 */
const homeStagger = useStaggerEnter(".last-card, .entry-cards, .news-panel", {
  fade: ".page-head",
});
const listStagger = useStaggerEnter(":scope > *");
const detailStagger = useStaggerEnter(".detail-instance > *");

function enterHomePage(el: Element, done: () => void) {
  if (el.classList.contains("list-mode")) {
    listStagger.enter(el, done);
  } else if (el.classList.contains("detail-content")) {
    detailStagger.enter(el, done);
  } else {
    homeStagger.enter(el, done);
  }
}

function leaveHomePage(_el: Element, done: () => void) {
  // 退场不做动画，但**不能同步 done()**：Vue 在 out-in 移除旧节点时会拿到 null，
  // 实测抛 unhandledrejection: parentNode，详情区随后一直空白。放到下一个宏任务。
  window.setTimeout(done, 0);
}
const newsLoading = ref(false);

/** 打开 / 关闭启动器主页（保留选中实例）；没有实例时主页是唯一内容，点了不切 */
function toggleNews() {
  if (homeLocked.value) return;
  newsActive.value = !newsActive.value;
}

// 主页画在右侧内容区，占满时它没有地方显示：进主页就把侧栏收回去。
// 多选期间不让它破功 —— 那一档固定占满，退出多选时再按出来前收回
watch(newsActive, (on) => {
  if (on && !multiSelect.value) paneMaximized.value = false;
});

// ---- 自定义主页面：服主导入的 zip 顶替内置主页，导入 / 删除在设置窗口「客户端设置」 ----
// 启用与否在 gui_config.client.customHome，已导入情况来自常驻压缩包，都由 status 现算

/** 自定义主页面状态；null 表示还没拉到或出错，一律回落内置主页 */
const customHome = ref<CustomHomeInfoDto | null>(null);

/** 是否用自定义页面顶替内置主页：启用 + 已导入 + 有入口 URL，任一不满足都回落，不白屏 */
const useCustomHome = computed(
  () =>
    !!customHome.value?.enabled &&
    !!customHome.value.installed &&
    (!!customHome.value.entryUrl || !!customHome.value.scriptUrl),
);

/** 拉取自定义主页面状态；没导入过就是 installed=false，不报错 */
async function loadCustomHome() {
  try {
    customHome.value = await commands.customHome.status();
  } catch {
    customHome.value = null;
  }
}

// 切换选中实例后自动滚动到详情顶部
//
// 监听 uuid 而不是 selected 对象本身：改实例设置会触发 instance-change → 重拉实例列表，
// 即 loadInstances，那里会把 selected 换成一个新对象，uuid 并没变。监听对象引用的话，
// 每次改设置都会把详情滚回顶部
const detailEl = ref<HTMLElement | null>(null);

watch(
  () => selected.value?.uuid,
  () => {
    nextTick(() => {
      if (detailEl.value) detailEl.value.scrollTop = 0;
    });
  },
);

const news = ref<NewsItem[]>([]);
const newsPage = ref(1);
const newsHasMore = ref(true);
let newsLoadedPage = 0; // 已成功加载的页码（0 = 未加载）

/** 拉取指定页的新闻；页码从 1 开始，翻到空页时回退并禁用下一页 */
async function fetchNews(page: number) {
  if (newsLoading.value) return;
  newsLoading.value = true;
  try {
    const list = await api.getNews(page);
    if (list.length === 0 && page > 1) {
      newsHasMore.value = false;
      return;
    }
    newsHasMore.value = true;
    newsPage.value = page;
    news.value = list;
    newsLoadedPage = page;
  } catch (e) {
    console.warn("[news] 加载失败", e);
  } finally {
    newsLoading.value = false;
  }
}

/** 启动 / 核心加载完成后加载首页新闻（已加载则跳过） */
function loadNews() {
  if (newsLoadedPage) return;
  fetchNews(1);
}

function nextNewsPage() {
  if (!newsHasMore.value) return;
  fetchNews(newsPage.value + 1);
}

/** 打开新闻原文（系统浏览器） */
function openNews(url: string) {
  api.openUrl(url);
}

function prevNewsPage() {
  if (newsPage.value > 1) fetchNews(newsPage.value - 1);
}

// ================= 账户 =================

// 账户与当前账户来自共享存储（与账户窗口联动）
const accounts = storeAccounts;
const currentAccount = storeCurrentAccount;

/** 当前是离线账户，且本机没有登录过微软正版账户：禁止启动 */
const offlineLaunchBlocked = computed(() =>
  currentAccount.value?.authType === "offline" &&
  !accounts.value.some((account) => account.authType === "microsoft")
);

function onAccountChange(account: AccountStoreDto) {
  setCurrentAccount(account);
}

// ================= 启动状态 =================

const statusText = ref(t("launch.ready"));

// ================= 启动进度（顶部进度条） =================
// 进度百分比由后端按 LaunchState 阶段随状态事件下发；无进度语义的状态走滚动条
const launchStage = ref("");
/** 内核随启动状态下发的阶段百分比，单位 %；没有进度语义的阶段为 null */
const statePct = ref<number | null>(null);

/** 下载队列的真实进度 */
const downloadProgress = useDownloadProgress();

/** 界面上的百分比：下载阶段用真实下载进度，其它阶段用内核的阶段近似值 */
const launchPct = computed(() =>
  launchStage.value === "download" && downloadProgress.hasTasks.value
    ? Math.round(downloadProgress.percent.value)
    : statePct.value,
);

const launchStageText = computed(() =>
  launchStage.value ? stateText(launchStage.value) : statusText.value,
);

// ================= 启动参数（经 IPC 读写核心实例配置） =================

/** 列表模式下的实例设置面板，内容与分组模式下的设置区一致 */
const settingsOpen = ref(false);
const execOpen = ref(false);
const serverOpen = ref(false);
const proxyOpen = ref(false);
const jsonOpen = ref(false);

/** 打开独立日志窗口；实例日志只在那个窗口里看，主页面不展示 */
function openLogWindow() {
  if (selected.value) openWindow("log", { uuid: selected.value.uuid });
}

/**
 * 这个实例的日志窗口是不是开着
 *
 * 多窗口模式问后端（窗口标签 `mml-log-<uuid>`）；单窗口模式日志是同一窗口里的页面，
 * 看当前页是不是日志。查询失败按"没开"处理 —— 宁可多弹一次提示，也别把错误吞掉。
 *
 * - `uuid`: 实例 uuid
 *
 * # 返回值
 *
 * 日志窗口 / 日志页开着时返回 `true`
 */
async function logWindowOpen(uuid: string): Promise<boolean> {
  if (!multiWindow.value) return currentKind.value === "log";
  try {
    return await commands.windows.isOpen(`mml-log-${uuid}`);
  } catch {
    return false;
  }
}

/** 异常退出：自动开日志窗口，优先最新崩溃报告，没有就回运行日志并滚到底 */
async function openLogForCrash(uuid: string) {
  let crash: string | null = null;
  try {
    crash = latestCrash(await api.getLogFiles(uuid));
  } catch (e) {
    console.error("[MainWindow] 查找崩溃报告失败", e);
  }
  openWindow("log", { uuid, logFile: crash ?? undefined, logBottom: true });
}

/**
 * 非 0 退出：开日志窗口看崩溃；窗口本来就开着时退出码提示由它自己给
 *
 * 日志窗口收到同一条退出事件后会弹崩溃 / 上传提示，主窗口再弹一次就是重复的
 * 用户反馈，日志窗口开着时按测试启动，主窗口背后还会弹一个「已退出，代码 1」。
 *
 * - `uuid`: 退出的实例
 * - `code`: 退出码
 */
async function reportCrashExit(uuid: string, code: number) {
  const open = await logWindowOpen(uuid);
  // 已经开着时只是聚焦到它；没开就按最新崩溃报告开一个
  void openLogForCrash(uuid);
  if (open) return;
  // 只有选中的实例才在主页上说一句；后台实例只开日志
  if (uuid === selected.value?.uuid) showError(t("launch.exitedCode", { code }));
}

function toggleSettings() {
  settingsOpen.value = !settingsOpen.value;
}
// 启动参数：懒加载骨架值与防抖写回；启动统计：时长与次数。见 composables/ 下的组合式函数
const { argsOf, updateArgs, onServerIp, onServerJoin } = useInstanceArgs({ selected });
const { statsOf, playHoursOf, refresh: refreshStats } = useInstanceStats({
  running: () => selected.value?.running ?? false,
});

/** 列表模式图标下那行：选中实例的启动统计；未选中实例时为空串，那一行不渲染 */
const listStats = computed(() => {
  const inst = selected.value;
  if (!inst) return "";
  return t("list.launchStats", {
    count: statsOf(inst.uuid)?.count ?? 0,
    hours: playHoursOf(inst.uuid),
  });
});

// ================= 实例操作 =================

type ActionId =
  | "addResource"
  | "manageResource"
  | "export"
  | "openFolder"
  | "viewLog"
  | "editConfig"
  | "rename"
  | "delete";

const ACTION_LABELS: Record<ActionId, string> = {
  addResource: "actions.addResource",
  manageResource: "actions.manageResource",
  export: "actions.export",
  openFolder: "actions.openFolder",
  viewLog: "actions.viewLog",
  editConfig: "actions.editConfig",
  rename: "actions.rename",
  delete: "actions.delete",
};

/** 打开实例导出窗口（导出整合包） */
function openExportWindow() {
  if (!selected.value) return;
  openWindow("export", { uuid: selected.value.uuid });
}

/** 打开当前实例的云同步窗口 */
function openCloudWindow() {
  if (!selected.value) return;
  openWindow("cloud", { uuid: selected.value.uuid });
}

// ================= 元信息：版本 / 加载器 / 整合包 / 语言，合并进实例设置 =================

async function onMetaUpdate(patch: Partial<InstanceInfoDto>) {
  if (!selected.value) return;
  try {
    await api.updateInstance(selected.value.uuid, patch);
    await loadInstances();
  } catch (e) {
    showError(tErr(e));
  }
}

/** 可选版本列表，供实例设置面板的版本下拉使用 */
const versions = ref<VersionInfoDto[]>([]);

/** 实例设置面板拉到新的版本列表后同步本窗口这份 */
function onVersionsRefreshed(list: VersionInfoDto[]) {
  versions.value = list;
}

// ================= 拖拽排序：useInstanceDrag，见下方多选初始化之后 =================

/** 点击分组标题，拖拽结束后抑制误触折叠 */
function onGroupTitleClick(id: string) {
  if (consumeSuppressClick()) return;
  toggleGroup(id);
}

// ================= 多选模式：逻辑见 composables/useMultiSelect =================
// 入口：右键分组 → 全选 → 进入多选；多选模式下右键实例出现操作菜单。

/** 侧栏组件引用：多选后把勾选的第一个实例滚进视野要按它的行表下标滚 */
const sidebarRef = ref<InstanceType<typeof MainSidebar> | null>(null);

const {
  multiSelect,
  selectedIds,
  enterMultiSelect,
  exitMultiSelect,
  toggleSelect,
} = useMultiSelect({
  selected,
  newsActive,
  scrollToInstance: (uuid) => sidebarRef.value?.scrollToInstance(uuid),
  onExit: closeCtxMenu,
});

// 多选固定占满，退出时回到进来之前那一档
watch(multiSelect, (on) => {
  animateSidebar();
  lockPaneGeometry(on);
  if (on) {
    maximizedBeforeMulti = paneMaximized.value;
    paneMaximized.value = true;
  } else {
    paneMaximized.value = maximizedBeforeMulti;
  }
});

const {
  dragActive,
  ghost: instanceGhost,
  draggingUuid,
  onDragPointerDown,
  isInstInsert,
  isInstInsertEnd,
  isGroupInsert,
  consumeSuppressClick,
} = useInstanceDrag({
  multiSelect,
  groups,
  collapsedGroups,
  loadInstances,
  loadGroups,
});

/** Shift 连选的锚点：上一次点中的实例 uuid */
let instAnchor: string | null = null;

/** 当前视图下实例的显示顺序，Shift 连选按它取区间 */
function visibleInstanceOrder(): InstanceInfoDto[] {
  return effectiveMode.value === "group"
    ? filteredGroups.value.flatMap((group) => group.items)
    : filteredInstances.value;
}

/** 实例点击：多选模式切换勾选，Shift 可连选；普通模式单选，拖拽结束后忽略误触点击 */
function onInstClick(inst: InstanceInfoDto, event?: MouseEvent) {
  if (consumeSuppressClick()) return;
  if (!multiSelect.value) {
    select(inst);
    instAnchor = inst.uuid;
    return;
  }
  const list = visibleInstanceOrder();
  const index = list.findIndex((item) => item.uuid === inst.uuid);
  const anchor = instAnchor ? list.findIndex((item) => item.uuid === instAnchor) : -1;
  if (event?.shiftKey && anchor >= 0 && index >= 0) {
    const from = Math.min(anchor, index);
    const to = Math.max(anchor, index);
    const next = new Set(selectedIds.value);
    for (let i = from; i <= to; i += 1) next.add(list[i].uuid);
    selectedIds.value = next;
  } else {
    toggleSelect(inst);
  }
  instAnchor = inst.uuid;
}

// ----- 自定义右键菜单 -----

const ctxMenu = ref<CtxMenuState | null>(null);
/** 目标分组选择弹窗是否打开；转移分组与移动选中实例共用 */
const showMoveGroupPick = ref(false);
/** 要转移的源分组；null 表示移动选中的实例 */
const groupMoveSource = ref<string | null>(null);
/** 弹窗下拉框里选中的目标分组 uuid */
const moveGroupTarget = ref("");
/** 只移动这些实例；空数组表示"当前多选的实例" */
const moveInstanceIds = ref<string[]>([]);
/** 单个实例移动时弹窗里显示的名字；空串表示多选 */
const moveSingleName = ref("");

function openCtxMenu(e: MouseEvent, payload: Omit<CtxMenuState, "x" | "y">) {
  // 简单边界钳制，避免菜单超出窗口
  const x = Math.min(e.clientX, window.innerWidth - 200);
  const y = Math.min(e.clientY, window.innerHeight - 180);
  ctxMenu.value = { x, y, ...payload };
  groupMoveSource.value = null;
}

function closeCtxMenu() {
  ctxMenu.value = null;
}

/** 右键分组标题：菜单提供“全选”进入多选 */
function onGroupContext(e: MouseEvent, groupId: string) {
  openCtxMenu(e, { kind: "group", groupId });
}

/** 分组菜单“全选”：选中该分组全部实例并进入多选 */
function onGroupSelectAll(groupId?: string) {
  const g = groups.value.find((x) => x.id === groupId);
  closeCtxMenu();
  if (!g || g.items.length === 0) return;
  enterMultiSelect(g.items.map((i) => i.uuid));
  showToast(t("multi.selectAllDone", { count: g.items.length }));
}

/**
 * 逐个启动给定实例，返回成功数
 *
 * 单个失败只把它自己的按钮放开，不影响其余实例。
 *
 * - `ids`: 要启动的实例 uuid
 *
 * # 返回值
 *
 * 真正进入启动流程的实例数
 */
async function launchMany(ids: string[]): Promise<number> {
  let launched = 0;
  for (const uuid of ids) {
    markLaunching(uuid);
    try {
      if (await launchGame(uuid)) launched += 1;
      else clearLaunching(uuid);
    } catch {
      clearLaunching(uuid);
    }
  }
  return launched;
}

/** 分组菜单“启动全部”：启动该分组全部实例 */
async function launchGroupAll(groupId?: string) {
  if (offlineLaunchBlocked.value) {
    showError(t("err.offlineNeedPremium"));
    return;
  }
  const g = groups.value.find((x) => x.id === groupId);
  closeCtxMenu();
  if (!g || g.items.length === 0) return;
  const launched = await launchMany(g.items.map((i) => i.uuid));
  if (launched) showToast(t("multi.launched", { count: launched }));
}

/** 分组菜单“转移分组”：源分组就是当前右键的那个分组 */
function onMoveGroupClick() {
  // 菜单一关 ctxMenu 就清空，右键目标要在这之前取出来
  const id = ctxMenu.value?.groupId;
  if (id) openMoveGroupPicker(id);
}

/**
 * 打开"选择目标分组"弹窗
 *
 * - `sourceId`: 源分组 uuid；null 表示移动实例
 * - `instances`: 要移动的实例 uuid；不传表示当前多选的实例
 * - `singleName`: 只移动一个实例时用于弹窗说明的实例名
 */
function openMoveGroupPicker(sourceId: string | null, instances: string[] = [], singleName = "") {
  // 顺序有讲究：closeCtxMenu 之后才记源分组，否则会被菜单的复位清掉
  closeCtxMenu();
  groupMoveSource.value = sourceId;
  moveInstanceIds.value = instances;
  moveSingleName.value = singleName;
  // 预设第一个候选（候选里已经排掉了源分组本身），免得"确定"下去等于没动
  moveGroupTarget.value = movePickOptions.value[0]?.id ?? "";
  showMoveGroupPick.value = true;
}

/** 候选里的具名分组（默认分组在候选里单独占一项） */
const moveTargets = computed(() => groups.value.filter((g) => !g.isDefault));

/** 有没有"别的分组"可去：只有默认分组一个组时，改分组这件事本身就无从谈起 */
const canChangeGroup = computed(() => groups.value.length > 1);

/** 默认分组的视图（候选里要显示它的实例数） */
const defaultGroupView = computed(() => groups.value.find((g) => g.isDefault));

/**
 * 下拉框里的候选：默认分组在前，其余按显示顺序
 *
 * **源分组自己不进候选**：选它等于没动，留在下拉里只会让人犹豫一下。
 * 所以"转移默认分组"时这里只剩具名分组，"转移具名分组"时默认分组也在。
 */
const movePickOptions = computed(() => {
  const list = [
    {
      id: defaultGroupId.value,
      name: t("group.default"),
      count: defaultGroupView.value?.items.length ?? 0,
    },
    ...moveTargets.value.map((g) => ({ id: g.id, name: g.name, count: g.items.length })),
  ];
  return list.filter((o) => o.id !== groupMoveSource.value);
});

/** 弹窗里那句说明：按"转移整个分组" / "移动单个实例" / "移动选中实例"三种来源取文案 */
const movePickDesc = computed(() => {
  const source = groupMoveSource.value;
  if (source) {
    const g = groups.value.find((x) => x.id === source);
    return t("group.pickGroupDesc", { count: g?.items.length ?? 0 });
  }
  if (moveSingleName.value) return t("group.pickInstanceDesc");
  return t("group.pickMultiDesc", { count: selectedIds.value.size });
});

/** 弹窗里单独一行的名字：整个分组 / 单个实例；移动多选时没有名字，返回空串 */
const movePickName = computed(() => {
  const source = groupMoveSource.value;
  if (source) return groups.value.find((x) => x.id === source)?.name ?? "";
  return moveSingleName.value;
});

/** 弹窗里点"确定"：把下拉框选中的目标交出去 */
async function confirmMoveTarget() {
  const id = moveGroupTarget.value;
  if (!id) return;
  // 默认分组按后端口径用 null 表示
  await pickMoveTarget(id === defaultGroupId.value ? null : id);
}

/** 弹窗里选定目标分组 */
async function pickMoveTarget(targetId: string | null) {
  const source = groupMoveSource.value;
  const ids = moveInstanceIds.value.length ? [...moveInstanceIds.value] : [...selectedIds.value];
  showMoveGroupPick.value = false;
  groupMoveSource.value = null;
  moveInstanceIds.value = [];
  moveSingleName.value = "";
  if (source) await moveGroupTo(source, targetId);
  else await moveInstancesToGroup(ids, targetId);
}

/** 把源分组的全部实例合并到目标分组（null = 默认分组），保留空分组 */
async function moveGroupTo(sourceId: string, targetId: string | null) {
  const g = groups.value.find((x) => x.id === sourceId);
  const target = targetId ?? defaultGroupId.value;
  if (!g || g.items.length === 0 || target === sourceId) return;
  for (const inst of g.items) {
    // 已经在目标组里的不必再发一次；一次一条 IPC，省掉无谓往返
    if (groupIdOf(inst) !== target) {
      await api.updateInstance(inst.uuid, { group: targetId });
    }
  }
  await loadInstances();
  showToast(t("multi.moved", { count: g.items.length }));
}

/** 删除分组（组内实例移至默认分组） */
const showDeleteGroup = ref(false);
const deleteGroupId = ref("");
const deleteGroupName = ref("");
const deleteGroupCount = ref(0);
const deleteGroupBusy = ref(false);

function onDeleteGroup(groupId?: string) {
  // 默认分组删不得；它的名字是空白，按 uuid 判，不看名字
  if (!groupId || groupId === defaultGroupId.value) return;
  const g = groups.value.find((x) => x.id === groupId);
  closeCtxMenu();
  if (!g) return;
  deleteGroupId.value = g.id;
  deleteGroupName.value = g.name;
  deleteGroupCount.value = g.items.length;
  showDeleteGroup.value = true;
}

async function doDeleteGroup() {
  deleteGroupBusy.value = true;
  const id = deleteGroupId.value;
  const name = deleteGroupName.value;
  for (const inst of instances.value) {
    if (groupIdOf(inst) === id) {
      await api.updateInstance(inst.uuid, { group: null });
    }
  }
  await api.removeGroup(id);
  deleteGroupBusy.value = false;
  showDeleteGroup.value = false;
  await Promise.all([loadInstances(), loadGroups()]);
  showToast(t("group.deleted", { name }));
}

/** 右键实例：多选模式打开操作菜单；普通模式弹出实例操作菜单 */
function onInstContext(e: MouseEvent, inst: InstanceInfoDto) {
  if (multiSelect.value) {
    // 右键未勾选的实例时先加入选择
    if (!selectedIds.value.has(inst.uuid)) {
      const s = new Set(selectedIds.value);
      s.add(inst.uuid);
      selectedIds.value = s;
    }
    openCtxMenu(e, { kind: "multi" });
  } else {
    // 实例锁定时选不中别的实例，菜单动作又是按选中实例执行的，这里直接不给开
    if (lockActive.value && !lockSet.value.has(inst.uuid)) return;
    // 普通模式：先选中该实例，再弹出实例菜单
    select(inst);
    openCtxMenu(e, { kind: "instance", instance: inst });
  }
}

/** 实例右键菜单动作（与详情面板一致） */
function onInstMenuAction(id: InstMenuAction) {
  // 菜单一关 ctxMenu 就清空，右键目标要在这之前取出来（"修改图标"、查看模组等都要用）
  const target = ctxMenu.value?.instance ?? null;
  closeCtxMenu();
  switch (id) {
    case "launch":
      launch();
      break;
    case "launchRenderDoc":
      launchDebugger();
      break;
    case "multiSelect":
      // 以这一项为起点进多选：之后勾别的实例，批量操作走顶部工具栏
      if (target) enterMultiSelect([target.uuid]);
      break;
    case "viewMods":
      // 资源管理窗口是"一个实例一个"的窗口族；带上类别，进去直接停在模组页
      if (target) openWindow("resource", { uuid: target.uuid, category: "mods" });
      break;
    case "manageResource":
      if (target) openWindow("resource", { uuid: target.uuid });
      break;
    case "changeIcon":
      if (target) void pickIconFile(target);
      break;
    case "clearBlockIcon":
      if (target) void clearBlockIcon(target);
      break;
    case "clearCustomIcon":
      if (target) void clearCustomIcon(target);
      break;
    case "export":
      openExportWindow();
      break;
    case "serverInstance":
      // 独立窗口：带目标实例，已开着时由壳层推送 server-instance-focus 换实例
      if (target && target.modpackType !== "serverpack") {
        openWindow("server_instance", { uuid: target.uuid });
      } else if (target) {
        showError(t("err.serverInstanceFromServer"));
      }
      break;
    case "cloudSave":
      if (target) openWindow("cloud", { uuid: target.uuid });
      break;
    case "shortcut":
      if (target) void createShortcutOf(target);
      break;
    case "copy":
      if (target) openCopy(target);
      break;
    case "moveGroup":
      if (target) openMoveGroupPicker(null, [target.uuid], target.name);
      break;
    case "rename":
      onAction("rename");
      break;
    case "delete":
      onAction("delete");
      break;
    default:
      onAction(id);
  }
}

/** "修改图标"的目标实例与已选图片（弹窗只在选到图之后才开） */
const iconPickInst = ref<InstanceInfoDto | null>(null);
const iconPickPath = ref("");

/** 方块列表是否已渲染：有渲染结果才给"用方块改图标"的第二个入口 */
const blocksRendered = ref(false);

/** 问一次方块列表是否可用；渲染完方块窗口回来后要重问，见下面的 onActivated */
async function refreshBlocksRendered() {
  try {
    blocksRendered.value = (await getBlockStatus()).rendered;
  } catch {
    blocksRendered.value = false;
  }
}

/**
 * 打开方块列表窗口挑图标
 *
 * 图标在窗口里设：右键方块 →「设为实例图标」，实例下拉默认高亮主窗口选中的那个。
 */
function openBlockWindow() {
  void openWindow("block");
}

/**
 * 悬停图标时补查一次方块列表
 *
 * 方块窗口可能刚渲染完，而多窗口模式下主窗口收不到它的通知；单窗口模式下
 * onActivated 已经覆盖，这里只在还没有结果时补一发。
 */
function onIconHover() {
  if (!blocksRendered.value) void refreshBlocksRendered();
}

/** 是否正在移除方块图标 */
const clearingBlockIcon = ref(false);

/**
 * 移除实例的方块图标设置，图标回到上传图片 / 默认占位
 *
 * - `inst`: 目标实例
 */
async function clearBlockIcon(inst: InstanceInfoDto) {
  if (clearingBlockIcon.value) return;
  clearingBlockIcon.value = true;
  try {
    await blockClearIcon(inst.uuid);
    // 事件会重拉列表；这里先改本地两份引用，按钮立刻消失
    const item = instances.value.find((each) => each.uuid === inst.uuid);
    if (item) item.blockIcon = false;
    const current = selected.value;
    if (current?.uuid === inst.uuid) current.blockIcon = false;
    showToast(t("blocks.blockIconCleared"));
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    clearingBlockIcon.value = false;
  }
}

/** 是否正在移除自定义图片图标 */
const clearingCustomIcon = ref(false);

/**
 * 移除实例的自定义图片图标，图标回到加载器占位
 *
 * - `inst`: 目标实例
 */
async function clearCustomIcon(inst: InstanceInfoDto) {
  if (clearingCustomIcon.value) return;
  clearingCustomIcon.value = true;
  try {
    await blockClearCustomIcon(inst.uuid);
    const item = instances.value.find((each) => each.uuid === inst.uuid);
    if (item) item.customIcon = false;
    const current = selected.value;
    if (current?.uuid === inst.uuid) current.customIcon = false;
    showToast(t("blocks.customIconCleared"));
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    clearingCustomIcon.value = false;
  }
}

/**
 * 右键菜单「选择图片」：**直接开系统文件对话框**，不先弹一层自己的窗口
 *
 * 选到图才开截图弹窗 —— 裁剪范围要用图片本身，那一步需要界面；
 * 取消选择就什么都不发生。
 */
async function pickIconFile(inst: InstanceInfoDto) {
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({
      title: t("actions.pickImage"),
      multiple: false,
      filters: [{ name: "Image", extensions: ["png", "jpg", "jpeg", "webp"] }],
    });
    if (typeof path !== "string") return;
    iconPickPath.value = path;
    iconPickInst.value = inst;
  } catch (e) {
    showError(tErr(e));
  }
}

// ---------- 复制实例 ----------

/** 正在复制 / 待复制的实例；null 表示弹窗没开 */
const copyInst = ref<InstanceInfoDto | null>(null);
/** 新实例名，默认「原名 副本」 */
const copyName = ref("");

/**
 * 实例名是否已被占用
 *
 * 忽略大小写与首尾空白；改名时用 `exceptUuid` 排除实例自己。
 *
 * - `name`: 待检查的名字
 * - `exceptUuid`: 不参与比较的实例 uuid，可缺省
 *
 * # 返回值
 *
 * 已有实例重名时为 `true`
 */
function nameTaken(name: string, exceptUuid?: string): boolean {
  const n = name.trim().toLowerCase();
  if (!n) return false;
  return instances.value.some(
    (i) => i.uuid !== exceptUuid && i.name.trim().toLowerCase() === n,
  );
}

/** 新名字与已有实例重名 */
const copyConflict = computed(() => nameTaken(copyName.value));
/** 正在复制：弹窗不关，按钮全部禁用 */
const copyBusy = ref(false);

/**
 * 打开复制弹窗并预填新名字
 *
 * - `inst`: 要复制的实例
 */
function openCopy(inst: InstanceInfoDto) {
  copyInst.value = inst;
  copyName.value = t("copy.defaultName", { name: inst.name });
}

/** 关复制弹窗；复制中不许关 */
function closeCopy() {
  if (copyBusy.value) return;
  copyInst.value = null;
  copyName.value = "";
}

/** 整份复制实例目录；成功后刷新列表并提示 */
async function doCopy() {
  const inst = copyInst.value;
  const name = copyName.value.trim();
  if (!inst || !name || copyBusy.value || copyConflict.value) return;
  copyBusy.value = true;
  try {
    await api.copyInstance(inst.uuid, name);
    copyInst.value = null;
    copyName.value = "";
    await loadInstances();
    showToast(t("copy.done", { name }));
  } catch (e) {
    showError(tErr(e));
  } finally {
    copyBusy.value = false;
  }
}

/** 顶部工具栏的“修改分组”：直接开目标分组弹窗（源 = 当前多选的实例） */
function openMoveFromBar() {
  openMoveGroupPicker(null);
}

/**
 * 把给定的实例移动到指定分组（null = 默认分组）
 *
 * - `ids`: 要移动的实例 uuid
 * - `targetId`: 目标分组 uuid；null 表示默认分组
 */
async function moveInstancesToGroup(ids: string[], targetId: string | null) {
  const target = targetId ?? defaultGroupId.value;
  for (const uuid of ids) {
    const inst = instances.value.find((i) => i.uuid === uuid);
    if (inst && groupIdOf(inst) !== target) {
      await api.updateInstance(uuid, { group: targetId });
    }
  }
  closeCtxMenu();
  await loadInstances();
  collapsedGroups.value = { ...collapsedGroups.value, [target]: false };
  showToast(t("multi.moved", { count: ids.length }));
}

/** 多选删除 */
const showMultiDelete = ref(false);
const multiDeleteBusy = ref(false);

// 多选删除进度：整体进度可知（已完成 / 总数），单实例内部不可知
const multiDone = ref(0);
const multiTotal = ref(0);

/** 多选删除总进度百分比（0-100） */
const multiPct = computed(() => {
  if (!multiTotal.value) return 0;
  return Math.min(100, Math.round((multiDone.value / multiTotal.value) * 100));
});

function onMultiDelete() {
  closeCtxMenu();
  showMultiDelete.value = true;
}

async function doMultiDelete() {
  multiDeleteBusy.value = true;
  const ids = [...selectedIds.value];
  multiDone.value = 0;
  multiTotal.value = ids.length;
  // 逐条删：正忙（在下载 / 游戏在跑）的那几个会被后端拦住，先记下、删完一起提示，
  // 一条被拒不该把后面几条一起带走
  let failed = 0;
  let reason = "";
  try {
    for (const uuid of ids) {
      try {
        await api.deleteInstance(uuid);
        multiDone.value += 1;
      } catch (e) {
        failed += 1;
        if (!reason) reason = tErr(e);
      }
    }
  } finally {
    multiDeleteBusy.value = false;
    multiTotal.value = 0;
  }
  showMultiDelete.value = false;
  exitMultiSelect();
  await Promise.all([loadInstances(), loadGroups()]);
  showToast(t("multi.deleted", { count: ids.length - failed }));
  if (failed) showError(t("multi.deleteFailed", { count: failed, reason }));
}

/** 启动所有选中实例 */
async function multiLaunch() {
  if (offlineLaunchBlocked.value) {
    showError(t("err.offlineNeedPremium"));
    return;
  }
  const ids = [...selectedIds.value];
  closeCtxMenu();
  const launched = await launchMany(ids);
  exitMultiSelect();
  if (launched) showToast(t("multi.launched", { count: launched }));
}

// 点击空白处关闭菜单；Ctrl+A 全选当前列表
function onDocClick(e: MouseEvent) {
  if (ctxMenu.value) closeCtxMenu();
  if (!updateAssetOpen.value) return;
  // 点在下拉自身（触发器或选项）里不关；浮层已 Teleport 到 body，要按 ref 判
  if (e.target instanceof Element && e.target.closest(".update-asset-select")) return;
  if (e.target instanceof Node && updateAssetMenuEl.value?.contains(e.target)) return;
  updateAssetOpen.value = false;
}

/** 这一下是不是"全选"：Ctrl+A / Cmd+A；带 Shift / Alt 的组合不算 */
function isSelectAllKey(e: KeyboardEvent): boolean {
  if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey) return false;
  return e.key.toLowerCase() === "a";
}

function onDocKeyDown(e: KeyboardEvent) {
  if (!isSelectAllKey(e)) return;
  // 主页新闻与列表模式里没有"一排实例"可选，Ctrl+A 仍归页面自己的文字选择
  if (newsActive.value || mode.value === "list") return;
  // 光标在输入框 / 可编辑区里，或者有弹窗挡着：全选归它们自己
  const target = e.target as HTMLElement | null;
  if (target?.closest("input, textarea, [contenteditable], .monaco-editor")) return;
  if (document.querySelector(".modal-mask")) return;
  const ids = filteredInstances.value.map((inst) => inst.uuid);
  if (!ids.length) return;
  e.preventDefault();
  closeCtxMenu();
  enterMultiSelect(ids);
  showToast(t("multi.selectAllDone", { count: ids.length }));
}

/** 刷新实例列表并选中给定实例；添加 / 整合包安装完成后调用 */
async function adoptAddedInstance(uuid: string) {
  await Promise.all([loadInstances(), loadGroups()]);
  const inst = instances.value.find((i) => i.uuid === uuid);
  if (inst) select(inst);
}

/** 添加实例窗口创建成功后（跨窗口存储通知），刷新并选中新实例 */
async function onAddedInstanceStorage(newValue: string | null) {
  if (!newValue) return;
  await adoptAddedInstance(newValue);
}

/** 上面那条通知的退订函数（挂载时订阅，卸载时摘掉） */
let unlistenAdded: (() => void) | null = null;

const showRename = ref(false);
const renameName = ref("");

/** 新名字与已有实例重名；实例自己不算 */
const renameConflict = computed(() => {
  const self = selected.value;
  return !!self && nameTaken(renameName.value, self.uuid);
});
const renameBusy = ref(false);
const showDelete = ref(false);
const deleteBusy = ref(false);

function onAction(id: ActionId) {
  if (!selected.value) return;
  switch (id) {
    case "rename":
      renameName.value = selected.value.name;
      showRename.value = true;
      break;
    case "delete":
      // 运行中 / 有任务占着（下载、扫描、导出、生成）就不让删：后端也会拦，这里先把原因说清楚
      if (selected.value.running) {
        showError(t("err.instanceRunning"));
        break;
      }
      if (selected.value.busy) {
        showError(t("err.instanceBusy"));
        break;
      }
      showDelete.value = true;
      break;
    case "manageResource":
      // 跳转到资源管理窗口；它是**一个实例一个**的窗口族，实例必须带上（窗口身份由它派生），
      // 已经在时只聚焦，所以重复点不会开出第二个
      openWindow("resource", { uuid: selected.value.uuid });
      break;
    case "addResource":
      // 跳转到添加资源窗口；它也是**一个实例一个**的窗口族，实例必须带上
      openWindow("add_resource", { uuid: selected.value.uuid });
      break;
    case "viewLog":
      // 日志只在独立窗口里看（主页面不展示日志内容）
      openLogWindow();
      break;
    case "openFolder":
      // 打开的是**实例目录**（instances/<实例名>/），不是游戏目录 .minecraft
      void openInstanceDirOf(selected.value);
      break;
    case "editConfig":
      // 配置文件窗口也是**一个实例一个**的窗口族，实例必须带上
      openWindow("config", { uuid: selected.value.uuid });
      break;
    case "export":
      openExportWindow();
      break;
    default:
      showToast(t("actions.wip", { name: t(ACTION_LABELS[id]) }));
  }
}

/**
 * 在桌面给实例建一个快捷方式
 *
 * 快捷方式指向启动器本体并带 `--game <uuid>`，双击等于「启动这个实例」。
 *
 * - `instance`: 目标实例
 */
async function createShortcutOf(instance: InstanceInfoDto) {
  try {
    await createShortcut(instance.uuid);
    showToast(t("actions.shortcutOk", { name: instance.name }));
  } catch (e) {
    showError(tErr(e));
  }
}

/** 在文件管理器里打开某个实例的目录；失败时把后端错误串提示出来 */
async function openInstanceDirOf(instance: InstanceInfoDto | null) {
  if (!instance) return;
  try {
    await openInstanceDir(instance.uuid);
  } catch (e) {
    showError(tErr(e));
  }
}

/** 全局搜索触发的实例动作：能复用既有入口的复用，其余在这里分派 */
function runGlobalSearchAction(id: GlobalSearchActionId) {
  const inst = selected.value;
  if (!inst) return;
  switch (id) {
    case "launch":
      if (!inst.running) onLaunchAction();
      break;
    case "stop":
      if (inst.running) onLaunchAction();
      break;
    case "cancelLaunch":
    case "cancelPrepare":
      onLaunchAction();
      break;
    case "launchDebugger":
      launchDebugger();
      break;
    case "manageResource":
      openWindow("resource", { uuid: inst.uuid });
      break;
    case "addResource":
      openWindow("add_resource", { uuid: inst.uuid });
      break;
    case "viewMods":
      openWindow("resource", { uuid: inst.uuid, category: "mods" });
      break;
    case "viewLog":
      openWindow("log", { uuid: inst.uuid });
      break;
    case "editConfig":
      openWindow("config", { uuid: inst.uuid });
      break;
    case "export":
      openWindow("export", { uuid: inst.uuid });
      break;
    case "cloudSync":
      openWindow("cloud", { uuid: inst.uuid });
      break;
    case "serverInstance":
      if (inst.modpackType === "serverpack") showError(t("err.serverInstanceFromServer"));
      else openWindow("server_instance", { uuid: inst.uuid });
      break;
    case "openServerPack":
      openWindow("server_pack", { uuid: inst.uuid });
      break;
    case "shortcut":
      void createShortcutOf(inst);
      break;
    case "copy":
      openCopy(inst);
      break;
    case "rename":
      onAction("rename");
      break;
    case "delete":
      onAction("delete");
      break;
    case "changeIcon":
      void pickIconFile(inst);
      break;
    case "clearBlockIcon":
      void clearBlockIcon(inst);
      break;
    case "clearCustomIcon":
      void clearCustomIcon(inst);
      break;
  }
}

/** 展开并定位到某个分组：切到分组视图、展开侧栏与分组，再滚到分组标题 */
function revealGroup(groupId: string) {
  if (mode.value !== "group") setViewMode("group");
  newsActive.value = false;
  if (sidebarCollapsed.value) collapseSidebar(false);
  collapsedGroups.value = { ...collapsedGroups.value, [groupId]: false };
  window.setTimeout(() => sidebarRef.value?.scrollToGroup(groupId), 220);
}

/** 展开实例设置并滚到某个设置项；列表模式先展开设置面板 */
async function revealInstanceSetting(anchor: string) {
  if (!selected.value) return;
  newsActive.value = false;
  if (mode.value === "list") settingsOpen.value = true;
  await nextTick();
  const scroll = () => document.getElementById(anchor)?.scrollIntoView({ block: "center", behavior: "smooth" });
  if (mode.value === "list") window.setTimeout(scroll, 220);
  else scroll();
}

/** 全局搜索指令：跟着当前选中实例重建，标题与关键词已本地化 */
const globalSearchCommands = computed(() =>
  buildGlobalSearchCommands({
    instance: selected.value
      ? {
          uuid: selected.value.uuid,
          name: selected.value.name,
          modpackType: selected.value.modpackType,
        }
      : null,
    main: {
      instance: selected.value,
      run: runGlobalSearchAction,
      availability: {
        launch: !isLaunching.value && !isPreparing.value && !offlineLaunchBlocked.value,
        debugger: renderdocSupported && canLaunchMenu.value,
        launching: isLaunching.value,
        preparing: isPreparing.value,
      },
      instances: lockActive.value ? lockedInstances.value : instances.value,
      groups: groups.value.map((item) => ({ uuid: item.id, name: item.name })),
      groupIdOf: (inst) => groupIdOf(inst),
      groupNameOf: (inst) => groupNameOf(groupIdOf(inst)),
      selectInstance: (uuid) => {
        const inst = instances.value.find((item) => item.uuid === uuid);
        if (inst) select(inst);
      },
      revealGroup,
      revealSetting: revealInstanceSetting,
    },
  }),
);

async function doRename() {
  if (!selected.value || renameConflict.value) return;
  renameBusy.value = true;
  try {
    const ok = await api.renameInstance(selected.value.uuid, renameName.value);
    if (ok) {
      showRename.value = false;
      await loadInstances();
      showToast(t("actions.rename"));
    }
  } catch (e) {
    // 重名等核心错误直接提示
    showError(tErr(e));
  } finally {
    renameBusy.value = false;
  }
}

async function doDelete() {
  if (!selected.value) return;
  deleteBusy.value = true;
  try {
    await api.deleteInstance(selected.value.uuid);
    showDelete.value = false;
    selected.value = null;
    await Promise.all([loadInstances(), loadGroups()]);
  } catch (e) {
    // 删除失败（如文件被占用）直接提示
    showError(tErr(e));
  } finally {
    deleteBusy.value = false;
  }
}

// ================= 启动器功能入口（顶部栏） =================

const features: Array<{ id: FeatureId; icon: string }> = [
  { id: "settings", icon: "gear" },
  { id: "stats", icon: "chart" },
  { id: "collect", icon: "star" },
  { id: "help", icon: "book" },
];

// ================= 拖拽文件：逻辑见 composables/useFileDrop =================

/**
 * 认出拖入 / 命令行给入的一个路径是什么，再交给对应窗口
 *
 * 快捷方式 → 「账户管理」预填地址；服务器包 → 直接导入；整合包与文件夹 → 「添加实例」。
 *
 * - `path`: 本机绝对路径
 */
async function openFromPath(path: string) {
  // 压缩包按后缀直接开「添加实例」：探测要开一次包，1GB 的包要等好几秒，
  // 拖进来会觉得"窗口迟迟不出来"。服务器包改由读条目那一步顺手识别
  if (isArchivePath(path)) {
    openWindow("add", { drop: { path, kind: "archive" } });
    return;
  }
  let probe: { kind: string; url: string };
  try {
    probe = await commands.windows.probeDrop(path);
  } catch (e) {
    showError(tErr(e));
    return;
  }
  if (probe.kind === "shortcut" && probe.url) {
    openWindow("account", { drop: { path, kind: "shortcut", url: probe.url } });
    return;
  }
  if (probe.kind === "serverPack") {
    showToast(t("serverPack.importing"));
    try { await commands.export.importServerPack(path); } catch (e) { showError(tErr(e)); }
    return;
  }
  if (probe.kind !== "folder" && probe.kind !== "archive") {
    showError(t("drop.notModpack"));
    return;
  }
  openWindow("add", { drop: { path, kind: probe.kind } });
}

/**
 * 拖入的文件 / 文件夹 / 登录卡片
 *
 * - **网页卡片**：地址已经在 DOM 给的数据里，直接开「账户管理」预填；
 * - **文件**：路径由路径桥补上后交给 `openFromPath` 认类型。
 *
 * 多个文件只取第一个。
 */
async function onFilesDropped(payload: FileDropPayload) {
  // 拖入多个文件时整次拒绝，不能取第一个偷偷继续
  if (payload.paths.length > 1) {
    showToast(t("drop.multiple"));
    return;
  }
  if (payload.url) {
    openWindow("account", { drop: { path: "", kind: "shortcut", url: payload.url } });
    return;
  }
  const first = payload.paths[0];
  if (!first) {
    // 路径桥没把真实路径送回来：说一声，别静默什么都不做
    showError(t("drop.noPath"));
    return;
  }
  await openFromPath(first);
}

const { fileDragOver, dragKind } = useFileDrop(onFilesDropped);

/**
 * 拖入遮罩的标题：按这次拖的是哪一档选，见 useFileDrop 的 DragKind
 *
 * 悬停阶段拿不到文件名，所以"整合包"只在 MIME 认得出来时才算。
 */
const DROP_TITLE_KEYS: Record<string, string> = {
  text: "drop.titleLogin",
  archive: "drop.titleArchive",
  folder: "drop.titleFolder",
  files: "drop.titleFiles",
};
const dropTitleKey = computed(() => DROP_TITLE_KEYS[dragKind.value] ?? DROP_TITLE_KEYS.files);

// ---- 添加分组弹窗 ----
const showAddGroup = ref(false);
const groupName = ref("");
const groupError = ref("");
const groupAdding = ref(false);

// ================= 服务器 MOTD 卡片 =================
// 地址来源、竞态保护与定时刷新见 composables/useMotd；卡片外观在 components/MotdCard.vue，
// 本窗口的悬浮卡、实例详情卡与资源窗口服务器列表上方那张三处共用同一份

// ---- 客户端设置，存在 gui_config.client：MOTD 卡片显示与自动刷新间隔 ----
const clientConfig = ref<ClientConfig>({
  motdCard: true,
  motdInterval: 15,
  loginLockOn: false,
  loginLock: [],
  autoJoin: false,
  accountCheck: true,
  autoSaveNotice: true,
  autoEnterSave: false,
  commandNotice: true,
  autoJoinServer: "",
  motdServer: "",
  lockInstances: [],
  lockClient: false,
  customHome: false,
  customHomeUrl: "",
  customHomeAutoUpdate: true,
  topbar: {
    home: null,
    settings: null,
    stats: null,
    collect: null,
    help: null,
    account: null,
    gamepad: null,
    download: null,
    modpack: null,
    resource: null,
    java: null,
    lobby: null,
  },
  customCssOn: false,
  customCss: [],
  customPageOn: false,
  customPageId: "",
  customPages: [],
  musicOn: false,
  musicSource: "",
  animations: true,
  windowEffect: "none",
  windowOpacity: 85,
  programIcon: "",
});

/** 顶部栏各入口的显示状态：自定义主页面生效时默认只留主页 / 设置 / 账户 / 手柄 / 下载 */
const topbarVisible = computed(() => resolveTopbar(clientConfig.value, useCustomHome.value));

/** 顶部栏功能入口：按显示状态过滤，隐藏的入口不占位 */
const topbarFeatures = computed(() => features.filter((f) => topbarVisible.value[f.id]));

// ---- 实例锁定：只能使用锁定的实例，入口在设置窗口「客户端设置 → 实例锁定」 ----
/** 锁定的实例 uuid 列表；空列表 = 未锁定 */
const lockUuids = computed(() => clientConfig.value.lockInstances);
/** 当前还存在的锁定实例；锁定时主窗口只允许在这些实例里切换 */
const lockedInstances = computed(() =>
  instances.value.filter((inst) => lockUuids.value.includes(inst.uuid)),
);
/** 锁定 uuid 集合，给选中与右键拦截用 */
const lockSet = computed(() => new Set(lockUuids.value));
/** 锁定是否生效：列表非空且至少还有一个实例在；全都不在了走 lockMissing 的错误页 */
const lockActive = computed(() => lockUuids.value.length > 0 && lockedInstances.value.length > 0);
/** 实例列表是否已加载过：区分「还在加载」与「确实没有这个实例」，避免启动瞬间闪错误页 */
const instancesLoaded = ref(false);
/**
 * 没有实例：内容区只剩启动器主页（见模板的空实例分支），主页因此关不掉
 *
 * 要等列表加载完再判：启动瞬间 instances 还是空的，按它锁会把"启动页 = 实例列表"顶成主页
 */
const homeLocked = computed(() => instancesLoaded.value && instances.value.length === 0);
// 空实例时强制停在主页：删掉最后一个实例、或启动页设成列表，都回落到这里
watch(homeLocked, (locked) => {
  if (locked) newsActive.value = true;
}, { immediate: true });
/** 锁定的实例一个都不存在了，例如整合包作者的实例目录被删 / 改名：主窗口整块换成错误页 */
const lockMissing = computed(
  () => instancesLoaded.value && lockUuids.value.length > 0 && lockedInstances.value.length === 0,
);
/** 锁定生效时强制按列表模式渲染；只覆盖渲染，不写回 gui_config，解锁后自动回到原模式 */
const effectiveMode = computed<ViewMode>(() => (lockActive.value ? "list" : mode.value));

// 显示模式切换（设置里改 / 锁定生效）时整块淡入，侧栏同时从 0 宽展开
watch(effectiveMode, () => playModeSwap());

/**
 * 分组模式下把选中的实例滚进侧栏视野
 *
 * 选中项不一定来自点侧栏某一行：启动时恢复上次选中、新建 / 导入实例后自动选中、
 * 命令行或 `mml:` 协议指定实例、从列表模式切回分组模式，都可能把选中项设到列表可视区
 * 下方。`nearest` 只在看不见时滚，所以点已经露出来的行不会跟着跳。
 *
 * 启动时还要等启动页关掉：主界面整块挂在 `splashVisible` 为假的 v-else 里，
 * 启动页没关之前侧栏还不存在，这时候滚会落空。
 */
watch(
  [() => selected.value?.uuid, effectiveMode, splashVisible],
  ([uuid, current, splash]) => {
    if (!uuid || current !== "group" || splash) return;
    // 等侧栏按新的分组展开状态重算行表后再滚
    void nextTick(() => sidebarRef.value?.scrollToInstance(uuid, "nearest"));
  },
);

// 锁定生效时当前选中项必须在锁定列表内；还停在别处（比如上次退出时选的另一个）就换到
// 第一个仍存在的锁定实例。不走 select()——那会关掉启动器主页。
watch(
  [
    lockActive,
    () => selected.value?.uuid,
    () => lockedInstances.value.map((item) => item.uuid).join("|"),
  ],
  () => {
    if (!lockActive.value) return;
    if (selected.value && lockSet.value.has(selected.value.uuid)) return;
    const inst = lockedInstances.value[0];
    if (!inst) return;
    selected.value = inst;
    setSelectedInstance(inst.uuid);
  },
);

// ---- 登录方式锁定：账户选择列表只显示锁定类型，当前账户被滤掉就取消选择 ----
/** 锁定的登录类型；总开关关闭或列表为空时不过滤 */
const lockedTypes = computed(
  () =>
    new Set(
      clientConfig.value.loginLockOn
        ? clientConfig.value.loginLock.map((e) => e.ty)
        : [],
    ),
);

/** 过滤后的账户列表（传给顶栏选择器） */
const visibleAccounts = computed(() => {
  const lock = lockedTypes.value;
  const list = accounts.value;
  return lock.size ? list.filter((a) => lock.has(a.authType)) : list;
});

watch([lockedTypes, currentAccount], ([lock, acc]) => {
  if (lock.size && acc && !lock.has(acc.authType)) void clearCurrentAccount();
});

// 两处 MOTD 卡片：最上方那张查客户端设置的全局地址，实例「自定义服务器」里那张查
// 实例自己配的地址；地址来源、竞态保护与定时刷新都在这里
const {
  motdInfo,
  motdLoading,
  instMotd,
  instMotdLoading,
  motdCardVisible,
  refreshMotd,
  restartMotdTimer,
} = useMotd({ clientConfig, selected, argsOf });

/** 设置窗口保存 client 后广播：实时更新卡片显隐与刷新间隔 */
function onClientConfig(c: ClientConfig) {
  clientConfig.value = c;
  // 没配地址就没东西可查，卡片不显示
  motdCardVisible.value = c.motdCard && !!c.motdServer.trim();
  restartMotdTimer();
  void refreshMotd();
  // 「启用自定义主页面」开关在这里；enabled 由 status 现算，顺手回拉一次
  void loadCustomHome();
}

// ================= 事件订阅 =================

const unlistens: Array<() => void> = [];
/** 组件是否已卸载：异步订阅回来时据此当场退订，别塞进已经清空的列表 */
let gone = false;

/** 登记一个异步订阅；订阅返回前组件已卸载时立即退订 */
function trackAsync(subscribing: Promise<() => void>) {
  subscribing
    .then((unlisten) => {
      if (gone) unlisten();
      else unlistens.push(unlisten);
    })
    .catch(() => {
      /* 订阅失败（窗口已销毁）无需处理 */
    });
}

// 整合包安装任务：进度本身已交给标题栏上的 ModpackTitleIndicator 指示器，
// 这里只借它做一件事 —— 安装成功后刷新实例列表并选中刚装好的那个，即 adoptAddedInstance。
// 所以不取 status，只用 init 返回的订阅。
const { init: initModpackStatus } = useModpackStatus(false, adoptAddedInstance);

/**
 * 应用一条启动阶段事件
 *
 * - `e`: 后端 `launch-state` 的快照
 */
function applyLaunchState(e: StateEvent) {
  // 用户取消：后端不算失败，只把启动态收回去
  if (e.state === "cancelled") {
    clearLaunching(e.uuid);
    if (e.uuid === selected.value?.uuid) {
      statusText.value = t("launch.ready");
      launchStage.value = "";
      statePct.value = null;
    }
    return;
  }
  // 进程起来之后推 end / post：按钮从「启动中」转「运行中」。
  // 其余状态可能是别处发起的启动（资源窗口右键「进入存档」），要置成启动中，
  // 否则主界面不知道有人在启动，按钮一直停在「启动游戏」
  if (e.state === "end" || e.state === "post") {
    markStarted(e.uuid);
    // 进程起来的这一刻内核记了一次启动，列表 / 详情里的次数要立刻跟上
    if (e.state === "end") void refreshStats();
  } else {
    markLaunching(e.uuid);
  }
  if (e.uuid !== selected.value?.uuid) return;
  statusText.value = stateText(e.state);
  launchStage.value = e.state;
  statePct.value = e.progress ?? null;
}

/**
 * 主动补一次当前启动阶段
 *
 * 窗口重载、或在启动中途才切回主窗口时，事件可能已经错过；后端留了最后一份快照。
 *
 * - `uuid`: 要查询的实例
 */
async function syncLaunchState(uuid: string) {
  try {
    const state = await api.launchState(uuid);
    if (state) applyLaunchState(state);
  } catch {
    // 查询失败不影响界面，后续事件仍会推进
  }
}

/**
 * 订阅启动状态事件；失败时重试，避免主窗口启动早期注册失败后再也收不到启动信号
 *
 * - `attempt`: 当前第几次尝试
 */
function listenLaunchState(attempt = 0) {
  onLaunchState(applyLaunchState)
    .then((fn) => {
      if (gone) fn();
      else unlistens.push(fn);
    })
    .catch((error) => {
      if (attempt < 5) {
        window.setTimeout(() => listenLaunchState(attempt + 1), 400);
      } else {
        console.error("[MainWindow] 启动状态事件订阅失败", error);
      }
    });
}

async function subscribeEvents() {
  listenLaunchState();
  const fns = await Promise.all(
    [
      onGameExit((e) => {
      // 先收状态：后台实例退出时也要把按钮/绿点放开，不能只在选中时才清
      clearLaunching(e.uuid);
      // 非 0 退出：不管退出的是不是当前选中的实例，都自动开日志看崩溃；
      // 日志窗口本来就开着时，退出码提示交给它自己，主窗口不再弹一次
      if (e.code !== 0) void reportCrashExit(e.uuid, e.code);
      // 这一局的时长 / 次数刚记进内核统计；后台实例退出也要重拉，别只认当前选中的那个
      void refreshStats();
      if (e.uuid !== selected.value?.uuid) return;
      statusText.value =
        e.code === 0 ? t("launch.exited") : t("launch.exitedCode", { code: e.code });
      launchStage.value = "";
      statePct.value = null;
    }),
    onJavaMissing((java) => {
      javaMissing.value = java;
    }),
    onLaunchError((e) => {
      if (e.uuid) {
        clearLaunching(e.uuid);
        // 失败也记一次启动，次数与失败数都要重拉
        void refreshStats();
      }
      // 同上：失败的结论不能只写在那行状态里，它随 running 一起消失
      showError(e.message);
      if (e.uuid && e.uuid !== selected.value?.uuid) return;
      statusText.value = t("launch.failed");
      launchStage.value = "";
      statePct.value = null;
    }),
    // 后台补全失败：界面上只有按钮回到「启动游戏」，失败原因靠这条事件弹框说明
    onPrepareError((e) => {
      prepareError.value = { uuid: e.uuid ?? "", message: e.message };
    }),
    // 关窗后进程留在后台，再启动一次 exe 会把参数转过来：窗口已经开着不会重新初始化，
    // 只能在这里再取一次待办
    onStartArg(() => {
      void handleStartArg();
    }),
    onInstanceChange(() => {
      loadInstances();
      loadGroups();
    }),
    // 设置里增删云同步服务器：重新探测，主窗口的云同步入口跟着显隐
    onCloudServerChange(() => {
      void testCloudServers();
    }),
    // 自定义主页面导入 / 删除：该动作不改 gui_config，client-config-change 不会发
    onCustomHomeChange(() => {
      void loadCustomHome();
    }),
    // Java 列表变更：添加 / 删除 / 配置加载完成，都重新拉取
    onJavaChange(() => {
      loadJava();
    }),
    // 显示模式在设置窗口改：多窗口模式下这里是另一个 webview，只能靠这条广播同步
    onGuiViewModeChange((v) => {
      viewMode.value = v;
    }),
    // 侧栏位置同理：不广播的话设置里选了「右侧」，主窗口仍停在左边
    onGuiSidebarSideChange((side) => {
      sidebarSide.value = side;
    }),
    ].map((p) =>
      p.catch((error) => {
        console.error("[MainWindow] 事件订阅失败", error);
        return null;
      }),
    ),
  );
  unlistens.push(...fns.filter((fn): fn is () => void => fn !== null));
}

// ================= 初始化 =================

// 只初始化一次：load-done 事件与下面的状态查询兜底可能先后到达
let inited = false;

/** 启动时读一次配置：首启判断与客户端设置都用它 */
const configReady = loadGuiConfig();

/** 首启向导：语言 → 旧数据 → 主页面设置 */
const firstRun = ref(false);
/** 第一步（语言）弹窗是否显示中 */
const langSetup = ref(false);
/** 语言那一步是否已经结束 */
const langDone = ref(false);
/** 等语言那一步答完；不是首次启动时由 checkFirstRun 立刻解开 */
let langSettled: (() => void) | null = null;
const langReady = new Promise<void>((resolve) => (langSettled = resolve));

/** 首次启动的「发现旧数据」弹窗数据（非空 = 弹窗显示中） */
const oldData = ref<{ colormc: ColorMcInfoDto | null; minecraft: MinecraftInfoDto | null } | null>(
  null,
);
/** 弹窗"已结束"信号：答完或直接关掉时解开 */
let oldDataSettled: (() => void) | null = null;
/** 旧数据探测已经有结论，不管有没有要问的 */
let oldDataChecked = false;

/** 主页面设置弹窗是否打开；旧数据那段询问结束后出现 */
const firstRunSetup = ref(false);
/** 在旧数据向导中选定、等首启最后「完成」才执行的方案 */
const firstRunPlan = ref<FirstRunOldDataPlan | null>(null);
/** 非空表示正在执行旧数据处理；兼容模式完成后会自动重启 */
const firstRunApplyPlan = ref<FirstRunOldDataPlan | null>(null);

/**
 * 判断要不要走首启向导：没有 gui_config.json 才算首次启动
 *
 * 用启动时第一次读到的标记（见 startupIsFresh）：初始化会写配置，之后再问后端永远是
 * 非首次。客户端被锁时整段跳过 —— 服主已经把界面定好，别再弹。非首次启动要立刻解开
 * `langReady`，否则 doInit 会一直等在加载页上。
 */
async function checkFirstRun() {
  const cfg = await configReady;
  if (!startupIsFresh() || cfg?.client.lockClient) {
    endLang();
    return;
  }
  firstRun.value = true;
  langSetup.value = true;
}

/** 语言那一步结束：收起弹窗，后面的步骤接着走 */
function endLang() {
  langDone.value = true;
  langSettled?.();
  langSettled = null;
}

/**
 * 首启向导往下走一步：语言与旧数据都问过了，就进主页面设置
 *
 * 三个步骤的顺序在这里定：语言 → 旧数据 → 主页面设置。旧数据没探测到就跳过那一步；
 * 选了 .minecraft 兼容模式则直接去执行旧数据处理并重启，不走主页面设置。
 */
function advanceFirstRun() {
  if (!firstRun.value || !langDone.value || !oldDataChecked || oldData.value) return;
  // 兼容模式的按钮已经写明「重启启动器」，直接进执行流程并重启，不再弹主页面设置
  if (firstRunPlan.value?.minecraft?.mode === "compat") {
    void onFirstRunDone();
    return;
  }
  firstRunSetup.value = true;
}

/** 语言弹窗关闭：进入下一步 */
function onLangClosed() {
  langSetup.value = false;
  endLang();
  advanceFirstRun();
}

/** 跳过 / 不导入类选择只落"问过了"标记，下次启动不再询问 */
async function markOldDataSkipped(plan: FirstRunOldDataPlan | null) {
  if (plan?.colorMc?.mode === "skip") {
    try {
      await api.skipColorMc();
    } catch {
      /* 标记写不上不挡完成，下次启动顶多再问一次 */
    }
  }
  if (plan?.minecraft?.mode === "skip") {
    try {
      await api.skipMinecraft();
    } catch {
      /* 标记写不上不挡完成，下次启动顶多再问一次 */
    }
  }
}

/** 方案里是否有需要搬运 / 导入的内容；只有跳过选择时不需要进度弹窗 */
function oldDataNeedsWork(plan: FirstRunOldDataPlan | null) {
  return (
    !!plan &&
    ((!!plan.colorMc && plan.colorMc.mode !== "skip") ||
      (!!plan.minecraft && plan.minecraft.mode !== "skip"))
  );
}

/** 执行旧数据方案：跳过只落标记，复制 / 移动 / 导入 / 兼容进执行弹窗 */
async function runOldDataPlan(plan: FirstRunOldDataPlan | null) {
  if (!plan) return;
  await markOldDataSkipped(plan);
  if (oldDataNeedsWork(plan)) firstRunApplyPlan.value = plan;
}

/**
 * 首启向导走完
 *
 * 向导里语言与窗口模式只改了内存（见 FirstRunLanguage），这里落盘一次；主题没在向导里
 * 问过，按「跟随系统」存，别把此刻解析出来的明暗固化下来。落盘后 is_fresh 变 false，
 * 向导不再出现。
 */
async function onFirstRunDone() {
  firstRunSetup.value = false;
  if (!firstRun.value) return;
  const plan = firstRunPlan.value;
  firstRunPlan.value = null;
  firstRun.value = false;
  await saveGuiConfig({
    locale: locale.value,
    theme: "System",
    windowMode: multiWindow.value ? "Multi" : "Single",
  });
  // 「前一步只收集选择，最后完成才执行」：不迁移只落标记，其余进执行弹窗做进度；兼容模式做完自动重启
  await runOldDataPlan(plan);
}

/**
 * 问后端有没有可迁移的旧数据（ColorMC / .minecraft），**在加载期间问，主页面之前**
 *
 * 探测只读几个目录项、不依赖内核，所以挂载时就能发起（见 onMounted），与核心加载并行；
 * 一旦要弹窗，就**等用户答完**才放行主界面 —— 加载页继续盖着，见 doInit。
 * 两边都已问过（标记文件存在）或本机都没有时返回 null，直接放行。
 */
async function checkOldData() {
  try {
    const [colormc, minecraft] = await Promise.all([api.checkColorMc(), api.checkMinecraft()]);
    if (!colormc && !minecraft) return;
    oldData.value = { colormc, minecraft };
    await new Promise<void>((resolve) => {
      oldDataSettled = resolve;
    });
  } catch {
    oldData.value = null;
  } finally {
    oldDataChecked = true;
    advanceFirstRun();
  }
}

/** 旧数据向导点了下一步：首启时推迟到「完成」执行；老用户配置已落盘，直接执行方案 */
async function onOldDataNext(plan: FirstRunOldDataPlan) {
  firstRunPlan.value = firstRun.value ? plan : null;
  oldData.value = null;
  // 无论首启还是已有配置的老用户，跳过 / 不导入都立刻落标记，避免下次启动又弹
  await markOldDataSkipped(plan);
  if (!firstRun.value && oldDataNeedsWork(plan)) firstRunApplyPlan.value = plan;
  oldDataSettled?.();
  oldDataSettled = null;
}

/**
 * 有一节搬完了数据
 *
 * 账户已经写进账户模块，重拉列表就能看到。ColorMC 那节是"文件夹搬进来"的，运行中的
 * 核心**不会**重新扫实例目录，见 windows/colormc.rs，重拉只是万一被文件监听捡到了能
 * 立刻显示；.minecraft 那节走实例 API 建实例，重拉就能看到。
 */
function onOldDataDone() {
  void loadInstances();
  void loadGroups();
  // ColorMC 迁移会合并账户，顶栏的账户列表要跟着刷新
  void loadAccounts();
}

/**
 * 首启向导的两个任务都在**建组件时**发起（此刻还在加载页上），与核心加载并行：
 * 先判断要不要问语言，再探测有没有可迁移的旧数据；`doInit` 里依次 await 它们，
 * 都答完才关启动页 —— 于是整个向导都跑在主页面之前。
 */
void checkFirstRun();
void checkUpdate();
const oldDataReady = checkOldData();

async function doInit() {
  if (inited) return;
  inited = true;
  try {
    // 统计在这一步重拉一次：挂在 onMounted 上的那次可能早于核心加载完成，只拿到空表
    // 逐项 await 是为了让启动页下方能跟着显示当前读的是哪一步
    setSplashStage("init.stage.instances");
    await loadInstances();
    setSplashStage("init.stage.groups");
    await loadGroups();
    setSplashStage("init.stage.java");
    await loadJava();
    setSplashStage("init.stage.customHome");
    await loadCustomHome();
    setSplashStage("init.stage.stats");
    await refreshStats();
    restoreSelection();
    // 首启向导在主页面**之前**：先语言、再旧数据，都答完才关启动页。
    // 配置也在这里等一次：顶栏的显示开关要用它，别先画一版全显示的顶栏再跳
    setSplashStage("init.stage.config");
    const cfg = await configReady.catch(() => null);
    if (cfg?.client) onClientConfig(cfg.client);
    setSplashStage("init.stage.firstRun");
    await langReady;
    setSplashStage("init.stage.oldData");
    await oldDataReady;
    closeSplash();
    // 自定义主页面网络升级：配置、主页状态与 HTTP 客户端都就绪后再检查，
    // 有更新会弹升级窗口；失败只当没检查过，不挡启动
    void autoCheckCustomHomeUpdate(cfg?.client ?? null);
    // 启动后异步探测云同步服务器，离线只提示，不挡启动
    void testCloudServers();
    // 启动参数（命令行 / 协议）留到实例表就绪之后再执行
    void handleStartArg();
    loadVersions();
    loadNews();
  } catch (e) {
    // 初始化失败：关闭启动页并显示错误页
    closeSplash(String(e));
  }
}

/** 是否存在可用的云同步服务器；启动探测与服务器增删时更新 */
const cloudReady = ref(false);

/** 启动时探测云同步服务器，失败的服务器用一条提示汇总 */
async function testCloudServers() {
  try {
    const list = await commands.settings.cloudTestServers();
    cloudReady.value = list.some((item) => item.online);
    // 顺手把全部云服务器的状态测一遍并缓存，设置页打开时直接显示，不再等一轮
    void commands.settings.cloudServerStatuses(false).catch(() => {});
    const offline = list.filter((item) => !item.online).map((item) => item.name);
    if (offline.length) {
      showToast(t("cloud.startupOffline", { names: offline.join("、") }));
    }
  } catch {
    // 没配置服务器或后端未就绪时不打扰用户
    cloudReady.value = false;
  }
}

/** 初始化失败反馈：打开 GitHub Issues */
function openFeedback() {
  api.openUrl(ISSUES_URL);
}

// ================= 数据加载 =================

async function loadInstances() {
  const list = await api.getInstances();
  // 启动中的实例后端还没登记成运行中，别让它在这一刻变回可点。
  // 后端 DTO 也带 launching：窗口重载 / 事件错过时靠它恢复按钮。
  // 列表是当前真相：launching 由后端按"进程没起来"判定，事件错过时也能恢复 / 清掉
  const active = new Set(list.filter((i) => i.launching).map((i) => i.uuid));
  launching.value = active;
  instances.value = list.map((i) => (active.has(i.uuid) ? { ...i, running: true } : i));
  instancesLoaded.value = true;
  // 保留当前选中；不自动选中实例（默认停在启动器主页）
  if (selected.value) {
    const now = instances.value.find((i) => i.uuid === selected.value?.uuid);
    if (now) selected.value = now;
    else selected.value = null;
  }
  if (selected.value) void syncLaunchState(selected.value.uuid);
}

/**
 * 启动时按 gui_config 恢复上次选中的实例
 *
 * 故意不走 select()：那会把 newsActive 置 false，而启动页设成「启动器主页」时应停在主页。
 */
function restoreSelection() {
  const uuid = selectedInstance.value;
  if (!uuid) return;
  selected.value = instances.value.find((i) => i.uuid === uuid) ?? null;
}

async function loadGroups() {
  try {
    groupList.value = await api.getGroups();
  } catch {
    groupList.value = [];
  }
}

async function loadJava() {
  try {
    javas.value = await api.getJavaList();
    // 空 javaName 表示「自动」：由 core 按版本要求的 Java 主版本去挑，不用列表里第一个
  } catch {
    javas.value = [];
  }
}

async function loadVersions() {
  try {
    versions.value = await api.getVersions();
  } catch {
    versions.value = [];
  }
}

// F5：重拉实例、分组与版本列表；启动状态与日志不走这里（那是运行时状态，不是"数据"）
useRefreshKey(async () => {
  await Promise.all([loadInstances(), loadGroups(), loadVersions()]);
});

// ================= 启动 =================
// 不弹窗：启动中按钮里是阶段 + 进度，运行中显示「运行中」；
// 两种状态下悬停都会换成动作（取消启动 / 关闭游戏），点击即执行

/**
 * 正在启动中的实例 uuid
 *
 * 后端要到**进程真正起来**才把实例算作运行中（`is_running`），检查 / 下载那段窗口期它还是
 * false；这期间只要列表刷新一次，按钮就会变回可点，于是能重复点出两次启动。界面靠这一份顶住：
 * 启动失败、进程退出、IPC 报错时摘掉。
 */
const launching = ref<Set<string>>(new Set());

/**
 * 同步实例的运行标记
 *
 * - `uuid`: 实例 uuid
 * - `running`: 是否运行中
 */
function setInstanceRunning(uuid: string, running: boolean) {
  const inst = instances.value.find((i) => i.uuid === uuid);
  if (inst) inst.running = running;
  // selected 可能是上一次列表刷新留下的旧对象，按钮读的是它
  if (selected.value?.uuid === uuid) selected.value.running = running;
}

/**
 * 记下一次启动尝试，并把该实例的按钮按住
 *
 * - `uuid`: 实例 uuid
 */
function markLaunching(uuid: string) {
  // Set 要整体换掉才会触发响应式
  launching.value = new Set(launching.value).add(uuid);
  setInstanceRunning(uuid, true);
}

/**
 * 结束一次启动尝试：摘掉"启动中"，按钮恢复可点
 *
 * - `uuid`: 实例 uuid
 */
function clearLaunching(uuid: string) {
  if (launching.value.has(uuid)) {
    const next = new Set(launching.value);
    next.delete(uuid);
    launching.value = next;
  }
  setInstanceRunning(uuid, false);
}

/**
 * 进程已经起来了：从"启动中"转成"运行中"
 *
 * 按钮不再显示进度，悬停动作从「取消启动」换成「关闭游戏」。
 *
 * - `uuid`: 实例 uuid
 */
function markStarted(uuid: string) {
  if (launching.value.has(uuid)) {
    const next = new Set(launching.value);
    next.delete(uuid);
    launching.value = next;
  }
  setInstanceRunning(uuid, true);
}

/** 当前选中实例是否还在启动流程里（进程未起来） */
const isLaunching = computed(() => {
  const uuid = selected.value?.uuid;
  return !!uuid && launching.value.has(uuid);
});

/** 启动中 / 运行中时，按钮上悬停显示的动作 */
const launchActionText = computed(() =>
  isLaunching.value ? t("launch.cancel") : t("launch.stop"),
);

/** 当前选中实例是否正在补全文件：建实例后的自动下载，结束后才能启动 */
const isPreparing = computed(() => !!selected.value?.preparing);

/** 补全阶段的进度：下载阶段用真实下载进度，检查阶段没有确定值 */
const preparingPct = computed(() => {
  if (selected.value?.preparing !== "download" || !downloadProgress.hasTasks.value) return null;
  return Math.round(downloadProgress.percent.value);
});

/** 补全阶段文案：检查中 / 下载文件中 */
const preparingText = computed(() =>
  selected.value?.preparing === "download"
    ? t("launch.downloadingFiles")
    : t("launch.checkingFiles"),
);

/** 主页卡片那颗启动按钮里的阶段文案：启动中 / 补全中各一套 */
const homeLaunchText = computed(() => {
  if (isLaunching.value) return launchStageText.value;
  if (isPreparing.value) return preparingText.value;
  return "";
});

/** 主页卡片那颗启动按钮的进度；两段都没有确定值时给 null（进度条走滚动） */
const homeLaunchPct = computed(() => {
  if (isLaunching.value) return launchPct.value;
  if (isPreparing.value) return preparingPct.value;
  return null;
});

/**
 * 取消正在进行的文件补全
 *
 * 后端停下载并清掉阶段，实例列表刷新后按钮回到「启动游戏」；已经下完的文件留着。
 *
 * - `uuid`: 实例 uuid
 */
async function cancelPrepare(uuid: string) {
  try {
    await commands.main.cancelPrepare(uuid);
  } catch (e) {
    showError(tErr(e));
  }
}

/** 关闭游戏确认弹窗 */
const stopAsk = ref(false);
/** 关闭动作正在跑，防连点 */
const stopBusy = ref(false);

/**
 * 把实例的启动取消掉
 *
 * - `uuid`: 实例 uuid
 */
async function cancelLaunch(uuid: string) {
  try {
    // 正在同步服务器包：先问跳过这次更新继续启动，还是结束这次启动
    if (isServerPackStage(launchStage.value)) {
      const answer = await askLaunchCancel(launchStage.value);
      if (answer === "resume") return;
      if (answer === "skip") {
        await api.skipServerPackUpdate(uuid);
        return;
      }
    }
    if (!(await api.cancelLaunch(uuid))) return;
    clearLaunching(uuid);
    if (selected.value?.uuid === uuid) {
      statusText.value = t("launch.ready");
      launchStage.value = "";
      statePct.value = null;
    }
  } catch (e) {
    showError(tErr(e));
  }
}

/** 启动按钮：忙时点它是取消 / 关闭游戏，闲时才是启动 */
function onLaunchAction() {
  const inst = selected.value;
  if (!inst) return;
  if (isPreparing.value) {
    void cancelPrepare(inst.uuid);
  } else if (isLaunching.value) {
    void cancelLaunch(inst.uuid);
  } else if (inst.running) {
    stopAsk.value = true;
  } else {
    void launch();
  }
}

/** 确认关闭游戏：强制结束进程，界面等 game-exit 事件收尾 */
async function doStop() {
  const inst = selected.value;
  if (!inst || stopBusy.value) return;
  stopBusy.value = true;
  try {
    await api.stopGame(inst.uuid);
    stopAsk.value = false;
  } catch (e) {
    showError(tErr(e));
  } finally {
    stopBusy.value = false;
  }
}

/**
 * 处理启动参数（命令行 / `mml:` 协议）：启动实例，或用文件 / 文件夹打开「添加实例」
 *
 * 参数由 Rust 在进程启动时先存下，这里在实例表加载完之后取走执行 ——
 * 启动那一刻内核实例表还没加载，所以不能在后端直接动手。
 */
async function handleStartArg() {
  let arg: StartArgDto | null = null;
  try {
    arg = await api.takeStartArg();
  } catch {
    return;
  }
  if (!arg) return;

  if (arg.action === "install") {
    // 与拖入文件同一个落点
    await openFromPath(arg.value);
    return;
  }

  const inst = instances.value.find((i) => i.uuid === arg.value);
  if (!inst) {
    showError(t("err.gameNotFound"));
    return;
  }
  select(inst);
  // 实例锁定生效时 select 会拒绝列表外的实例：别顺手把当前选中的实例启动了
  if (selected.value?.uuid !== arg.value) {
    showError(t("err.gameNotFound"));
    return;
  }
  await launch();
}

/**
 * 启动选中实例
 *
 * - `kind`: 用哪个图形调试器启动；不传就是普通启动
 * - `jvmDebug`: JVM 远程调试端口；给了就加 JDWP 参数
 *
 * # 返回值
 *
 * 启动请求已交给后端时返回 `true`；被离线限制拦住、启动前弹窗里取消或启动失败返回 `false`
 */
async function launch(
  kind: "renderdoc" | "nsight" | null = null,
  jvmDebug: number | null = null,
): Promise<boolean> {
  if (!selected.value || selected.value.running) return false;
  if (offlineLaunchBlocked.value) {
    showError(t("err.offlineNeedPremium"));
    return false;
  }
  const uuid = selected.value.uuid;
  markLaunching(uuid);
  statusText.value = kind ? t("debugger.preparing") : t("launch.launching");
  launchStage.value = "";
  statePct.value = null;
  try {
    if (!(await launchGame(uuid, undefined, kind === "renderdoc", kind === "nsight", jvmDebug ?? undefined))) {
      clearLaunching(uuid);
      statusText.value = t("launch.ready");
      return false;
    }
  } catch (e) {
    clearLaunching(uuid);
    statusText.value = t("launch.failed");
    showError(tErr(e));
    return false;
  }
  return true;
}

/**
 * 在日志窗口打开：照常启动，启动请求被接受后直接把该实例的日志窗口带出来
 *
 * 只这一次生效，与实例设置里的「自动打开日志窗口」无关；启动前弹窗里取消则不打开。
 */
async function launchInLogWindow() {
  const inst = selected.value;
  if (!inst) return;
  if (await launch()) openWindow("log", { uuid: inst.uuid });
}

/** 启动按钮右侧的下拉菜单：在日志窗口打开、调试启动、导出启动参数、换账户启动 */
const launchMenuOpen = ref(false);
/** 下拉菜单相对视口的位置，打开时按按钮矩形算 */
const launchMenuPos = ref({ x: 0, y: 0 });

/** 启动附加动作（在日志窗口打开 / 调试启动 / 导出启动参数）是否可用：与启动按钮同口径，运行中 / 启动中 / 离线限制都按住 */
const canLaunchMenu = computed(
  () =>
    !!selected.value &&
    !selected.value.running &&
    !offlineLaunchBlocked.value &&
    !isLaunching.value &&
    !isPreparing.value,
);

/** 下拉菜单项：在日志窗口打开、调试启动（macOS 没有）、导出启动参数、换账户启动 */
const launchMenuItems = computed<RowMenuItem[]>(() => {
  const items: RowMenuItem[] = [{
    id: "log",
    label: t("launchMenu.openLog"),
    tip: t("launchMenu.openLogTip"),
    disabled: !canLaunchMenu.value,
  }];
  if (renderdocSupported) {
    items.push({
      id: "debug",
      label: t("debugger.debugLaunch"),
      tip: t("debugger.entryTip"),
      disabled: !canLaunchMenu.value,
    });
  }
  items.push({
    id: "export",
    label: t("launchMenu.exportArgs"),
    tip: t("launchMenu.exportArgsTip"),
    disabled: !canLaunchMenu.value,
  });
  items.push({
    id: "account",
    label: t("launchMenu.otherAccount"),
    tip: otherAccounts.value.length ? t("launchMenu.otherAccountTip") : t("launchMenu.noOtherAccount"),
    disabled: !canLaunchMenu.value || otherAccounts.value.length === 0,
  });
  return items;
});

/**
 * 打开启动方式下拉
 *
 * - `event`: 下拉按钮的点击事件，用它的矩形把菜单贴到右下角
 */
function openLaunchMenu(event: MouseEvent) {
  if (!canLaunchMenu.value) return;
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
  // 菜单最小宽 150px，按右边缘对齐；越界由 RowMenu 自己夹回视口
  launchMenuPos.value = { x: rect.right - 150, y: rect.bottom + 6 };
  launchMenuOpen.value = true;
}

/**
 * 下拉菜单选中
 *
 * - `id`: 菜单项 id
 */
function onLaunchMenuPick(id: string) {
  launchMenuOpen.value = false;
  if (id === "log") void launchInLogWindow();
  if (id === "debug") launchDebugger();
  if (id === "export") void exportLaunchArgs();
  if (id === "account") openAccountPick();
}

/** 当前账户之外的其它账户，「使用其他账户启动」从这里挑 */
const otherAccounts = computed(() =>
  accounts.value.filter((acc) => acc.uuid !== currentAccount.value?.uuid),
);

/** 换账户启动弹窗是否打开 */
const accountPickOpen = ref(false);
/** 弹窗里选中的账户 uuid */
const pickAccountUuid = ref("");
/** 正在切换账户并启动 */
const pickingAccount = ref(false);

/** 打开换账户启动弹窗：先重拉一次账户，别的窗口刚加 / 删过账户时不能停在旧快照 */
function openAccountPick() {
  if (!otherAccounts.value.length) return;
  pickAccountUuid.value = otherAccounts.value[0]?.uuid ?? "";
  accountPickOpen.value = true;
  void loadAccounts();
}

// 列表晚到或被同步改掉时，保证选着一个仍然存在的账户
watch(otherAccounts, (list) => {
  if (!accountPickOpen.value) return;
  if (!list.some((acc) => acc.uuid === pickAccountUuid.value)) {
    pickAccountUuid.value = list[0]?.uuid ?? "";
  }
});

/** 用选中的账户启动：后端按「当前账户」取凭据，所以先切过去再走普通启动 */
async function launchWithAccount() {
  if (pickingAccount.value || !pickAccountUuid.value) return;
  pickingAccount.value = true;
  try {
    // 切换失败（如联机大厅锁定）时中止，提示已经由账户存储弹过
    if (!(await setCurrentAccountByUuid(pickAccountUuid.value))) return;
    accountPickOpen.value = false;
    await launch();
  } finally {
    pickingAccount.value = false;
  }
}

/**
 * 导出启动参数
 *
 * 与「生成调试参数」同一份生成结果，但落成**能直接双击运行的脚本**：Windows 可选
 * .bat 或 .ps1，Linux / macOS 只有 .sh。参数里含登录令牌，只写进用户自己选的位置。
 */
async function exportLaunchArgs() {
  const item = selected.value;
  if (!item) return;
  const name = (item.name || item.uuid).replace(/[\\/:*?"<>|]/g, "_");
  // 脚本格式跟着平台走：Windows 两选一，其它平台只有 sh
  const isWin = detectOs() === "windows";
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({
      title: t("launchMenu.exportArgs"),
      defaultPath: name + (isWin ? "-launch.bat" : "-launch.sh"),
      filters: isWin
        ? [
            { name: "BAT", extensions: ["bat"] },
            { name: "PowerShell", extensions: ["ps1"] },
          ]
        : [{ name: "sh", extensions: ["sh"] }],
    });
    if (!path) return;
    // 格式以落点的扩展名为准：在保存框里切了筛选器、或自己改了后缀都跟着走；
    // 后缀不认识就按平台补一个，免得写出一个没有扩展名的脚本
    const ext = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
    const known = ext === "bat" || ext === "ps1" || ext === "sh";
    const format = known ? ext : isWin ? "bat" : "sh";
    await api.exportLaunchArgs(item.uuid, known ? path : path + "." + format, format);
    showToast(t("launchMenu.exported"));
  } catch (e) {
    showError(tErr(e));
  }
}

/** 文件补全失败的原因；非空时弹错误框，可以就地重试 */
const prepareError = ref<{ uuid: string; message: string } | null>(null);

/** 重试文件补全：关掉错误框，重新开始下载缺的文件 */
async function retryPrepare() {
  const uuid = prepareError.value?.uuid;
  prepareError.value = null;
  if (!uuid) return;
  try {
    if (!(await commands.main.startPrepare(uuid))) showError(t("err.instanceBusy"));
  } catch (e) {
    showError(tErr(e));
  }
}

/** 启动时缺少的 Java 主版本；非 null 时弹出「下载 Java」提示 */
const javaMissing = ref<number | null>(null);

/**
 * 从缺失 Java 提示直接去下载对应版本
 *
 * 关掉提示，打开 Java 下载窗口并把所需主版本带过去，窗口加载候选后会自动选中这一版。
 */
function downloadMissingJava() {
  const java = javaMissing.value;
  if (java === null) return;
  javaMissing.value = null;
  openWindow("java_download", { javaMajor: java });
}

/** 调试器弹窗是否打开：选哪个调试器，或只生成启动指令 */
const debuggerAsk = ref(false);

/** 本机装的 Nsight Graphics；没装为 null，弹窗里就不出那个子选项 */
const nsightInstall = ref<NsightInstallDto | null>(null);
/** 本机有没有比 RenderDoc 多出来的调试器：有就把入口改名成「从调试器启动」 */
const hasNsight = computed(() => !!nsightInstall.value);

/** 右键菜单 / 按钮的调试器入口；非 Windows 不提供。选择交给弹窗，见 DebuggerLaunchModal */
function launchDebugger() {
  if (!renderdocSupported || !canLaunchMenu.value) return;
  debuggerAsk.value = true;
}

/**
 * 调试器弹窗的启动请求
 *
 * - `payload.kind`: 渲染调试用的调试器；null 表示不做渲染调试
 * - `payload.jvmDebug`: JVM 调试端口；null 表示不开 JVM 调试
 */
function onDebuggerLaunch(payload: {
  kind: "renderdoc" | "nsight" | null;
  jvmDebug: number | null;
}) {
  void launch(payload.kind, payload.jvmDebug);
}

/** 拉一次本机的调试器情况；失败按没装处理，不影响普通启动 */
async function loadDebuggers() {
  try {
    nsightInstall.value = (await api.detectDebuggers()).nsight;
  } catch {
    nsightInstall.value = null;
  }
}

function onPickInstance(uuid: string) {
  const inst = instances.value.find((i) => i.uuid === uuid);
  if (inst) select(inst);
}

// ================= 自更新 =================

/** 发现的新版本信息；null 表示没有新版本或还没查完 */
const updateInfo = ref<UpdateInfoDto | null>(null);

/** 更新确认弹窗是否打开 */
const updateAsk = ref(false);

/** 下载 + 安装进行中，按钮据此置灰 */
const updating = ref(false);

/** 自更新下载进度（update-progress 事件）；null = 还没收到 */
const updateProgress = ref<UpdateTaskDto | null>(null);

/** 自更新下载百分比，总长度未知时返回 0，进度条改走滚动动画 */
const updateDownloadPercent = computed(() => {
  const progress = updateProgress.value;
  if (!progress || progress.total <= 0) return 0;
  return Math.min(100, Math.round((progress.downloaded / progress.total) * 100));
});

/** 当前选中的下载产物名 */
const updateAsset = ref("");

/** 打开确认弹窗时现算的当前可执行文件 SHA1（更新前） */
const updateCurrentSha1 = ref("");

/** 更新成功后展示的更新前后 SHA1 校验结果 */
const updateVerify = ref<UpdateTaskDto | null>(null);

/** 下载产物自绘下拉是否展开（WebKitGTK 不认 base-select，不能用原生 select 弹层） */
const updateAssetOpen = ref(false);
/** 下拉触发按钮与浮层：浮层 Teleport 到 body，避免被弹窗的滚动区裁掉 */
const updateAssetBtnEl = ref<HTMLButtonElement | null>(null);
const updateAssetMenuEl = ref<HTMLElement | null>(null);
const updateAssetMenuStyle = ref<Record<string, string>>({});

/** 按触发按钮的位置摆放下拉浮层；下方不够时往上翻，并给浮层封顶高度 */
function placeUpdateAssetMenu() {
  const btn = updateAssetBtnEl.value;
  const menu = updateAssetMenuEl.value;
  if (!btn || !menu) return;
  const rect = btn.getBoundingClientRect();
  const gap = 4;
  const edge = 8;
  const natural = menu.scrollHeight;
  const below = window.innerHeight - rect.bottom - gap - edge;
  const above = rect.top - gap - edge;
  const up = natural > below && above > below;
  updateAssetMenuStyle.value = {
    left: `${Math.max(edge, Math.min(rect.left, window.innerWidth - rect.width - edge))}px`,
    width: `${rect.width}px`,
    maxHeight: `${Math.max(120, Math.min(220, Math.max(below, up ? above : 0)))}px`,
    ...(up ? { bottom: `${window.innerHeight - rect.top + gap}px` } : { top: `${rect.bottom + gap}px` }),
  };
}

/** 打开 / 收起下载产物下拉 */
async function toggleUpdateAssetMenu() {
  if (updating.value) return;
  if (updateAssetOpen.value) {
    updateAssetOpen.value = false;
    return;
  }
  const rect = updateAssetBtnEl.value?.getBoundingClientRect();
  if (rect) {
    updateAssetMenuStyle.value = {
      left: `${rect.left}px`,
      width: `${rect.width}px`,
      top: `${rect.bottom + 4}px`,
    };
  }
  updateAssetOpen.value = true;
  await nextTick();
  placeUpdateAssetMenu();
}

/** 点选一个下载产物并收起下拉 */
function pickUpdateAsset(name: string) {
  if (updating.value) return;
  updateAsset.value = name;
  updateAssetOpen.value = false;
}

// 浮层挂到 body：滚动或改窗口大小时跟着重新摆位，展开期间才监听
watch(updateAssetOpen, (open) => {
  if (open) {
    window.addEventListener("resize", placeUpdateAssetMenu);
    window.addEventListener("scroll", placeUpdateAssetMenu, true);
  } else {
    window.removeEventListener("resize", placeUpdateAssetMenu);
    window.removeEventListener("scroll", placeUpdateAssetMenu, true);
  }
});

// 弹窗关掉后别留下展开状态：再次打开时默认收起
watch(updateAsk, (open) => {
  if (!open) updateAssetOpen.value = false;
});

/** 直接由后端替换安装、不需要用户挑保存位置的产物类型 */
function isDirectInstall(kind: string): boolean {
  return kind === "exe" || kind === "msi" || kind === "setup" || kind === "app";
}

/** 当前所选系统产物的服务器最新版本 SHA1：优先用服务器给的新 exe SHA1，
 *  没有时退回产物包 SHA1（Linux 安装包等）。换系统产物下拉项时跟着换。 */
const updateLatestSha1 = computed(() => {
  const asset = updateInfo.value?.assets.find((item) => item.name === updateAsset.value);
  return asset ? asset.exeSha1 || asset.sha1 : "";
});

/** 当前选中的产物是不是需要用户挑保存位置（Linux 的 deb / rpm / AppImage） */
const needsUpdateTarget = computed(() => {
  const asset = updateInfo.value?.assets.find((item) => item.name === updateAsset.value);
  return !!asset && !isDirectInstall(asset.kind);
});

/** 启动后查一次最新版本；离线、限流都静默跳过，不打扰使用 */
async function checkUpdate() {
  try {
    // 刚更新并重启过：后端记着更新前的旧 exe 和服务器包 SHA1，启动后弹一次校验结果。
    // 「当前 SHA1」必须是重启后的这个 exe，所以重新读一次当前可执行文件覆盖旧值。
    const verify = await commands.update.takeResult();
    if (verify) {
      try {
        const info = await commands.buildInfo.exeInfo();
        verify.beforeSha1 = info.sha1;
      } catch {
        /* 读不到当前 exe 就保留原记录 */
      }
      updateVerify.value = verify;
    }
  } catch {
    /* 没有记录或纯浏览器环境，忽略 */
  }
  try {
    const info = await commands.update.check();
    updateInfo.value = info.available ? info : null;
    updateAsset.value = info.assets[0]?.name ?? "";
  } catch {
    /* 拉不到发布信息就当作没有新版本 */
  }
}

/** 主页提示条上的「更新」：打开确认弹窗，并现算当前 exe 的 SHA1 */
function openUpdate() {
  if (!updateInfo.value) return;
  updateAsk.value = true;
  updateCurrentSha1.value = "";
  updateProgress.value = null;
  void commands.buildInfo
    .exeInfo()
    .then((info) => {
      if (updateAsk.value) updateCurrentSha1.value = info.sha1;
    })
    .catch(() => {
      /* 拿不到就不显示这一行 */
    });
}

/**
 * 下载并应用更新
 *
 * Linux 的 deb / rpm / AppImage 先让用户挑保存位置，Windows / macOS 由后端
 * 替换当前安装并重启，调用成功后进程会自己退出
 */
async function applyUpdate() {
  const info = updateInfo.value;
  const asset = info?.assets.find((item) => item.name === updateAsset.value);
  if (!asset || updating.value) return;
  updateAssetOpen.value = false;
  updating.value = true;
  updateProgress.value = null;
  try {
    let target: string | null = null;
    if (!isDirectInstall(asset.kind)) {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const picked = await save({ defaultPath: asset.name });
      if (typeof picked !== "string") return;
      target = picked;
    }
    const applied = await commands.update.apply(asset.url, asset.name, target);
    updateAsk.value = false;
    updateInfo.value = null;
    updateVerify.value = applied;
    // Linux 已经拿到返回值，消费掉落盘记录，避免下次启动再弹一次
    if (!isDirectInstall(asset.kind)) {
      try {
        await commands.update.takeResult();
      } catch {
        /* 删记录失败不影响展示 */
      }
    }
    if (target) showToast(t("update.saved", { path: target }));
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    updating.value = false;
  }
}

// ================= 兼容模式迁移 =================

/** 是否以 .minecraft 兼容模式运行：主页顶部据此显示迁移提示 */
const compatMode = ref(false);

/** 迁移确认弹窗是否打开 */
const migrateAsk = ref(false);

/** 迁移进行中，按钮据此置灰 */
const migrating = ref(false);

void configReady.then((cfg) => {
  compatMode.value = !!cfg?.experimental?.minecraftFolderCompat;
});

/** 主页提示条上的「迁移实例」：先确认再执行，见 confirmMigrateCompat */
function openMigrateCompat() {
  if (migrating.value) return;
  migrateAsk.value = true;
}

/**
 * 执行兼容模式迁移：游戏数据复制回各实例目录，成功后关掉兼容开关并直接重启
 *
 * 有文件没搬成功时后端保持兼容模式不变，这里只报错不重启，数据不会两边不全
 */
async function confirmMigrateCompat() {
  if (migrating.value) return;
  migrating.value = true;
  try {
    const res = await api.migrateCompat();
    if (res.failed.length) {
      showError(t("compatMode.failed", { failed: res.failed.length }));
      return;
    }
    migrateAsk.value = false;
    await commands.windows.restartApp();
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    migrating.value = false;
  }
}

// ================= 添加实例（独立窗口） =================

function openAdd() {
  // 实例锁定生效时禁止新建实例；入口本就随侧边栏 / 禁用按钮不可达，这里兜底
  if (lockActive.value) return;
  openWindow("add");
}

// ================= 添加分组 =================

async function createGroup() {
  if (!groupName.value.trim()) {
    groupError.value = t("group.nameEmpty");
    return;
  }
  groupAdding.value = true;
  groupError.value = "";
  try {
    const uuid = await api.addGroup(groupName.value.trim());
    if (!uuid) {
      groupError.value = t("group.exists");
      return;
    }
    groupName.value = "";
    showAddGroup.value = false;
    await loadGroups();
    // 新组默认是展开的，别让用户以为没建上
    collapsedGroups.value = { ...collapsedGroups.value, [uuid]: false };
  } catch (e) {
    // 名字不合法等后端校验失败，直接显示后端文案
    groupError.value = tErr(e);
  } finally {
    groupAdding.value = false;
  }
}

// ================= 生命周期 =================

/** 主窗口根元素：贴靠热区在里面惰性查找自己的最大化按钮 */
const rootEl = ref<HTMLElement | null>(null);

// 加载期间标题栏的平台口径：macOS 的插件按钮占住左端、全屏还要让出刘海，
// 与 MainTopbar 同一套，见 main-window.css 的 .boot-head
const isMac = detectOs() === "macos";
/** RenderDoc 有 Windows / Linux x64 包；macOS 上不提供入口 */
const renderdocSupported = detectOs() !== "macos";
const bootFullscreen = useWindowFullscreen();
const bootPluginControls = computed(() => isMac && titleBarStyle === "macos");

// 窗口装饰：激活插件装饰 + 交出贴靠热区，与其它窗口共用同一套逻辑。
// 主窗口的特别之处只在"启动画面"——标题栏要等核心 load 完成才渲染，
// waitForSnapTarget 会一直等到那时，所以这里无需额外处理
useWindowDecoration(rootEl);

// 从方块窗口渲染完回来时刷新一次：这个入口只在方块列表可用时出现
onActivated(() => {
  void refreshBlocksRendered();
  onWindowFocus();
});

/** 回到前台：重拉列表并补一次当前实例的启动阶段 */
function onWindowFocus() {
  void loadInstances();
}

onMounted(async () => {
  subscribeEvents();
  // 本机装没装 Nsight Graphics：界面上的调试器入口按它换文案，弹窗按它多一个子选项
  void loadDebuggers();
  // 多窗口模式下主窗口可能被日志窗口盖住：回到前台时补一次启动阶段
  window.addEventListener("focus", onWindowFocus);
  // macOS 菜单栏：动作 id 见 mml-gui 的 menu 模块
  trackAsync(
    onMenuAction((action) => {
      switch (action) {
        case "add":
          openAdd();
          break;
        case "add_modpack":
          void openWindow("add_modpack");
          break;
        case "manage":
          // 回到实例列表：单窗口模式下从别的功能页切回来，多窗口模式下聚焦主窗口
          void openWindow("main");
          break;
        case "add_account":
          void openWindow("account", { action: "add" });
          break;
        case "collect":
        case "settings":
        case "stats":
          void openWindow(action);
          break;
        case "about":
          // 应用菜单的「关于」打开应用自己的关于窗口（帮助窗口顶部那一块）
          void openWindow("help");
          break;
      }
    }),
  );
  void refreshBlocksRendered();
  trackAsync(initModpackStatus());
  document.addEventListener("click", onDocClick);
  document.addEventListener("keydown", onDocKeyDown);
  unlistenAdded = onStorageChange(KEYS.addedInstance, (v) => void onAddedInstanceStorage(v));
  // 客户端设置：初始加载 + 设置窗口保存后实时跟随
  try {
    const cfg = await configReady;
    if (cfg?.client) onClientConfig(cfg.client);
  } catch {
    /* 浏览器环境忽略 */
  }
  trackAsync(onClientConfigChange(onClientConfig));
});

onUnmounted(() => {
  gone = true;
  // 三个过渡开关的定时器：组件没了就别再回调改 ref
  window.clearTimeout(sidebarAnimTimer);
  window.clearTimeout(paneAbsoluteTimer);
  window.clearTimeout(modeSwapTimer);
  window.removeEventListener("focus", onWindowFocus);
  window.removeEventListener("resize", placeUpdateAssetMenu);
  window.removeEventListener("scroll", placeUpdateAssetMenu, true);
  unlistens.forEach((fn) => fn());
  document.removeEventListener("click", onDocClick);
  document.removeEventListener("keydown", onDocKeyDown);
  unlistenAdded?.();
});

// 后端核心加载完成事件：决定关闭启动页（进入主界面）还是显示错误页
trackAsync(
  listen<LoadState>(LoadDone, async (data) => {
    const state = data.payload;
    if (state.ok) {
      doInit();
    } else {
      closeSplash(state.error || t("init.failed"));
    }
  }),
);

// 核心加载的阶段：后端每进入一步就发来阶段 id，显示在启动页下方
trackAsync(
  listen<string>(LoadProgress, (data) => {
    setSplashStage(`init.stage.${data.payload}`);
  }),
);

// 自更新下载进度：后端流式下载逐块发已下载字节数，更新弹窗里的进度条据此刷新
trackAsync(
  listen<UpdateTaskDto>(UpdateProgress, (data) => {
    if (!updating.value) return;
    updateProgress.value = data.payload;
  }),
);

// 兜底：启动很快时 load-done 可能在页面监听注册前就已发出而被错过，
// 挂载后主动查一次核心状态（已加载则直接进主界面）
onMounted(async () => {
  try {
    const state = await getLoadState();
    if (state.ok) {
      doInit();
    }
  } catch {
    /* 浏览器环境忽略，等 load-done 事件 */
  }
});
</script>

<template>
  <div class="main-window" ref="rootEl">
    <!-- 加载期间：只画品牌与关闭按钮的标题栏，不放整条顶栏。
         品牌不能省 —— 发现旧数据的弹窗会盖住启动画面中央的程序名，顶栏空着就像没标题。
         两颗不画的按钮用 visibility 占位，见 .boot-head 的样式 —— 自绘装饰激活要量
         "最大化按钮"的矩形，即 lib/decoration.ts 的 findMaximizeBtn，量不到插件会退回
         原生 frame、系统标题栏就又冒出来。 -->
    <header v-if="splashVisible || splashError" class="boot-head" :class="[titleBarStyle, {
      'is-macos': isMac,
      'is-plugin-controls': bootPluginControls,
      'is-fullscreen': bootFullscreen,
    }]" @pointerdown="onTitleBarPointerDown">
      <MainBrand />
      <span class="spacer" />
      <WindowControls :style="titleBarStyle" />
    </header>

    <!-- 主界面顶栏：加载完成后才出现；加载期间上面那条只给关闭按钮 -->
    <MainTopbar v-else :features="topbarFeatures" :visible="topbarVisible" :news-active="newsActive" :current-account="currentAccount"
      :accounts="visibleAccounts" :home-locked="homeLocked" :search-commands="globalSearchCommands"
      :search-instance-name="selected?.name ?? ''" @toggle-news="toggleNews" @feature="openWindow"
      @update:account="onAccountChange" />

    <!-- ===== 启动画面 / 初始化失败错误页（SplashScreen 组件） ===== -->
    <SplashScreen v-if="splashVisible || splashError" :splash-visible="splashVisible" :splash-error="splashError"
      :splash-stage="splashStage" @feedback="openFeedback" />

    <!-- ===== 主界面 ===== -->
    <template v-else>
      <!-- 服务器 MOTD 卡片：整个启动器只有这一处，摆在主页面最上方。
           地址与开关在客户端设置里配置，外观与内容在 components/MotdCard.vue -->
      <div v-if="motdCardVisible || multiSelect || offlineLaunchBlocked" class="main-top-bars">
      <div v-if="motdCardVisible" class="motd-top">
        <MotdCard refreshable :motd="motdInfo" :loading="motdLoading" :name="motdInfo?.ip || t('server.name')"
          @refresh="refreshMotd" />
      </div>

      <!-- 多选模式工具栏：与其它窗口同一套外观。排在内容区最上方，
           出现时把下面的内容一起挤下去，不压住第一行 -->
      <div v-if="multiSelect" class="multi-bar" @contextmenu.prevent @click.stop>
        <span class="multi-count">{{ t("multi.selected", { count: selectedIds.size }) }}</span>
        <button class="multi-btn" :disabled="!canChangeGroup" v-tip="canChangeGroup ? '' : t('group.pickNone')"
          @click="openMoveFromBar">{{ t("multi.moveGroup") }}</button>
        <button class="multi-btn danger" @click="onMultiDelete">{{ t("multi.delete") }}</button>
        <button class="multi-btn" :disabled="offlineLaunchBlocked" @click="multiLaunch">{{ t("multi.launch") }}</button>
        <span class="multi-sep"></span>
        <button class="multi-exit" @click="exitMultiSelect">{{ t("multi.exit") }}</button>
      </div>

      <!-- 离线启动限制：未登录过微软正版账户时，离线账户不能启动 -->
      <section v-if="offlineLaunchBlocked" class="premium-lock" role="alert">
        <GlyphIcon class="premium-lock-icon" name="alert" :size="16" />
        <div class="premium-lock-text">
          <strong>{{ t("launch.premiumOfflineBlocked") }}</strong>
          <span>{{ t("launch.premiumOfflineHint") }}</span>
        </div>
        <BaseButton size="sm" variant="accent" @click="openWindow('account')">
          {{ t("empty.addAccount") }}
        </BaseButton>
      </section>
      </div>

      <!-- 整合包安装与资源下载的进度都在标题栏指示器里（ModpackTitleIndicator /
           ResourceTitleIndicator），对应弹窗由 App.vue 渲染：内容区不再留卡片占位 -->

      <!-- 主体 -->
      <main class="main relative flex flex-1 min-h-0"
        :class="{ 'side-right': sidebarSide === 'Right', 'sidebar-anim': sidebarAnim, 'pane-max': paneMaximized, 'pane-absolute': paneAbsolute,
          'sidebar-collapsed': sidebarCollapsed, 'home-active': newsActive, 'mode-swap': modeSwapping }">
        <!-- 锁定的实例一个都不存在，例如整合包作者的实例目录被删 / 改名：整块换成错误页，顶部栏保留 -->
        <template v-if="lockMissing">
          <section class="lock-error">
            <div class="lock-error-badge">!</div>
            <p class="lock-error-text">{{ t("launch.instanceLockError") }}</p>
          </section>
        </template>

        <!-- 空实例：强制打开启动器主页，主页内融合空状态引导（隐藏实例分组） -->
        <template v-else-if="instances.length === 0">
          <!-- 自定义主页面：整块铺满内容区，不留四周内边距，也不给底部留白 -->
          <section v-if="useCustomHome" class="custom-home-page flex min-h-0 flex-1 flex-col">
            <CustomHomePage :entry-url="customHome?.entryUrl ?? ''" />
          </section>
          <section v-else class="news-page">
            <HomePage :items="news" :loading="newsLoading" @refresh="fetchNews(newsPage)" :page="newsPage"
              :has-more="newsHasMore" @prev="prevNewsPage" @next="nextNewsPage" @open="openNews"
              :current-instance="null" :empty="true" :compat-mode="compatMode"
              :update-version="updateInfo?.latest ?? ''" @update="openUpdate"
              @migrate-compat="openMigrateCompat"
              @add-instance="openAdd" @add-account="openWindow('account')" />
          </section>
        </template>

        <!-- 列表模式：启动器主页 ↔ 实例列表。两者布局角色一致（flex:1 纵向），
             直接作为进出动画的两个子节点，内容不用包一层 -->
        <template v-else-if="effectiveMode === 'list'">
          <Transition :css="false" mode="out-in" @enter="enterHomePage" @leave="leaveHomePage">
            <!-- 自定义主页面：与列表模式一样铺满内容区（自己滚动，不留内边距） -->
            <section v-if="newsActive && useCustomHome" key="custom-home" class="custom-home-page flex min-h-0 flex-1 flex-col">
              <CustomHomePage :entry-url="customHome?.entryUrl ?? ''" />
            </section>

            <section v-else-if="newsActive" key="home" class="news-page">
              <HomePage :items="news" :loading="newsLoading" @refresh="fetchNews(newsPage)" :page="newsPage"
                :has-more="newsHasMore" @prev="prevNewsPage" @next="nextNewsPage" @open="openNews"
                :current-instance="selected" :launching="isLaunching" :launch-stage-text="homeLaunchText"
                :launch-percent="homeLaunchPct" :can-launch-menu="canLaunchMenu" :launch-menu-open="launchMenuOpen"
                :offline-blocked="offlineLaunchBlocked" @quick-launch="onLaunchAction"
                @launch-menu="openLaunchMenu" :compat-mode="compatMode"
                :update-version="updateInfo?.latest ?? ''" @update="openUpdate"
                @migrate-compat="openMigrateCompat" back-label-key="home.backToList"
                @back="newsActive = false" />
            </section>

            <section v-else key="list" class="list-mode">
              <!-- 实例图标：悬停压暗并露出改图标入口；方块列表渲染过时多给一个"用方块"的入口 -->
              <InstanceIcon :name="selected?.name ?? '—'" :uuid="selected?.uuid ?? '0'"
                :loader="selected?.loader ?? ''" :size="120" :running="selected?.running ?? false"
                @mouseenter="onIconHover">
                <div v-if="selected" class="icon-edit-overlay" :class="{ 'is-clearable': selected.blockIcon || selected.customIcon }">
                  <button type="button" class="icon-edit" v-tip="t('actions.pickImage')"
                    :aria-label="t('actions.pickImage')" @click="pickIconFile(selected)">
                    <GlyphIcon name="image" :size="15" />
                  </button>
                  <button v-if="blocksRendered" type="button" class="icon-edit" v-tip="t('actions.blockIcon')"
                    :aria-label="t('actions.blockIcon')" @click="openBlockWindow">
                    <GlyphIcon name="cube" :size="15" />
                  </button>
                  <button v-if="selected.blockIcon" type="button" class="icon-edit"
                    v-tip="t('actions.blockIconClear')" :aria-label="t('actions.blockIconClear')"
                    @click="clearBlockIcon(selected)">
                    <GlyphIcon name="close" :size="15" />
                  </button>
                  <button v-if="selected.customIcon" type="button" class="icon-edit"
                    v-tip="t('actions.customIconClear')" :aria-label="t('actions.customIconClear')"
                    @click="clearCustomIcon(selected)">
                    <GlyphIcon name="close" :size="15" />
                  </button>
                </div>
              </InstanceIcon>

              <!-- 图标下面这行是**启动统计**（实例名在下拉框里已经有一份，不重复）；
                   一个实例都没选时整行不渲染，免得与下拉框的「选择游戏实例」说两遍 -->
              <p v-if="listStats" class="list-stats">{{ listStats }}</p>

              <!-- 实例锁定生效：只能在锁定的实例里切换；只剩一个时切换入口整块隐藏 -->
              <InstanceSelect v-if="!lockActive || lockedInstances.length > 1" variant="card"
                :instances="lockActive ? lockedInstances : instances"
                :model-value="selected?.uuid ?? null" :add-label="lockActive ? '' : t('add.title')"
                @update:model-value="onPickInstance" @add="openAdd" />

              <!-- 启动按钮一行、次级操作一行方形图标键，两块宽度不同、整块居中不撑满，
                   见 main-window.css .launch-actions -->
              <div class="launch-actions">
                <div class="launch-row">
                  <BaseButton variant="primary" size="lg" class="launch-main-btn" :class="{ running: selected?.running }"
                    :disabled="!selected || (!selected.running && !isPreparing && offlineLaunchBlocked)"
                    @click="onLaunchAction">
                    <!-- 启动中：按钮里是阶段 + 进度；运行中：运行中。悬停两者都换成取消 / 关闭动作 -->
                    <span v-if="selected?.running" class="launch-busy">
                      <LaunchProgress v-if="isLaunching" :text="launchStageText" :percent="launchPct" />
                      <span v-else class="launch-running">{{ t("launch.running") }}</span>
                      <span class="launch-hover">
                        <GlyphIcon :name="isLaunching ? 'close' : 'power'" :size="14" />
                        {{ launchActionText }}
                      </span>
                    </span>
                    <!-- 文件补全中：显示检查 / 下载阶段与进度，点它是取消补全 -->
                    <span v-else-if="isPreparing" class="launch-busy">
                      <LaunchProgress :text="preparingText" :percent="preparingPct" />
                      <span class="launch-hover">
                        <GlyphIcon name="close" :size="14" />
                        {{ t("launch.cancelPrepare") }}
                      </span>
                    </span>
                    <template v-else>
                      <GlyphIcon name="play" :size="15" /> {{ t("launch.play") }}
                    </template>
                  </BaseButton>
                  <!-- 启动方式下拉：调试启动与导出启动参数 -->
                  <button type="button" class="launch-drop-toggle"
                    :disabled="!canLaunchMenu" v-tip="t('launchMenu.more')" :aria-label="t('launchMenu.more')"
                    :aria-expanded="launchMenuOpen" @click="openLaunchMenu">
                    <GlyphIcon name="chevron-down" :size="14" />
                  </button>
                </div>
                <!-- 两组按钮各自贴紧：左边两个文字按钮一组、右边三个图标键一组，
                     两组之间的间距保持原样（见 main-window.css .launch-sub-actions） -->
                <div class="launch-sub-actions">
                  <div class="launch-sub-group">
                    <!-- 实例设置：含启动参数（与分组模式下的设置面板一致）。带文字：这两项是常用入口 -->
                    <BaseButton size="sm" class="has-text" :aria-label="t('detail.settings')" :disabled="!selected"
                      @click="toggleSettings">
                      <GlyphIcon name="gear" :size="15" /> {{ t("detail.settings") }}
                    </BaseButton>
                    <!-- 资源管理：分组模式的右侧详情面板里有这个入口，而列表模式没有详情面板，
                         这里不补一个就进不去资源管理窗口 -->
                    <BaseButton size="sm" class="has-text" :aria-label="t('actions.manageResource')"
                      :disabled="!selected" @click="onAction('manageResource')">
                      <GlyphIcon name="package" :size="15" /> {{ t("actions.manageResource") }}
                    </BaseButton>
                  </div>
                  <div class="launch-sub-group">
                    <!-- 打开实例文件夹：调试启动已挪到启动按钮右侧的下拉里 -->
                    <BaseButton size="sm" class="icon-btn-head" v-tip="t('actions.openFolder')"
                      :aria-label="t('actions.openFolder')" :disabled="!selected" @click="onAction('openFolder')">
                      <GlyphIcon name="folder" :size="15" />
                    </BaseButton>
                    <!-- 实例日志：主页面不展示日志内容，直接开独立日志窗口 -->
                    <BaseButton size="sm" class="icon-btn-head" v-tip="t('detail.logs')" :aria-label="t('detail.logs')"
                      :disabled="!selected" @click="openLogWindow">
                      <GlyphIcon name="log" :size="15" />
                    </BaseButton>
                    <!-- 导出实例：与右侧详情面板里的导出按钮同一个动作 -->
                    <BaseButton size="sm" class="icon-btn-head" v-tip="t('actions.export')"
                      :aria-label="t('actions.export')" :disabled="!selected" @click="openExportWindow">
                      <GlyphIcon name="export" :size="15" />
                    </BaseButton>
                    <!-- 实例云同步：有可用云同步服务器时才出现 -->
                    <BaseButton v-if="cloudReady && !compatMode" size="sm" class="icon-btn-head" v-tip="t('actions.cloudSync')"
                      :aria-label="t('actions.cloudSync')" :disabled="!selected" @click="openCloudWindow">
                      <GlyphIcon name="cloud" :size="15" />
                    </BaseButton>
                  </div>
                </div>
              </div>
              <!-- 设置面板整体展开/收起；宽度与居中由外层槽位承担，与原 .list-args 的占位一致 -->
              <CollapsePanel :open="settingsOpen && !!selected" class="list-settings-wrap">
                <div v-if="selected" class="list-args list-settings">
                  <InstanceMetaPanel :instance="selected" :versions="versions" :locked="lockActive"
                    :compat-mode="compatMode" @update="onMetaUpdate" @refreshed="onVersionsRefreshed" />
                  <LaunchArgsPanel :args="argsOf(selected.uuid)" :javas="javas" :locked="lockActive"
                    @update:args="updateArgs" />
                </div>
              </CollapsePanel>
            </section>
          </Transition>
        </template>

        <!-- 模式：游戏分组；列表模式已在上面的分支处理，这里兜底 -->
        <template v-else>
          <!-- 侧栏槽位：宽度在展开 300px / 收起 24px 之间过渡，动画期间内容被裁掉而不被压扁 -->
          <div class="sidebar-slot" :class="{ collapsed: sidebarCollapsed }">
            <MainSidebar ref="sidebarRef" :search-text="searchText" :groups="groups"
              :filtered-groups="filteredGroups" :searching="searching"
              :selected="selected" :multi-select="multiSelect" :selected-ids="selectedIds" :drag-active="dragActive"
              :maximized="paneMaximized" @toggle-maximize="togglePaneMaximize" :dragging-uuid="draggingUuid"
              :ghost="instanceGhost" :is-collapsed="isCollapsed" :on-drag-pointer-down="onDragPointerDown"
              :on-inst-click="onInstClick" :on-inst-context="onInstContext" :on-group-context="onGroupContext"
              :on-group-title-click="onGroupTitleClick" :is-inst-insert="isInstInsert"
              :is-inst-insert-end="isInstInsertEnd" :is-group-insert="isGroupInsert"
              @update:search-text="searchText = $event" @add-instance="openAdd" @add-group="showAddGroup = true"
              @collapse="collapseSidebar(true)" />

            <!-- 展开把手：绝对定位在槽位外缘，收起时淡入（不占位，避免展开瞬间内容跳动） -->
            <button class="sidebar-expand" v-tip="t('sidebar.expand')" :aria-label="t('sidebar.expand')"
              @click="collapseSidebar(false)">
              <GlyphIcon name="chevron-right" :size="18" />
            </button>
          </div>

          <!-- 右侧内容区：实例详情 / 启动器主页（进出都走动画） -->
          <section ref="detailEl" class="detail" :inert="paneMaximized">
            <!-- 自定义主页面走自己的 flex 布局：.detail 带 padding 且可滚动，直接塞 iframe 时
                 height:100% 解析不出高度（父元素没有确定高度），会把页面压扁；这里单独包一层
                 去掉 padding 的撑满容器，让 iframe 铺满整个内容区 -->
            <Transition :css="false" mode="out-in" @enter="enterHomePage" @leave="leaveHomePage">
              <div v-if="newsActive && useCustomHome" key="custom-home" class="custom-home-fill flex min-h-0 flex-1 flex-col">
                <CustomHomePage :entry-url="customHome?.entryUrl ?? ''" />
              </div>

              <HomePage v-else-if="newsActive" key="home" :items="news" :loading="newsLoading"
                @refresh="fetchNews(newsPage)" :page="newsPage" :has-more="newsHasMore" @prev="prevNewsPage"
                @next="nextNewsPage" @open="openNews" :current-instance="selected" :launching="isLaunching"
                :launch-stage-text="homeLaunchText" :launch-percent="homeLaunchPct"
                :can-launch-menu="canLaunchMenu" :launch-menu-open="launchMenuOpen"
                :offline-blocked="offlineLaunchBlocked" @quick-launch="onLaunchAction"
                @launch-menu="openLaunchMenu" :compat-mode="compatMode"
                :update-version="updateInfo?.latest ?? ''" @update="openUpdate"
                @migrate-compat="openMigrateCompat" back-label-key="home.backToDetail"
                @back="newsActive = false" />

              <div v-else key="detail" class="detail-content flex flex-1 flex-col gap-4" :class="{ 'is-swap-back': swapBackward }">
                <!-- 按实例 uuid 做 key：切换实例时整块详情走进出动画 -->
                <Transition name="view-swap">
                  <div v-if="selected" :key="selected.uuid" class="detail-instance flex flex-col gap-2.5">
                    <div class="detail-top flex items-start gap-[18px]">
                      <!-- 实例图标：悬停压暗并露出改图标入口，与列表模式同一套 -->
                      <InstanceIcon :name="selected.name" :uuid="selected.uuid" :loader="selected.loader" :size="84"
                        :running="selected.running"
                        @mouseenter="onIconHover">
                        <div class="icon-edit-overlay" :class="{ 'is-clearable': selected.blockIcon || selected.customIcon }">
                          <button type="button" class="icon-edit" v-tip="t('actions.pickImage')"
                            :aria-label="t('actions.pickImage')" @click="pickIconFile(selected)">
                            <GlyphIcon name="image" :size="15" />
                          </button>
                          <button v-if="blocksRendered" type="button" class="icon-edit" v-tip="t('actions.blockIcon')"
                            :aria-label="t('actions.blockIcon')" @click="openBlockWindow">
                            <GlyphIcon name="cube" :size="15" />
                          </button>
                          <button v-if="selected.blockIcon" type="button" class="icon-edit"
                            v-tip="t('actions.blockIconClear')" :aria-label="t('actions.blockIconClear')"
                            @click="clearBlockIcon(selected)">
                            <GlyphIcon name="close" :size="15" />
                          </button>
                          <button v-if="selected.customIcon" type="button" class="icon-edit"
                            v-tip="t('actions.customIconClear')" :aria-label="t('actions.customIconClear')"
                            @click="clearCustomIcon(selected)">
                            <GlyphIcon name="close" :size="15" />
                          </button>
                        </div>
                      </InstanceIcon>
                      <div class="detail-info">
                        <h2>{{ selected.name }}</h2>
                      </div>
                      <!-- 右侧：启动游戏用大按钮，添加 / 管理资源用小按钮 -->
                      <div class="detail-side">
                        <div class="launch-row">
                          <BaseButton variant="primary" size="lg" class="launch-main-btn play-btn"
                            :class="{ running: selected.running }"
                            :disabled="!selected.running && !isPreparing && offlineLaunchBlocked"
                            @click="onLaunchAction">
                            <span v-if="selected.running" class="launch-busy">
                              <LaunchProgress v-if="isLaunching" :text="launchStageText" :percent="launchPct" />
                              <span v-else class="launch-running">{{ t("launch.running") }}</span>
                              <span class="launch-hover">
                                <GlyphIcon :name="isLaunching ? 'close' : 'power'" :size="14" />
                                {{ launchActionText }}
                              </span>
                            </span>
                            <!-- 文件补全中：与列表模式同一套，点它是取消补全 -->
                            <span v-else-if="isPreparing" class="launch-busy">
                              <LaunchProgress :text="preparingText" :percent="preparingPct" />
                              <span class="launch-hover">
                                <GlyphIcon name="close" :size="14" />
                                {{ t("launch.cancelPrepare") }}
                              </span>
                            </span>
                            <template v-else>
                              <GlyphIcon name="play" :size="15" /> {{ t("launch.play") }}
                            </template>
                          </BaseButton>
                          <!-- 启动方式下拉：与列表模式同一颗按钮，点开是调试启动与导出启动参数 -->
                          <button type="button" class="launch-drop-toggle"
                            :disabled="!canLaunchMenu" v-tip="t('launchMenu.more')"
                            :aria-label="t('launchMenu.more')" :aria-expanded="launchMenuOpen"
                            @click="openLaunchMenu">
                            <GlyphIcon name="chevron-down" :size="14" />
                          </button>
                        </div>
                        <div class="side-row">
                          <BaseButton size="sm" variant="accent" @click="onAction('addResource')">{{
                            t("actions.addResource") }}</BaseButton>
                          <BaseButton size="sm" variant="accent" @click="onAction('manageResource')">{{
                            t("actions.manageResource") }}</BaseButton>
                        </div>
                      </div>
                    </div>

                    <div class="detail-meta">
                      <!-- 时间与次数单独一块：背景图模式下只有文字要垫底，图标按钮自带底色 -->
                      <span class="meta-stats">
                        <span>{{ t("detail.playTime", { hours: playHoursOf(selected.uuid) }) }}</span>
                        <span class="sep">·</span>
                        <span>{{ t("detail.launchCount", { count: statsOf(selected.uuid)?.count ?? 0 }) }}</span>
                      </span>
                      <!-- 小图标快捷操作（单色 SVG） -->
                      <!-- 只有图标：v-tip 之外还要 aria-label，读屏与自动化只看得到后者 -->
                      <div class="meta-actions">
                        <button class="icon-btn" v-tip="t('actions.openFolder')" :aria-label="t('actions.openFolder')"
                          @click="onAction('openFolder')">
                          <GlyphIcon name="folder" :size="15" />
                        </button>
                        <button class="icon-btn" v-tip="t('actions.export')" :aria-label="t('actions.export')"
                          @click="openExportWindow">
                          <GlyphIcon name="export" :size="15" />
                        </button>
                        <!-- 实例云同步：有可用云服务器时才出现 -->
                        <button v-if="cloudReady && !compatMode" class="icon-btn" v-tip="t('actions.cloudSync')"
                          :aria-label="t('actions.cloudSync')" @click="openCloudWindow">
                          <GlyphIcon name="cloud" :size="15" />
                        </button>
                        <!-- 实例日志窗口：与列表模式的「日志」按钮同一个图标，两种模式里认得出来 -->
                        <button class="icon-btn" v-tip="t('actions.viewLog')" :aria-label="t('actions.viewLog')"
                          @click="onAction('viewLog')">
                          <GlyphIcon name="log" :size="15" />
                        </button>
                        <button class="icon-btn" v-tip="t('actions.editConfig')" :aria-label="t('actions.editConfig')"
                          @click="onAction('editConfig')">
                          <GlyphIcon name="sliders" :size="15" />
                        </button>
                        <button class="icon-btn" v-tip="t('actions.rename')" :aria-label="t('actions.rename')"
                          @click="onAction('rename')">
                          <GlyphIcon name="pencil" :size="15" />
                        </button>
                        <button class="icon-btn danger" v-tip="t('actions.delete')" :aria-label="t('actions.delete')"
                          @click="onAction('delete')">
                          <GlyphIcon name="trash" :size="15" />
                        </button>
                      </div>
                    </div>

                    <!-- 实例设置：版本 / 加载器 / 整合包 / 语言 / 内存 / Java / 启动参数，全部直接展示 -->
                    <div class="inline-settings">
                  <InstanceMetaPanel :instance="selected" :versions="versions" :locked="lockActive"
                    :compat-mode="compatMode" @update="onMetaUpdate" @refreshed="onVersionsRefreshed" />
                      <LaunchArgsPanel :args="argsOf(selected.uuid)" :javas="javas" :locked="lockActive"
                        @update:args="updateArgs" />
                    </div>

                    <!-- 自定义执行 -->
                    <div class="args-section collapse-card">
                      <button class="collapse-head" :class="{ merged: execOpen }"
                        @click="execOpen = !execOpen">
                        <span>
                          <GlyphIcon name="gear" :size="14" /> {{ t("exec.title") }}
                        </span>
                        <svg class="collapse-chevron" :class="{ flip: execOpen }" viewBox="0 0 24 24" width="13"
                          height="13" fill="none" stroke="currentColor" stroke-width="1.5">
                          <path d="m6 9 6 6 6-6" />
                        </svg>
                      </button>
                      <CollapsePanel :open="execOpen">
                        <CustomExecPanel :args="argsOf(selected.uuid)" @update:args="updateArgs" />
                      </CollapsePanel>
                    </div>

                    <!-- 自定义启动配置（json/ 目录）：与 ColorMC 游戏编辑窗口 tab1 同一张表 -->
                    <div class="args-section collapse-card">
                      <button class="collapse-head" :class="{ merged: jsonOpen }"
                        @click="jsonOpen = !jsonOpen">
                        <span>
                          <GlyphIcon name="gear" :size="14" /> {{ t("customJson.title") }}
                        </span>
                        <svg class="collapse-chevron" :class="{ flip: jsonOpen }" viewBox="0 0 24 24" width="13"
                          height="13" fill="none" stroke="currentColor" stroke-width="1.5">
                          <path d="m6 9 6 6 6-6" />
                        </svg>
                      </button>
                      <CollapsePanel :open="jsonOpen">
                        <CustomJsonPanel v-if="!compatMode" :uuid="selected.uuid" />
                      </CollapsePanel>
                    </div>

                    <!-- 自定义服务器（自动加入 + MOTD 展示） -->
                    <div class="args-section collapse-card">
                      <button class="collapse-head" :class="{ merged: serverOpen }"
                        @click="serverOpen = !serverOpen">
                        <span>
                          <GlyphIcon name="gear" :size="14" /> {{ t("server.title") }}
                        </span>
                        <svg class="collapse-chevron" :class="{ flip: serverOpen }" viewBox="0 0 24 24" width="13"
                          height="13" fill="none" stroke="currentColor" stroke-width="1.5">
                          <path d="m6 9 6 6 6-6" />
                        </svg>
                      </button>
                      <CollapsePanel :open="serverOpen">
                        <div class="server-config">
                          <!-- 自动加入服务器设置：地址可带 `:端口`，不写就用 25565；另有"启动时加入"开关 -->
                          <div class="server-row">
                            <span class="server-label">{{ t("server.ip") }}</span>
                            <input class="field-input field-grow" :value="argsOf(selected.uuid).serverIp"
                              :placeholder="t('server.ipPlaceholder')" spellcheck="false"
                              @input="onServerIp(($event.target as HTMLInputElement).value)" />
                            <label class="chk">
                              <input type="checkbox" :checked="argsOf(selected.uuid).joinServer"
                                @change="onServerJoin(($event.target as HTMLInputElement).checked)" />
                              {{ t("server.join") }}
                            </label>
                          </div>

                          <!-- MOTD 展示：只在填了服务器地址时出现，否则会像"查过但没结果"；
                               卡片外观在 components/MotdCard.vue，与主页面最上方那张同一份 -->
                          <MotdCard v-if="argsOf(selected.uuid).serverIp.trim()" compact :motd="instMotd"
                            :loading="instMotdLoading" :name="instMotd?.ip || argsOf(selected.uuid).serverIp" />
                        </div>
                      </CollapsePanel>
                    </div>

                    <!-- 游戏内代理 -->
                    <div class="args-section collapse-card">
                      <button class="collapse-head" :class="{ merged: proxyOpen }"
                        @click="proxyOpen = !proxyOpen">
                        <span>
                          <GlyphIcon name="gear" :size="14" /> {{ t("proxy.title") }}
                        </span>
                        <svg class="collapse-chevron" :class="{ flip: proxyOpen }" viewBox="0 0 24 24" width="13"
                          height="13" fill="none" stroke="currentColor" stroke-width="1.5">
                          <path d="m6 9 6 6 6-6" />
                        </svg>
                      </button>
                      <CollapsePanel :open="proxyOpen">
                        <ProxyPanel :args="argsOf(selected.uuid)" @update:args="updateArgs" />
                      </CollapsePanel>
                    </div>
                  </div>
                </Transition>

                <!-- 未选中实例：多选提示 / 空提示。两者都要是 .detail-content 的直接 flex 子节点，
                   靠 flex:1 垂直居中 -->
                <template v-if="!selected">
                  <template v-if="multiSelect">
                    <div class="multi-detail">
                      <div class="multi-detail-icon">
                        <GlyphIcon name="check-square" :size="32" />
                      </div>
                      <h2>{{ t("multi.detailTitle") }}</h2>
                      <p>{{ t("multi.detailDesc", { count: selectedIds.size }) }}</p>
                    </div>
                  </template>
                  <div v-else class="placeholder">{{ t("detail.selectHint") }}</div>
                </template>
              </div>
            </Transition>
          </section>
        </template>

      </main>


      <!-- ===== 右键菜单（MainCtxMenu 组件） ===== -->
      <MainCtxMenu :menu="ctxMenu" :groups="groups" :cloud-ready="cloudReady" :compat-mode="compatMode"
    :renderdoc-available="renderdocSupported" @close="closeCtxMenu" @select-all="onGroupSelectAll"
        @launch-group="launchGroupAll" @move-group="onMoveGroupClick" @delete-group="onDeleteGroup"
        @inst-action="onInstMenuAction" @multi-move="openMoveGroupPicker(null)" @multi-delete="onMultiDelete"
        @multi-launch="multiLaunch" />
    </template>

    <!-- ===== 关闭游戏确认 ===== -->
    <BaseModal v-if="stopAsk && selected" :title="t('launch.stop')" :closable="false"
      @close="!stopBusy && (stopAsk = false)">
      <p class="delete-tip">{{ t("launch.stopConfirm") }}</p>
      <div class="modal-actions">
        <BaseButton :disabled="stopBusy" @click="stopAsk = false">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="danger" :disabled="stopBusy" @click="doStop">{{ t("launch.stop") }}</BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 使用其他账户启动：挑一个账户，切成当前账户后再启动 ===== -->
    <BaseModal v-if="accountPickOpen" :title="t('launchMenu.pickAccountTitle')" :closable="false"
      @close="accountPickOpen = false">
      <p class="modal-text">{{ t("launchMenu.pickAccountDesc") }}</p>
      <div class="pick-account-list">
        <label v-for="acc in otherAccounts" :key="acc.uuid" class="pick-account-row"
          :class="{ 'is-on': pickAccountUuid === acc.uuid }">
          <input v-model="pickAccountUuid" type="radio" :value="acc.uuid" class="pick-account-radio" />
          <span class="pick-account-name">{{ acc.userName }}</span>
          <span class="pick-account-type">{{ accountTypeLabel(acc) }}</span>
        </label>
      </div>
      <div class="modal-actions">
        <BaseButton @click="accountPickOpen = false">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="pickingAccount || !pickAccountUuid" @click="launchWithAccount">
          {{ t("launchMenu.pickAccountStart") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 重命名实例弹窗 ===== -->
    <BaseModal v-if="showRename && selected" :title="t('actions.renameTitle')" :closable="false"
      @close="showRename = false">
      <label class="field-label" for="inst-rename">{{ t("add.name") }}</label>
      <!-- autofocus：弹窗一开就能直接改名字，不用先点一下输入框 -->
      <input id="inst-rename" v-model="renameName" class="field-input" autofocus
        :class="{ 'is-invalid': renameConflict }" @keyup.enter="doRename" spellcheck="false" />
      <p v-if="renameConflict" class="error-text" role="alert">{{ t("actions.nameExists") }}</p>

      <div class="modal-actions">
        <BaseButton @click="showRename = false">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="renameBusy || renameConflict || !renameName.trim()" @click="doRename">
          {{ t("actions.confirm") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 复制实例：整份实例目录复制到新名字下 ===== -->
    <BaseModal v-if="copyInst" :title="t('actions.copyInstance')" :closable="false" @close="closeCopy">
      <label class="field-label" for="inst-copy-name">{{ t("copy.nameLabel") }}</label>
      <input id="inst-copy-name" v-model="copyName" class="field-input" autofocus
        :class="{ 'is-invalid': copyConflict }" :disabled="copyBusy" @keyup.enter="doCopy" spellcheck="false" />
      <p v-if="copyConflict" class="error-text" role="alert">{{ t("actions.nameExists") }}</p>
      <p v-else class="field-hint">{{ t("copy.hint") }}</p>

      <!-- 要复制多少文件事先不知道，只给滚动动画条 -->
      <div v-if="copyBusy" class="delete-progress">
        <div class="delete-progress-bar rolling"></div>
      </div>
      <p v-if="copyBusy" class="delete-progress-text">{{ t("copy.copying") }}</p>

      <div class="modal-actions">
        <BaseButton :disabled="copyBusy" @click="closeCopy">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="copyBusy || !copyName.trim() || copyConflict" @click="doCopy">
          {{ copyBusy ? t("copy.copying") : t("actions.copyInstance") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 删除实例确认 ===== -->
    <BaseModal v-if="showDelete && selected" :title="t('actions.deleteTitle')" :closable="false"
      @close="!deleteBusy && (showDelete = false)">
      <p class="delete-tip">{{ t("actions.deleteConfirm") }}</p>
      <p class="modal-detail">{{ selected.name }}</p>

      <!-- 删除进度：整目录挪回收站无法取得真实进度，只显示滚动动画条 -->
      <div v-if="deleteBusy" class="delete-progress">
        <div class="delete-progress-bar rolling"></div>
      </div>
      <p v-if="deleteBusy" class="delete-progress-text">{{ t("actions.deleting") }}</p>

      <div class="modal-actions">
        <BaseButton :disabled="deleteBusy" @click="showDelete = false">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="danger" :disabled="deleteBusy" @click="doDelete">
          {{ deleteBusy ? t("actions.deleting") : t("actions.delete") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 多选删除确认 ===== -->
    <BaseModal v-if="showMultiDelete" :title="t('multi.deleteTitle')" :closable="false"
      @close="!multiDeleteBusy && (showMultiDelete = false)">
      <p class="delete-tip">{{ t("multi.deleteConfirm", { count: selectedIds.size }) }}</p>

      <!-- 删除进度：真实进度，已完成实例数 / 总数 -->
      <div v-if="multiDeleteBusy" class="delete-progress">
        <div class="delete-progress-bar" :style="{ width: multiPct + '%' }"></div>
      </div>
      <p v-if="multiDeleteBusy" class="delete-progress-text">
        {{ t("multi.deleting", { done: multiDone, total: multiTotal }) }}
      </p>

      <div class="modal-actions">
        <BaseButton :disabled="multiDeleteBusy" @click="showMultiDelete = false">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="danger" :disabled="multiDeleteBusy" @click="doMultiDelete">
          {{ multiDeleteBusy ? t("actions.deleting") : t("multi.delete") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 文件补全失败：后台下载没跑通，说清原因并给重试 ===== -->
    <BaseModal v-if="prepareError" :title="t('launch.prepareErrorTitle')" :width="440"
      @close="prepareError = null">
      <p class="modal-text">{{ prepareError.message }}</p>
      <div class="modal-actions">
        <BaseButton @click="prepareError = null">{{ t("actions.close") }}</BaseButton>
        <BaseButton variant="primary" @click="retryPrepare">{{ t("launch.prepareRetry") }}</BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 启动缺 Java：先提示，确认后去下载对应版本 ===== -->
    <BaseModal v-if="javaMissing !== null" :title="t('launch.javaMissingTitle')" :width="440"
      :closable="false" @close="javaMissing = null">
      <p class="modal-text">{{ t("launch.javaMissingText", { java: javaMissing }) }}</p>
      <div class="modal-actions">
        <BaseButton @click="javaMissing = null">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="primary" @click="downloadMissingJava">
          {{ t("launch.javaMissingDownload", { java: javaMissing }) }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 图形调试器：选哪个调试器启动，或只生成界面要填的参数 ===== -->
    <DebuggerLaunchModal :open="debuggerAsk && !!selected" :uuid="selected?.uuid ?? ''" :nsight="hasNsight"
      @close="debuggerAsk = false" @launch="onDebuggerLaunch" />

    <!-- ===== 修改实例图标：右键实例 → 选择图片 → 截图范围 ===== -->
    <IconPickModal v-if="iconPickInst" :uuid="iconPickInst.uuid" :name="iconPickInst.name" :path="iconPickPath"
      @close="((iconPickInst = null), (iconPickPath = ''))" />

    <!-- ===== 自更新：确认后下载并按平台安装（见主页顶部「发现新版本」）===== -->
    <BaseModal v-if="updateAsk && updateInfo" :title="t('update.title')" :width="520" :closable="!updating"
      @close="updateAsk = false">
      <p class="modal-text">
        {{ t("update.current", { current: updateInfo.current, latest: updateInfo.latest }) }}
      </p>
      <div v-if="updateCurrentSha1" class="update-hash-row">
        <span class="update-hash-label">{{ t("update.currentSha1") }}</span>
        <code class="update-hash">{{ updateCurrentSha1 }}</code>
      </div>
      <div class="update-hash-row">
        <span class="update-hash-label">{{ t("update.latestSha1") }}</span>
        <code class="update-hash">{{ updateLatestSha1 || t("update.sha1Missing") }}</code>
      </div>
      <div v-if="updating" class="update-download-progress">
        <div class="progress-track" role="progressbar" aria-valuemin="0" aria-valuemax="100"
          :aria-valuenow="updateProgress && updateProgress.total ? updateDownloadPercent : undefined">
          <div class="progress-fill" :class="{ 'is-roll': !updateProgress?.total }"
            :style="updateProgress?.total ? { width: updateDownloadPercent + '%' } : undefined" />
        </div>
        <p class="update-download-detail">
          <template v-if="!updateProgress">{{ t("update.preparingDownload") }}</template>
          <template v-else-if="updateProgress.total">{{ t("update.progress", { percent: updateDownloadPercent, done: formatSize(updateProgress.downloaded), total: formatSize(updateProgress.total) }) }}</template>
          <template v-else>{{ t("update.progressUnknown", { done: formatSize(updateProgress.downloaded) }) }}</template>
        </p>
      </div>

      <template v-if="updateInfo.assets.length > 1">
        <label class="update-section-label" for="update-asset">{{ t("update.asset") }}</label>
        <!-- WebKit 走不了 base-select 的原生弹层，用自绘下拉；浮层 Teleport 到 body，免得被弹窗裁切 -->
        <div class="update-asset-select">
          <button id="update-asset" ref="updateAssetBtnEl" type="button" class="field-select update-asset-btn"
            :disabled="updating" aria-haspopup="listbox" :aria-expanded="updateAssetOpen"
            @click="toggleUpdateAssetMenu">
            <span class="update-asset-text">{{ updateAsset }}</span>
          </button>
          <Teleport to="body">
            <Transition name="drop">
              <div v-if="updateAssetOpen" ref="updateAssetMenuEl" class="update-asset-menu"
                :style="updateAssetMenuStyle" role="listbox" :aria-label="t('update.asset')">
                <button v-for="item in updateInfo.assets" :key="item.name" type="button" role="option"
                  class="update-asset-option" :class="{ 'is-selected': item.name === updateAsset }"
                  :aria-selected="item.name === updateAsset" :disabled="updating"
                  @click="pickUpdateAsset(item.name)">
                  {{ item.name }}
                </button>
              </div>
            </Transition>
          </Teleport>
        </div>
      </template>
      <p v-if="updateInfo.notes" class="update-section-label">{{ t("update.notes") }}</p>
      <pre v-if="updateInfo.notes" class="update-notes">{{ updateInfo.notes }}</pre>
      <p v-if="needsUpdateTarget" class="field-hint">{{ t("update.linuxHint") }}</p>
      <div class="modal-actions update-dialog-actions">
        <BaseButton :disabled="updating" @click="updateAsk = false">{{ t("compatMode.later") }}</BaseButton>
        <BaseButton variant="primary" :disabled="updating" @click="applyUpdate">
          {{ updating ? t("update.applying") : t("update.action") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 自更新校验：当前 SHA1 与服务器最新版本 SHA1，方便核对新可执行文件 ===== -->
    <BaseModal v-if="updateVerify" :title="t('update.verifyTitle')" :width="600" @close="updateVerify = null">
      <p class="modal-text">{{ t("update.verifyDesc") }}</p>
      <div class="update-hash-row">
        <span class="update-hash-label">{{ t("update.currentSha1") }}</span>
        <code class="update-hash">{{ updateVerify.beforeSha1 }}</code>
      </div>
      <div class="update-hash-row">
        <span class="update-hash-label">{{ t("update.latestSha1") }}</span>
        <code class="update-hash">{{ updateVerify.latestSha1 }}</code>
      </div>
      <div class="modal-actions update-verify-actions">
        <BaseButton variant="primary" @click="updateVerify = null">{{ t("actions.close") }}</BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 兼容模式迁移：确认后执行，成功直接重启（见主页顶部提示条的「迁移实例」）===== -->
    <BaseModal v-if="migrateAsk" :title="t('compatMode.title')" :width="470" :closable="!migrating"
      @close="migrateAsk = false">
      <p class="modal-text">{{ t("compatMode.desc") }}</p>
      <p class="modal-text">{{ t("compatMode.ask") }}</p>
      <div class="modal-actions">
        <BaseButton :disabled="migrating" @click="migrateAsk = false">{{ t("compatMode.later") }}</BaseButton>
        <BaseButton variant="primary" :loading="migrating" @click="confirmMigrateCompat">
          {{ migrating ? t("compatMode.running") : t("compatMode.migrate") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 首启向导第一步：界面语言（见 checkFirstRun）===== -->
    <FirstRunLanguage v-if="langSetup" @close="onLangClosed" />

    <!-- ===== 首启向导第二步：把旧启动器的数据搬过来（见 checkOldData）=====
         语言那一步答完才显示，免得两个弹窗叠在一起 -->
    <OldDataModal v-if="oldData && langDone" :colormc="oldData.colormc" :minecraft="oldData.minecraft"
      @next="onOldDataNext" />

    <!-- ===== 首启向导第三步：主页面设置（见 advanceFirstRun）===== -->
    <FirstRunSetup v-if="firstRunSetup" @close="onFirstRunDone" />

    <!-- ===== 首启最后：执行前面收集的旧数据处理，兼容模式完成后自动重启 ===== -->
    <FirstRunApplyModal v-if="firstRunApplyPlan" :plan="firstRunApplyPlan"
      @updated="onOldDataDone" @close="firstRunApplyPlan = null" />

    <!-- ===== 选择目标分组：转移分组与移动选中实例共用 ===== -->
    <BaseModal v-if="showMoveGroupPick" :title="t('group.pickTitle')" :closable="false"
      @close="showMoveGroupPick = false">
      <p class="delete-tip">{{ movePickDesc }}</p>
      <p v-if="movePickName" class="modal-detail">{{ movePickName }}</p>

      <!-- 目标分组：候选里已排掉源分组自己，所以"确定"下去一定有实际动作 -->
      <select v-model="moveGroupTarget" class="field-select pick-select" :disabled="!movePickOptions.length">
        <option v-for="o in movePickOptions" :key="o.id" :value="o.id">
          {{ t("group.pickOption", { name: o.name, count: o.count }) }}
        </option>
      </select>
      <p v-if="!movePickOptions.length" class="modal-sub">{{ t("group.pickNone") }}</p>

      <div class="modal-actions">
        <BaseButton @click="showMoveGroupPick = false">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="!movePickOptions.length" @click="confirmMoveTarget">
          {{ t("actions.confirm") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 删除分组确认 ===== -->
    <BaseModal v-if="showDeleteGroup" :title="t('group.delete')" :closable="false" @close="showDeleteGroup = false">
      <p class="delete-tip">{{ t("group.deleteConfirm", { count: deleteGroupCount }) }}</p>
      <p class="modal-detail">{{ deleteGroupName }}</p>

      <div class="modal-actions">
        <BaseButton @click="showDeleteGroup = false">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="danger" :disabled="deleteGroupBusy" @click="doDeleteGroup">
          {{ t("group.delete") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 添加分组弹窗 ===== -->
    <BaseModal v-if="showAddGroup" :title="t('group.addGroup')" :closable="false" @close="showAddGroup = false">
      <label class="field-label" for="inst-group-name">{{ t("group.namePlaceholder") }}</label>
      <input id="inst-group-name" v-model="groupName" class="field-input" autofocus @keyup.enter="createGroup"
        spellcheck="false" />

      <p v-if="groupError" class="error-text">{{ groupError }}</p>

      <div class="modal-actions">
        <BaseButton @click="showAddGroup = false">{{ t("add.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="groupAdding" @click="createGroup">
          {{ t("group.addGroup") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- ===== 拖拽整合包文件遮罩层 ===== -->
    <!-- 拖拽文件 / 登录卡片时的遮罩；标题按拖入类型变，见 DROP_TITLE_KEYS -->
    <DropOverlay v-if="fileDragOver" :title="t(dropTitleKey)" />

    <!-- 启动方式菜单：列表 / 详情 / 主页三处启动按钮共用一份，落点由点击处给 -->
    <RowMenu v-if="launchMenuOpen" :x="launchMenuPos.x" :y="launchMenuPos.y" :items="launchMenuItems"
      @pick="onLaunchMenuPick" @close="launchMenuOpen = false" />
  </div>
</template>

<style scoped src="./main-window.css"></style>
<style scoped src="../../styles/parts/multi-bar.css"></style>
<style scoped src="../../styles/parts/instance-check.css"></style>
