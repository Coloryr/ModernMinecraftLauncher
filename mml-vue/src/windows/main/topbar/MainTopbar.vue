<script setup lang="ts">
// 主窗口顶部栏：同时充当自绘标题栏（整条可拖动，两端放窗口按钮）
// 布局：品牌 + 主页切换 + 功能入口 + 主题切换 + 账户选择
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { t } from "../../../lib/i18n";
import AccountSelector from "../../../components/AccountSelector.vue";
import WindowControls from "../../../components/ui/WindowControls.vue";
import ModpackTitleIndicator from "../../../components/ModpackTitleIndicator.vue";
import DownloadTitleIndicator from "../../../components/DownloadTitleIndicator.vue";
import ResourceTitleIndicator from "../../../components/ResourceTitleIndicator.vue";
import JavaTitleIndicator from "../../../components/JavaTitleIndicator.vue";
import { detectOs, onTitleBarPointerDown, titleBarStyle } from "../../../lib/titlebar";
import { useWindowFullscreen } from "../../../lib/useWindowFullscreen";
import { useModpackStatus } from "../../../lib/modpackTasks";
import { pluginDecorated } from "../../../lib/decoration";
import GamepadPopup from "../../../components/GamepadPopup.vue";
import { useGamepadPresent } from "../../../lib/gamepadPresent";
import GlobalSearchBar from "../../../components/GlobalSearchBar.vue";
import type { GlobalSearchCommand } from "../../../lib/globalSearch";
import MainBrand from "./MainBrand.vue";
import { commands, type AccountStoreDto, type LobbyBackgroundDto } from "../../../lib/bindings";
import { isTauri } from "../../../lib/util";
import { openWindow } from "../../windowManager";
import type { FeatureId } from "../types";
import type { TopbarVisibility } from "../../../lib/topbar";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";

defineProps<{
  /** 功能入口列表，顺序即显示顺序 */
  features: Array<{ id: FeatureId; icon: string }>;
  /** 启动器主页是否正显示，用来给主页按钮上按下态 */
  newsActive: boolean;
  /** 当前账户；没有账户时为 null */
  currentAccount: AccountStoreDto | null;
  /** 可切换的账户列表，来自共享存储 */
  accounts: AccountStoreDto[];
  /** 没有实例时启动器主页是唯一内容，主页键固定按下且不可再切换 */
  homeLocked?: boolean;
  /** 各入口的显示状态；隐藏的入口整块不渲染 */
  visible: TopbarVisibility;
  /** 全局搜索指令，由主窗口按当前选中实例构建 */
  searchCommands: GlobalSearchCommand[];
  /** 当前选中实例名，用于搜索面板上下文 */
  searchInstanceName?: string;
}>();

// 下载 / 整合包两个进度指示器默认挂在下载整合包窗口，那个窗口关着时才回到这里。
// 单窗口模式下它只是应用内的一页，`windowOpen` 恒为 false，由那一页自己挂
const { status: modpackStatus, init: initModpackStatus } = useModpackStatus(false);
/** 全屏时顶栏要让出 macOS 的刘海 / 菜单栏区域 */
const fullscreen = useWindowFullscreen();
/** 平台判定：安全区这类"按系统"的样式用它，不跟标题栏样式走，否则换样式时外观会反转 */
const isMac = detectOs() === "macos";
/** 原生红黄绿由插件负责摆放：此时不再自绘窗口按钮，左侧按插件给的清空量让位 */
const pluginControls = computed(() => isMac && titleBarStyle === "macos");
let unsubModpack: (() => void) | null = null;

onMounted(async () => {
  unsubModpack = await initModpackStatus();
});

onUnmounted(() => {
  unsubModpack?.();
});

/** 下载整合包窗口是否还开着 */
const modpackWindowOpen = computed(() => !!modpackStatus.value?.windowOpen);
/** 手柄弹窗是否打开 */
const gamepadOpen = ref(false);
/** 有没有连着手柄：入口只在插着手柄时出现 */
const { present: hasGamepad } = useGamepadPresent();
/** 搜索展开或弹窗打开时隐藏顶栏右侧的 5 个图标按钮（主页 + 4 个功能入口），账户选择器保留 */
const searchActive = ref(false);

// 手柄拔掉后入口就没了，留着弹窗会再也关不上
watch(hasGamepad, (present) => {
  if (!present) gamepadOpen.value = false;
});

/** 后台联机会话：大厅窗口关着但房间还在 */
const lobbyInfo = ref<LobbyBackgroundDto | null>(null);
/** 上一次查询还没回来就不叠加下一次 */
let lobbyQuerying = false;
let lobbyTimer: ReturnType<typeof setInterval> | undefined;

/**
 * 查一次后台联机会话
 *
 * 后端会顺带刷新陶瓦状态：房间结束后这里拿到 null，按钮跟着消失。
 */
async function refreshLobbyInfo() {
  if (!isTauri() || lobbyQuerying) return;
  lobbyQuerying = true;
  try {
    lobbyInfo.value = await commands.lobby.background();
  } catch {
    lobbyInfo.value = null;
  } finally {
    lobbyQuerying = false;
  }
}

onMounted(() => {
  void refreshLobbyInfo();
  lobbyTimer = setInterval(refreshLobbyInfo, 3000);
});

onUnmounted(() => {
  clearInterval(lobbyTimer);
});

/** 后台联机的悬停提示：房主带房间码，加入方只说明在房间 */
const lobbyTip = computed(() => {
  const info = lobbyInfo.value;
  if (!info) return "";
  return info.room
    ? t("lobby.backgroundTip", { room: info.room })
    : t("lobby.backgroundTipNoRoom");
});

/** 打开大厅：后台会话还在时按同一个窗口 uuid 接回去 */
function openLobby() {
  void openWindow("lobby");
}

/** 顶栏动作，一律抛给主窗口执行 */
const emit = defineEmits<{
  /** 切换启动器主页 */
  (e: "toggle-news"): void;
  /** 打开某个功能入口 */
  (e: "feature", id: FeatureId): void;
  /** 账户选择器换人 */
  (e: "update:account", acc: AccountStoreDto): void;
}>();
</script>

<template>
  <header
    class="topbar relative z-10 flex shrink-0 items-center gap-3 border-b border-border bg-side px-[18px] h-[var(--titlebar-h)] max-h-[var(--titlebar-h)] min-h-[var(--titlebar-h)]"
    :class="[titleBarStyle, {
    'is-macos': isMac,
    'is-plugin-decorated': pluginDecorated,
    'is-plugin-controls': pluginControls,
    'is-fullscreen': fullscreen,
  }]" @pointerdown="onTitleBarPointerDown">
    <!-- 品牌块与加载期间的标题栏共用，见 MainBrand.vue -->
    <MainBrand />

    <div class="topbar-right ml-auto flex items-center gap-1.5">
      <!-- 进度指示器：排在主页按钮左边（整排的最前面）。
           主页面在两种窗口模式下都是这个顶栏，所以两种模式都挂；
           功能页用的是 WindowFrame 那套标题栏，那边也有同名组件，跟着当时的标题栏走。
           没有任务时各自整块不存在，不留空位 -->
      <ModpackTitleIndicator v-if="visible.modpack && !modpackWindowOpen" />
      <DownloadTitleIndicator v-if="visible.download && !modpackWindowOpen" />
      <ResourceTitleIndicator v-if="visible.resource" />
      <JavaTitleIndicator v-if="visible.java" />

      <!-- 后台联机：大厅窗口关了但房间还在，点一下接回大厅 -->
      <button v-if="visible.lobby && lobbyInfo" class="topbar-icon-btn lobby-status" v-tip="lobbyTip"
        :aria-label="lobbyTip" @click="openLobby">
        <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.5"
          stroke-linecap="round" stroke-linejoin="round">
          <path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2" />
          <circle cx="9" cy="7" r="4" />
          <path d="M23 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75" />
        </svg>
        <span class="lobby-dot" aria-hidden="true" />
      </button>

      <!-- 全局搜索：点放大镜在顶栏原地展开输入框与下拉结果，输入框内按钮可切到弹窗搜索 -->
      <GlobalSearchBar v-model:searching="searchActive" :commands="searchCommands"
        :instance-name="searchInstanceName ?? ''" variant="topbar" width="clamp(160px, 24vw, 240px)" />

      <!-- 搜索展开时右侧 5 个图标按钮组收拢，账户选择器保留；收起后展开 -->
      <div class="topbar-tools" :class="{ 'is-hidden': searchActive }" :inert="searchActive ? true : undefined">
        <div class="topbar-tools-inner flex items-center gap-1.5">
      <!-- 启动器主页（切换按钮） -->
      <button v-if="visible.home" class="topbar-icon-btn" :class="{ pressed: newsActive || homeLocked }" :disabled="homeLocked"
        v-tip="homeLocked ? t('home.locked') : t('home.entry')"
        :aria-label="homeLocked ? t('home.locked') : t('home.entry')" @click="emit('toggle-news')">
        <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.5"
          stroke-linecap="round" stroke-linejoin="round">
          <path d="m3 10 9-7 9 7v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V10z" />
          <path d="M9 22V12h6v10" />
        </svg>
      </button>

      <!-- 功能入口 -->
      <!-- 只有图标：v-tip 之外补 aria-label，读屏与自动化只看得到后者 -->
      <button v-for="f in features" :key="f.id" class="topbar-icon-btn" v-tip="t('features.' + f.id)"
        :aria-label="t('features.' + f.id)" @click="emit('feature', f.id)">
        <svg v-if="f.icon === 'gear'" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor"
          stroke-width="1.5">
          <circle cx="12" cy="12" r="3.2" />
          <path
            d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.03-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.56-1.03 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34h.01a1.7 1.7 0 0 0 1.03-1.56V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87v.01a1.7 1.7 0 0 0 1.56 1.03H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.56 1.03z" />
        </svg>
        <GlyphIcon v-else-if="f.icon === 'chart'" name="bars" :size="17" />
        <GlyphIcon v-else-if="f.icon === 'star'" name="star" :size="17" />
        <svg v-else viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.5"
          stroke-linecap="round">
          <path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20" />
          <path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z" />
        </svg>
      </button>

      <!-- 手柄：检测到手柄才出现，点开选哪台手柄、用哪份配置、游戏内开关 -->
      <button v-if="visible.gamepad && hasGamepad" class="topbar-icon-btn" v-tip="t('gamepadPopup.title')"
        :aria-label="t('gamepadPopup.title')" @click="gamepadOpen = true">
        <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.5"
          stroke-linecap="round" stroke-linejoin="round">
          <path d="M7 8h10a4 4 0 0 1 3.9 3.1l1 4.6a2.6 2.6 0 0 1-4.6 2.2L16 16H8l-1.3 1.9A2.6 2.6 0 0 1 2.1 15.7l1-4.6A4 4 0 0 1 7 8z" />
          <path d="M7.5 11v3M6 12.5h3" />
          <path d="M16 11.5h.01M17.5 13.5h.01" />
        </svg>
      </button>
        </div>
      </div>

      <AccountSelector v-if="visible.account" :account="currentAccount" :accounts="accounts"
        @update:account="emit('update:account', $event)" />
    </div>

    <!-- 窗口按钮：插件摆原生按钮时不画（macOS 正常形态）；原生被藏掉时
         这里按对调后的样式自己画一套，位置跟着样式走。
         Windows 的贴靠热区由 lib/decoration.ts 把这三个按钮的矩形报给插件 -->
    <WindowControls v-if="!pluginControls" :style="titleBarStyle" />

    <!-- 弹窗自己 Teleport 到 body，放在顶栏里只是为了就地持有开关状态 -->
    <GamepadPopup :open="gamepadOpen" @close="gamepadOpen = false" />
  </header>
</template>

<style scoped>
/* 顶栏的排版已改用工具类（见模板）：高度 / 间距 / 底色 / 边框都在 class 上，
   这里只留状态变体 —— 它们要么改子组件（:deep），要么叠了多层状态。
   顶栏高度与子窗口框架 WindowFrame 的 .frame-head 共用 --titlebar-h，两边必须一致，
   否则单窗口模式切换页面时标题栏会跳高；高度锁死在 min/max 上，内容再高也不撑开。
   顶栏还叠了 z-index: 10：开了透明高斯模糊后 backdrop-filter 让它成为层叠上下文，
   顶栏里的下拉靠这一层压住内容区，见 AGENTS.md §16.6 */

/* 搜索展开时右侧工具按钮组收拢：grid 的 1fr → 0fr 让实际内容宽度平滑收起，再淡出并压掉两侧 gap */
.topbar-tools {
  display: grid;
  grid-template-columns: 1fr;
  overflow: hidden;
  transition:
    grid-template-columns 0.18s var(--ease-in-out),
    opacity 0.12s var(--ease-out),
    margin 0.18s var(--ease-in-out);
}

.topbar-tools.is-hidden {
  grid-template-columns: 0fr;
  opacity: 0;
  /* 只吃掉左侧那一个 gap，保留搜索框与账户选择器之间的 6px 右边距 */
  margin-left: -6px;
  pointer-events: none;
}

.topbar-tools-inner {
  min-width: 0;
  overflow: hidden;
}

/* 插件接管后原生红黄绿摆在内容上方：按插件发布的清空量让出左侧，
   此时自己的 WindowControls 已被 v-if 掉，不会重复占位。
   全屏时插件把清空量发成 0，用 max 退回常规内边距，免得内容贴到窗口边缘；
   进出全屏是窗口尺寸形变，间距跟着一起过渡，不然退出全屏会先贴边再跳开 */
/* 全屏切换会同时改左内边距、上内边距与高度：三条放同一个过渡里，否则内容会先右移再上移，
   看着像两段动画。时长与窗口进出全屏的尺寸动画同档 */
.topbar.is-macos {
  transition: padding-left 0.3s, padding-top 0.3s, height 0.3s;
}

/* 按系统而不是按标题栏样式：Windows 的插件接管不发布 left-clearance，带上会白多一段内边距 */
.topbar.is-macos.is-plugin-controls {
  padding-left: var(--titlebar-left-clearance);
}

/* macOS 全屏时窗口铺满整屏，顶栏顶在屏幕最上沿，刘海与菜单栏会挡住内容：
   整体下压一层安全区，顶部露出的仍是顶栏底色，下面的布局跟着一起下去 */
.topbar.is-macos.is-fullscreen {
  /* 顶上 24px 是刘海 / 菜单栏的安全区，剩下 28px 是内容；总高与非全屏一致。
     顶栏内的方形键跟着缩到 26px，否则 32px 的按钮撑出这条 28px 的内容区 */
  --titlebar-actual-h: var(--titlebar-h);
  --ctl-h: 26px;
  box-sizing: border-box;
  height: var(--titlebar-actual-h);
  padding-top: 24px;
}

/* 28px 的内容区：账户按钮按内容定高（头像 + 内边距），这里压到 26px 上下；
   必须穿透到子组件，见 AccountSelector 的 .account-btn。品牌块自己收一档，见 MainBrand */
.topbar.is-macos.is-fullscreen :deep(.account-btn) {
  padding: 2px 6px;
}

.topbar.is-macos.is-fullscreen :deep(.account-btn .avatar) {
  width: 20px;
  height: 20px;
  font-size: 10px;
}

.topbar.is-macos.is-fullscreen :deep(.account-btn .account-name) {
  font-size: 11.5px;
}

/* 全屏时只留账户名一行，类型标签挤不下 */
.topbar.is-macos.is-fullscreen :deep(.account-btn .account-type) {
  display: none;
}

/* windows 样式的窗口按钮是小方块、不贴边，右侧留一点呼吸空间；
   macos 样式的圆点留在左内边距之后，与系统一致留 ~18px 空白。
   注意：**不要**在这里叠加插件的 --tauri-plugin-decoration-right-clearance ——
   插件那套按钮 DOM 已全局隐藏、不参与布局，见 styles/decoration.css，
   视觉与占位都由 M²L 自己的 WindowControls 提供，再让一次宽度会多出一段空白 */
.topbar.windows {
  padding-right: 10px;
}

/* 尺寸与圆角走标题栏标准（styles/titlebar.css 的方形图标键），这里只留外观 */
/* 后台联机按钮：右下角一个状态点，表示房间还在跑 */
.lobby-status {
  position: relative;
}

.lobby-dot {
  position: absolute;
  top: 4px;
  right: 4px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--green);
}

</style>
