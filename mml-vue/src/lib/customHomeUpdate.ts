// 自定义主页面网络升级：检查清单、显示更新说明与下载进度、替换完成后提示重启
//
// 后端只负责拉清单 / 下载 / 校验 SHA1 / 替换；弹窗状态与进度都在这里。
// 进度事件只发给发起升级的那个窗口（Rust 侧 emit_to），所以每个窗口各有一份状态，
// 由 App.vue 统一挂一份弹窗，主窗口启动检查与设置页手动检查共用。
import { computed, reactive, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import {
  commands,
  CustomHomeUpdateProgress,
  type CustomHomeUpdateCheckDto,
  type CustomHomeUpdateProgressDto,
} from "./bindings";
import type { ClientConfig } from "./guiConfig";
import { t, tErr } from "./i18n";
import { showError } from "./errorDialog";
import { showToast } from "./toast";

/** 升级弹窗的阶段：下载中 / 完成 / 失败 */
type UpdatePhase = "idle" | "downloading" | "done" | "error";

/** 升级弹窗状态；模块内单例，每个窗口一份 */
export const customHomeUpdate = reactive({
  /** 弹窗是否显示 */
  visible: false,
  /** 当前阶段 */
  phase: "idle" as UpdatePhase,
  /** 清单里的版本号，空串表示没写 */
  version: "",
  /** 清单里的更新说明 */
  notes: [] as string[],
  /** 已下载字节数 */
  downloaded: 0,
  /** 总字节数；0 表示还不知道 */
  total: 0,
  /** 失败原因，已翻译 */
  error: "",
});

/** 下载百分比，0–100；总大小未知时为 0，弹窗改用滚动条 */
export const customHomeUpdatePercent = computed(() =>
  customHomeUpdate.total
    ? Math.min(100, (customHomeUpdate.downloaded / customHomeUpdate.total) * 100)
    : 0,
);

/** 总大小未知：进度条走无限滚动 */
export const customHomeUpdateRolling = computed(() => customHomeUpdate.total === 0);

/** 自动重启倒计时，单位秒；0 表示没有计时（有游戏在跑或已取消） */
export const customHomeUpdateCountdown = ref(0);

/** 自动重启计时器 */
let restartTimer: number | null = null;

/** 取消自动重启，保留"立即重启"按钮 */
function cancelAutoRestart() {
  if (restartTimer !== null) {
    window.clearInterval(restartTimer);
    restartTimer = null;
  }
  customHomeUpdateCountdown.value = 0;
}

/** 是否有实例正在运行或启动中；取不到实例列表时按有游戏处理，宁可多问一次 */
async function hasRunningInstance(): Promise<boolean> {
  return commands.main
    .getInstances()
    .then((list) => list.some((item) => item.running || item.launching))
    .catch(() => true);
}

/**
 * 升级完成后安排自动重启
 *
 * 有实例在跑时**不自动重启**：重启会把游戏一起带走，留给用户点「立即重启」。
 */
async function startAutoRestart() {
  cancelAutoRestart();
  const running = await hasRunningInstance();
  // 查询期间用户可能已经点了「稍后」或「立即重启」，别在弹窗关了之后又自己重启
  if (!customHomeUpdate.visible || customHomeUpdate.phase !== "done") return;
  if (running) return;
  customHomeUpdateCountdown.value = 5;
  restartTimer = window.setInterval(() => {
    customHomeUpdateCountdown.value -= 1;
    if (customHomeUpdateCountdown.value <= 0) {
      cancelAutoRestart();
      // 倒计时期间可能刚好开了游戏：再查一次，别把它一起带走
      void hasRunningInstance().then((busy) => {
        if (!busy && customHomeUpdate.visible && customHomeUpdate.phase === "done") {
          void restartLauncherForHomeUpdate();
        }
      });
    }
  }, 1000);
}

/** 进度事件初始化 Promise；每个窗口挂一次 */
let listenerReady: Promise<void> | null = null;

/**
 * 订阅下载进度事件
 *
 * 多次调用共用同一个 Promise，并发进入也只挂一条监听；
 * 浏览器里没有 Tauri 事件时静默跳过。
 */
export function initCustomHomeUpdate(): Promise<void> {
  listenerReady ??= (async () => {
    try {
      await listen<CustomHomeUpdateProgressDto>(CustomHomeUpdateProgress, (event) => {
        customHomeUpdate.downloaded = event.payload.downloaded;
        customHomeUpdate.total = event.payload.total;
      });
    } catch {
      /* 浏览器预览没有 IPC，忽略 */
    }
  })();
  return listenerReady;
}

/** 打开弹窗并开始下载 */
function start(check: CustomHomeUpdateCheckDto) {
  cancelAutoRestart();
  customHomeUpdate.visible = true;
  customHomeUpdate.phase = "downloading";
  customHomeUpdate.version = check.version;
  customHomeUpdate.notes = check.notes;
  customHomeUpdate.downloaded = 0;
  customHomeUpdate.total = check.size;
  customHomeUpdate.error = "";
  void runUpdate();
}

/** 调后端下载；结果只用来切换弹窗状态 */
async function runUpdate() {
  try {
    const result = await commands.customHome.update();
    if (!result.updated) {
      // 另一处已经换过包：这次没有替换，按"已是最新"收尾
      customHomeUpdate.visible = false;
      customHomeUpdate.phase = "idle";
      showToast(t("winSettings.customHomeUpToDate"));
      return;
    }
    customHomeUpdate.visible = true;
    customHomeUpdate.phase = "done";
    void startAutoRestart();
  } catch (error) {
    customHomeUpdate.visible = true;
    customHomeUpdate.phase = "error";
    customHomeUpdate.error = tErr(error);
  }
}

/**
 * 启动时自动检查
 *
 * 先拉清单比 SHA1；没有更新、或关掉自动检查且本地已有包时不打扰。
 * 失败只当没检查过，等用户手动点「立即检查」。
 *
 * - `client`: 当前客户端设置
 */
export async function autoCheckCustomHomeUpdate(client: ClientConfig | null) {
  if (!client?.customHome || !client.customHomeUrl.trim()) return;
  await initCustomHomeUpdate();
  try {
    // 关掉自动检查且本地已有包时连清单都不拉，别让"关掉"变成每次启动都联网
    if (!client.customHomeAutoUpdate) {
      const status = await commands.customHome.status().catch(() => null);
      if (status?.installed) return;
    }
    const check = await commands.customHome.check();
    if (!check.available) return;
    start(check);
  } catch {
    /* 离线或地址写错不打扰启动 */
  }
}

/**
 * 手动检查：没有更新给轻提示，有更新就打开弹窗开始下载
 */
export async function manualCustomHomeUpdate() {
  if (customHomeUpdate.phase === "downloading") return;
  await initCustomHomeUpdate();
  try {
    const check = await commands.customHome.check();
    if (!check.available) {
      showToast(t("winSettings.customHomeUpToDate"));
      return;
    }
    start(check);
  } catch (error) {
    showError(`${t("winSettings.customHomeUpdateFailed")}${t("common.detailSep")}${tErr(error)}`);
  }
}

/** 关掉弹窗；下载中不允许关，由弹窗的 closable 控制 */
export function closeCustomHomeUpdate() {
  if (customHomeUpdate.phase === "downloading") return;
  cancelAutoRestart();
  customHomeUpdate.visible = false;
  customHomeUpdate.phase = "idle";
}

/** 失败后重试：重新拉清单，再走一遍检查与下载 */
export async function retryCustomHomeUpdate() {
  cancelAutoRestart();
  customHomeUpdate.visible = false;
  customHomeUpdate.phase = "idle";
  await manualCustomHomeUpdate();
}

/** 重启启动器，让新主页面从干净进程加载 */
export async function restartLauncherForHomeUpdate() {
  cancelAutoRestart();
  try {
    await commands.windows.restartApp();
  } catch (error) {
    showError(tErr(error));
  }
}
