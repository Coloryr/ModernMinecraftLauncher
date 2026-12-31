<script setup lang="ts">
// 根组件：按当前窗口标识（currentKind）挂载对应窗口，附全局 Toast
import { computed, defineAsyncComponent, defineComponent, h, onMounted, onUnmounted, ref, watch, type Component } from "vue";
import { t } from "./lib/i18n";
import { activeBgImage, bgLayerStyle, loadTerrainBg } from "./lib/appearance";
import { customPageOn, customUiPageUrl, resolveWindowPage, windowPageVersion } from "./lib/customUi";
import { api, answerNameConflict, onAddNameConflict, onCloseBlocked } from "./lib/api";
import { commands } from "./lib/bindings";
import type { NameConflictAnswer, NameConflictDto } from "./lib/bindings";
import { showError } from "./lib/errorDialog";

import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "./lib/util";
import { LoadDone, TerrainBgChange } from "./lib/listens";
import {
  closeWindow,
  closeDownloadPopup,
  closeJavaPopup,
  closeModpackPopup,
  closeResourcePopup,
  currentKind,
  downloadPopupOpen,
  javaPopupOpen,
  modpackPopupOpen,
  multiWindow,
  quitWindow,
  resourcePopupOpen,
  watchWindowMode,
} from "./windows/windowManager";
import type { WindowKind } from "./windows/registry";
import { configClosePrompt, savingOnClose } from "./windows/config/closeGuard";
import { setModpackFallbackToast, useModpackStatus } from "./lib/modpackTasks";
import { initMusic } from "./lib/music";
import { useResourceStatus } from "./lib/resourceTasks";
import { initJavaTasks, javaTasks } from "./lib/javaTasks";
import { initCustomHomeUpdate } from "./lib/customHomeUpdate";
import AppToast from "./components/ui/AppToast.vue";
import AppErrorDialog from "./components/ui/AppErrorDialog.vue";
import UpgradeOverlay from "./components/UpgradeOverlay.vue";
import BaseButton from "./components/ui/BaseButton.vue";
import BaseModal from "./components/ui/BaseModal.vue";
import ModpackPopup from "./components/ModpackPopup.vue";
import ResourcePopup from "./components/ResourcePopup.vue";
import JavaInstallPopup from "./components/JavaInstallPopup.vue";
import CustomUiPage from "./components/CustomUiPage.vue";
import AccountLockModal from "./components/AccountLockModal.vue";
import NameConflictModal from "./windows/add/parts/NameConflictModal.vue";
import AutoSaveModal from "./components/AutoSaveModal.vue";
import LaunchCommandModal from "./components/LaunchCommandModal.vue";
import LaunchCheckModal from "./components/LaunchCheckModal.vue";
import ServerPackUpdateModal from "./components/ServerPackUpdateModal.vue";
import ServerPackModsModal from "./components/ServerPackModsModal.vue";
import LaunchCancelModal from "./components/LaunchCancelModal.vue";
import GamepadAsmModal from "./components/GamepadAsmModal.vue";
import CustomHomeUpdateDialog from "./components/CustomHomeUpdateDialog.vue";

/** 下载管理：既是可切换的窗口页，也会在单窗口模式下当悬浮弹窗用（下面单独渲染一份） */
const DownloadWindow = defineAsyncComponent(() => import("./windows/download/DownloadWindow.vue"));

/** 游戏日志：**一个实例一个**的工具型窗口
 *
 * 多窗口模式下每个实例一个真实窗口（标签 `mml-log-<实例uuid>`，身份由后端按实例派生，
 * 实例不可更改）；单窗口模式下它像别的窗口一样应用内跳转，实例由 windowParams 带进来。
 */
const LogWindow = defineAsyncComponent(() => import("./windows/log/LogWindow.vue"));

// 各窗口按需加载：每个窗口编译为独立 chunk，打开时才拉取对应 JS
const windowMap: Record<WindowKind, Component> = {
  main: defineAsyncComponent(() => import("./windows/main/MainWindow.vue")),
  settings: defineAsyncComponent(() => import("./windows/settings/SettingsWindow.vue")),
  stats: defineAsyncComponent(() => import("./windows/stats/StatsWindow.vue")),
  help: defineAsyncComponent(() => import("./windows/help/HelpWindow.vue")),
  resource: defineAsyncComponent(() => import("./windows/resource/ResourceWindow.vue")),
  account: defineAsyncComponent(() => import("./windows/account/AccountWindow.vue")),
  add: defineAsyncComponent(() => import("./windows/add/AddInstanceWindow.vue")),
  add_modpack: defineAsyncComponent(() => import("./windows/add_modpack/AddModpackWindow.vue")),
  add_resource: defineAsyncComponent(() => import("./windows/add_resource/AddResourceWindow.vue")),
  collect: defineAsyncComponent(() => import("./windows/collect/CollectWindow.vue")),
  download: DownloadWindow,
  downloaded_resources: defineAsyncComponent(
    () => import("./windows/downloaded_resources/DownloadedResourcesWindow.vue"),
  ),
  java_download: defineAsyncComponent(() => import("./windows/java_download/JavaDownloadWindow.vue")),
  block: defineAsyncComponent(() => import("./windows/block/BlockWindow.vue")),
  log: LogWindow,
  export: defineAsyncComponent(() => import("./windows/export/ExportWindow.vue")),
  lobby: defineAsyncComponent(() => import("./windows/lobby/LobbyWindow.vue")),
  config: defineAsyncComponent(() => import("./windows/config/ConfigWindow.vue")),
  // 服务器包导出与实例导出共用一套界面：同一个组件按 kind 锁成服务器包模式
  server_pack: defineAsyncComponent(() => import("./windows/export/ExportWindow.vue")),
  server_instance: defineAsyncComponent(
    () => import("./windows/server_instance/ServerInstanceWindow.vue"),
  ),
  cloud: defineAsyncComponent(() => import("./windows/cloud/CloudWindow.vue")),
  openlist: defineAsyncComponent(() => import("./windows/openlist/OpenListWindow.vue")),
};

/** 主页面是单窗口模式下的常驻外壳：后台任务完成、游戏退出等全局事件仍由它接收，
 * 切到别的页面时只失活不销毁。其它页面不进 KeepAlive，离开即卸载，返回时重新挂载。
 */
const MAIN_PAGE_NAME = "MmlPage-main";
const mainPageHost = defineComponent({
  name: MAIN_PAGE_NAME,
  inheritAttrs: false,
  setup(_, { attrs }) {
    return () => h(windowMap.main, attrs);
  },
});

/** 固定数组，避免每次渲染都换一个 include 触发 KeepAlive 重新裁剪 */
const KEEP_ALIVE_INCLUDE = [MAIN_PAGE_NAME];

const currentWindow = computed(() =>
  currentKind.value === "main" ? mainPageHost : windowMap[currentKind.value],
);

/** Java 安装进度弹窗是否显示
 *
 * 下载窗口与单窗口模式下的下载管理弹窗整页都是下载管理，不在它们上面叠 Java 安装列表。
 */
const showJavaInstallPopup = computed(
  () =>
    javaPopupOpen.value &&
    javaTasks.value.length > 0 &&
    currentKind.value !== "download" &&
    !downloadPopupOpen.value,
);

// 整页包里的组件可以直接复用内置窗口：ReplaceWindow 会从 window.__mmlWindows 取 main
; (window as unknown as { __mmlWindows?: Record<string, Component> }).__mmlWindows = windowMap;

/** 整页 iframe 只在主窗口生效
 *
 * 设置等工具窗口保留内置界面，否则用户改错页面地址后没有入口改回来；
 * 这些窗口仍可由整页包按 kind 提供组件替换，见下面的 `windowPage`。
 */
const customPage = computed(
  () => customPageOn.value && customUiPageUrl.value !== "" && currentKind.value === "main",
);

/** 整页包按窗口 kind 提供的替换组件
 *
 * 回调在挂载前由 initCustomUi 加载并注册，这里同步就能取到；取不到时继续用内置窗口。
 */
const windowPage = computed(() => {
  void windowPageVersion.value;
  return customPageOn.value ? resolveWindowPage(currentKind.value) : null;
});

/** 整合包安装任务的全局状态
 *
 * 进度弹窗是全局浮层，标题栏入口在各窗口自己那边挂，而安装跑在后台、用户可能已经离开了
 * "下载整合包"那一页。
 *
 * `own=false` + `setModpackFallbackToast(true)`：主窗口那份订阅还要刷新并选中新实例，
 * 所以指定"整合包那页不在前台时，终态提示只由根组件弹"。
 */
setModpackFallbackToast(true);
const { status: modpackStatus, init: initModpackStatus } = useModpackStatus(false);

/** 资源下载任务的全局状态
 *
 * 与整合包那份同理：进度弹窗是全局浮层，而下载跑在后台、用户可能已经离开了"添加资源"
 * 那一页。标题栏指示器自带订阅，这里这份只喂弹窗。
 */
const { status: resourceStatus, init: initResourceStatus } = useResourceStatus(true);

/** 本窗口标签：关闭被拦截事件只认发给自己的那一条，否则别的窗口也会弹同一句话 */
const myLabel = getCurrentWindow().label;

const closeAsk = ref(false);
/** 这次拦的是"退出应用"还是"关掉下载窗口"——只影响文案 */
const closeAskQuit = ref(false);

/** 重名确认队列：安装流程在后台暂停等答复，App 根组件统一弹窗，切到主页面也能直接处理 */
const nameConflicts = ref<NameConflictDto[]>([]);
/** 当前要答的重名确认；null 表示没有 */
const nameConflict = computed(() => nameConflicts.value[0] ?? null);

/** 自定义音乐的配置订阅（配了音乐才需要） */
let unsubMusic: (() => void) | null = null;
let unsubWindowMode: (() => void) | null = null;
let unsubCloseBlocked: (() => void) | null = null;
let unsubNameConflict: (() => void) | null = null;
let unsubModpackStatus: (() => void) | null = null;
let unsubResourceStatus: (() => void) | null = null;
let unsubJavaStatus: (() => void) | null = null;

// 实验性地形背景图：各窗口按自己的 kind 出一张，单窗口模式下切页也跟着换
void watch(currentKind, (kind) => void loadTerrainBg(kind), { immediate: true });

// 启动瞬间内核还没加载完、库目录可能还没初始化，地形图会拿不到；
// load-done 之后补一次，主窗口不用等下次开窗
if (isTauri()) {
  void listen(LoadDone, () => void loadTerrainBg(currentKind.value));
  // 设置窗口开了 / 关了地形背景：后端已经补齐（或不必再要）贴图，各窗口重取自己的背景
  void listen(TerrainBgChange, () => void loadTerrainBg(currentKind.value));
}

onMounted(async () => {
  /** 关闭被拦截：还有下载任务在跑
   *
   * Rust 侧对主窗口设了关闭保护（src-tauri 的 `close_guarded`）：没有实例在跑时关窗就是
   * 退出应用、会停掉下载，所以先拒绝并发 `close-blocked`，由这里问一句；有实例在跑时关窗
   * 只是退回后台，不会到这里。放根组件是因为单窗口模式下任何页面点 ✕ 都算退出。
   */
  unsubCloseBlocked = await onCloseBlocked(async (blocked) => {
    // 事件带的是被拦下的那个窗口的标签：不是自己就忽略，别在别的窗口也弹一遍
    if (blocked && blocked !== myLabel) return;
    // 启动数据升级还没跑完：后端拒绝关闭，给一句提示
    if (await commands.windows.upgradeStatus().then((s) => s.running).catch(() => false)) {
      showError(t("upgrade.hint"));
      return;
    }
    // 资源映射正在搬文件：后端拒绝关闭，给一句提示，不要弹下载退出确认
    if (await commands.settings.resourceMapRunning().catch(() => false)) {
      showError(t("winSettings.resourceLinkBusy"));
      return;
    }
    // 导出窗口自己处理：导出中它拦下关闭并问"取消导出并关窗"，这里不再插一句
    if (currentKind.value === "export" || currentKind.value === "server_pack") return;
    // 单窗口模式：唯一的真实窗口就是主窗口，任何页面都算退出；
    // 多窗口模式：只有主窗口算退出
    closeAskQuit.value = !multiWindow.value || currentKind.value === "main";
    closeAsk.value = true;
  });

  // 窗口模式在别的窗口里被切掉时，这一侧跟着改（模式是每个 webview 各自一份内存状态）
  unsubWindowMode = await watchWindowMode();
  // 实例重名确认：后端向本窗口发事件等答复，根组件统一接住，不再依赖发起页是否还在
  unsubNameConflict = await onAddNameConflict((e) => nameConflicts.value.push(e));
  // 整合包安装状态订阅：挂在这里而不是各窗口里，安装跑在后台、进度要能在任何页面显示
  unsubModpackStatus = await initModpackStatus();
  // 资源下载同理：进度弹窗是全局浮层，下载跑在后台
  unsubResourceStatus = await initResourceStatus();
  // Java 安装任务：标题栏指示器与进度弹窗共用这一份
  unsubJavaStatus = await initJavaTasks();
  // 自定义音乐：读一遍配置，配了就起播（自动播放被拦时停在未播放，等标题栏那枚按钮）
  unsubMusic = await initMusic();
  // 自定义主页面网络升级的下载进度：只收本窗口发起的那次，后端用 emit_to 定向发
  await initCustomHomeUpdate();
});

onUnmounted(() => {
  unsubMusic?.();
  unsubWindowMode?.();
  unsubNameConflict?.();
  unsubCloseBlocked?.();
  unsubModpackStatus?.();
  unsubResourceStatus?.();
  unsubJavaStatus?.();
});

/**
 * 回答当前这条重名确认
 *
 * - `answer`: 覆盖、重命名或取消
 */
function answerConflict(answer: NameConflictAnswer) {
  const cur = nameConflicts.value.shift();
  if (cur) void answerNameConflict(cur.id, answer).catch(() => { });
}

/** 确认「停止并关闭 / 停止并退出」：先停掉所有下载，任务清空后 Rust 侧不再拦截，再重放这次关闭 */
async function stopDownloadsAndClose() {
  closeAsk.value = false;
  try {
    await api.stopAllDownloads();
  } catch {
    // 停下载是本地清表，正常不会失败；真出错也让关闭走一遍——
    // 关不掉会再收到一次 close-blocked、弹窗重新出现，不会卡在关不掉的窗口上
  }
  quitWindow();
}

/** 两套文案：退出应用 / 关掉下载窗口 */
const closeAskTitle = computed(() =>
  closeAskQuit.value ? t("winDownload.quitTitle") : t("winDownload.closeTitle"),
);
const closeAskText = computed(() =>
  closeAskQuit.value ? t("winDownload.quitConfirm") : t("winDownload.closeConfirm"),
);
const closeAskButton = computed(() =>
  closeAskQuit.value ? t("winDownload.stopAndQuit") : t("winDownload.stopAndClose"),
);
</script>

<template>
  <!-- 整页包提供组件时，任何窗口都直接换成它 -->
  <component :is="windowPage" :key="currentKind" v-if="windowPage" />

  <!-- 否则主窗口仍可用 iframe 整页；内置界面与浮层都不渲染 -->
  <CustomUiPage v-else-if="customPage" :url="customUiPageUrl" />

  <template v-else>
    <!-- 背景图层：按设置里的背景来源显示（无 / 地形背景图 / 自定义背景图） -->
    <div v-if="activeBgImage" class="app-bg" :style="bgLayerStyle" />
    <!-- 单窗口模式的页面切换动画：多窗口模式下每个窗口是独立 webview、组件不会变，
       这里平时不动。动画只作用在内容区（base.css 的 .win-page-*），标题栏与窗口按钮
       不参与；根元素自身不产生过渡、Vue 推断不出时长，所以显式给 180ms（与 base.css 同档）。 -->
    <Transition name="win-page" mode="out-in" :duration="180">
      <!-- 只缓存主页面：其它页面没有 KeepAlive 包裹，切走/返回时整棵组件树卸载，
           Teleport 到 body 的弹窗、菜单与页面数据一并销毁，下次进入从干净的一页开始 -->
      <KeepAlive :include="KEEP_ALIVE_INCLUDE">
        <component :is="currentWindow" :key="currentKind" @close="closeWindow" />
      </KeepAlive>
    </Transition>
    <!-- 单窗口模式：下载管理浮在当前页面之上，属工具窗口，见 windowManager 的
       openWindow 特例；关掉只是收起，任务照跑 -->
    <DownloadWindow v-if="!multiWindow && downloadPopupOpen && currentKind !== 'download'"
      @close="closeDownloadPopup" />
    <!-- 整合包安装进度弹窗：由标题栏上那个指示器点开。单窗口模式下是主窗口顶栏，
       多窗口模式下各窗口自己的标题栏里也有指示器，点开同一个弹窗。
       关掉它只是收起，安装照常跑 -->
    <ModpackPopup v-if="modpackPopupOpen && modpackStatus?.tasks.length" :status="modpackStatus"
      @close="closeModpackPopup" />
    <!-- 资源下载进度弹窗：入口是标题栏上的 ResourceTitleIndicator，关掉只收起、下载照跑 -->
    <ResourcePopup v-if="resourcePopupOpen && resourceStatus?.tasks.length" :status="resourceStatus"
      @close="closeResourcePopup" />
    <!-- Java 安装进度弹窗：入口是标题栏上的 JavaTitleIndicator，关掉只收起、安装照跑；
         下载窗口 / 下载管理弹窗之上不显示 -->
    <JavaInstallPopup v-if="showJavaInstallPopup" :tasks="javaTasks"
      @close="closeJavaPopup" />
    <!-- 自定义主页面升级：更新说明 + 下载进度，完成后再提示重启 -->
    <CustomHomeUpdateDialog />
    <!-- 全局轻提示（所有窗口统一）：只用于成功 / 状态提示，错误一律走下面的弹窗 -->
    <AppToast />
    <!-- 全局错误弹窗（所有窗口统一）：错误提示必须让用户看到并确认 -->
    <AppErrorDialog />

    <!-- 关闭被拦截：还有下载任务时先问一句再停下载、关窗 / 退出。
       Rust 侧的关闭保护见 src-tauri 的 close_guarded -->
    <BaseModal v-if="closeAsk" :title="closeAskTitle" :closable="false" @close="closeAsk = false">
      <p class="modal-text">{{ closeAskText }}</p>
      <div class="modal-actions">
        <BaseButton @click="closeAsk = false">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="danger" @click="stopDownloadsAndClose">{{ closeAskButton }}</BaseButton>
      </div>
    </BaseModal>
  </template>

  <!-- 启动数据升级：盖住整个界面，升级结束后自己消失 -->
  <UpgradeOverlay />

  <BaseModal v-if="configClosePrompt" :title="t('config.unsaved')"
    :close-disabled="savingOnClose" @close="configClosePrompt?.('cancel')">
    <p class="modal-text">{{ t("config.closeChanges") }}</p>
    <div class="modal-actions">
      <BaseButton :disabled="savingOnClose" @click="configClosePrompt?.('cancel')">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="danger" :disabled="savingOnClose" @click="configClosePrompt?.('discard')">{{ t("config.discard") }}</BaseButton>
      <BaseButton variant="primary" :disabled="savingOnClose" @click="configClosePrompt?.('save')">
        {{ t(savingOnClose ? "config.saving" : "config.saveAndClose") }}
      </BaseButton>
    </div>
  </BaseModal>

  <!-- 账户占用确认：任何窗口里点启动都可能弹，所以挂在根上 -->
  <AccountLockModal />
  <!-- 实例重名确认：安装流程在后台等答复，挂根上，切到主页面也能直接处理 -->
  <NameConflictModal v-if="nameConflict" :name="nameConflict.name" @answer="answerConflict" />
  <!-- 游戏内手柄开着但没启用 ColorASM 时问一次 -->
  <GamepadAsmModal />
  <!-- 启动后自动进入存档的确认，与上面同理 -->
  <AutoSaveModal />
  <!-- 启动前 / 后命令的确认：配了命令的实例启动前问一次 -->
  <LaunchCommandModal />
  <!-- 启动前检查：加载器没启用 / 模组多而内存低时问一次 -->
  <LaunchCheckModal />
  <!-- 服务器包有新版本时问一句：更新后启动 / 直接启动 / 取消 -->
  <ServerPackUpdateModal />
  <!-- 选了更新之后再挑这次要更新哪几个可选模组 -->
  <ServerPackModsModal />
  <!-- 启动中取消：正在同步服务器包时问跳过更新还是结束启动 -->
  <LaunchCancelModal />
</template>
