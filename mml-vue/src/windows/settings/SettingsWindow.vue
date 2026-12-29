<script setup lang="ts">
// 启动器设置窗口：左侧标签导航 + 右侧内容区
// 标签：界面 / Java / 网络与下载 / 游戏启动 / 手柄 / 皮肤与头像 / 客户端设置 / 本地文件 / 启动器功能
//
// 这里只做编排：状态与保存逻辑全在 composables/（每个标签一份），排版在 parts/tabs/，窗口级样式在 settings.css。
// 本文件负责：标签切换（记忆上次所在页）、Esc 关窗、分组级「恢复默认」的派发与高亮。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import TabRail from "../../components/ui/TabRail.vue";
import GlobalSearchBar from "../../components/GlobalSearchBar.vue";
import SaveStateText from "./parts/SaveStateText.vue";
import UiTab from "./parts/tabs/UiTab.vue";
import JavaTab from "./parts/tabs/JavaTab.vue";
import NetworkTab from "./parts/tabs/NetworkTab.vue";
import LaunchTab from "./parts/tabs/LaunchTab.vue";
import GamepadTab from "./parts/tabs/GamepadTab.vue";
import SkinTab from "./parts/tabs/SkinTab.vue";
import ClientTab from "./parts/tabs/ClientTab.vue";
import LocalFilesTab from "./parts/tabs/LocalFilesTab.vue";
import CloudTab from "./parts/tabs/CloudTab.vue";
import ExperimentalTab from "./parts/tabs/ExperimentalTab.vue";
import { loadBuildInfo } from "../../lib/buildInfo";
import { t } from "../../lib/i18n";
import { showToast } from "../../lib/toast";
import { loadGuiConfig } from "../../lib/guiConfig";
import { scrollToElementSmooth } from "../../lib/scrollTop";
import { selectedInstance } from "../../lib/settings";
import { commands, type InstanceInfoDto } from "../../lib/bindings";
import { buildGlobalSearchCommands } from "../main/globalSearchCommands";
import {
  applySettingsTarget,
  clearTargetSettingsGroup,
  clearTargetSettingsItem,
  clearTargetSettingsTab,
  isTauri,
  SETTINGS_TARGET_EVENT,
  targetSettingsGroup,
  targetSettingsItem,
  targetSettingsTab,
  windowParams,
  type SettingsTargetPayload,
} from "../windowManager";
import { useUnlisteners } from "../../composables/useUnlisteners";
import { KEYS, readString, writeString } from "../../lib/storage";
import { useSettingsUi } from "./composables/useSettingsUi";
import { useSettingsSkin } from "./composables/useSettingsSkin";
import { useSettingsNetwork } from "./composables/useSettingsNetwork";
import { useSettingsLaunch } from "./composables/useSettingsLaunch";
import { useSettingsJava } from "./composables/useSettingsJava";
import { useSettingsClient } from "./composables/useSettingsClient";
import { useSettingsLocalFiles } from "./composables/useSettingsLocalFiles";
import { useSettingsGamepad } from "./composables/useSettingsGamepad";
import { useStaggerEnter } from "../../composables/useStaggerEnter";
import { isSettingsTab, SETTINGS_TABS, type SettingsTab } from "./types";
import { GROUP_TITLES, groupsOfTab, RESETTABLE_GROUPS, settingsHitOf, type SettingsHit } from "./search";
import "./settings.css";

const emit = defineEmits<{
  /** 请求关闭本窗口，由标题栏关闭按钮与 Esc 触发 */
  (e: "close"): void;
}>();

// ================= 全局搜索 =================

/** 设置标题栏搜索是否展开 / 弹窗打开，用来让右侧手柄配置条平滑让位 */
const searchActive = ref(false);
/** 主窗口当前选中的实例 uuid；读配置，跨窗口切换实例后打开搜索也能跟上 */
const searchInstanceUuid = ref(selectedInstance.value);
/** 主窗口实例列表，用来把 uuid 换成显示名 */
const searchInstances = ref<InstanceInfoDto[]>([]);
/** 全局搜索当前上下文里的实例 */
const searchInstance = computed(
  () => searchInstances.value.find((item) => item.uuid === searchInstanceUuid.value) ?? null,
);
/** 全局搜索指令：文件夹、窗口导航与设置项，不含主窗口专属的启动 / 重命名等动作 */
const globalSearchCommands = computed(() =>
  buildGlobalSearchCommands({
    instance: searchInstance.value
      ? {
          uuid: searchInstance.value.uuid,
          name: searchInstance.value.name,
          modpackType: searchInstance.value.modpackType,
        }
      : null,
  }),
);

/** 展开搜索或打开弹窗前刷新选中的实例与实例列表，拿不到实例时仍可搜索全局窗口与设置项 */
async function refreshSearchContext() {
  try {
    const cfg = await loadGuiConfig();
    searchInstanceUuid.value = cfg?.mainWindow.selectedInstance ?? selectedInstance.value;
    searchInstances.value = await commands.main.getInstances();
  } catch (e) {
    console.error("[SettingsWindow] 读取全局搜索实例上下文失败", e);
  }
}

// ================= 标签（记住上次所在页） =================

/**
 * 读回上次停留的标签页
 *
 * # 返回值
 *
 * 本地存过且仍合法时用它，否则回落到「界面」
 */
function storedTab(): SettingsTab {
  const raw = readString(KEYS.settingsTab);
  return isSettingsTab(raw) ? raw : "ui";
}

const tab = ref<SettingsTab>(storedTab());
/** 右侧内容滚动容器 */
const contentEl = ref<HTMLElement | null>(null);
/** 页头滚出标题栏后显示面包屑 */
const showBreadcrumb = ref(false);
/** 当前滚动到的分组 id；空串表示还没进入分组 */
const currentGroupId = ref("");

/** 标题栏文案：页头滚出标题栏后显示「启动器设置 > 当前标签 > 当前分组」 */
const windowTitle = computed(() => {
  if (!showBreadcrumb.value) return t("features.settings");
  const parts = [t("features.settings"), t(`winSettings.tab.${tab.value}`)];
  const groupKey = GROUP_TITLES[currentGroupId.value];
  if (groupKey) parts.push(t(groupKey));
  return parts.join(" > ");
});

/**
 * 落到本次打开指定的标签
 *
 * 入口是主窗口标题栏的手柄弹窗（「手柄设置」），单窗口模式下可能已经停在本窗口，
 * 所以除了挂载时读一次，还要跟着参数变化再读。参数读完即清，之后切页不受它影响。
 */
const pendingSettingsGroup = ref<string | null>(null);
/** 本次要精确高亮的设置项文案键；与分组一起读走 */
const pendingSettingsItem = ref<string | null>(null);
/** 配置是否加载完；加载前不处理分组跳转，免得锁定的分组被当成未锁定 */
let settingsReady = false;

function applyTargetTab() {
  const wanted = targetSettingsTab();
  const wantedGroup = targetSettingsGroup();
  const wantedItem = targetSettingsItem();
  if (!wanted && !wantedGroup && !wantedItem) return;
  clearTargetSettingsTab();
  clearTargetSettingsGroup();
  clearTargetSettingsItem();
  if (isSettingsTab(wanted)) tab.value = wanted;
  ensureVisibleTab();
  pendingSettingsGroup.value = wantedGroup;
  pendingSettingsItem.value = wantedItem;
  if (settingsReady) void applyPendingSettingsGroup();
}

/** 滚到全局搜索指定的设置分组；锁定时先走解锁 */
async function applyPendingSettingsGroup() {
  const group = pendingSettingsGroup.value;
  if (!group) return;
  pendingSettingsGroup.value = null;
  const item = pendingSettingsItem.value;
  pendingSettingsItem.value = null;
  const hit = settingsHitOf(tab.value, group, item);
  if (hit) await onSearchSelect(hit);
}

watch(() => [windowParams.value.tab, windowParams.value.settingsGroup, windowParams.value.settingsItem], applyTargetTab);

/** 右侧换页：标题只渐变、不位移；各分组按顺序落下 */
const { enter: enterPage, leave: leavePage } = useStaggerEnter(".setting-group", {
  fade: ".set-content-head",
});

watch(tab, (v) => {
  writeString(KEYS.settingsTab, v);
  clearFlash();
  void nextTick(updateBreadcrumb);
});

// ================= 各区域状态 =================

const ui = useSettingsUi();
const skin = useSettingsSkin();
const network = useSettingsNetwork();
const launch = useSettingsLaunch();
const java = useSettingsJava();
const client = useSettingsClient();
// 本地文件的统计只在打开那一页时做，见 LocalFilesTab 的 onMounted
const files = useSettingsLocalFiles();
/** 资源映射是否可用：开启且不在兼容模式 */
const resourceLinkOn = computed(() => client.experimental.value.resourceLink && !client.experimental.value.minecraftFolderCompat);
// 手柄编辑状态放在这一层：切标签时 GamepadTab 会被卸载，未保存内容不能跟着丢
const gamepad = useSettingsGamepad();

/** 当前页的保存状态：放到标题栏搜索框左边 */
const headerSave = computed(() => {
  if (tab.value === "network") {
    return { state: network.saveState.value, pending: network.proxyDirty.value };
  }
  if (tab.value === "launch") return { state: launch.saveState.value };
  if (tab.value === "client") return { state: client.saveState.value };
  return null;
});

// ================= 锁定客户端设置 =================

/** 本次打开设置窗口是否已用密码解锁；不跨窗口、不落盘 */
const clientUnlocked = ref(false);
const unlockOpen = ref(false);
const unlockPassword = ref("");
const unlockError = ref("");
/** 搜索命中锁定分组时，解锁成功后再跳过去 */
const pendingHit = ref<SettingsHit | null>(null);

/** 客户端设置是否被锁定 */
const clientLocked = computed(() => client.client.value.lockClient);

/** 锁定时要隐藏的设置分组：服主定制内容 + 高级 / 危险项，见 docs 的锁定说明 */
const LOCKED_GROUPS = [
  "servers", "cloud", "loginLock", "instanceLock", "customHome",
  "customUi", "music", "gameTitle", "serverPack",
  "theme", "bgImage", "jvm", "launchCmd", "experimental",
  "launcherFeatures",
];

/**
 * 搜索跳转时额外按锁定处理的组
 *
 * `window` 组里只有材质 / 不透明度被 `v-if="!locked"` 藏掉，`launchCheck` 组里只有自动进入存档那两条；
 * 整组不在 LOCKED_GROUPS 里，搜索命中时必须先解锁，否则会跳到控件已被藏掉的分组。
 */
const SEARCH_LOCKED_GROUPS = [...LOCKED_GROUPS, "window", "launchCheck"];

/** 本次是否处于锁定状态；解锁后本次设置窗口全部放开 */
const locked = computed(() => clientLocked.value && !clientUnlocked.value);

/** 锁定时这些页在导航里不显示；恢复到上次标签或从别的窗口跳进来后要退回首页 */
function ensureVisibleTab() {
  if (!locked.value) return;
  if (tab.value === "client" || tab.value === "cloud") tab.value = "ui";
}

/**
 * 这个分组本次是否隐藏
 *
 * - `id`: 分组 id，见 search.ts 的索引
 *
 * # 返回值
 *
 * 锁着且属于锁定范围时返回 `true`
 */
function isLockedGroup(id: string): boolean {
  return locked.value && LOCKED_GROUPS.includes(id);
}

/** 左侧导航：未锁定，或本次已解锁时才显示「客户端设置」 */
const visibleTabs = computed(() =>
  SETTINGS_TABS.filter(
    (item) =>
      (item.id !== "client" && item.id !== "cloud") ||
      !clientLocked.value ||
      clientUnlocked.value,
  ),
);

/** 左侧导航条目：标题与说明随语言切换，其余交给共用的标签栏 */
const railItems = computed(() =>
  visibleTabs.value.map((item) => ({
    id: item.id,
    icon: item.icon,
    label: t(`winSettings.tab.${item.id}`),
    desc: t(`winSettings.tabDesc.${item.id}`),
  })),
);

/** 第一次加载配置期间不把「刚锁定」误判成需要踢回首页 */
let loadingConfig = true;

watch(
  () => client.client.value.lockClient,
  (value) => {
    if (loadingConfig || !value) return;
    // 刚在本页设置完密码：本次留在客户端设置页，让用户能看到「已锁定 / 解除」
    clientUnlocked.value = true;
  },
  // 加载配置时同步触发，避免 loadingConfig 复位后才跑到回调、把初始锁定误判成刚解锁
  { flush: "sync" },
);

/** 解锁弹窗的密码框：打开即聚焦，免得还要再点一下才能输入 */
const unlockInput = ref<HTMLInputElement | null>(null);
watch(unlockOpen, async (open) => {
  if (!open) return;
  await nextTick();
  unlockInput.value?.focus();
});

/** 打开解锁弹窗 */
function openUnlock(hit: SettingsHit | null = null) {
  pendingHit.value = hit;
  unlockPassword.value = "";
  unlockError.value = "";
  unlockOpen.value = true;
}

/** 校验密码并放行本次设置窗口 */
async function unlockClientSettings() {
  if (!unlockPassword.value) {
    unlockError.value = t("winSettings.clientLockWrong");
    return;
  }
  const ok = await client.verifyClientLock(unlockPassword.value);
  if (!ok) {
    unlockError.value = t("winSettings.clientLockWrong");
    return;
  }
  clientUnlocked.value = true;
  unlockOpen.value = false;
  unlockPassword.value = "";
  unlockError.value = "";
  const hit = pendingHit.value;
  pendingHit.value = null;
  if (hit) {
    await onSearchSelect(hit);
  } else {
    tab.value = "client";
  }
}

// 游戏标题那组显示在客户端设置页，但数据属于 window 设置：这里取出给 ClientTab
const { win: launchWin } = launch;

/** 搜索命中项的高亮框，坐标相对 .set-page，单位 px */
interface FlashBox {
  /** 左边缘 */
  left: number;
  /** 上边缘 */
  top: number;
  /** 宽度 */
  width: number;
  /** 高度 */
  height: number;
}

/** 刚被搜索命中的分组：找不到具体设置项时的兜底高亮 */
const flashGroup = ref("");
/** 搜索命中具体设置项时的高亮框 */
const flashBox = ref<FlashBox | null>(null);
let flashTimer: number | null = null;

/** 清掉当前高亮 */
function clearFlash() {
  flashGroup.value = "";
  flashBox.value = null;
  if (flashTimer !== null) {
    clearTimeout(flashTimer);
    flashTimer = null;
  }
}

/** 让某个分组短暂高亮（兜底），等用户看清落点 */
function flash(id: string) {
  clearFlash();
  flashGroup.value = id;
  flashTimer = window.setTimeout(clearFlash, 1600);
}

/** 折叠文本空白，用于把搜索索引文案和 DOM 文本对齐 */
function normalizeLabel(text: string): string {
  return text.replace(/\s+/g, " ").trim();
}

/** 在 root 里找文案 / aria-label / placeholder 与 label 精确匹配的最深可见元素 */
function findLabelElement(root: HTMLElement, label: string): HTMLElement | null {
  const wanted = normalizeLabel(label);
  if (!wanted) return null;
  const all = Array.from(root.querySelectorAll<HTMLElement>("*"));
  const matches = all.filter((el) => {
    const text = normalizeLabel(el.textContent ?? "");
    const aria = normalizeLabel(el.getAttribute("aria-label") ?? "");
    const placeholder = normalizeLabel(el.getAttribute("placeholder") ?? "");
    return text === wanted || aria === wanted || placeholder === wanted;
  });
  const leaves = matches.filter((el) => !matches.some((other) => other !== el && el.contains(other)));
  return leaves.find((el) => {
    const rect = el.getBoundingClientRect();
    return rect.width > 0 && rect.height > 0;
  }) ?? leaves[0] ?? null;
}

/** 直接挂在分组下的标签往后并控件时，遇到这些兄弟就停：它们属于下一个设置项 */
function isSettingBoundary(el: HTMLElement): boolean {
  return el.matches(
    ".group-head, .field-label, .args-label, .range-label, .look-label, .switch-row, .args-row, .args-switch-row, .range-row, .local-files-head, .local-files-list, .custom-ui-head, .custom-ui-sep, .custom-ui-actions, .java-add-row, .set-save-row, .tip-note, .lock-list, .lock-add, .custom-home-row, .program-icon-row, .bg-buttons, .pair-row, .grid-2, .look-row, .sample-row, .java-list-actions, .java-progress, .empty-tip",
  );
}

/** 把命中的标签元素扩成要框住的设置项：整行卡片优先，其次标签 + 后面的控件 */
function settingFlashTargets(labelEl: HTMLElement): HTMLElement[] {
  if (labelEl.matches("button, input, select, textarea")) {
    // 开关按钮（aria-label 命中）扩到所在行 / 标题行；其它按钮 / 输入框直接框控件
    if (labelEl.matches("button.switch")) {
      const row = labelEl.closest<HTMLElement>(".switch-row, .custom-ui-head, .gp-button-mode");
      if (row) return [row];
    }
    return [labelEl];
  }
  const row = labelEl.closest<HTMLElement>(
    ".local-file-row, .switch-row, .range-row, .args-switch, .look-item, .pair-item, .general-col, .gp-field, .gp-button-mode, .custom-ui-head, .custom-home-row, .java-add-row, .bg-buttons, .program-icon-row, .lock-add, .lock-item, .cloud-server, .custom-page-item, .custom-css-item, .java-card, .sample-row, .args-row, .group-head",
  );
  if (row) return [row];
  const parent = labelEl.parentElement;
  if (
    parent &&
    parent.matches(
      ".grid-2 > div, .general-col, .pair-item, .look-item, .gp-field, .custom-ui-head, .switch-text, .args-switch, .mem-group, .size-controls, .java-add-row, .bg-buttons, .program-icon-row, .lock-add, .custom-home-row",
    )
  ) {
    return [parent];
  }
  if (
    labelEl.matches(
      ".field-label, .args-label, .range-label, .look-label, .switch-label, .gp-bar-label, .custom-ui-title, .local-file-name, .group-title, .set-content-sub",
    )
  ) {
    const targets: HTMLElement[] = [labelEl];
    let sibling = labelEl.nextElementSibling;
    while (sibling instanceof HTMLElement) {
      if (isSettingBoundary(sibling)) break;
      targets.push(sibling);
      sibling = sibling.nextElementSibling;
    }
    return targets;
  }
  return [labelEl];
}

/** 找搜索命中项对应的 DOM 高亮目标；找不到返回 null */
function findSettingTarget(groupEl: HTMLElement, hit: SettingsHit): HTMLElement[] | null {
  const page = groupEl.closest<HTMLElement>(".set-page");
  if (hit.anchor) {
    const anchored = groupEl.querySelector<HTMLElement>(hit.anchor) ?? page?.querySelector<HTMLElement>(hit.anchor);
    if (anchored) return [anchored];
  }
  const header = page?.querySelector<HTMLElement>(".set-content-head");
  const labelEl = findLabelElement(groupEl, hit.label) ?? (header ? findLabelElement(header, hit.label) : null);
  return labelEl ? settingFlashTargets(labelEl) : null;
}

/** 把目标元素的矩形并起来，换算成 .set-page 内的坐标并留 4px 边距 */
function measureFlashBox(targets: HTMLElement[]): FlashBox | null {
  const page = targets[0]?.closest<HTMLElement>(".set-page");
  if (!page) return null;
  const pageRect = page.getBoundingClientRect();
  let left = Infinity;
  let top = Infinity;
  let right = -Infinity;
  let bottom = -Infinity;
  for (const el of targets) {
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) continue;
    left = Math.min(left, rect.left);
    top = Math.min(top, rect.top);
    right = Math.max(right, rect.right);
    bottom = Math.max(bottom, rect.bottom);
  }
  if (!Number.isFinite(left)) return null;
  const pad = 4;
  return {
    left: left - pageRect.left - pad,
    top: top - pageRect.top - pad,
    width: right - left + pad * 2,
    height: bottom - top + pad * 2,
  };
}

/** 让具体设置项短暂高亮；量不到矩形时返回 false，由调用方退回分组高亮 */
function flashTargets(targets: HTMLElement[]): boolean {
  const box = measureFlashBox(targets);
  if (!box) return false;
  clearFlash();
  flashBox.value = box;
  flashTimer = window.setTimeout(clearFlash, 1600);
  return true;
}

/** 等具体设置项渲染出来（本地文件统计 / 手柄配置是异步加载的），超时返回 null */
async function waitForSettingTarget(groupEl: HTMLElement, hit: SettingsHit, timeoutMs = 1500): Promise<HTMLElement[] | null> {
  const deadline = performance.now() + timeoutMs;
  for (;;) {
    const targets = findSettingTarget(groupEl, hit);
    if (targets) return targets;
    if (performance.now() >= deadline) return null;
    await new Promise((resolve) => window.setTimeout(resolve, 50));
  }
}

/** 各区域的 composable，顺序即"恢复默认"的派发顺序 */
function handlers() {
  return [ui, skin, network, launch, java, client];
}

/** 本页包含哪些分组；由搜索索引派生，锁定中的分组不参与"恢复本页默认" */
const pageGroups = computed(() =>
  groupsOfTab(tab.value).filter((id) => !isLockedGroup(id)),
);

/** 本页有没有可恢复的默认值；Java 页没有，列表是系统扫描出来的 */
const canResetPage = computed(() => pageGroups.value.some((id) => RESETTABLE_GROUPS.includes(id)));

/**
 * 恢复本页默认
 *
 * 只在内容区右上角保留这一个重置入口：范围是本页包含的分组，其它页不受影响。
 */
const confirmResetPage = ref(false);

async function onResetPage() {
  confirmResetPage.value = false;
  for (const id of pageGroups.value) {
    // 一个分组可能横跨两个 composable：窗口组的界面偏好归 ui，材质 / 透明度归 client，
    // 所以这里不 break，两个都跑一遍（不认这个 id 的会直接返回 false）
    for (const h of handlers()) await h.resetGroup(id);
  }
  showToast(t("winSettings.resetDone"));
}

// ================= 设置项搜索 =================

/** 取自绘标题栏高度，单位 px；取不到主题变量时按 0 处理 */
function titlebarHeight(): number {
  const raw = getComputedStyle(document.documentElement).getPropertyValue("--titlebar-h");
  const value = Number.parseFloat(raw);
  return Number.isFinite(value) ? value : 0;
}

/** 根据滚动位置更新标题栏面包屑：页头滚出标题栏后显示当前标签与分组 */
function updateBreadcrumb() {
  const scroller = contentEl.value;
  if (!scroller) return;
  const page = scroller.querySelector<HTMLElement>(".set-page");
  if (!page) {
    showBreadcrumb.value = false;
    currentGroupId.value = "";
    return;
  }
  const scrollerTop = scroller.getBoundingClientRect().top;
  const bar = titlebarHeight();
  const header = page.querySelector<HTMLElement>(".set-content-head");
  const scrolled = !!header && header.getBoundingClientRect().bottom <= scrollerTop + bar + 1;
  showBreadcrumb.value = scrolled;
  if (!scrolled) {
    currentGroupId.value = "";
    return;
  }
  // 取最后一个顶部越过标题栏下沿（含页面 22px 上边距）的分组作为当前分组
  const threshold = scrollerTop + bar + 22;
  let current = "";
  for (const group of page.querySelectorAll<HTMLElement>(".setting-group")) {
    if (group.getBoundingClientRect().top <= threshold) current = group.id.startsWith("set-") ? group.id.slice(4) : "";
    else break;
  }
  currentGroupId.value = current;
}

/** 命中搜索项：切到它的标签页，滚到命中的设置项，短暂高亮 */
async function onSearchSelect(hit: SettingsHit) {
  // 目标分组或整个客户端设置页锁着：先要密码，解锁后再跳转
  if (locked.value && (hit.tab === "client" || SEARCH_LOCKED_GROUPS.includes(hit.group))) {
    openUnlock(hit);
    return;
  }
  tab.value = hit.tab;
  // 右侧有 out-in 过渡：新面板要等旧面板退场后才挂上，轮询等它出现再找锚点
  let target: HTMLElement | null = null;
  for (let i = 0; i < 12; i += 1) {
    await nextTick();
    const el = document.getElementById(`set-${hit.group}`);
    if (el) {
      target = el;
      break;
    }
    await new Promise((resolve) => setTimeout(resolve, 30));
  }
  if (!target) return;
  // 新页的入场动画带 translateY 位移：等目标分组的位移动画结束再量位置，滚动距离才准；
  // 界面动画关闭时没有动画，直接滚。
  const running = target.getAnimations?.() ?? [];
  if (running.length) {
    await Promise.race([
      Promise.allSettled(running.map((animation) => animation.finished)),
      new Promise<void>((resolve) => window.setTimeout(resolve, 900)),
    ]);
  }
  const targets = await waitForSettingTarget(target, hit);
  // 具体设置项没渲染出来（如列表为空 / 异步未到）时，退到分组标题或本地文件统计行，别框整组
  const fallback = target.querySelector<HTMLElement>(".group-head, .local-files-head");
  // 标题栏悬浮在内容上方，定位时要在页面 22px 上边距之外再让出标题栏高度；已在目标位置时差值为 0，不再滚动
  scrollToElementSmooth(targets?.[0] ?? fallback ?? target, 22 + titlebarHeight());
  if (targets && flashTargets(targets)) return;
  if (fallback && flashTargets([fallback])) return;
  flash(hit.group);
}

// ================= 初始化 =================

/** 键盘监听：挂载时装上，卸载时摘掉，否则切到别的页面按 Esc 会被当成"关闭本窗口" */
function bindKeys() {
  document.addEventListener("keydown", onKeyDown);
}

function unbindKeys() {
  document.removeEventListener("keydown", onKeyDown);
}

const { track: trackUnlisteners } = useUnlisteners();

onMounted(async () => {
  bindKeys();
  window.addEventListener("resize", updateBreadcrumb);
  if (isTauri()) {
    // 其它窗口的全局搜索选中设置项：就地切页 / 滚动，不重载本窗口
    trackUnlisteners(
      listen<SettingsTargetPayload>(SETTINGS_TARGET_EVENT, (event) => {
        applySettingsTarget(event.payload?.tab, event.payload?.settingsGroup, event.payload?.settingsItem);
      }),
    );
  }
  applyTargetTab();
  // 各区域的加载互不依赖，一起发（失败的各自留空）；用 allSettled 兜底，
  // 任一处抛错也不能把 loadingConfig 永久卡住，否则锁定状态再也不会被同步
  await Promise.allSettled([
    network.load(),
    launch.load(),
    java.load(),
    client.load(),
    client.refreshLockInstances(),
    client.refreshCustomHome(),
    loadBuildInfo(),
  ]);
  loadingConfig = false;
  ensureVisibleTab();
  settingsReady = true;
  await applyPendingSettingsGroup();
  void nextTick(updateBreadcrumb);
});

onUnmounted(() => {
  unbindKeys();
  clearFlash();
  window.removeEventListener("resize", updateBreadcrumb);
});

/** 切到客户端设置页时刷新实例列表 / 自定义主页状态；设置窗口开着时它们可能已被改动 */
watch(tab, (v) => {
  if (v !== "client") return;
  void client.refreshLockInstances();
  void client.refreshCustomHome();
});

// ================= Esc 关窗 =================

/** 关闭前还有没保存的代理草稿时先确认，别让用户白填 */
const proxyLeaveAsk = ref(false);

function requestClose() {
  if (network.proxyDirty.value) {
    proxyLeaveAsk.value = true;
    return;
  }
  emit("close");
}

function discardProxyAndClose() {
  proxyLeaveAsk.value = false;
  emit("close");
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  // 本窗口自己的弹窗先关：BaseModal 不处理键盘，按 Esc 不能毫无反应
  if (unlockOpen.value) {
    unlockOpen.value = false;
    return;
  }
  if (confirmResetPage.value) {
    confirmResetPage.value = false;
    return;
  }
  if (proxyLeaveAsk.value) {
    proxyLeaveAsk.value = false;
    return;
  }
  // 其它弹窗（如 Java 页的确认框）自己听 Esc，别把整扇窗关掉
  if (document.querySelector(".modal-mask")) return;
  requestClose();
}
</script>

<template>
  <WindowFrame :class="['settings-frame', { 'is-search-active': searchActive, 'is-breadcrumb': showBreadcrumb }]" enter=":scope > *" glass-head :title="t('features.settings')" :display-title="windowTitle" body-fill body-flush @close="requestClose">
    <!-- 设置项搜索放在标题栏：全局可用，切哪个标签都在，且不随内容区滚动 -->
    <template #head-right>
      <SaveStateText v-if="headerSave" class="head-save-state" :state="headerSave.state"
        :pending="headerSave.pending" />
      <!-- 手柄页把配置条 Teleport 到这里：标题栏右侧工具槽 -->
      <span id="settings-head-tools" class="settings-head-tools" />
      <!-- 搜索放最右边：展开时右侧手柄配置条平滑收拢让位 -->
      <GlobalSearchBar v-model:searching="searchActive" :commands="globalSearchCommands"
        :instance-name="searchInstance?.name ?? ''" :width="tab === 'gamepad' ? '220px' : '320px'"
        @open="refreshSearchContext" />
    </template>

    <div class="settings-layout flex flex-1 min-h-0">
      <TabRail v-model="tab" :items="railItems" />

      <!-- 右侧内容区：每个标签一个面板，独立滚动 -->
      <div ref="contentEl" class="tab-content flex-1 min-w-0 overflow-y-scroll [scrollbar-gutter:stable] pt-0 pb-[22px]" @scroll.passive="updateBreadcrumb">
        <Transition :css="false" mode="out-in" @enter="enterPage" @leave="leavePage">
          <div :key="tab" class="set-page pt-[22px]">
        <!-- 当前页大标题 + 恢复本页默认（整页只保留这一个重置入口） -->
        <header class="set-content-head flex items-start justify-between gap-4">
          <div>
            <h2 class="set-content-title text-[19px] font-extrabold">{{ t(`winSettings.tab.${tab}`) }}</h2>
            <p class="set-content-sub text-[12px] text-dim mt-[3px]">{{ t(`winSettings.tabDesc.${tab}`) }}</p>
          </div>
          <BaseButton v-if="canResetPage" size="sm" class="shrink-0" @click="confirmResetPage = true">
            {{ t("winSettings.resetPage") }}
          </BaseButton>
        </header>

        <section class="set-panel pb-2">
          <UiTab v-if="tab === 'ui'" :settings="ui" :look="client" :locked="locked" :flash-group="flashGroup" />
          <JavaTab v-else-if="tab === 'java'" :settings="java" :flash-group="flashGroup" />
          <NetworkTab v-else-if="tab === 'network'" :settings="network" :flash-group="flashGroup" />
          <LaunchTab v-else-if="tab === 'launch'" :settings="launch" :look="client" :locked="locked"
            :flash-group="flashGroup" />
          <GamepadTab v-else-if="tab === 'gamepad'" :settings="gamepad" :flash-group="flashGroup" />
          <SkinTab v-else-if="tab === 'skin'" :settings="skin" :flash-group="flashGroup" />
          <ClientTab v-else-if="tab === 'client' && (clientUnlocked || !clientLocked)" :settings="client"
            v-model:win="launchWin" :flash-group="flashGroup" />
          <LocalFilesTab v-else-if="tab === 'files'" :files="files" :resource-link="resourceLinkOn"
            :flash-group="flashGroup" />
          <CloudTab v-else-if="tab === 'cloud'" :flash-group="flashGroup" />
          <ExperimentalTab v-else :settings="client" :client-unlocked="clientUnlocked" :flash-group="flashGroup"
            @unlock="openUnlock()" />
        </section>
        <!-- 搜索命中具体设置项时的高亮框：按目标元素的实际矩形计算，只框住命中的那一项 -->
        <div v-if="flashBox" class="setting-flash-box" aria-hidden="true"
          :style="{ left: flashBox.left + 'px', top: flashBox.top + 'px', width: flashBox.width + 'px', height: flashBox.height + 'px' }" />
          </div>
        </Transition>
      </div>
    </div>

    <!-- 解锁客户端设置：密码错误只在本弹窗里提示，不关窗 -->
    <BaseModal v-if="unlockOpen" :title="t('winSettings.clientLockUnlockTitle')" @close="unlockOpen = false">
      <p class="modal-text">{{ t("winSettings.clientLockUnlockPrompt") }}</p>
      <input ref="unlockInput" v-model="unlockPassword" class="field-input" type="password" spellcheck="false"
        :aria-label="t('winSettings.clientLockPassword')" @keyup.enter="unlockClientSettings" />
      <p v-if="unlockError" class="error-text">{{ unlockError }}</p>
      <div class="modal-actions">
        <BaseButton @click="unlockOpen = false">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="primary" @click="unlockClientSettings">
          {{ t("winSettings.clientLockUnlock") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- 恢复本页默认：只影响当前页，仍先确认一次 -->
    <BaseModal v-if="confirmResetPage" :title="t('winSettings.resetPageTitle')" @close="confirmResetPage = false">
      <p class="modal-text">{{ t("winSettings.resetPageConfirm") }}</p>
      <p class="modal-detail">{{ t(`winSettings.tab.${tab}`) }}</p>
      <div class="modal-actions">
        <BaseButton @click="confirmResetPage = false">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="danger" @click="onResetPage">{{ t("winSettings.resetPage") }}</BaseButton>
      </div>
    </BaseModal>
    <BaseModal v-if="proxyLeaveAsk" :title="t('winSettings.proxyUnsavedTitle')" @close="proxyLeaveAsk = false">
      <p class="modal-text">{{ t("winSettings.proxyUnsavedText") }}</p>
      <div class="modal-actions">
        <BaseButton @click="proxyLeaveAsk = false">{{ t("winSettings.proxyKeepEditing") }}</BaseButton>
        <BaseButton variant="danger" @click="discardProxyAndClose">{{ t("winSettings.proxyDiscard") }}</BaseButton>
      </div>
    </BaseModal>
  </WindowFrame>
</template>
