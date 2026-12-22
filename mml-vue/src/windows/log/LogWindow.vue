<script setup lang="ts">
// 游戏日志窗口：**一个实例一个**，打开时锁定，窗口内不再选择实例
//
// 多窗口模式下是独立真实窗口，标签形如 `mml-log-<实例uuid>`（身份由后端按实例派生，
// 同一实例重复打开只聚焦）；单窗口模式下与别的窗口一样是应用内的一页，实例由
// windowParams 带进来，已在本页上时参数变化就是换实例，见 lockedUuid 的 watch。
//
// 标题栏放日志来源与一排操作 / 开关图标键（换行、自动下拉、过滤等），内容区给日志正文占满；
// 崩溃报告的分析有结论时，内容区分成上下两个分区：上面分析区、下面日志正文，中间分割线可拖。
// 等级 / 线程 / 分组规则收在标题栏的过滤弹窗里：过滤默认不启用，启用后才按规则筛。
// 等级与自动下拉存进实例的 `gui_setting.json`（一个实例一套）；自动打开日志窗口也存在那里，
// 但开关在实例设置里，本窗口不再提供。**自动换行不跟实例走** —— 它是全局偏好（lib/editorWrap），
// 与配置编辑器共用一份，Alt+Z 在任一处都能切。线程与分组只筛当前这份日志，不落盘。
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import BaseSwitch from "../../components/ui/BaseSwitch.vue";
import { toggleWordWrap, wordWrap } from "../../lib/editorWrap";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import InstanceChip from "../../components/ui/InstanceChip.vue";
import LaunchProgress from "../../components/LaunchProgress.vue";
import CrashAnalysisCard from "../../components/CrashAnalysisCard.vue";
import DownloadTitleIndicator from "../../components/DownloadTitleIndicator.vue";
import LogSourceSelect from "./LogSourceSelect.vue";
// Monaco 编辑器按需加载：它一块就是 ~2.6 MB（gzip 674 kB）。
// 异步化不能省掉这次下载（打开就是要看日志），但能让窗口外壳与工具条先画出来。
const MonacoLogView = defineAsyncComponent(() => import("../../components/MonacoLogView.vue"));
import { t, tErr } from "../../lib/i18n";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";

import { copyText } from "../../lib/clipboard";
import { api, onGameExit, onGameLog, onLaunchError, onLaunchState } from "../../lib/api";
import { isServerPackStage, stateText } from "../../lib/launchState";
import { askLaunchCancel } from "../../lib/launchCancelAsk";
import { useDownloadProgress } from "../../composables/useDownloadProgress";
import { familyInstanceFromLabel, targetLogBottom, targetLogFile, targetUuid } from "../windowManager";
import { crashTimeOf, latestCrash } from "../../lib/crash";
import { launchGame } from "../../lib/launch";
import { useWindowRefresh } from "../../composables/useWindowRefresh";
import { useInstanceChange } from "../../composables/useInstanceChange";
import { usePageActive } from "../../lib/pageActive";
import type { CrashAnalysisDto, InstanceInfoDto, LogLine, LogSettingDto, StateEvent } from "../../lib/bindings";
import { uniq } from "../../lib/util";

/** 请求关闭本窗口 / 收起面板 */
defineEmits<{ (e: "close"): void }>();

/** 每个实例的日志内存上限，与内核 InstanceRuntimeLog 保持一致 */
const MAX_LOG_LINES = 10000;

/**
 * 本窗口锁定的实例 uuid
 *
 * 多窗口模式按窗口标签，那是后端派生窗口身份时用的同一份实例；
 * 单窗口模式按本次跳转带入的 windowParams，已在本页上换个实例打开时它就是新值。
 * 浏览器预览没有标签，同样退回 URL / windowParams 上的参数。
 */
const lockedUuid = computed(() => familyInstanceFromLabel("log") ?? targetUuid() ?? "");

/**
 * 锁定实例的信息，只用来在标题栏显示 chip
 *
 * 与资源管理 / 添加资源 / 配置文件窗口同一个 chip：名字后面带游戏版本，几处窗口口径一致。
 * 窗口标题里不再重复实例名。
 */
const instance = ref<InstanceInfoDto | null>(null);

/** 标题栏 chip 的数据：名字 + 游戏版本，见上面 */
const instanceChip = computed(() =>
  instance.value ? { name: instance.value.name, version: instance.value.version } : null,
);

/** 窗口标题：只有窗口名，实例在标题栏的 chip 上 */
const title = computed(() => t("logWindow.title"));

// ---------------- 设置：自动下拉 / 五个等级（换行是全局偏好，不在这里） ----------------

/** 默认值与后端 `GameLogSettingObj::default` 一致：自动下拉关、等级全开 */
const setting = ref<LogSettingDto>({
  // wordWrap 只为对齐后端结构留着：界面上的换行读全局偏好，不读它
  wordWrap: true,
  auto: false,
  // 自动打开日志窗口：开关在实例设置，这里只为对齐 DTO 保留
  autoShow: false,
  enableNone: true,
  enableInfo: true,
  enableWarn: true,
  enableError: true,
  enableDebug: true,
});

/** 设置是否已从磁盘读过：读完之前不写回，否则会把默认值盖到用户设置上 */
let settingLoaded = false;

/** 等级开关与文案键，顺序即显示顺序 */
const LEVELS = [
  { key: "enableInfo", label: "logWindow.levelInfo" },
  { key: "enableWarn", label: "logWindow.levelWarn" },
  { key: "enableError", label: "logWindow.levelError" },
  { key: "enableDebug", label: "logWindow.levelDebug" },
  { key: "enableNone", label: "logWindow.levelNone" },
] as const;

/**
 * 这一行该不该显示
 *
 * - `level`: 日志行的等级，取自内核解析结果，可能是空串
 *
 * # 返回值
 *
 * 该等级开着时返回 true；解析不出等级的普通行归「其他」
 */
function levelOn(level: string): boolean {
  if (level === "Info") return setting.value.enableInfo;
  if (level === "Warn") return setting.value.enableWarn;
  if (level === "Error" || level === "Fatal") return setting.value.enableError;
  if (level === "Debug") return setting.value.enableDebug;
  return setting.value.enableNone;
}

/** 读一次设置；实例不存在或读失败都退回默认值 */
async function loadSetting() {
  if (!lockedUuid.value) return;
  try {
    setting.value = await api.getLogSetting(lockedUuid.value);
  } catch (e) {
    console.error("[LogWindow] 读取日志设置失败", e);
  } finally {
    settingLoaded = true;
  }
}

// 改一项就整份回写：设置项少，后端按文件去重合并写入，不会积压
watch(
  setting,
  () => {
    if (!settingLoaded || !lockedUuid.value) return;
    void api.setLogSetting(lockedUuid.value, { ...setting.value }).catch((e) => {
      console.error("[LogWindow] 保存日志设置失败", e);
    });
  },
  { deep: true },
);

// ---------------- 日志来源：运行日志 / 某个日志文件 ----------------

/** 日志文件列表，绝对路径 */
const logFiles = ref<string[]>([]);
/** 当前来源；空串表示运行日志（实时） */
const file = ref("");
/** 当前来源的全部日志行 */
const sourceLogs = ref<LogLine[]>([]);
/** 正在读文件 */
const loadingSource = ref(false);

/** 线程 / 分组筛选；空串表示全部 */
const thread = ref("");
const category = ref("");
/** 过滤悬浮卡是否打开 */
const filterOpen = ref(false);
/** 悬浮卡位置：贴着标题栏过滤按钮下方、右缘对齐（fixed 定位，单位 px） */
const filterPos = ref({ top: 0, right: 0 });
/** 过滤规则是否启用：默认不启用，关闭时显示全部日志；启用后才按等级 / 线程 / 分组筛 */
const filterOn = ref(false);

/** 日志行是否属于当前运行日志来源（只有它跟着 game-log 事件增长） */
const liveSource = computed(() => file.value === "");

/** 打开 / 收起过滤悬浮卡；打开时按标题栏那枚过滤按钮的位置摆好 */
async function toggleFilter() {
  if (filterOpen.value) {
    filterOpen.value = false;
    return;
  }
  filterOpen.value = true;
  await nextTick();
  const button = document.querySelector<HTMLElement>(".log-filter-btn");
  const rect = button?.getBoundingClientRect();
  if (rect) filterPos.value = { top: rect.bottom + 4, right: Math.max(8, window.innerWidth - rect.right) };
}

/** 点悬浮卡与过滤按钮之外的任何地方（包括日志正文）就收起 */
function onFilterOutside(e: PointerEvent) {
  if (!filterOpen.value) return;
  const target = e.target as Element | null;
  if (target?.closest(".log-filter-pop, .log-filter-btn")) return;
  filterOpen.value = false;
}

/** Esc 收起过滤悬浮卡 */
function onFilterEsc(e: KeyboardEvent) {
  if (e.key === "Escape" && filterOpen.value) filterOpen.value = false;
}

/** 要显示的行：过滤未启用时全部原样显示，启用后按等级 / 线程 / 分组筛 */
const shownLogs = computed(() =>
  !filterOn.value
    ? sourceLogs.value
    : sourceLogs.value.filter(
        (l) =>
          levelOn(l.level) &&
          (thread.value === "" || l.thread === thread.value) &&
          (category.value === "" || l.category === category.value),
      ),
);

/** 当前来源里出现过的线程名，去重后作筛选下拉的选项 */
const threads = computed(() => uniq(sourceLogs.value.map((l) => l.thread)));
/** 当前来源里出现过的分组名，去重后作筛选下拉的选项 */
const categories = computed(() => uniq(sourceLogs.value.map((l) => l.category)));

/** 刷新日志文件列表；失败按空处理 */
async function refreshList() {
  if (!lockedUuid.value) return;
  try {
    logFiles.value = await api.getLogFiles(lockedUuid.value);
  } catch (e) {
    console.error("[LogWindow] 加载日志文件列表失败", e);
    logFiles.value = [];
  }
}

/** 本次打开是否还要滚到底；加载完成后消费 */
let pendingBottom = false;

/** 加载完当前来源后，若本次打开要求滚到底就滚一次 */
async function scrollIfPending() {
  if (!pendingBottom) return;
  await nextTick();
  // Monaco 视图是异步组件，还没挂上时先留着，等 viewRef 的 watch 再滚
  if (!viewRef.value) return;
  pendingBottom = false;
  viewRef.value.scrollBottom();
}

/** 当前日志的崩溃分析结果；没有结果时为 null */
const analysis = ref<CrashAnalysisDto | null>(null);
/** 分析请求序号：换文件后旧请求的结果直接丢掉 */
let analyzeSeq = 0;
/** 正在分析当前文件：标题栏那颗按钮在这期间不能再点 */
const analyzing = ref(false);

// ---------------- 崩溃分析区 / 日志正文：上下分区 ----------------

/** 分析区最小高度，单位 px */
const ANALYSIS_MIN_HEIGHT = 96;
/** 日志正文最小高度，单位 px */
const LOG_MIN_HEIGHT = 96;

/** 分析区高度，单位 px；null 表示按内容自动定高（刚显示分析时的默认） */
const analysisHeight = ref<number | null>(null);
/** 是否正在拖动中间分割线 */
const resizingSplit = ref(false);
/** 上下内容区、分析区与分割线节点，用来量高度 */
const logBodyEl = ref<HTMLElement | null>(null);
const analysisPaneEl = ref<HTMLElement | null>(null);
const analysisSplitterEl = ref<HTMLElement | null>(null);
/** 结束本次拖动，并把挂在 window 上的监听摘掉 */
let stopSplitResize: (() => void) | null = null;

/** 分析区样式：拖过就按 px 固定；没拖过则贴合内容，最多留下日志正文的最小高度 */
const analysisPaneStyle = computed(() =>
  analysisHeight.value === null
    ? { maxHeight: `calc(100% - ${LOG_MIN_HEIGHT}px)` }
    : { height: `${analysisHeight.value}px` },
);

/** 当前容器里分析区允许的高度范围，单位 px；量不到容器就返回 null */
function analysisSplitBounds(): { min: number; max: number } | null {
  const body = logBodyEl.value;
  const total = body?.clientHeight ?? 0;
  if (total <= 0) return null;
  const handle = analysisSplitterEl.value?.offsetHeight ?? 0;
  const max = Math.max(ANALYSIS_MIN_HEIGHT, total - handle - LOG_MIN_HEIGHT);
  return { min: Math.min(ANALYSIS_MIN_HEIGHT, max), max };
}

/** 窗口缩放后把手动定的分析区高度夹回合法范围，别把日志正文挤没 */
function clampAnalysisHeight() {
  if (analysisHeight.value === null) return;
  const bounds = analysisSplitBounds();
  if (!bounds) return;
  analysisHeight.value = Math.min(bounds.max, Math.max(bounds.min, analysisHeight.value));
}

/**
 * 按下中间分割线：之后跟指针上下移动，松开 / 取消 / 失焦时收尾
 *
 * 取消时回到按下前的高度，避免一次误触永久改了高度。
 */
function startSplitResize(event: PointerEvent) {
  if (event.button !== 0 || !event.isPrimary) return;
  const body = logBodyEl.value;
  const pane = analysisPaneEl.value;
  if (!body || !pane) return;
  event.preventDefault();
  stopSplitResize?.();
  resizingSplit.value = true;
  const startY = event.clientY;
  const startHeight = pane.getBoundingClientRect().height;
  const originalHeight = analysisHeight.value;

  function onMove(e: PointerEvent) {
    if (e.pointerId !== event.pointerId) return;
    const bounds = analysisSplitBounds();
    if (!bounds) return;
    const next = Math.min(bounds.max, Math.max(bounds.min, startHeight + e.clientY - startY));
    analysisHeight.value = next;
  }

  function cleanup() {
    resizingSplit.value = false;
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancel);
    window.removeEventListener("blur", cancel);
    stopSplitResize = null;
  }

  function onUp(e: PointerEvent) {
    if (e.pointerId !== event.pointerId) return;
    cleanup();
  }

  function cancel() {
    analysisHeight.value = originalHeight;
    cleanup();
  }

  function onCancel(e: PointerEvent) {
    if (e.pointerId === event.pointerId) cancel();
  }

  stopSplitResize = cleanup;
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onCancel);
  window.addEventListener("blur", cancel);
}

/** 分割线获得焦点时方向键每次调 16px，Home / End 到上下边界 */
function onSplitKeydown(event: KeyboardEvent) {
  if (resizingSplit.value) return;
  const pane = analysisPaneEl.value;
  const bounds = analysisSplitBounds();
  if (!pane || !bounds) return;
  let next = pane.getBoundingClientRect().height;
  switch (event.key) {
    case "ArrowUp": next -= 16; break;
    case "ArrowDown": next += 16; break;
    case "Home": next = bounds.min; break;
    case "End": next = bounds.max; break;
    default: return;
  }
  event.preventDefault();
  const clamped = Math.min(bounds.max, Math.max(bounds.min, next));
  analysisHeight.value = clamped;
}

// 每份分析刚显示时用贴合内容的默认高度；之后只有用户拖过才固定成 px
watch(() => analysis.value, (now) => {
  if (now?.findings.length) analysisHeight.value = null;
});

/**
 * 分析当前日志文件
 *
 * - `notifyError`: 手动触发时把失败提示出来，自动分析只在控制台留一行
 *
 * # 返回值
 *
 * 拿到分析结果时为 true；运行日志、请求被后来的分析取代或后端报错时为 false
 */
async function analyzeCurrent(notifyError = false): Promise<boolean> {
  const seq = ++analyzeSeq;
  if (!lockedUuid.value || liveSource.value) {
    analysis.value = null;
    return false;
  }
  analyzing.value = true;
  try {
    const result = await api.analyzeLog(lockedUuid.value, file.value);
    if (seq !== analyzeSeq) return false;
    analysis.value = result;
    return true;
  } catch (e) {
    console.error("[LogWindow] 分析日志失败", e);
    if (seq === analyzeSeq) {
      analysis.value = null;
      if (notifyError) showError(tErr(e));
    }
    return false;
  } finally {
    if (seq === analyzeSeq) analyzing.value = false;
  }
}

/** 手动分析当前文件；没识别出结论时也给一句提示，否则点了像没反应 */
async function analyzeManually() {
  if (analyzing.value) return;
  if (!(await analyzeCurrent(true))) return;
  if (!analysis.value?.findings.length) showToast(t("analysis.noFinding"));
}

/** 在文件管理器里打开当前日志所在目录；运行日志没有文件，交给后端落到实例的 logs 目录 */
async function openLogDir() {
  if (!lockedUuid.value) return;
  try {
    await api.openLogDir(lockedUuid.value, liveSource.value ? null : file.value);
  } catch (e) {
    showError(tErr(e));
  }
}

/** 载入当前来源的全部日志行 */
async function loadSource() {
  if (!lockedUuid.value) return;
  // 换了来源，旧的分析结果与在途请求都作废
  analyzeSeq += 1;
  analysis.value = null;
  analyzing.value = false;
  // 换了来源，旧的筛选选项不再成立；待入列的实时行也不属于新来源
  dropPending();
  thread.value = "";
  category.value = "";
  if (liveSource.value) {
    try {
      sourceLogs.value = await api.getRuntimeLog(lockedUuid.value);
    } catch (e) {
      console.error("[LogWindow] 加载运行日志失败", e);
      sourceLogs.value = [];
    }
    await scrollIfPending();
    return;
  }

  loadingSource.value = true;
  try {
    sourceLogs.value = await api.readLogFile(lockedUuid.value, file.value);
  } catch (e) {
    console.error("[LogWindow] 读取日志文件失败", e);
    sourceLogs.value = [];
  } finally {
    loadingSource.value = false;
  }
  // 只有崩溃报告自动分析；其它日志要看结论，点标题栏上的「崩溃分析」
  if (crashTimeOf(file.value) !== null) void analyzeCurrent();
  await scrollIfPending();
}

watch(file, loadSource);

/**
 * 应用本次打开带入的日志参数
 *
 * 指定了文件且列表里有就切过去，没有就回运行日志；要求滚到底时等来源加载完再滚。
 */
async function applyOpenParams() {
  await refreshList();

  const wanted = targetLogFile();
  if (targetLogBottom()) pendingBottom = true;

  if (wanted && logFiles.value.includes(wanted)) {
    if (file.value !== wanted) {
      // 由 file 的 watch 负责加载，加载完消费 pendingBottom
      file.value = wanted;
    } else {
      await scrollIfPending();
    }
    return;
  }

  if (file.value !== "") {
    // 没有可用的崩溃文件：回运行日志，由 watch 加载
    file.value = "";
  } else {
    await loadSource();
  }
}

// ---------------- 运行状态：测试启动 / 停止 ----------------

/** 该实例当前是否在运行，以后端 getRunning 的结果为准 */
const running = ref(false);

/**
 * 启动中：进程还没起来的那一段
 *
 * 后端要到**进程真正起来**才把实例算作运行中（内核 add_run_game），这期间 getRunning() 还是
 * false。所以启动态由本地顶住：**主窗口点的启动也算**，否则"检查文件"那几秒里这颗按钮
 * 仍然可点；进程起来时内核推 End / Post，据此换成停止，见 onLaunchState。
 */
const launching = ref(false);
/** 当前阶段名与进度，来自 launch-state 事件 */
const stageKey = ref("");
/** 内核给的阶段百分比：按 LaunchState 等权近似，下载阶段恒为 36 */
const statePct = ref<number | null>(null);

/** 下载队列的真实进度 */
const downloadProgress = useDownloadProgress();

/** 阶段文案；还没收到阶段就按"正在启动…" */
const stageText = computed(() => (stageKey.value ? stateText(stageKey.value) : t("launch.launching")));

/** 按钮上的百分比：下载阶段用真实下载进度，其它阶段用内核的阶段近似值 */
const stagePct = computed(() =>
  stageKey.value === "download" && downloadProgress.hasTasks.value
    ? Math.round(downloadProgress.percent.value)
    : statePct.value,
);

/** 拉一次该实例是否在运行 */
async function refreshRunning() {
  if (!lockedUuid.value) return;
  try {
    running.value = (await api.getRunning()).includes(lockedUuid.value);
    // 进程起来了：启动阶段结束，按钮该换成停止键
    if (running.value) launching.value = false;
  } catch (e) {
    console.error("[LogWindow] 读取运行状态失败", e);
  }
}

/**
 * 应用一条启动阶段事件
 *
 * - `e`: 后端 `launch-state` 的快照
 */
function applyLaunchState(e: StateEvent) {
  if (e.uuid !== lockedUuid.value) return;
  // 用户取消：启动线程退出，收回启动态
  if (e.state === "cancelled") {
    launching.value = false;
    stageKey.value = "";
    statePct.value = null;
    return;
  }
  // 与主窗口同一口径：end / post 表示进程已经起来，其余阶段都算"启动中"。
  // **启动可能是主窗口点的**，只认自己那颗按钮的话，检查文件那几秒里这里仍然可点
  if (e.state === "end" || e.state === "post") {
    running.value = true;
    launching.value = false;
  } else {
    launching.value = true;
  }
  // 启动一开始（不管从主窗口还是这里的测试启动）就切回运行日志：
  // 停在历史文件上会看不到这次启动的输出
  if (!liveSource.value && !running.value) file.value = "";
  stageKey.value = e.state;
  statePct.value = e.progress ?? null;
}

/** 窗口打开 / 切回时补一次启动阶段，事件可能已经错过 */
async function syncLaunchState() {
  if (!lockedUuid.value) return;
  try {
    const state = await api.launchState(lockedUuid.value);
    if (state) {
      applyLaunchState(state);
      return;
    }
    // 后端没有在途启动：本地启动态一律收回，再按运行态刷一次按钮。
    // 不能拿 instance.value.launching 兜底——那是窗口打开时拉的一份快照，这次启动早就结束了，
    // 拿它按住按钮会把上一轮的阶段名与百分比重新顶出来，表现为一直停在「启动完成 75%」
    launching.value = false;
    stageKey.value = "";
    statePct.value = null;
    await refreshRunning();
  } catch {
    // 查询失败不影响日志本身
  }
}

/** 测试启动：与主页面同一个命令，日志会流进本窗口 */
async function testLaunch() {
  // 点了就先按住按钮：后端起进程之前 getRunning() 还是 false，光靠它按钮会一直像"可点"
  launching.value = true;
  stageKey.value = "";
  statePct.value = null;
  // 自己点的启动：立刻切回运行日志，不等第一阶段事件
  file.value = "";
  try {
    const started = await launchGame(lockedUuid.value);
    if (!started) {
      launching.value = false;
      return;
    }
    // 自己启动的实例就是要盯着它的输出，顺手把自动下拉打开（与参考实现一致）
    setting.value.auto = true;
    await refreshRunning();
  } catch (e) {
    launching.value = false;
    showError(tErr(e));
  }
}

/**
 * 启动中再点一次：取消这次启动
 *
 * 进程还没起来时后端才有取消令牌；已经起来返回 `false`，那时按钮已换成停止键。
 */
async function cancelLaunch() {
  try {
    // 正在同步服务器包：先问跳过这次更新继续启动，还是结束这次启动
    if (isServerPackStage(stageKey.value)) {
      const answer = await askLaunchCancel(stageKey.value);
      if (answer === "resume") return;
      if (answer === "skip") {
        await api.skipServerPackUpdate(lockedUuid.value);
        return;
      }
    }
    if (!(await api.cancelLaunch(lockedUuid.value))) return;
    launching.value = false;
    stageKey.value = "";
    statePct.value = null;
  } catch (e) {
    showError(tErr(e));
  }
}

/** 停止确认弹窗 */
const stopAsk = ref(false);

/** 强制停止该实例 */
async function doStop() {
  stopAsk.value = false;
  try {
    await api.stopGame(lockedUuid.value);
    running.value = false;
  } catch (e) {
    showError(tErr(e));
  }
}

// ---------------- 搜索 / 上传 ----------------

/** 日志视图的公开方法，见 MonacoLogView 的 defineExpose */
const viewRef = ref<{ openFind: () => void; scrollBottom: () => void } | null>(null);

// Monaco 视图异步加载：挂上之后补一次待办的滚底
watch(viewRef, (view) => {
  if (view) void scrollIfPending();
});

/** 打开页内查找框：Ctrl+F 走这里（标题栏不再放搜索按钮） */
function onSearch() {
  viewRef.value?.openFind();
}

/** 本页是否在前台；单窗口模式切走时不能继续抢全局快捷键 */
const active = usePageActive();

/** Ctrl+F：焦点不在编辑器里时开 Monaco 的查找框，别落到浏览器自带的页内查找 */
function onFindKey(e: KeyboardEvent) {
  if (e.defaultPrevented) return;
  if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey) return;
  if (e.key.toLowerCase() !== "f") return;
  // 无论焦点在工具栏还是编辑器里，都先吃掉这次按键，再开编辑器自己的查找框
  e.preventDefault();
  onSearch();
}

watch(
  active,
  (on) => {
    if (on) window.addEventListener("keydown", onFindKey, true);
    else window.removeEventListener("keydown", onFindKey, true);
  },
  { immediate: true },
);

/** 上传确认弹窗 */
const uploadAsk = ref(false);
/** 上传中，避免连点 */
const uploading = ref(false);
/** 上传成功后的分享地址，非空即弹结果框 */
const uploadUrl = ref("");

/** 上传的是**整份日志**（当前来源），不是界面上筛过的那几行 */
async function doUpload() {
  if (uploading.value) return;
  uploading.value = true;
  try {
    uploadUrl.value = await api.uploadLog(lockedUuid.value, liveSource.value ? null : file.value);
    // 成功才收起确认框；结果框由 uploadUrl 打开，两者不能同时挂着
    uploadAsk.value = false;
    crashAsk.value = false;
    // 与参考实现一致：结果框弹出的同时就把地址放进剪贴板，省得再点一次
    await copyUrl();
  } catch (e) {
    // 失败时确认框留着，按钮恢复可点，用户可以直接重试
    showError(tErr(e));
  } finally {
    uploading.value = false;
  }
}

/** 游戏异常退出时问一句要不要上传日志 */
const crashAsk = ref(false);
/** 异常退出的返回码，只用于文案 */
const crashCode = ref(0);

/** 复制分享地址 */
async function copyUrl() {
  if (await copyText(uploadUrl.value)) {
    showToast(t("logWindow.copied"));
  }
}

// ---------------- 初始化 ----------------

/**
 * 补一次实例名、设置、文件列表与当前日志
 *
 * - `applyParams`: 是否应用本次打开带入的文件 / 滚底参数；切回面板时只刷新当前来源
 */
async function syncInstance(applyParams = false) {
  if (!lockedUuid.value) return;
  try {
    const list: InstanceInfoDto[] = await api.getInstances();
    instance.value = list.find((i) => i.uuid === lockedUuid.value) ?? null;
  } catch (e) {
    console.error("[LogWindow] 读取实例列表失败", e);
  }
  await loadSetting();
  if (applyParams) {
    await applyOpenParams();
  } else {
    await refreshList();
    await loadSource();
  }
  await refreshRunning();
  await syncLaunchState();
}

// 兼容旧的切回刷新入口（现为空实现）；每次进入日志页由 onMounted 加载
useWindowRefresh(() => syncInstance(false));

// 实例在别处被改名 / 删掉：只更这里记的实例，不重放打开参数，也不打断正在跟的日志
useInstanceChange(async (type) => {
  if (type !== "edit" && type !== "remove") return;
  try {
    const list = await api.getInstances();
    instance.value = list.find((item) => item.uuid === lockedUuid.value) ?? null;
  } catch {
    // 重拉失败就维持旧名字，切回窗口时还会再读一次
  }
});

// 单窗口模式：已停在本页时再开另一个实例就是换锁定对象 —— 会走这里。
// 来源先清空（file 的 watch 会先拉一遍，syncInstance 再整补一次，读同一份数据幂等），
// 否则换实例头一眼看到的还是上一个实例的正文
watch(
  lockedUuid,
  (now, before) => {
    if (!now || now === before) return;
    sourceLogs.value = [];
    void syncInstance(true);
  },
);

// 单窗口模式：已经停在日志页时 openWindow 换了文件 / 要求滚底，参数变化走这里。
// 换实例由上面 lockedUuid 的 watch 整补，这里跳过，免得同一份数据拉两遍。
watch(
  () => [targetUuid(), targetLogFile(), targetLogBottom()] as const,
  (now, before) => {
    if (!now[0] || now[0] !== before?.[0]) return;
    if (now[1] === before?.[1] && now[2] === before?.[2]) return;
    void applyOpenParams();
  },
);

let unlistenGameLog: UnlistenFn | null = null;
let unlistenLaunchState: UnlistenFn | null = null;
let unlistenLaunchError: UnlistenFn | null = null;
let unlistenGameExit: UnlistenFn | null = null;

/** 攒批周期，单位 ms */
const FLUSH_INTERVAL = 100;

/** 还没并入 sourceLogs 的行
 *
 * 事件是**逐行**来的，收一行就 push 一次的话，一次渲染的活儿（筛选、线程 / 分组去重、
 * Monaco 追加、滚到底）会跟着行数跑几千遍 —— 游戏一次性刷几千行时窗口就卡住了。
 */
let pendingLines: LogLine[] = [];
let flushTimer = 0;

/** 收一行：先攒着，到点一次性并入 */
function enqueueLine(line: LogLine) {
  pendingLines.push(line);
  // 一次性灌几十万行时只留最近这一段：上限本来也是 MAX_LOG_LINES，攒太多只是白占内存
  if (pendingLines.length > MAX_LOG_LINES * 2) {
    pendingLines.splice(0, pendingLines.length - MAX_LOG_LINES * 2);
  }
  if (flushTimer === 0) flushTimer = window.setTimeout(flushPending, FLUSH_INTERVAL);
}

/** 把攒下的行一次并入，超出上限丢最旧的 */
function flushPending() {
  flushTimer = 0;
  if (pendingLines.length === 0) return;
  const merged = sourceLogs.value.concat(pendingLines);
  pendingLines = [];
  sourceLogs.value = merged.length > MAX_LOG_LINES ? merged.slice(-MAX_LOG_LINES) : merged;
}

/** 丢掉还没入列的行：清空、换实例、换来源时都要，别让旧行事后冒出来 */
function dropPending() {
  pendingLines = [];
  if (flushTimer !== 0) {
    clearTimeout(flushTimer);
    flushTimer = 0;
  }
}

/** 回到前台：启动阶段事件可能已经错过，补一次 */
function onWindowFocus() {
  void syncLaunchState();
}

let gone = false;

onMounted(async () => {
  window.addEventListener("focus", onWindowFocus);
  window.addEventListener("resize", clampAnalysisHeight);
  // 先挂启动状态：后面的实例 / 日志加载期间也可能推进阶段
  try {
    const un = await onLaunchState(applyLaunchState);
    if (gone) { un(); return; }
    unlistenLaunchState = un;
  } catch (e) {
    console.error("[LogWindow] 启动状态事件订阅失败", e);
  }
  if (gone) return;
  await syncInstance(true);
  if (gone) return;

  const gameLog = await onGameLog((e) => {
    // 锁定了实例：只收它自己的日志行；看历史文件时不追加实时行
    if (e.uuid !== lockedUuid.value || !liveSource.value) return;
    if (e.clear) {
      // 清屏并收下跟在清屏之后的行（"游戏启动中…"这类就在这批里）
      dropPending();
      sourceLogs.value = [...e.lines];
      return;
    }
    for (const line of e.lines) enqueueLine(line);
  });
  if (gone) { gameLog(); return; }
  unlistenGameLog = gameLog;

  // 本实例的启停：切换「测试启动 / 停止」按钮
  const launchError = await onLaunchError((e) => {
    if (e.uuid && e.uuid !== lockedUuid.value) return;
    launching.value = false;
    running.value = false;
  });
  if (gone) { launchError(); return; }
  unlistenLaunchError = launchError;

  const gameExit = await onGameExit((e) => {
    if (e.uuid !== lockedUuid.value) return;
    // 退出后连阶段一起清掉：留着的话下次窗口获得焦点会被 syncLaunchState 当成"启动中"顶出来
    launching.value = false;
    running.value = false;
    stageKey.value = "";
    statePct.value = null;
    // 非 0 退出：刷一次文件列表（崩溃报告刚写出来），问一句要不要上传，
    // 并切到最新崩溃报告；没有就回运行日志并滚到底
    if (e.code !== 0) {
      crashCode.value = e.code;
      crashAsk.value = true;
      void refreshList().then(() => {
        // 主窗口已经带着崩溃文件重开时，URL 上会有滚底参数，这里不再抢着切
        if (targetLogBottom()) return;
        const crash = latestCrash(logFiles.value);
        pendingBottom = true;
        if (crash && crash !== file.value) {
          file.value = crash;
        } else if (!crash && file.value !== "") {
          file.value = "";
        } else {
          void scrollIfPending();
        }
      });
    }
  });
  if (gone) { gameExit(); return; }
  unlistenGameExit = gameExit;
});

onMounted(() => {
  document.addEventListener("pointerdown", onFilterOutside, true);
  document.addEventListener("keydown", onFilterEsc);
});

onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", onFilterOutside, true);
  document.removeEventListener("keydown", onFilterEsc);
  gone = true;
  dropPending();
  window.removeEventListener("keydown", onFindKey, true);
  window.removeEventListener("focus", onWindowFocus);
  window.removeEventListener("resize", clampAnalysisHeight);
  stopSplitResize?.();
  unlistenGameLog?.();
  unlistenLaunchState?.();
  unlistenLaunchError?.();
  unlistenGameExit?.();
});
</script>

<template>
  <WindowFrame enter=":scope > *" :title="title" body-fill body-flush hide-download-indicator class="log-frame"
    @close="$emit('close')">
    <!-- 日志来源与操作都放标题栏：不占内容区高度；除「测试启动」外只留图标，文字进提示 -->
    <template #head-right>
      <div class="head-log flex min-w-0 shrink items-center gap-2">
        <!-- 当前实例：与资源管理窗口同一个 chip，名字后面带游戏版本 -->
        <InstanceChip :instance="instanceChip" />
        <LogSourceSelect v-model="file" class="head-select" :files="logFiles" />
        <!-- 下载入口紧跟日志来源下拉框：从这儿测试启动时，缺文件的下载就在手边 -->
        <DownloadTitleIndicator />
        <BaseButton size="sm" variant="ghost" class="icon-btn-head" v-tip="t('logWindow.refreshList')"
          :aria-label="t('logWindow.refreshList')" @click="refreshList">
          <GlyphIcon name="refresh" :size="15" />
        </BaseButton>
        <BaseButton v-if="!liveSource" size="sm" variant="ghost" class="icon-btn-head" :disabled="analyzing"
          v-tip="analyzing ? t('logWindow.analyzing') : t('logWindow.analyze')"
          :aria-label="analyzing ? t('logWindow.analyzing') : t('logWindow.analyze')" @click="analyzeManually">
          <GlyphIcon name="alert" :size="15" />
        </BaseButton>
        <BaseButton size="sm" variant="ghost" class="icon-btn-head"
          v-tip="t('logWindow.openDir')" :aria-label="t('logWindow.openDir')" @click="openLogDir">
          <GlyphIcon name="folder" :size="15" />
        </BaseButton>
        <!-- 显示开关搬到标题栏：自动换行读全局偏好，自动下拉跟实例走；按下（variant=accent）即开启 -->
        <BaseButton size="sm" :variant="wordWrap ? 'accent' : 'ghost'" class="icon-btn-head"
          v-tip="t('logWindow.wordWrap')" :aria-label="t('logWindow.wordWrap')" :aria-pressed="wordWrap"
          @click="toggleWordWrap()">
          <GlyphIcon name="wrap-text" :size="15" :weight="1.8" />
        </BaseButton>
        <BaseButton size="sm" :variant="setting.auto ? 'accent' : 'ghost'" class="icon-btn-head"
          v-tip="t('logWindow.autoScroll')" :aria-label="t('logWindow.autoScroll')" :aria-pressed="setting.auto"
          @click="setting.auto = !setting.auto">
          <GlyphIcon name="chevrons-down" :size="15" :weight="1.8" />
        </BaseButton>
        <!-- 过滤按钮：按下开 / 关悬浮卡，蓝底表示过滤规则已启用（默认不启用） -->
        <BaseButton size="sm" :variant="filterOn ? 'accent' : 'ghost'" class="icon-btn-head log-filter-btn"
          v-tip="t('logWindow.filter')" :aria-label="t('logWindow.filter')" :aria-pressed="filterOn"
          :aria-expanded="filterOpen" @click="toggleFilter">
          <GlyphIcon name="filter" :size="15" :weight="1.8" />
        </BaseButton>
        <BaseButton size="sm" variant="ghost" class="icon-btn-head" :disabled="uploading"
          v-tip="uploading ? t('logWindow.uploading') : t('logWindow.upload')"
          :aria-label="uploading ? t('logWindow.uploading') : t('logWindow.upload')" @click="uploadAsk = true">
          <GlyphIcon name="export" :size="15" />
        </BaseButton>
        <!-- 测试启动 / 停止：也是图标按钮，但它会改变实例状态，所以给一档有色变体与三个幽灵按钮区分 -->
        <BaseButton v-if="running" size="sm" variant="danger" class="icon-btn-head" v-tip="t('logWindow.stop')"
          :aria-label="t('logWindow.stop')" @click="stopAsk = true">
          <GlyphIcon name="stop" :size="15" />
        </BaseButton>
        <!-- 启动中不锁按钮：检查资源 / 下载阶段再点一次就是取消启动 -->
        <BaseButton v-else size="sm" :variant="launching ? 'primary' : 'accent'" class="icon-btn-head"
          :class="{ 'launch-live': launching }"
          v-tip="launching ? t('launch.cancel') : t('logWindow.testLaunch')"
          :aria-label="launching ? t('launch.cancel') : t('logWindow.testLaunch')"
          @click="launching ? cancelLaunch() : testLaunch()">
          <!-- 启动中：平时是阶段 + 进度，悬停换成「取消启动」（同主窗口的启动键） -->
          <span v-if="launching" class="launch-busy relative flex min-w-0 items-center justify-center">
            <LaunchProgress :text="stageText" :percent="stagePct" />
            <span class="launch-hover">
              <GlyphIcon name="close" :size="14" />
              {{ t("launch.cancel") }}
            </span>
          </span>
          <GlyphIcon v-else name="play" :size="15" />
        </BaseButton>
      </div>
    </template>

    <div ref="logBodyEl" class="log-window flex h-full min-h-0 flex-col">
      <!-- 崩溃分析：有结论时上为分析区、下为日志正文；中间分割线可拖动 -->
      <template v-if="analysis && analysis.findings.length">
        <div ref="analysisPaneEl" class="analysis-pane" :style="analysisPaneStyle">
          <CrashAnalysisCard fill :analysis="analysis" />
        </div>
        <div ref="analysisSplitterEl" class="analysis-splitter" :class="{ 'is-resizing': resizingSplit }"
          role="separator" aria-orientation="horizontal" tabindex="0"
          :aria-label="t('logWindow.splitResize')" @pointerdown="startSplitResize"
          @keydown="onSplitKeydown" />
      </template>

      <!-- 日志正文：有分析区时占下方剩余高度 -->
<MonacoLogView ref="viewRef" :logs="shownLogs" :auto-scroll="setting.auto"
        :class="{ 'is-under-analysis': !!(analysis && analysis.findings.length) }"
        :empty-hint="loadingSource ? t('logWindow.loading') : undefined" fill @scroll-away="setting.auto = false" />
    </div>

    <!-- 过滤规则：标题栏过滤按钮下的悬浮卡（不是弹窗）；点日志区域或 Esc 收起 -->
    <Teleport to="body">
      <div v-if="filterOpen" class="log-filter-pop" role="dialog" :aria-label="t('logWindow.filter')"
        :style="{ top: filterPos.top + 'px', right: filterPos.right + 'px' }">
        <label class="sw flex cursor-pointer select-none items-start justify-between gap-3 text-body text-fg">
          <span class="flex min-w-0 flex-col gap-1">
            <span class="text-title font-semibold">{{ t("logWindow.filterEnable") }}</span>
            <span class="text-meta text-dim">{{ t("logWindow.filterHint") }}</span>
          </span>
          <BaseSwitch v-model="filterOn" />
        </label>

        <div class="flex flex-col gap-2">
          <span class="lbl">{{ t("logWindow.level") }}</span>
          <div class="flex flex-wrap gap-x-3 gap-y-2">
            <label v-for="lv in LEVELS" :key="lv.key" class="sw">
              <BaseSwitch v-model="setting[lv.key]" />
              <span>{{ t(lv.label) }}</span>
            </label>
          </div>
        </div>

        <div class="flex flex-col gap-1.5">
          <label class="lbl" for="log-filter-thread">{{ t("logWindow.thread") }}</label>
          <select id="log-filter-thread" v-model="thread" class="field-select">
            <option value="">{{ t("logWindow.filterAll") }}</option>
            <option v-for="th in threads" :key="th" :value="th">{{ th }}</option>
          </select>
        </div>
        <div class="flex flex-col gap-1.5">
          <label class="lbl" for="log-filter-category">{{ t("logWindow.category") }}</label>
          <select id="log-filter-category" v-model="category" class="field-select">
            <option value="">{{ t("logWindow.filterAll") }}</option>
            <option v-for="c in categories" :key="c" :value="c">{{ c }}</option>
          </select>
        </div>
      </div>
    </Teleport>

    <!-- 上传确认：日志会发到第三方站点，先问一句。上传期间弹窗不关，
         关闭键与按钮都禁用，上传键原位换成转圈 + 上传中 -->
    <BaseModal v-if="uploadAsk" :title="t('logWindow.upload')" :close-disabled="uploading" @close="uploadAsk = false">
      <p class="modal-text">{{ t("logWindow.uploadConfirm") }}</p>
      <div class="modal-actions">
        <BaseButton :disabled="uploading" @click="uploadAsk = false">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="uploading" @click="doUpload">
          <GlyphIcon v-if="uploading" class="upload-spin" name="refresh" :size="15" />
          {{ t(uploading ? "logWindow.uploading" : "logWindow.upload") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- 异常退出：多半就是来找日志的，直接问一句要不要传；上传期间同上传确认框 -->
    <BaseModal v-if="crashAsk" :title="t('logWindow.crashTitle')" :close-disabled="uploading" @close="crashAsk = false">
      <p class="modal-text">{{ t("logWindow.crashUpload") }}</p>
      <p class="modal-detail">{{ t("logWindow.exitCode", { code: crashCode }) }}</p>
      <div class="modal-actions">
        <BaseButton :disabled="uploading" @click="crashAsk = false">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="uploading" @click="doUpload">
          <GlyphIcon v-if="uploading" class="upload-spin" name="refresh" :size="15" />
          {{ t(uploading ? "logWindow.uploading" : "logWindow.upload") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- 上传结果：只读展示，跟微软账户登录弹窗同一套（只读文本 + 强调色字，点整块复制） -->
    <BaseModal v-if="uploadUrl" :title="t('logWindow.uploadDone')" :closable="false" @close="uploadUrl = ''">
      <!-- 下面那块是只读值，不是表单控件：用 div 而不是 input，补 role / tabindex / 回车与空格 -->
      <span class="field-label">{{ t("logWindow.uploadUrl") }}</span>
      <div class="group flex cursor-pointer select-text items-center justify-between gap-2.5 rounded-card border border-border bg-side px-3.5 py-2.5 text-title text-accent break-all transition-[border-color] duration-150 hover:border-accent"
        role="button" tabindex="0" v-tip="t('logWindow.copyUrl')" :aria-label="t('logWindow.copyUrl')"
        @click="copyUrl" @keydown.enter.prevent="copyUrl" @keydown.space.prevent="copyUrl">
        <span class="min-w-0 text-left">{{ uploadUrl }}</span>
        <GlyphIcon name="copy" :size="14" class="shrink-0 opacity-[0.55] group-hover:opacity-100" />
      </div>
      <div class="modal-actions">
        <BaseButton variant="primary" @click="uploadUrl = ''">{{ t("logWindow.close") }}</BaseButton>
      </div>
    </BaseModal>

    <!-- 停止确认：强制结束游戏 -->
    <BaseModal v-if="stopAsk" :title="t('logWindow.stop')" @close="stopAsk = false">
      <p class="modal-text">{{ t("logWindow.stopConfirm") }}</p>
      <div class="modal-actions">
        <BaseButton @click="stopAsk = false">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="danger" @click="doStop">{{ t("logWindow.stop") }}</BaseButton>
      </div>
    </BaseModal>
  </WindowFrame>
</template>

<style scoped>

/* 崩溃分析上下分区：上区高度由 :style 的百分比控制，红框贴着边缘铺满上区；
   分割线自带 10px 拖动热区 */
.analysis-pane {
  flex: 0 0 auto;
  display: flex;
  flex-direction: column;
  min-height: 0;
  /* 1px：上边让标题栏底线与卡片上框分开（相邻时上框看着像 2px），左右让开 #app 描边 */
  padding: 1px 1px 0;
}

.analysis-splitter {
  position: relative;
  z-index: 2;
  flex: none;
  /* 不占高度：只贴着两区分界留 10px 热区，别在红框与日志之间再空一道 */
  height: 0;
  cursor: row-resize;
  touch-action: none;
  outline: none;
}

/* 跨在分界上的拖动热区：伪元素接住指针，事件照常冒泡到外面的 separator */
.analysis-splitter::after {
  content: "";
  position: absolute;
  left: 0;
  right: 0;
  top: -5px;
  height: 10px;
}

.analysis-splitter::before {
  content: "";
  position: absolute;
  left: 50%;
  top: 50%;
  width: 32px;
  height: 4px;
  transform: translate(-50%, -50%);
  border-radius: 999px;
  background: transparent;
  transition: background-color 0.12s;
}

.analysis-splitter:hover::before,
.analysis-splitter:focus-visible::before,
.analysis-splitter.is-resizing::before {
  background: var(--accent);
}

 .analysis-splitter:focus-visible::after {
  outline: 1px solid var(--accent);
  outline-offset: -1px;
  border-radius: var(--ctl-radius);
}

/* 有分析区时日志紧贴红框下沿：去掉编辑器那层上边，免得两条 1px 线叠出加粗边 */
.is-under-analysis :deep(.editor-host-wrap) {
  border-top: none;
}
/* 外壳排版（.log-window / .bar / .head-log / .sw / .lbl / .pick / .launch-busy）
   已改到模板上的工具类，类名保留给主题与毛玻璃表。
   这里只剩工具类表达不了的部分：悬停切换与 keyframes。 */

/* 过滤悬浮卡：固定在标题栏过滤按钮下方；层级与窗口内其它浮动卡一档（下拉 / 菜单 / 浮卡 20–40） */
.log-filter-pop {
  position: fixed;
  z-index: 40;
  display: flex;
  flex-direction: column;
  gap: 12px;
  width: 300px;
  padding: 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--bg-solid, var(--bg-card));
  box-shadow: var(--shadow-lg);
  color: var(--text);
}

/* 启动中悬停换成「取消启动」：进度与动作叠在同一位置，只切透明度，按钮宽度不变 */
.launch-busy .launch-in {
  transition: opacity 0.12s;
}

.launch-hover {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  white-space: nowrap;
  /* 点击交给按钮本身 */
  pointer-events: none;
  opacity: 0;
  transition: opacity 0.12s;
}

.ui-btn:hover .launch-hover {
  opacity: 1;
}

.ui-btn:hover .launch-busy .launch-in {
  opacity: 0;
}

/* 取消是危险动作：悬停整颗转红底红字，与主窗口启动键一致 */
.frame-head .ui-btn.launch-live:hover {
  background: color-mix(in srgb, var(--red) 20%, var(--bg-card));
  color: var(--red);
  box-shadow: 0 4px 14px color-mix(in srgb, var(--red) 28%, transparent);
}

/* 开关 + 文案：文案跟着开关走，点哪都算切换 */
.sw {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text);
  user-select: none;
  cursor: pointer;
}

.lbl {
  font-size: 12.5px;
  color: var(--text-dim);
}

.pick {
  flex: 1;
  min-width: 140px;
}


/* 弹窗正文与按钮行用 styles/modal.css 的 .modal-text / .modal-actions，
   这里只留上传中图标转圈 —— 颜色跟随按钮文字，动画与其它按钮里的转圈同一档 */
.upload-spin {
  flex-shrink: 0;
  animation: upload-spin 0.8s linear infinite;
}

@keyframes upload-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
