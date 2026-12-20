<script setup lang="ts">
// 游戏统计窗口：全局汇总 + 按实例与时间段查看每日游玩时间图 + 每实例汇总表
// 数据来自 Rust 侧 stats_get_data / stats_get_playtime，即内核 game_count::CountObj 快照；
// 运行中每 5 秒刷新，图表里的今天会跟着本次运行继续长
import { computed, nextTick, onActivated, onBeforeUnmount, onDeactivated, onMounted, reactive, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import InstanceIcon from "../../components/InstanceIcon.vue";
import DaySharePie from "./parts/DaySharePie.vue";
import { loadBlockFace, loadWorldTextures, type BlockTextures } from "../../lib/blockRender";
import { loadCanvasImage } from "../../lib/canvasImage";
import { drawReport, type ReportImages, type ReportBar, type ReportModel, type ReportRow } from "./report";
import { instanceColor } from "../../lib/instanceColor";
import { theme } from "../../lib/theme";
import BaseDatePicker from "../../components/ui/BaseDatePicker.vue";
import BaseSwitch from "../../components/ui/BaseSwitch.vue";
import SegmentedTabs from "../../components/ui/SegmentedTabs.vue";
import InstanceSelect from "../../components/InstanceSelect.vue";
import { api, blockRenderCancel, blockRenderStart, getBlockList, getBlockStatus, onBlockRender } from "../../lib/api";
import { accountAvatarUrl } from "../../lib/accountImages";
import { loadImageBase } from "../../lib/instanceIconCache";
import { currentAccount, loadAccounts } from "../../lib/accountStore";
import { locale, t, tErr } from "../../lib/i18n";
import { commands } from "../../lib/bindings";
import { showError } from "../../lib/errorDialog";
import { showToast } from "../../lib/toast";
import { useWindowRefresh } from "../../composables/useWindowRefresh";
import { createListScroll, useVirtualRows } from "../../composables/useVirtualRows";
import { useStaggerEnter } from "../../composables/useStaggerEnter";
import type { BlockStatusDto, StatsDataDto, StatsInstanceDto, StatsPlayDayDto, StatsPlaytimeDto } from "../../lib/bindings";
import type { InstanceOption } from "../../lib/instancePicker";

// 必须显式声明 close：不声明的话 Vue 会把父级的 @close 当 attrs 透传到根组件（WindowFrame），
// 与模板里的 @close="$emit('close')" 合并成两个处理器 —— 一次返回会调两遍 closeWindow()，
// 第二遍时 currentKind 已经回到 main，于是"返回"变成退出应用
/** 请求关闭本窗口 */
defineEmits<{ (e: "close"): void }>();

/** 窗口框架：拿它的内容区当行虚拟化的滚动容器 */
const frame = ref<{ bodyEl: HTMLElement | null } | null>(null);

/** 打开窗口时的分层入场：摘要卡 → 图表面板 → 汇总表，见 useStaggerEnter */
const { enter: statsEnter } = useStaggerEnter(
  ".summary-card, .play-panel, .stats-table",
  { duration: 280, step: 50, offset: 12 },
);
/** 行容器的根元素 */
const rowsEl = ref<HTMLElement | null>(null);

/** 表格一行的高度，单位 px；与模板里 .stats-row 的 h-12（48px）同源 */
const STATS_ROW_H = 48;

/** 整页滚动交给行虚拟化：几百个实例时只渲染视口附近那几行 */
const listScroll = createListScroll();

/** 全局汇总快照；null 表示还没读到 */
const data = ref<StatsDataDto | null>(null);

/** 表格可排序的列 */
type SortKey = "name" | "count" | "failed" | "seconds" | "last";

/** 当前排序列；默认按最近启动，与后端的初始顺序一致 */
const sortKey = ref<SortKey>("last");
/** 排序方向：true 降序 */
const sortDesc = ref(true);

/**
 * 按当前排序列排好的实例
 *
 * 同值时按名字兜底，刷新时顺序才不会来回跳。
 */
const sortedInstances = computed(() => {
  const list = [...(data.value?.instances ?? [])];
  const dir = sortDesc.value ? -1 : 1;
  list.sort((a, b) => {
    let cmp: number;
    switch (sortKey.value) {
      case "name":
        cmp = a.name.localeCompare(b.name);
        break;
      case "count":
        cmp = a.count - b.count;
        break;
      case "failed":
        cmp = a.failed - b.failed;
        break;
      case "seconds":
        cmp = a.seconds - b.seconds;
        break;
      default:
        // 没有启动记录的排在最后
        cmp = (a.last ?? -1) - (b.last ?? -1);
        break;
    }
    if (cmp === 0) cmp = a.name.localeCompare(b.name);
    return cmp * dir;
  });
  return list;
});

/**
 * 切换排序列
 *
 * - `key`: 点的那一列；再点同一列翻转方向
 */
function toggleSort(key: SortKey) {
  if (sortKey.value === key) {
    sortDesc.value = !sortDesc.value;
    return;
  }
  sortKey.value = key;
  // 名字默认升序，次数 / 时长 / 时间默认降序（先看大的）
  sortDesc.value = key !== "name";
}

/** 表头的 aria-sort 取值 */
function ariaSort(key: SortKey): "ascending" | "descending" | "none" {
  if (sortKey.value !== key) return "none";
  return sortDesc.value ? "descending" : "ascending";
}

const { start: rowStart, end: rowEnd, padTop, padBottom } = useVirtualRows({
  root: rowsEl,
  count: () => sortedInstances.value.length,
  rowH: STATS_ROW_H,
  scroll: listScroll,
});

/** 当前要渲染的那几行 */
const visibleInstances = computed(() =>
  sortedInstances.value.slice(rowStart.value, rowEnd.value),
);

// ---------------- 游玩时间图：实例 + 时间段 ----------------

/** 可选时间段，值是统计天数；all 表示从第一条记录起，不含天数 */
type RangeKey = "7" | "30" | "90" | "all";

/** 预设时间段，按按钮顺序 */
const RANGES: RangeKey[] = ["7", "30", "90", "all"];

/** 当前时间段，默认近 30 天 */
const range = ref<RangeKey>("30");

/** 是否走自定义日期范围；开着时隐藏 7 / 30 / 90 预设 */
const customRange = ref(false);
/** 自定义范围的起止日期，YYYY-MM-DD */
const fromDate = ref("");
const toDate = ref("");
/** 今天的本地日期：没有统计记录时的兜底上界；跨天后由刷新补上 */
const todayDate = ref(localDate(new Date()));

/** 时间段选项文案，语言切换后跟着重算 */
const rangeOptions = computed(() =>
  RANGES.map((value) => ({
    value,
    label: value === "all" ? t("winStats.rangeAll") : t("winStats.range" + value),
  })),
);

/**
 * 当前预设区间的天数
 *
 * # 返回值
 *
 * 近 7 / 30 / 90 天返回对应天数；「全部时间」返回 `null`，由调用方按第一条记录起算
 */
function rangeDays(): number | null {
  return range.value === "all" ? null : Number(range.value);
}

/** 当前实例数，不含已删除的 */
const currentCount = computed(() => data.value?.instances.filter((inst) => !inst.deleted).length ?? 0);
/** 有历史统计、但实例已经删掉的个数 */
const deletedCount = computed(() => data.value?.instances.filter((inst) => inst.deleted).length ?? 0);

/** 版本分布里的一行：一个游戏版本 / 加载器 / 加载器版本的汇总 */
interface DistRow {
  /** 分组键：版本号、加载器 ID 或加载器版本号；空串表示没有记录 */
  key: string;
  /** 显示名，加载器已翻好 */
  label: string;
  /** 累计游玩秒数 */
  seconds: number;
  /** 启动次数，含失败 */
  count: number;
}

/** 版本分布的一栏 */
interface DistGroup {
  /** 分组标识，用作列表 key */
  key: string;
  /** 栏目标题，已 t() 好的成品 */
  title: string;
  /** 参与分页的已知行，按时长降序 */
  rows: DistRow[];
  /** 没有记录的那一行，固定在栏底、不参与分页；全都记过时为 null */
  unknown: DistRow | null;
}

/** 加载器显示名：ID 取 LoaderType::id，与 add.loader.* 一一对应 */
function loaderLabel(id: string): string {
  return id ? t("add.loader." + id) : t("winStats.unknown");
}

/**
 * 按某个字段汇总所有实例的游玩时长与启动次数
 *
 * - `pick`: 取分组键；空串归到「未知」
 * - `label`: 把分组键变成显示名
 *
 * # 返回值
 *
 * 按时长降序；时长相同先比启动次数、再比显示名
 */
function groupInstances(
  pick: (inst: StatsInstanceDto) => string,
  label: (key: string) => string,
): DistRow[] {
  const map = new Map<string, DistRow>();
  for (const inst of data.value?.instances ?? []) {
    // 一次都没启动过的实例（刚建好 / 只留了名字的已删除实例）不该在版本分布里占一行
    if (inst.count === 0 && inst.seconds === 0) continue;
    const key = pick(inst).trim();
    const row = map.get(key) ?? { key, label: "", seconds: 0, count: 0 };
    row.seconds += inst.seconds;
    row.count += inst.count;
    map.set(key, row);
  }
  const rows = [...map.values()];
  for (const row of rows) row.label = label(row.key);
  rows.sort((a, b) => b.seconds - a.seconds || b.count - a.count || a.label.localeCompare(b.label));
  return rows;
}

/**
 * 合并栏的显示名：加载器 + 版本
 *
 * - `key`: `加载器 ID\0版本号`；空串表示没有记录
 *
 * # 返回值
 *
 * 形如「Forge 47.2.0」；没有版本号时只有加载器名，没有加载器时是「未知」
 */
function loaderVersionLabel(key: string): string {
  if (!key) return t("winStats.unknown");
  const [loader, version] = key.split("\u0000");
  const name = loaderLabel(loader ?? "");
  return version ? name + " " + version : name;
}

/**
 * 把「未知」那一行从列表里摘出来
 *
 * 空键是没记录的实例，固定放在栏底：不占列表那十行，也不跟着翻页。
 *
 * - `rows`: 汇总结果，已按时长降序
 *
 * # 返回值
 *
 * `rows` 是参与分页的已知行，`unknown` 是底部那一行（没有时为 null）
 */
function splitUnknown(rows: DistRow[]): { rows: DistRow[]; unknown: DistRow | null } {
  return {
    rows: rows.filter((row) => row.key !== ""),
    unknown: rows.find((row) => row.key === "") ?? null,
  };
}

/** 版本分布每页的行数，单位行 */
const DIST_PAGE_SIZE = 10;

/** 版本分布各栏的页码，键是 `DistGroup.key`，从 1 开始 */
const distPage = reactive<Record<string, number>>({});

/** 版本统计两栏：游戏版本 / 加载器（含版本），口径是全部实例的累计值 */
const distGroups = computed<DistGroup[]>(() => [
  {
    key: "version",
    title: t("winStats.distVersion"),
    ...splitUnknown(groupInstances((inst) => inst.version, (key) => key || t("winStats.unknown"))),
  },
  {
    key: "loader",
    title: t("winStats.distLoaderVersionMerged"),
    ...splitUnknown(
      groupInstances(
        // 加载器与版本合成一个键：同一个加载器的不同版本算两行
        (inst) => (inst.loader.trim() ? inst.loader.trim() + "\u0000" + inst.loaderVersion.trim() : ""),
        loaderVersionLabel,
      ),
    ),
  },
]);

/** 一栏的总页数，至少一页 */
function distPages(group: DistGroup): number {
  return Math.max(1, Math.ceil(group.rows.length / DIST_PAGE_SIZE));
}

/** 一栏当前在第几页：数据变少时按末页算，不把用户卡在空白页 */
function distPageOf(group: DistGroup): number {
  return Math.min(distPage[group.key] ?? 1, distPages(group));
}

/** 当前页要显示的那十行 */
function distPageRows(group: DistGroup): DistRow[] {
  const start = (distPageOf(group) - 1) * DIST_PAGE_SIZE;
  return group.rows.slice(start, start + DIST_PAGE_SIZE);
}

/** 一栏共几种：已知行加上底部的未知那一行 */
function distTotal(group: DistGroup): number {
  return group.rows.length + (group.unknown ? 1 : 0);
}

/**
 * 翻一栏的页
 *
 * - `group`: 哪一栏
 * - `delta`: +1 下一页，-1 上一页
 */
function turnDistPage(group: DistGroup, delta: number) {
  distPage[group.key] = Math.min(distPages(group), Math.max(1, distPageOf(group) + delta));
}

/** 图表选中的实例；空串表示全部实例 */
const selectedUuid = ref("");

/** 展示方式：全局汇总 / 单实例；标题栏那颗图标键来回切 */
type StatsView = "global" | "instance";
const view = ref<StatsView>("global");

/** 全局汇总 ↔ 单实例：标题栏图标键点一下换一边，当前在哪一边由下面的内容体现 */
function toggleView() {
  view.value = view.value === "global" ? "instance" : "global";
}

// 切回全局时把实例选择清掉：图表与累计口径都回到全局合计
watch(view, (now) => {
  if (now === "global") selectedUuid.value = "";
});

/** 当前选中的实例；全部实例或实例已消失时为 null */
const selectedInstance = computed(() =>
  selectedUuid.value
    ? (data.value?.instances.find((inst) => inst.uuid === selectedUuid.value) ?? null)
    : null,
);

/** 图表范围里的实例：选中一个就是它，否则全部 */
const scopeInstances = computed(() =>
  selectedUuid.value
    ? (data.value?.instances ?? []).filter((inst) => inst.uuid === selectedUuid.value)
    : (data.value?.instances ?? []),
);

/** 统计范围的第一天：最早一条记录，没有记录时为空串 */
const minDate = computed(() => {
  let min: number | null = null;
  for (const inst of scopeInstances.value) {
    if (inst.first == null) continue;
    if (min === null || inst.first < min) min = inst.first;
  }
  return min === null ? "" : localDate(new Date(min));
});

/** 统计范围的最后一天：最近一次启动，没有记录时为空串 */
const maxDate = computed(() => {
  let max: number | null = null;
  for (const inst of scopeInstances.value) {
    if (inst.last == null) continue;
    if (max === null || inst.last > max) max = inst.last;
  }
  return max === null ? "" : localDate(new Date(max));
});

/** 图表数据；null 表示还没读到 */
const playtime = ref<StatsPlaytimeDto | null>(null);
/** 至少成功读过一次，用来区分"正在读"与"这段时间真没有记录" */
const playtimeLoaded = ref(false);
/** 图表请求序号：换实例 / 换时间段后旧请求的结果直接丢掉 */
let playtimeSeq = 0;

/** 图表的实例下拉：全部实例 + 现有与有历史记录的实例；已删除的带标记，免得重名时分不清 */
const instanceOptions = computed<InstanceOption[]>(() =>
  (data.value?.instances ?? []).map((inst) => ({
    uuid: inst.uuid,
    name: instanceLabel(inst),
    running: inst.running,
  })),
);

/** 图表覆盖的天数：日均与单日判断按它算 */
const dayCount = computed(() => playtime.value?.days.length ?? 0);

/** 逐日画柱子的上限；超过就把相邻几天合并成一根 */
const MERGE_OVER_DAYS = 90;

/** 合并后的柱子数量档位，从密到疏 */
const MERGE_BUCKETS = [90, 60, 30] as const;

/** 加载骨架：柱状图的占位高度，百分比；只是撑出"有数据的长相"，不代表真实比例 */
const SKELETON_BARS = [34, 58, 42, 76, 50, 28, 64, 86, 40, 55, 70, 46] as const;
/** 加载骨架：饼图图例的占位行宽度，百分比 */
const SKELETON_LEGEND = [72, 54, 64, 46] as const;

/** 这次画多少根柱子：不超过 90 天一天一根，再长就从 90 / 60 / 30 里挑一档 */
const barCount = computed(() => {
  const days = dayCount.value;
  if (days <= MERGE_OVER_DAYS) return days;
  if (days <= 180) return MERGE_BUCKETS[0];
  if (days <= 360) return MERGE_BUCKETS[1];
  return MERGE_BUCKETS[2];
});

/** 图上的一根柱子：一天，或合并后的若干天 */
interface ChartBar {
  /** 起始日期，YYYY-MM-DD */
  from: string;
  /** 结束日期，含当天，YYYY-MM-DD */
  to: string;
  /** 这段的游玩秒数 */
  seconds: number;
  /** 这段的启动次数 */
  count: number;
  /** 这段的启动失败次数 */
  failed: number;
}

/** 按 barCount 把逐日数据切成等分的柱子，每根柱子覆盖的天数最多差一天 */
const chartBars = computed<ChartBar[]>(() => {
  const days = playtime.value?.days ?? [];
  const total = days.length;
  const buckets = barCount.value;
  if (total === 0 || buckets === 0) return [];
  const bars: ChartBar[] = [];
  for (let i = 0; i < buckets; i++) {
    const start = Math.floor((i * total) / buckets);
    const end = Math.max(start + 1, Math.floor(((i + 1) * total) / buckets));
    const slice = days.slice(start, Math.min(end, total));
    if (slice.length === 0) continue;
    bars.push({
      from: slice[0].date,
      to: slice[slice.length - 1].date,
      seconds: slice.reduce((sum, day) => sum + day.seconds, 0),
      count: slice.reduce((sum, day) => sum + day.count, 0),
      failed: slice.reduce((sum, day) => sum + day.failed, 0),
    });
  }
  return bars;
});

/** 只选了一天：此时用环形图看这一天各实例的占比 */
const isSingleDay = computed(() => playtime.value?.days.length === 1);

/** 范围内各实例的统计，按时长降序 */
const dayRows = computed(() => playtime.value?.byInstance ?? []);

/** 图表形态：`bars` 柱状图 / `pie` 饼图；只选一天时固定用饼图 */
const chartMode = ref("bars");

/**
 * 图表的过滤标识：实例与时间段一变就换 key
 *
 * 柱子与环的入场动画挂在元素上，key 不变时 Vue 复用元素、动画不会重播；
 * 5 秒轮询只改数值、不换 key，所以不会每轮都放一遍
 */
const chartKey = computed(() =>
  [selectedUuid.value, customRange.value ? fromDate.value + "~" + toDate.value : range.value].join("|"),
);

/** 当前是否画饼图：单日固定饼图，多日按用户选的 */
const showPie = computed(() => isSingleDay.value || chartMode.value === "pie");

/** 形态切换的选项：图标 + 文案，文案只作提示与读屏名，语言切换后跟着重算 */
const chartModeOptions = computed(() => [
  { value: "bars", label: t("winStats.modeBars"), icon: "bars" },
  { value: "pie", label: t("winStats.modePie"), icon: "pie" },
]);

/** 横轴网格列，柱子数量变化时重算 */
const chartColumns = computed(() => "repeat(" + Math.max(1, barCount.value) + ", minmax(0, 1fr))");

/** 柱间距；柱子一多，固定的间隙会把柱宽挤成 0，按数量收窄 */
const chartGap = computed(() => {
  const n = barCount.value;
  if (n > 240) return "0";
  if (n > 120) return "1px";
  return "2px";
});

/** 累计口径：选中实例时是该实例的总时长与启动次数，全部实例时是全局合计（不随日期范围变） */
const playSub = computed(() => {
  const inst = selectedInstance.value;
  const seconds = inst ? inst.seconds : (data.value?.totalSeconds ?? 0);
  const count = inst ? inst.count : (data.value?.launchCount ?? 0);
  return t("winStats.playSubInstance", { h: hoursNum(seconds), count });
});

/** 纵轴顶格小时数，至少 1 小时，向上取整到整小时 */
const axisMaxHours = computed(() => {
  const max = chartBars.value.reduce((acc, bar) => Math.max(acc, bar.seconds), 0);
  return Math.max(1, Math.ceil(max / 3600));
});

/** 纵轴刻度文案 */
const axisTop = computed(() => hourTick(axisMaxHours.value));
const axisMid = computed(() => hourTick(axisMaxHours.value / 2));
const axisBottom = computed(() => hourTick(0));

// ---------------- 数据读取 ----------------

let timer: number | null = null;

/** 拉一次全局统计；失败保留上次数据 */
async function load() {
  try {
    data.value = await api.getStatsData();
  } catch {
    return;
  }
  // 选中的实例可能已经被删掉：退回全部实例，不然下拉会停在空白项上
  if (selectedUuid.value && !data.value.instances.some((inst) => inst.uuid === selectedUuid.value)) {
    selectedUuid.value = "";
  }
}

/** 拉一次当前实例与日期范围内的每日游玩时长 */
async function loadPlaytime() {
  let from: string;
  let to: string;
  if (customRange.value) {
    if (!fromDate.value || !toDate.value) return;
    from = fromDate.value;
    to = toDate.value;
    // 两端填反了也不报错，按用户想要的那段画
    if (from > to) [from, to] = [to, from];
  } else {
    // 预设区间贴着"统计最后一天"往前数，不越过第一条记录；
    // 「全部时间」直接从第一条记录起，没有记录时就是最后那天一天
    const end = maxDate.value ? parseLocalDate(maxDate.value) : new Date();
    const days = rangeDays();
    const start = new Date(end);
    if (days === null) {
      if (minDate.value) start.setTime(parseLocalDate(minDate.value).getTime());
    } else {
      start.setDate(start.getDate() - (days - 1));
    }
    from = localDate(start);
    to = localDate(end);
    if (minDate.value && from < minDate.value) from = minDate.value;
  }

  const seq = ++playtimeSeq;
  try {
    const result = await api.getStatsPlaytime(selectedUuid.value || null, from, to);
    if (seq !== playtimeSeq) return;
    playtime.value = result;
    playtimeLoaded.value = true;
  } catch {
    // 读失败保留上一次图表，别把已有数据清空；第一次就读失败时至少结束「正在读取」
    if (seq === playtimeSeq) playtimeLoaded.value = true;
  }
}

/** 统计窗口的一次完整刷新：汇总表与图表一起更新 */
async function refreshAll() {
  todayDate.value = localDate(new Date());
  await load();
  await loadPlaytime();
  // 表格上方的图表高低会变（有记录 / 无记录两种状态），行的落点跟着挪，重量一次
  listScroll.bump();
}

/** 打开 5 秒轮询：汇总表与图表一起刷新 */
function startTimer() {
  if (timer === null) {
    timer = window.setInterval(() => {
      void refreshAll();
    }, 5000);
  }
}

/** 停掉轮询；窗口隐藏或切走时调用，别在后台空转 IPC */
function stopTimer() {
  if (timer !== null) {
    window.clearInterval(timer);
    timer = null;
  }
}

onMounted(async () => {
  // 滚动容器是窗口框架的内容区：表格行在整页滚动里虚拟化，不另起一个滚动条
  listScroll.attach(frame.value?.bodyEl ?? null);
  // 入场与读数据并行：先把卡片 / 面板 / 表格放出来，数字随后填上，不必等 IPC
  const body = frame.value?.bodyEl;
  if (body) statsEnter(body, () => { });
  await refreshAll();
  startTimer();
});

// 单窗口模式：组件被 KeepAlive 缓存，切走不卸载。切走停掉轮询（别在后台空转 IPC），
// 切回先补一次数据再继续，useWindowRefresh 就是"切回时补一次"
useWindowRefresh(refreshAll);
onActivated(startTimer);
onDeactivated(stopTimer);

// 多窗口模式：每个窗口是独立 webview，窗口被最小化 / 隐藏时**不会**触发 onDeactivated，
// 光靠上面那对钩子会一直空转。这里再按文档可见性停一次；单窗口模式下切页面时
// document 始终可见，两者互不干扰。
function onVisibilityChange() {
  if (document.hidden) {
    stopTimer();
  } else {
    void refreshAll();
    startTimer();
  }
}
onMounted(() => {
  document.addEventListener("visibilitychange", onVisibilityChange);
  document.addEventListener("keydown", onReportKeydown);
});

onBeforeUnmount(() => {
  stopTimer();
  document.removeEventListener("visibilitychange", onVisibilityChange);
  document.removeEventListener("keydown", onReportKeydown);
});

// 换实例 / 换时间段 / 换自定义日期只重拉图表，汇总表跟着 5 秒轮询，不用为这一下再拉一遍
watch([selectedUuid, range, customRange, fromDate, toDate], () => {
  void loadPlaytime();
});

// 换实例或数据刷新后，自定义日期不能落在统计范围外
watch([selectedUuid, minDate, maxDate], clampCustomRange);

// ---------------- 展示格式 ----------------

/** 本地日期文本，YYYY-MM-DD；日期输入框与后端都用这个口径 */
function localDate(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return d.getFullYear() + "-" + p(d.getMonth() + 1) + "-" + p(d.getDate());
}

/**
 * 把 YYYY-MM-DD 解析成本地时间的零点
 *
 * 不能用 new Date("YYYY-MM-DD")：那是按 UTC 解析，东八区会退到前一天。
 *
 * - `text`: 日期文本，YYYY-MM-DD
 *
 * # 返回值
 *
 * 当天零点的本地时间
 */
function parseLocalDate(text: string): Date {
  const [y, m, d] = text.split("-").map(Number);
  return new Date(y, m - 1, d);
}

/**
 * 双击柱子：把范围收窄到这根柱子覆盖的那段
 *
 * 合并柱可能跨好几天，收窄后按新范围重画；只剩一天时图表自动切成饼图。
 *
 * - `from`: 起始日期，YYYY-MM-DD
 * - `to`: 结束日期，含当天
 */
function pickRange(from: string, to: string) {
  fromDate.value = from;
  toDate.value = to;
  customRange.value = true;
}

/**
 * 从下拉里选一个实例
 *
 * - `uuid`: 实例 uuid，空串表示全部实例
 */
function pickInstance(uuid: string) {
  selectedUuid.value = uuid;
}


/**
 * 切换自定义日期范围
 *
 * - `on`: 是否启用自定义范围
 */
function setCustomRange(on: boolean) {
  customRange.value = on;
  // 第一次打开时用当前预设区间起手，用户不至于面对两个空日期框
  if (on && (!fromDate.value || !toDate.value)) {
    const end = maxDate.value ? parseLocalDate(maxDate.value) : new Date();
    const days = rangeDays();
    const start = new Date(end);
    if (days === null) {
      if (minDate.value) start.setTime(parseLocalDate(minDate.value).getTime());
    } else {
      start.setDate(start.getDate() - (days - 1));
    }
    let from = localDate(start);
    if (minDate.value && from < minDate.value) from = minDate.value;
    fromDate.value = from;
    toDate.value = localDate(end);
  }
  if (on) clampCustomRange();
}

/**
 * 把自定义日期收进当前实例的统计范围
 *
 * 下界是最早一条记录（实例创建 / 统计开始），上界是最近一次启动；
 * 换实例或数据刷新后调用，避免停在范围外的日期上。
 */
function clampCustomRange() {
  if (!customRange.value) return;
  if (fromDate.value && minDate.value && fromDate.value < minDate.value) {
    fromDate.value = minDate.value;
  }
  if (toDate.value && maxDate.value && toDate.value > maxDate.value) {
    toDate.value = maxDate.value;
  }
  if (fromDate.value && toDate.value && fromDate.value > toDate.value) {
    fromDate.value = toDate.value;
  }
}

/** 秒数折成小时数文本，保留一位小数；超过 100 小时不再留小数 */
function hoursNum(seconds: number): string {
  const hours = seconds / 3600;
  return hours >= 100 ? hours.toFixed(0) : hours.toFixed(1);
}

/** 时长列文本 */
function hoursOf(seconds: number): string {
  return t("winStats.hours", { h: hoursNum(seconds) });
}

/** 次数列文本 */
function timesOf(n: number): string {
  return t("winStats.times", { n });
}

/** 卡片 / 图表里的短时长，如 12.3h */
function hoursShort(seconds: number): string {
  return t("winStats.hourShort", { h: hoursNum(seconds) });
}

/** 纵轴刻度：整小时不留小数，半小时保留一位 */
function hourTick(hours: number): string {
  const text = Number.isInteger(hours) ? String(hours) : hours.toFixed(1);
  return t("winStats.hourShort", { h: text });
}

/** 总游戏时长 */
const totalPlay = computed(() => hoursShort(data.value?.totalSeconds ?? 0));

/** 最近游玩时间：epoch 毫秒转 YYYY-MM-DD HH:mm */
function fmtTime(ms: number | null) {
  if (!ms) return t("detail.none");
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return d.getFullYear() + "-" + p(d.getMonth() + 1) + "-" + p(d.getDate()) + " " + p(d.getHours()) + ":" + p(d.getMinutes());
}

/** 柱高：按纵轴顶格取百分比；有记录的最少 2%，免得看不见 */
function barHeight(seconds: number): string {
  if (seconds <= 0) return "0%";
  const pct = (seconds / (axisMaxHours.value * 3600)) * 100;
  return Math.max(2, pct).toFixed(2) + "%";
}

/** 横轴范围是否跨年：跨年时只给月-日分不清是哪一年 */
const crossYear = computed(() => {
  const days = playtime.value?.days ?? [];
  if (days.length < 2) return false;
  return days[0].date.slice(0, 4) !== days[days.length - 1].date.slice(0, 4);
});

/** 横轴标签：跨年只标年份，同一年内取月-日 */
function xLabel(date: string): string {
  return crossYear.value ? date.slice(0, 4) : date.slice(5);
}

/** 柱子提示里的日期：跨年给完整日期，同一年内给月-日 */
function tipDate(date: string): string {
  return crossYear.value ? date : date.slice(5);
}

/** 横轴标签抽稀：天数多时隔几天标一个，首尾都标；跨年时只在年份换掉的那根上标 */
function showXLabel(index: number): boolean {
  const bars = chartBars.value;
  if (crossYear.value) {
    if (index === 0) return true;
    const prev = bars[index - 1];
    const cur = bars[index];
    return !!prev && !!cur && prev.from.slice(0, 4) !== cur.from.slice(0, 4);
  }
  const n = barCount.value;
  if (n <= 10) return true;
  const step = Math.ceil(n / 6);
  return index % step === 0 || index === n - 1;
}

/** 柱子的悬停提示：日期（合并柱是区间）、这段时长与启动次数；有失败时补上失败次数 */
function barTip(bar: ChartBar): string {
  const date = bar.from === bar.to ? tipDate(bar.from) : tipDate(bar.from) + "–" + tipDate(bar.to);
  const args = { date, h: hoursNum(bar.seconds), count: bar.count };
  return bar.failed > 0
    ? t("winStats.barTipFail", { ...args, failed: bar.failed })
    : t("winStats.barTip", args);
}

/** 失败段占整根柱子的高度：按失败次数占比，太低时留 4px 保证看得见 */
function failHeight(bar: ChartBar): string {
  const pct = (bar.failed / Math.max(1, bar.count)) * 100;
  return "min(100%, max(4px, " + pct.toFixed(1) + "%))";
}

/** 实例下拉项文案：已删除的实例补一个标记，免得只剩 UUID 时分不清 */
function instanceLabel(inst: StatsInstanceDto): string {
  return inst.deleted ? t("winStats.deletedName", { name: inst.name }) : inst.name;
}

// ---------------- 游玩报告（年度总结） ----------------

/** 报告预览弹窗是否打开 */
const reportOpen = ref(false);

/**
 * 年度报告的入口要不要露出来：只在 12 月
 *
 * 它是年终总结，平时挂在标题栏没意义；窗口是 12 月开的就一直留着，不用等到次年刷新。
 * 要放宽成「12 月到次年 1 月」改这里的判断即可。
 */
const reportEntryVisible = new Date().getMonth() === 11;

/** 报告可选的年份：从最早一条记录到今年，新的在前 */
const reportYears = computed(() => {
  const list = data.value?.instances ?? [];
  let first = Number.POSITIVE_INFINITY;
  let last = 0;
  for (const inst of list) {
    if (inst.first != null) first = Math.min(first, inst.first);
    if (inst.last != null) last = Math.max(last, inst.last);
  }
  const now = new Date().getFullYear();
  const startYear = Number.isFinite(first) ? new Date(first).getFullYear() : now;
  const endYear = Math.max(now, last ? new Date(last).getFullYear() : now);
  const years: number[] = [];
  for (let year = endYear; year >= startYear; year--) years.push(year);
  return years;
});

/** 报告当前选的年份；all 表示全部时间 */
const reportYear = ref<number | "all">(new Date().getFullYear());
watch(
  reportYears,
  (years) => {
    if (reportYear.value !== "all" && !years.includes(reportYear.value)) {
      reportYear.value = years[0] ?? new Date().getFullYear();
    }
  },
  { immediate: true },
);

/** 报告这一年（或选中实例这一年）的每日数据，与图表选择的时间段无关 */
const reportPlaytime = ref<StatsPlaytimeDto | null>(null);
/** 报告请求序号：换年份 / 换实例后旧结果直接丢掉 */
let reportSeq = 0;

/** 拉报告范围的每日数据：指定年份，或「全部时间」从第一条记录到现在 */
async function loadReportPlaytime() {
  const year = reportYear.value;
  const seq = ++reportSeq;
  let from: string;
  let to: string;
  if (year === "all") {
    let earliest = Number.POSITIVE_INFINITY;
    for (const inst of data.value?.instances ?? []) {
      if (inst.first != null) earliest = Math.min(earliest, inst.first);
    }
    from = Number.isFinite(earliest) ? localDate(new Date(earliest)) : localDate(new Date());
    to = localDate(new Date());
  } else {
    from = year + "-01-01";
    to = year + "-12-31";
  }
  try {
    const result = await api.getStatsPlaytime(selectedUuid.value || null, from, to);
    if (seq !== reportSeq) return;
    reportPlaytime.value = result;
  } catch {
    if (seq === reportSeq) reportPlaytime.value = null;
  }
}

// 打开弹窗、换年份或换实例都要重拉这一年
watch([reportOpen, reportYear, selectedUuid], () => {
  if (!reportOpen.value) return;
  // 主窗口可能刚换过账户：报告头图上的头像要跟着走
  void loadAccounts();
  void loadReportPlaytime();
});

/** 报告头图上要贴的账户头像地址；没有账户时为空串，没有皮肤时是那张固定的黑白史蒂夫 */
const reportAvatarUrl = computed(() =>
  currentAccount.value ? accountAvatarUrl(currentAccount.value) : "",
);

/** 按 uuid 查实例，报告里给范围内的实例补版本 / 加载器 */
const metaByUuid = computed(() => {
  const map = new Map<string, StatsInstanceDto>();
  for (const inst of data.value?.instances ?? []) map.set(inst.uuid, inst);
  return map;
});

/**
 * 这一年 12 个月的柱高
 *
 * - `days`: 报告年份的逐日数据，后端已按天补齐
 *
 * # 返回值
 *
 * 1 到 12 月各一根，柱高按当年最大值取
 */
function reportMonths(days: StatsPlayDayDto[]): ReportBar[] {
  const totals = new Array<number>(12).fill(0);
  for (const day of days) {
    const month = Number(day.date.slice(5, 7)) - 1;
    if (month >= 0 && month < 12) totals[month] += day.seconds;
  }
  const max = totals.reduce((acc, value) => Math.max(acc, value), 0);
  return totals.map((seconds, index) => ({
    label: String(index + 1),
    ratio: max > 0 ? seconds / max : 0,
    value: hoursShort(seconds),
  }));
}

/**
 * 最长连续游玩天数
 *
 * - `days`: 报告年份的逐日数据，按日期升序且没有缺口
 *
 * # 返回值
 *
 * 连续有游玩记录的最长天数
 */
function longestStreak(days: StatsPlayDayDto[]): number {
  let best = 0;
  let run = 0;
  for (const day of days) {
    if (day.seconds > 0) {
      run += 1;
      best = Math.max(best, run);
    } else {
      run = 0;
    }
  }
  return best;
}

/**
 * 玩得最多的那个月
 *
 * - `days`: 报告范围的逐日数据，后端已按天补齐
 *
 * # 返回值
 *
 * 月份数字 1 到 12；没有记录时返回 0
 */
function busiestMonth(days: StatsPlayDayDto[]): number {
  const totals = new Array<number>(12).fill(0);
  for (const day of days) {
    const month = Number(day.date.slice(5, 7)) - 1;
    if (month >= 0 && month < 12) totals[month] += day.seconds;
  }
  let best = 0;
  for (let index = 1; index < 12; index += 1) {
    if (totals[index] > totals[best]) best = index;
  }
  return totals[best] > 0 ? best + 1 : 0;
}

/** 本地时间文本，格式 YYYY-MM-DD HH:mm，统计期间与生成时间都用它 */
function stamp(date: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return (
    date.getFullYear() +
    "-" +
    p(date.getMonth() + 1) +
    "-" +
    p(date.getDate()) +
    " " +
    p(date.getHours()) +
    ":" +
    p(date.getMinutes())
  );
}

/**
 * 统计期间，精确到小时
 *
 * 「全部时间」取第一条记录到最近一次启动；选了年份就是那一年的起止。
 *
 * # 返回值
 *
 * 已翻好的文案；完全没有记录时为空串
 */
function reportPeriod(): string {
  const year = reportYear.value;
  if (year !== "all") {
    return t("winStats.reportPeriod", {
      from: year + "-01-01 00:00",
      to: year + "-12-31 23:59",
    });
  }
  let first = Number.POSITIVE_INFINITY;
  let last = 0;
  for (const inst of data.value?.instances ?? []) {
    if (inst.first != null) first = Math.min(first, inst.first);
    if (inst.last != null) last = Math.max(last, inst.last);
  }
  if (!Number.isFinite(first)) return "";
  return t("winStats.reportPeriod", {
    from: stamp(new Date(first)),
    to: stamp(new Date(Math.max(last, first))),
  });
}

/** 一次多久这类短时长：不足一分钟给秒，不足一小时给分钟，其余按小时 */
function shortDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return hoursShort(0);
  if (seconds < 60) return t("winStats.secondsShort", { n: Math.round(seconds) });
  if (seconds < 3600) return t("winStats.minutesShort", { n: Math.round(seconds / 60) });
  return hoursShort(seconds);
}

/**
 * 报告里一栏的行：按时长降序取前 5，条长按组内最大值
 *
 * - `items`: 已汇总好的行（名称 / 时长 / 次数）
 *
 * # 返回值
 *
 * 见 [`ReportRow`]
 */
function reportRows(items: { name: string; seconds: number; count: number }[]): ReportRow[] {
  const list = items.filter((item) => item.seconds > 0 || item.count > 0);
  list.sort((a, b) => b.seconds - a.seconds || b.count - a.count);
  const max = list.reduce((acc, item) => Math.max(acc, item.seconds), 1);
  return list.slice(0, 6).map((item) => ({
    name: item.name,
    value: hoursShort(item.seconds) + " · " + timesOf(item.count),
    ratio: item.seconds / max,
  }));
}

/**
 * 把这一年的实例按某个字段归组
 *
 * - `pick`: 取分组键；空串归到「未知」
 * - `label`: 把分组键变成显示名
 *
 * # 返回值
 *
 * 每组一行的时长与次数，名称已翻好
 */
function groupRange(
  pick: (inst: StatsInstanceDto | undefined) => string,
  label: (key: string) => string,
): { name: string; seconds: number; count: number }[] {
  const map = new Map<string, { name: string; seconds: number; count: number }>();
  for (const row of reportPlaytime.value?.byInstance ?? []) {
    const key = pick(metaByUuid.value.get(row.uuid)).trim();
    const entry = map.get(key) ?? { name: label(key), seconds: 0, count: 0 };
    entry.seconds += row.seconds;
    entry.count += row.count;
    map.set(key, entry);
  }
  return [...map.values()];
}

/**
 * 某一列里真正出现过的分类数
 *
 * 空键只是统计桶（实例没有版本 / 加载器快照），不能算成一种版本或加载器。
 *
 * - `pick`: 取分类键，与 `groupRange` 用的一样
 *
 * # 返回值
 *
 * 去重后的非空键个数
 */
function distinctOf(pick: (inst: StatsInstanceDto | undefined) => string): number {
  const set = new Set<string>();
  for (const row of reportPlaytime.value?.byInstance ?? []) {
    const key = pick(metaByUuid.value.get(row.uuid)).trim();
    if (key) set.add(key);
  }
  return set.size;
}

/** 年度报告的内容：口径是选中实例（或全部实例）在这一整年的数据 */
const reportModel = computed<ReportModel>(() => {
  const play = reportPlaytime.value;
  const days = play?.days ?? [];
  const total = play?.totalSeconds ?? 0;
  const launches = days.reduce((sum, day) => sum + day.count, 0);
  const best = days.reduce<StatsPlayDayDto | null>(
    (acc, day) => (!acc || day.seconds > acc.seconds ? day : acc),
    null,
  );
  const topRows = (play?.byInstance ?? []).slice(0, 10);
  return {
    appName: t("app.name"),
    kicker: t("winStats.report"),
    account: currentAccount.value?.userName ?? "",
    year: reportYear.value === "all" ? t("winStats.rangeAll") : String(reportYear.value),
    coverOwner: currentAccount.value
      ? t("winStats.reportCoverOf", { name: currentAccount.value.userName })
      : t("winStats.reportCoverOwn"),
    coverTitle:
      reportYear.value === "all"
        ? t("winStats.reportCoverTitleAll")
        : t("winStats.reportCoverTitle", { year: reportYear.value }),
    coverLine: t(reportYear.value === "all" ? "winStats.reportCoverLineAll" : "winStats.reportCoverLine", {
      total: t("winStats.hours", { h: hoursNum(total) }),
    }),
    coverHint: t("winStats.reportCoverHint"),
    scope: selectedInstance.value?.name ?? t("winStats.allInstances"),
    total: t("winStats.hours", { h: hoursNum(total) }),
    equivalent: t("winStats.reportEquivalent", { days: (total / 86400).toFixed(1) }),
    summary: t("winStats.reportSummary", {
      instances: (play?.byInstance ?? []).length,
      versions: distinctOf((inst) => inst?.version ?? ""),
      loaders: distinctOf((inst) => inst?.loader ?? ""),
    }),
    stats: [
      { value: String(launches), label: t("winStats.colCount") },
      { value: String(play?.activeDays ?? 0), label: t("winStats.activeDays") },
      {
        value: shortDuration(launches > 0 ? total / launches : 0),
        label: t("winStats.reportAvgSession"),
      },
      {
        value: t("winStats.reportStreakValue", { n: longestStreak(days) }),
        label: t("winStats.reportStreak"),
      },
      {
        value: hoursShort(total / Math.max(1, days.length)),
        label: t("winStats.reportDaily"),
      },
      {
        value: t("winStats.reportMonthValue", { month: busiestMonth(days) }),
        label: t("winStats.reportBusyMonth"),
      },
    ],
    bestDay:
      best && best.seconds > 0
        ? {
            label: t("winStats.reportBestDay"),
            value: best.date + "  " + hoursShort(best.seconds),
          }
        : null,
    months: reportMonths(days),
    topInstances: topRows.map((row) => ({
      uuid: row.uuid,
      name: row.name,
      loader: metaByUuid.value.get(row.uuid)?.loader ?? "",
      value: hoursShort(row.seconds),
      ratio: total > 0 ? row.seconds / total : 0,
      percent: total > 0 ? Math.round((row.seconds / total) * 100) : 0,
      launches: row.count,
    })),
    versions: reportRows(groupRange((inst) => inst?.version ?? "", (key) => key || t("winStats.unknown"))),
    // 加载器与版本合成一行，和页面上的版本统计同一口径：同一加载器的不同版本算两行
    loaders: reportRows(
      groupRange(
        (inst) => {
          const loader = inst?.loader?.trim() ?? "";
          return loader ? loader + "\u0000" + (inst?.loaderVersion?.trim() ?? "") : "";
        },
        loaderVersionLabel,
      ),
    ),
    labels: {
      months: t("winStats.reportMonths"),
      topInstance: t("winStats.reportTopInstances"),
      versions: t("winStats.distVersion"),
      loaders: t("winStats.distLoaderVersionMerged"),
      share: t("winStats.reportShareLabel"),
      launches: t("winStats.colCount"),
      total: t("winStats.reportTotal"),
      rank: t("winStats.reportRankHint"),
      highlights: t("winStats.reportHighlights"),
    },
    period: reportPeriod(),
    generated: t("winStats.reportGenerated", { date: stamp(new Date()) }),
    emptyText: t("winStats.reportEmpty"),
    footer: t("winStats.reportFooter"),
  };
});

/** 报告画布：进入子窗口后才存在 */
const reportCanvas = ref<HTMLCanvasElement | null>(null);
/** 底图还在 Rust 那边生成：画布上盖一条提示，算完再撤 */
const reportBackdropLoading = ref(false);
/** 头图上的两张图，没加载出来时报告用色块兜底 */
const reportImages = ref<ReportImages>({ launcher: null, avatar: null });
/** 正在导出 PNG */
const reportSaving = ref(false);
/** 已发起请求的榜单实例 uuid：防止同一张图并发重拉，失败后也等下次榜单变化再试 */
const reportInstanceLoading = new Set<string>();

/**
 * 拉当前榜单实例的真实图标，到了补画
 *
 * 榜单数据是异步拉的：进入报告时先画空榜，数据到了才上榜；换年份 / 实例也会换一批。
 * 所以不能只在打开报告时按当时的榜单拉一次，否则新上榜的 uuid 在图片表里永远是空的。
 */
async function loadReportInstanceImages() {
  const base = await loadImageBase();
  if (!base) return;
  const rows = reportModel.value.topInstances;
  const known = reportImages.value.instances ?? {};
  const pending = rows.filter((row) => !(row.uuid in known) && !reportInstanceLoading.has(row.uuid));
  if (pending.length === 0) return;
  for (const row of pending) reportInstanceLoading.add(row.uuid);
  const loaded = await Promise.all(
    pending.map(async (row) => [
      row.uuid,
      await loadCanvasImage(base + "/instance/" + row.uuid + "?v=0"),
    ] as const),
  ).finally(() => {
    for (const row of pending) reportInstanceLoading.delete(row.uuid);
  });
  // 底图也在并发加载，写回前取最新的映射，别把期间已经装进去的图盖掉
  const instances = { ...(reportImages.value.instances ?? {}) };
  let changed = false;
  for (const [uuid, img] of loaded) {
    if (!img) continue;
    instances[uuid] = img;
    changed = true;
  }
  if (changed) reportImages.value = { ...reportImages.value, instances };
}

/** 年份选项卡：全部时间排在最前，后面是有记录的年份 */
const reportYearOptions = computed(() => [
  { value: "all", label: t("winStats.rangeAll") },
  ...reportYears.value.map((year) => ({
    value: String(year),
    label: t("winStats.reportYear", { year }),
  })),
]);

/**
 * 切换报告范围
 *
 * - `value`: 选项卡的值，`all` 或年份字符串
 */
function onPickReportYear(value: string) {
  reportYear.value = value === "all" ? "all" : Number(value);
}

/** 重画报告预览 */
function paintReport() {
  if (reportCanvas.value) drawReport(reportCanvas.value, reportModel.value, reportImages.value);
}

/** 颁奖台的十档方块：按名次由高到低，冠军钻石、亚军金、季军铁…… */
const PODIUM_BLOCK_IDS = [
  "minecraft:diamond_block",
  "minecraft:gold_block",
  "minecraft:iron_block",
  "minecraft:emerald_block",
  "minecraft:copper_block",
  "minecraft:lapis_block",
  "minecraft:redstone_block",
  "minecraft:netherite_block",
  "minecraft:quartz_block",
  "minecraft:coal_block",
];

/**
 * 三张数据小卡右下角固定的那块方块，顺序与卡片一致：
 * 全年游玩用金块，时间最值钱；启动次数用红石块，启动信号；
 * 有游玩的天数用草方块，玩过的那片世界。
 */
const CARD_BLOCK_IDS = [
  "minecraft:gold_block",
  "minecraft:redstone_block",
  "minecraft:grass_block",
];

/** 报告里点装饰用的方块池大小：一次只抽这么多，免得开报告时拉几百张图 */
const DECOR_POOL_SIZE = 96;

/** 全部 1×1 方块的 ID，拉过一次就留着：报告每次打开都取一次列表太重 */
let decorPoolIds: string[] | null = null;

/** 方块列表拿不到时的兜底装饰方块：宁可少几种，也别一张海报上光秃秃 */
const DECOR_FALLBACK_IDS = [
  "minecraft:grass_block",
  "minecraft:oak_log",
  "minecraft:diamond_ore",
  "minecraft:gold_ore",
  "minecraft:deepslate",
];

/**
 * 随机挑一批装饰方块
 *
 * 池子是方块列表里所有 1×1 的方块：后端只给整块立方体出 2D 平面贴图，台阶、楼梯、
 * 栅栏这些拼出来的几何没有 2D 面，用 `faces2d` 是否为空就能筛掉它们。
 * 每次打开报告重新抽一批，不会一直是同几个方块。
 *
 * # 返回值
 *
 * 最多 DECOR_POOL_SIZE 个方块 ID；方块列表拉不到时为空数组
 */
async function pickDecorIds(): Promise<string[]> {
  if (!decorPoolIds) {
    try {
      const list = await getBlockList(locale.value);
      decorPoolIds = list.filter((item) => item.faces2d.length > 0).map((item) => item.id);
    } catch {
      return [];
    }
  }
  // 先打乱整池再取前 N 个：每次打开报告抽到的是不同的一批
  const ids = [...(decorPoolIds.length > 0 ? decorPoolIds : DECOR_FALLBACK_IDS)];
  for (let i = ids.length - 1; i > 0; i -= 1) {
    const j = Math.floor(Math.random() * (i + 1));
    [ids[i], ids[j]] = [ids[j], ids[i]];
  }
  return ids.slice(0, DECOR_POOL_SIZE);
}

/**
 * 拉一个方块的立体贴图
 *
 * 矿石这类只有顶面、没有侧面：缺侧面时拿顶面顶替，方块照样能画出来。
 *
 * - `id` / `base` / `version`: 见 `loadBlockFace`
 *
 * # 返回值
 *
 * 两面齐全的方块贴图；顶面都没有时返回 null
 */
async function loadIsoBlockTextures(
  id: string,
  base: string,
  version: string,
): Promise<BlockTextures | null> {
  const [top, side] = await Promise.all([
    loadBlockFace(id, "top", base, version),
    loadBlockFace(id, "side", base, version),
  ]);
  return top ? { top, side: side ?? top } : null;
}

/** 拉启动器图标、账户头像与榜单实例的图标，到了再补画一次 */
async function loadReportImages() {
  // 必须现取一次：每个窗口是独立的 webview，缓存只在取过之后才有值；
  // 报告要是在实例列表渲染之前打开，这里的缓存还是 null，所有方块与图标都会拉空
  const base = await loadImageBase();
  const version = blockStatus.value?.version ?? "";
  // 底图走 Rust 的地形切片：报告每次都换随机世界种子与切片坐标，要现算几秒，期间在画布上提示
  reportBackdropLoading.value = true;
  const backdrop = await commands.settings
    .terrainBg("report")
    .then((url) => loadCanvasImage(url))
    .catch(() => null)
    .finally(() => {
      reportBackdropLoading.value = false;
    });
  const [launcher, avatar, world] = await Promise.all([
    commands.stats.launcherIcon().then(loadCanvasImage).catch(() => null),
    loadCanvasImage(reportAvatarUrl.value),
    loadWorldTextures(base, version),
  ]);

  const podium = (
    await Promise.all(PODIUM_BLOCK_IDS.map((id) => loadIsoBlockTextures(id, base, version)))
  ).filter((faces): faces is BlockTextures => faces !== null);
  // 三张小卡各配一块固定方块；预渲染图优先，缺了再退回现拼的等距立方体
  const cardDecor = await Promise.all(
    CARD_BLOCK_IDS.map((id) => loadIsoBlockTextures(id, base, version)),
  );
  const cardArt = await Promise.all(
    CARD_BLOCK_IDS.map((id) => loadCanvasImage(base ? base + "/block/" + id : "")),
  );
  // 装饰方块：从全部 1×1 方块里抽一批，只取预渲染的 3D 图（现拼的等距立方体偏扁）
  const decorArt = await Promise.all(
    (await pickDecorIds()).map((id) => loadCanvasImage(base ? base + "/block/" + id : "")),
  );
  reportImages.value = {
    launcher,
    avatar,
    // 已经拉到的榜单实例图标留着，换年份时不用重拉同一张
    instances: reportImages.value.instances ?? {},
    world,
    backdrop,
    decor: [],
    podium,
    decorArt,
    cardDecor,
    cardArt,
  };
  paintReport();
}

/** 挑落点并把报告写成 PNG */
async function exportReport() {
  const canvas = reportCanvas.value;
  if (!canvas || reportSaving.value) return;
  reportSaving.value = true;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({
      title: t("winStats.reportExport"),
      defaultPath: reportFileName.value,
      filters: [{ name: "PNG", extensions: ["png"] }],
    });
    if (!path) return;
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
    if (!blob) throw new Error("canvas.toBlob failed");
    const url = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result ?? ""));
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(blob);
    });
    await commands.stats.saveReport(path, url.slice(url.indexOf(",") + 1));
    showToast(t("winStats.reportExported"));
  } catch (error) {
    showError(tErr(error));
  } finally {
    reportSaving.value = false;
  }
}

// 进入子窗口：先把版面画出来，图标与头像到了再补画；数据刷新时也跟着重画
watch(reportOpen, async (open) => {
  if (!open) return;
  await nextTick();
  paintReport();
  // 图拉不到就按缺图出报（函数内部对单张图已是这个口径），别让它变成未处理的 rejection
  void loadReportImages().catch(() => undefined);
});
watch([reportModel, reportImages], () => {
  if (reportOpen.value) paintReport();
});
// 榜单变了（报告数据刚到 / 换年份 / 换实例）就补拉这一批实例的真实图标；
// 与底图、方块贴图的加载解耦，谁先回来都不会漏图
watch(
  () => (reportOpen.value ? reportModel.value.topInstances.map((row) => row.uuid).join("\u0000") : ""),
  (key) => {
    if (key) void loadReportInstanceImages();
  },
);
// 海报有亮 / 暗两套：主题一换就重画，不必等下次打开报告
watch(theme, () => {
  if (reportOpen.value) paintReport();
});

/** Esc 退出报告子窗口，与其它窗口的子窗口一致（§16.9） */
function onReportKeydown(event: KeyboardEvent) {
  if (event.key === "Escape" && reportOpen.value) {
    event.preventDefault();
    reportOpen.value = false;
  }
}

/** 保存框里的默认文件名：报告 + 范围 + 年份，去掉路径里不能用的字符 */
const reportFileName = computed(() => {
  const scope = selectedInstance.value?.name ?? t("winStats.allInstances");
  const span = reportYear.value === "all" ? t("winStats.rangeAll") : String(reportYear.value);
  return (t("winStats.report") + "-" + scope + "-" + span + ".png").replace(
    /[\\/:*?"<>|]/g,
    "_",
  );
});

// ---------------- 报告前置：方块贴图必须先渲染 ----------------
//
// 报告里的实例图标是按方块贴图现场渲染的，贴图没有就出不来立体方块，
// 所以进报告前先查渲染状态：没渲染过就先渲染，渲染完自动进报告，不给"跳过"。

/** 方块贴图渲染状态；null 表示还没查到 */
const blockStatus = ref<BlockStatusDto | null>(null);
/** 报告前的这道门：空串不显示，ask 未渲染，running 渲染中 */
const blockGate = ref<"" | "ask" | "running">("");
/** 已发出渲染请求、还没收到第一条状态：防连点 */
const blockStarting = ref(false);
/** 渲染完成就接着打开报告；取消时清掉 */
let openAfterRender = false;

/** 渲染前置阶段（拉清单 / 下载核心），进度还是 0 / 0 */
const blockPreparing = computed(
  () => blockGate.value === "running" && (blockStatus.value?.now ?? 0) === 0,
);

/** 渲染进度百分比 */
const blockPercent = computed(() => {
  const total = blockStatus.value?.total ?? 0;
  return total > 0 ? Math.min(100, ((blockStatus.value?.now ?? 0) / total) * 100) : 0;
});

/**
 * 渲染状态事件
 *
 * - `status`: 最新快照
 */
function onBlockStatus(status: BlockStatusDto) {
  blockStatus.value = status;
  if (status.running) {
    if (blockGate.value) blockGate.value = "running";
    return;
  }
  // 跑完且已渲染：接着把报告打开
  if (status.rendered && openAfterRender) {
    openAfterRender = false;
    blockGate.value = "";
    reportOpen.value = true;
    return;
  }
  // 失败或取消：留在门里，失败时弹窗里给重试
  if (blockGate.value === "running") blockGate.value = "ask";
}

/** 点报告按钮：贴图没渲染过就先渲染，渲染完再进报告 */
async function requestReport() {
  blockStatus.value = await getBlockStatus().catch(() => null);
  if (blockStatus.value?.rendered) {
    reportOpen.value = true;
    return;
  }
  openAfterRender = true;
  blockGate.value = blockStatus.value?.running ? "running" : "ask";
}

/** 开始渲染方块贴图 */
async function startBlockRender() {
  if (blockStarting.value) return;
  blockStarting.value = true;
  try {
    blockGate.value = "running";
    await blockRenderStart(false);
  } catch (e) {
    showError(tErr(e));
    blockGate.value = "ask";
  } finally {
    blockStarting.value = false;
  }
}

/** 退出这道门；渲染中退出就把渲染一并取消 */
async function leaveBlockGate() {
  openAfterRender = false;
  const running = blockGate.value === "running";
  blockGate.value = "";
  if (running) await blockRenderCancel().catch(() => false);
}

/** 渲染状态事件的注销函数 */
let unlistenBlockStatus: (() => void) | null = null;
/** 组件已卸载：订阅晚于卸载时立刻退订，别把监听留到窗口关闭之后 */
let blockDisposed = false;

onMounted(async () => {
  const off = await onBlockRender(onBlockStatus);
  if (blockDisposed) off();
  else unlistenBlockStatus = off;
});

onBeforeUnmount(() => {
  blockDisposed = true;
  unlistenBlockStatus?.();
  unlistenBlockStatus = null;
});

</script>

<template>
  <WindowFrame ref="frame" class="stats-frame"
    :title="reportOpen ? t('winStats.report') : t('features.stats')"
    :back="reportOpen ? t('winCommon.back') : undefined" body-gutter
    @back="reportOpen = false" @close="$emit('close')">
    <!-- 全局汇总 / 单实例只在标题栏切：一颗图标键，点一下换过去、再点一下换回来。
         图标画的是"切过去之后"那一边：单层薄片去单实例，三层叠放去全局；
         当前在哪一边看下面的内容（摘要卡 / 表格），停在单实例时这颗键另有点亮 -->
    <template v-if="!reportOpen" #head-right>
      <BaseButton size="sm" variant="ghost" class="icon-btn-head stats-view-btn"
        :class="{ 'is-on': view === 'instance' }"
        v-tip="view === 'global' ? t('winStats.toInstance') : t('winStats.toGlobal')"
        :aria-label="view === 'global' ? t('winStats.toInstance') : t('winStats.toGlobal')" @click="toggleView">
        <GlyphIcon :name="view === 'global' ? 'layer' : 'layers'" :size="15" />
      </BaseButton>
      <!-- 游玩报告：只在 12 月露出来的年终入口，先出预览，确认后再导出 PNG -->
      <BaseButton v-if="reportEntryVisible" size="sm" variant="ghost" class="icon-btn-head"
        v-tip="t('winStats.report')" :aria-label="t('winStats.report')" @click="requestReport">
        <GlyphIcon name="report" :size="15" />
      </BaseButton>
    </template>

    <!-- 整页一列：摘要 → 图表 → 表格。这一层撑满内容区，多出来的高度由图表区吃掉 -->
    <div v-if="!reportOpen" class="stats-body flex min-h-full flex-col">
      <div v-if="view === 'global'" class="summary mb-4 flex flex-wrap gap-3.5">
        <div class="summary-card flex min-w-[120px] flex-1 flex-col items-center gap-1.5 rounded-panel border border-border bg-card p-4">
          <span class="summary-num text-display font-extrabold tabular-nums text-accent transition-colors duration-[0.12s]">{{ currentCount }}</span>
          <span class="summary-label text-meta text-dim">{{ t("winStats.instances") }}</span>
        </div>
        <div class="summary-card flex min-w-[120px] flex-1 flex-col items-center gap-1.5 rounded-panel border border-border bg-card p-4">
          <span class="summary-num text-display font-extrabold tabular-nums text-accent transition-colors duration-[0.12s]">{{ deletedCount }}</span>
          <span class="summary-label text-meta text-dim">{{ t("winStats.deletedInstances") }}</span>
        </div>
        <div class="summary-card flex min-w-[120px] flex-1 flex-col items-center gap-1.5 rounded-panel border border-border bg-card p-4">
          <span class="summary-num text-display font-extrabold tabular-nums text-accent transition-colors duration-[0.12s]">{{ data?.launchCount ?? 0 }}</span>
          <span class="summary-label text-meta text-dim">{{ t("winStats.totalLaunch") }}</span>
        </div>
        <div class="summary-card flex min-w-[120px] flex-1 flex-col items-center gap-1.5 rounded-panel border border-border bg-card p-4">
          <span class="summary-num text-display font-extrabold tabular-nums text-accent transition-colors duration-[0.12s]" :class="{ danger: (data?.launchErrorCount ?? 0) > 0 }">{{
            data?.launchErrorCount ?? 0 }}</span>
          <span class="summary-label text-meta text-dim">{{ t("winStats.totalFailed") }}</span>
        </div>
        <div class="summary-card flex min-w-[120px] flex-1 flex-col items-center gap-1.5 rounded-panel border border-border bg-card p-4">
          <span class="summary-num text-display font-extrabold tabular-nums text-accent transition-colors duration-[0.12s]">{{ totalPlay }}</span>
          <span class="summary-label text-meta text-dim">{{ t("winStats.totalPlay") }}</span>
        </div>
      </div>

      <!-- 游玩时间图：工具条里选实例与时间段，图表跟着两者变 -->
      <section class="play-panel relative flex flex-1 flex-col rounded-panel border border-border bg-card p-4">
        <!-- 工具条固定两行：第一行标题 + 实例 + 时间区间，第二行三个区间统计。
             标题与两个控件组各占自己的格子，谁都不按内容去挤别人，换实例时版式不动 -->
        <div class="play-bar flex flex-col gap-3 pb-3">
          <div class="play-top flex flex-wrap items-center gap-3">
            <h2 class="play-title m-0 flex-none text-heading font-bold text-fg">{{ t("winStats.playTitle") }}</h2>
            <InstanceSelect v-if="view === 'instance'" class="inst-picker min-w-[120px] flex-[1_1_auto]" :instances="instanceOptions" :model-value="selectedUuid"
              :empty-label="t('winStats.allInstances')" :menu-min-width="240"
              @update:model-value="pickInstance" />
            <div class="range-controls flex flex-none flex-wrap items-center gap-2">
              <label class="range-custom flex cursor-pointer items-center gap-1.5 whitespace-nowrap text-body text-fg select-none">
                <BaseSwitch :model-value="customRange" @update:model-value="setCustomRange" />
                <span>{{ t("winStats.customRange") }}</span>
              </label>
              <SegmentedTabs v-if="!customRange" v-model="range" :options="rangeOptions" />
            </div>
            <!-- 自定义时间段：日期框跟在开关后面，缩窄后与第一行同排；窄窗才整组换行。
                 这里不加进出场过渡：关掉开关时日期行要在原位多留 180ms，
                 同排的分段控件会同时出现，窄窗里会闪一下换行 -->
            <div v-if="customRange" class="range-row flex flex-none items-center gap-2">
              <BaseDatePicker v-model="fromDate" class="range-date w-[120px]" :min="minDate" :max="toDate || maxDate || todayDate"
                :aria-label="t('winStats.dateFrom')" />
              <span class="range-sep text-dim">–</span>
              <BaseDatePicker v-model="toDate" class="range-date w-[120px]" :min="fromDate || minDate" :max="maxDate || todayDate"
                :aria-label="t('winStats.dateTo')" />
            </div>
            <!-- 形态切换：单日固定饼图，不给切。只画图标，文案进提示与读屏名 -->
            <SegmentedTabs v-if="!isSingleDay" v-model="chartMode" class="chart-mode ml-auto" :options="chartModeOptions"
              icon-only />
          </div>

          <div class="play-stats flex items-end gap-6">
            <div class="play-stat flex flex-col gap-0.5">
              <span class="play-num text-display font-extrabold tabular-nums text-fg">{{ hoursShort(playtime?.totalSeconds ?? 0) }}</span>
              <span class="play-cap text-meta text-dim">{{ t("winStats.rangePlay") }}</span>
            </div>
            <div class="play-stat flex flex-col gap-0.5">
              <span class="play-num text-display font-extrabold tabular-nums text-fg">{{ playtime?.activeDays ?? 0 }}</span>
              <span class="play-cap text-meta text-dim">{{ t("winStats.activeDays") }}</span>
            </div>
            <div class="play-stat flex flex-col gap-0.5">
              <span class="play-num text-display font-extrabold tabular-nums text-fg">{{ hoursShort((playtime?.totalSeconds ?? 0) / Math.max(1, dayCount)) }}</span>
              <span class="play-cap text-meta text-dim">{{ t("winStats.dailyAverage") }}</span>
            </div>
            <!-- 累计口径贴在统计行右端：选中实例时是该实例的累计，全部实例时是全局合计 -->
            <p v-if="data" class="play-total m-0 mb-px ml-auto overflow-hidden text-ellipsis whitespace-nowrap text-meta text-dim" :title="playSub">{{ playSub }}</p>
          </div>
        </div>

        <!-- 图表区：只选一天时换成饼图看实例占比，多天时是柱状图。
             零记录与还没读到时各给一句说明，不留空框。
             这一层 flex-1：窗口拉高时多出来的高度落在这里，柱子与骨架跟着长 -->
        <div class="chart-area flex min-h-[var(--chart-h)] flex-1 flex-col">
          <div v-if="showPie && dayRows.length > 0" class="day-share flex flex-1 flex-col justify-center gap-3.5">
            <div :key="chartKey" class="ring-row flex justify-around gap-4 py-1">
              <DaySharePie :items="dayRows.map((r) => ({ uuid: r.uuid, name: r.name, value: r.seconds }))"
                :title="t('winStats.colHours')" kind="hours" />
              <DaySharePie :items="dayRows.map((r) => ({ uuid: r.uuid, name: r.name, value: r.count }))"
                :title="t('winStats.colCount')" kind="count" />
              <DaySharePie :items="dayRows.map((r) => ({ uuid: r.uuid, name: r.name, value: r.failed }))"
                :title="t('winStats.colFailed')" kind="count" />
            </div>
            <!-- 三个环共用一份图例：同一实例在三个环里是同一个颜色，图例列也对齐 -->
            <div class="day-legend flex flex-col gap-1.5">
              <div class="legend-head grid grid-cols-[minmax(0,1fr)_92px_72px_72px] items-center gap-2 text-meta tabular-nums text-dim">
                <span>{{ t("winStats.colInstance") }}</span>
                <span>{{ t("winStats.colHours") }}</span>
                <span>{{ t("winStats.colCount") }}</span>
                <span>{{ t("winStats.colFailed") }}</span>
              </div>
              <div v-for="(row, index) in dayRows" :key="row.uuid" class="legend-item grid grid-cols-[minmax(0,1fr)_92px_72px_72px] items-center gap-2 text-body tabular-nums"
                :style="{ animationDelay: Math.min(index * 12, 180) + 'ms' }">
                <span class="legend-name flex min-w-0 items-center gap-2">
                  <span class="legend-dot h-2.5 w-2.5 shrink-0 rounded-full" :style="{ background: instanceColor(row.uuid) }"></span>
                  <span class="legend-text min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" :title="row.name">{{ row.name }}</span>
                </span>
                <span>{{ hoursOf(row.seconds) }}</span>
                <span>{{ timesOf(row.count) }}</span>
                <span :class="{ danger: row.failed > 0 }">{{ timesOf(row.failed) }}</span>
              </div>
            </div>
          </div>
          <div v-else-if="playtime && playtime.totalSeconds > 0" class="chart flex flex-1 gap-2">
            <div class="chart-y flex w-10 flex-col items-end justify-between whitespace-nowrap text-caption text-dim">
              <span>{{ axisTop }}</span>
              <span>{{ axisMid }}</span>
              <span>{{ axisBottom }}</span>
            </div>
            <div class="chart-main flex min-w-0 flex-1 flex-col overflow-hidden">
              <div class="chart-body relative min-h-0 flex-1">
                <!-- 网格只画顶（纵轴顶格）与中线两根：底部那根跟柱子的基线、
                     「那天没玩」那条 2px 基线正好落在同一行，不再画 -->
                <div class="chart-lines pointer-events-none absolute inset-0" aria-hidden="true">
                  <span class="absolute inset-x-0 top-0"></span>
                  <span class="absolute inset-x-0 top-1/2"></span>
                </div>
                <div :key="chartKey" class="chart-bars absolute inset-0 grid items-end" :style="{ gridTemplateColumns: chartColumns, gap: chartGap }">
                  <div v-for="(bar, index) in chartBars" :key="bar.from" class="chart-slot flex h-full items-end justify-center">
                    <div class="chart-bar relative w-full max-w-[34px] overflow-hidden rounded-t-[3px] bg-accent" :class="{ empty: bar.seconds === 0 }" :style="{
                      height: bar.seconds > 0 ? barHeight(bar.seconds) : undefined,
                      animationDelay: Math.min(index * 6, 360) + 'ms',
                    }" v-tip="barTip(bar)" @dblclick="pickRange(bar.from, bar.to)">
                      <span v-if="bar.failed > 0" class="chart-bar-fail absolute bottom-0 left-0 right-0 bg-red" :style="{ height: failHeight(bar) }"></span>
                    </div>
                  </div>
                </div>
              </div>
              <div class="chart-x mt-1.5 grid shrink-0" :style="{ gridTemplateColumns: chartColumns, gap: chartGap }">
                <span v-for="(bar, index) in chartBars" :key="bar.from" class="relative h-[15px]">
                  <i v-if="showXLabel(index)"
                    class="absolute left-1/2 -translate-x-1/2 whitespace-nowrap text-caption not-italic text-dim">{{ xLabel(bar.from) }}</i>
                </span>
              </div>
            </div>
          </div>
          <!-- 加载中：按当前形态给一份骨架，形状与真图一致，数据到了原地换成真图，版式不跳 -->
          <div v-else-if="!playtimeLoaded && showPie" class="day-share-sk" role="status"
            :aria-label="t('winStats.loading')">
            <div class="ring-row">
              <span v-for="i in 3" :key="i" class="sk sk-ring"></span>
            </div>
            <div class="sk-legend">
              <span v-for="(width, i) in SKELETON_LEGEND" :key="i" class="sk sk-line"
                :style="{ width: width + '%' }"></span>
            </div>
          </div>
          <div v-else-if="!playtimeLoaded" class="chart flex flex-1" role="status" :aria-label="t('winStats.loading')">
            <div class="chart-y flex w-10 flex-col items-end justify-between whitespace-nowrap text-caption text-dim">
              <span v-for="i in 3" :key="i" class="sk sk-tick block h-2.5 w-[22px] rounded-ctl"></span>
            </div>
            <div class="chart-main flex min-w-0 flex-1 flex-col overflow-hidden">
              <div class="sk-bars grid min-h-0 flex-1 grid-cols-12 items-end gap-0.5">
                <span v-for="(height, i) in SKELETON_BARS" :key="i" class="sk sk-bar w-full max-w-[34px] justify-self-center rounded-t-[3px]"
                  :style="{ height: height + '%' }"></span>
              </div>
              <div class="sk-x mt-1.5 flex h-[15px] shrink-0 justify-between">
                <span v-for="i in 6" :key="i" class="sk sk-tick block h-2.5 w-[22px] rounded-ctl"></span>
              </div>
            </div>
          </div>
          <div v-else class="chart-empty flex min-h-[var(--chart-h)] flex-1 items-center justify-center rounded-card border border-dashed border-border text-body text-dim">{{ t("winStats.chartEmpty") }}</div>
        </div>
      </section>

      <!-- 版本统计：游戏版本 / 加载器（含版本）两栏，口径是全部实例的累计值。
           列表一页十行；「未知」是没记录的实例，固定钉在栏底，不占那十行、也不参与翻页 -->
      <section v-if="view === 'global'"
        class="mt-4 grid gap-x-6 gap-y-4 rounded-panel border border-border bg-card p-4 md:grid-cols-2">
        <div v-for="group in distGroups" :key="group.key" class="flex min-w-0 flex-col gap-1.5">
          <h3 class="m-0 flex items-baseline gap-2 text-title font-semibold text-fg">
            {{ group.title }}
            <span class="text-meta font-normal text-dim">{{ distTotal(group) }}</span>
          </h3>
          <ul v-if="group.rows.length" class="flex list-none flex-col gap-1">
            <li v-for="row in distPageRows(group)" :key="row.key" class="flex items-center gap-3 text-body">
              <span class="min-w-0 flex-1 overflow-hidden text-ellipsis whitespace-nowrap" :title="row.label">{{
                row.label }}</span>
              <span class="shrink-0 tabular-nums">{{ hoursShort(row.seconds) }}</span>
              <span class="w-[52px] shrink-0 text-right tabular-nums text-dim">{{ timesOf(row.count) }}</span>
            </li>
          </ul>
          <!-- 超过一页才画分页条 -->
          <div v-if="distPages(group) > 1" class="flex items-center justify-center gap-2">
            <button type="button" class="page-btn" :disabled="distPageOf(group) <= 1" @click="turnDistPage(group, -1)">
              {{ t("winStats.prevPage") }}
            </button>
            <span class="page-num">{{ distPageOf(group) }} / {{ distPages(group) }}</span>
            <button type="button" class="page-btn" :disabled="distPageOf(group) >= distPages(group)"
              @click="turnDistPage(group, 1)">
              {{ t("winStats.nextPage") }}
            </button>
          </div>
          <!-- 未知固定在最下面：不占列表那十行，也不跟着翻页 -->
          <div v-if="group.unknown" class="flex items-center gap-3 border-t border-border pt-1.5 text-body text-dim">
            <span class="min-w-0 flex-1 overflow-hidden text-ellipsis whitespace-nowrap">{{ group.unknown.label }}</span>
            <span class="shrink-0 tabular-nums">{{ hoursShort(group.unknown.seconds) }}</span>
            <span class="w-[52px] shrink-0 text-right tabular-nums">{{ timesOf(group.unknown.count) }}</span>
          </div>
          <p v-if="!group.rows.length && !group.unknown" class="m-0 text-meta text-dim">{{ t("winStats.noData") }}</p>
        </div>
      </section>

      <!-- 实例汇总：行虚拟化，几百个实例也只渲染视口附近那几行。
           滚动容器是 WindowFrame 的内容区（整页滚动不变），上下留白撑住总高度 -->
      <div v-if="view === 'instance'" class="stats-table mt-4 overflow-hidden rounded-panel border border-border bg-card" role="table">
        <div class="stats-head grid h-10 grid-cols-[minmax(0,1fr)_88px_64px_104px_132px] items-center gap-4 border-b border-border bg-side px-4 text-meta font-semibold text-dim" role="row">
          <span role="columnheader" :aria-sort="ariaSort('name')">
            <button type="button" class="sort-btn inline-flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 text-left text-inherit transition-colors duration-[0.12s] hover:text-fg [font:inherit]" @click="toggleSort('name')">
              {{ t("winStats.colInstance") }}
              <span v-if="sortKey === 'name'" class="sort-arrow inline-block w-2.5 text-caption text-accent">{{ sortDesc ? "▼" : "▲" }}</span>
            </button>
          </span>
          <span role="columnheader" :aria-sort="ariaSort('count')">
            <button type="button" class="sort-btn inline-flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 text-left text-inherit transition-colors duration-[0.12s] hover:text-fg [font:inherit]" @click="toggleSort('count')">
              {{ t("winStats.colCount") }}
              <span v-if="sortKey === 'count'" class="sort-arrow inline-block w-2.5 text-caption text-accent">{{ sortDesc ? "▼" : "▲" }}</span>
            </button>
          </span>
          <span role="columnheader" :aria-sort="ariaSort('failed')">
            <button type="button" class="sort-btn inline-flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 text-left text-inherit transition-colors duration-[0.12s] hover:text-fg [font:inherit]" @click="toggleSort('failed')">
              {{ t("winStats.colFailed") }}
              <span v-if="sortKey === 'failed'" class="sort-arrow inline-block w-2.5 text-caption text-accent">{{ sortDesc ? "▼" : "▲" }}</span>
            </button>
          </span>
          <span role="columnheader" :aria-sort="ariaSort('seconds')">
            <button type="button" class="sort-btn inline-flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 text-left text-inherit transition-colors duration-[0.12s] hover:text-fg [font:inherit]" @click="toggleSort('seconds')">
              {{ t("winStats.colHours") }}
              <span v-if="sortKey === 'seconds'" class="sort-arrow inline-block w-2.5 text-caption text-accent">{{ sortDesc ? "▼" : "▲" }}</span>
            </button>
          </span>
          <span role="columnheader" :aria-sort="ariaSort('last')">
            <button type="button" class="sort-btn inline-flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 text-left text-inherit transition-colors duration-[0.12s] hover:text-fg [font:inherit]" @click="toggleSort('last')">
              {{ t("winStats.colLast") }}
              <span v-if="sortKey === 'last'" class="sort-arrow inline-block w-2.5 text-caption text-accent">{{ sortDesc ? "▼" : "▲" }}</span>
            </button>
          </span>
        </div>
        <div v-if="!data || data.instances.length === 0" class="empty-cell p-6 text-center text-body text-dim">{{ t("winStats.noData") }}</div>
        <div v-else ref="rowsEl" class="stats-rows"
          :style="{ paddingTop: padTop + 'px', paddingBottom: padBottom + 'px' }">
          <div v-for="inst in visibleInstances" :key="inst.uuid"
            class="stats-row grid h-12 grid-cols-[minmax(0,1fr)_88px_64px_104px_132px] items-center gap-4 px-4 text-body tabular-nums shadow-[inset_0_-1px_0_var(--border)]"
            :class="{ 'row-active': inst.uuid === selectedUuid }" role="row" @click="pickInstance(inst.uuid)">
            <div class="cell-inst inst-cell flex min-w-0 items-center gap-2.5 font-semibold" role="cell">
              <InstanceIcon :name="inst.name" :uuid="inst.uuid" :size="30" :running="inst.running" />
              <span class="inst-name overflow-hidden text-ellipsis whitespace-nowrap">{{ inst.name }}</span>
              <span v-if="inst.deleted" class="deleted-tag shrink-0 whitespace-nowrap rounded-pill border border-border px-1.5 py-0.5 text-caption font-semibold text-dim">{{ t("winStats.deleted") }}</span>
              <span v-else-if="inst.running" class="running-tag shrink-0 whitespace-nowrap rounded-pill border border-accent px-1.5 py-0.5 text-caption font-semibold text-accent">{{ t("winStats.running") }}</span>
            </div>
            <span role="cell">{{ inst.count }}</span>
            <span :class="{ danger: inst.failed > 0 }" role="cell">{{ inst.failed }}</span>
            <span role="cell">{{ hoursOf(inst.seconds) }}</span>
            <span role="cell">{{ fmtTime(inst.last) }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- 年度报告子窗口（§16.9）：整块替换内容区，返回键在标题栏；年份与导出在页头一行 -->
    <div v-if="reportOpen" class="report-page flex min-h-full flex-col gap-4">
      <div class="flex flex-wrap items-center gap-3">
        <SegmentedTabs :model-value="String(reportYear)" :options="reportYearOptions"
          @update:model-value="onPickReportYear" />
        <BaseButton variant="primary" class="ml-auto" :loading="reportSaving" @click="exportReport">
          {{ t("winStats.reportExport") }}
        </BaseButton>
      </div>
      <div class="report-canvas-wrap">
        <canvas ref="reportCanvas" class="report-canvas"></canvas>
        <div v-if="reportBackdropLoading" class="report-backdrop-hint" role="status">
          <span class="report-spinner" aria-hidden="true"></span>
          {{ t("winStats.reportBackdropLoading") }}
        </div>
      </div>
    </div>

    <!-- 报告强制要求方块贴图：没渲染过就先渲染，渲染完自动进报告 -->
    <BaseModal v-if="blockGate" :title="t('winStats.reportBlocksTitle')"
      :closable="blockGate !== 'running'" @close="leaveBlockGate">
      <p class="modal-text">{{ t("winStats.reportBlocksNeed") }}</p>
      <template v-if="blockGate === 'running'">
        <p class="modal-text">
          {{ blockStatus?.text || (blockPreparing ? t("blocks.downloadingCore") : t("blocks.rendering")) }}
        </p>
        <div class="progress-track" role="progressbar">
          <div class="progress-fill" :class="{ 'is-roll': blockPreparing }"
            :style="blockPreparing ? undefined : { width: blockPercent + '%' }"></div>
        </div>
      </template>
      <p v-else-if="blockStatus?.error" class="modal-text">{{ blockStatus.error }}</p>
      <div class="modal-actions">
        <BaseButton @click="leaveBlockGate">
          {{ blockGate === "running" ? t("blocks.cancelRender") : t("blocks.cancel") }}
        </BaseButton>
        <BaseButton v-if="blockGate === 'ask'" variant="primary" @click="startBlockRender">
          {{ blockStatus?.error ? t("blocks.retry") : t("blocks.renderNow") }}
        </BaseButton>
      </div>
    </BaseModal>

  </WindowFrame>
</template>

<style scoped>
/* 排版 / 间距 / 字号 / 颜色都在模板的工具类上；这里只留动画、状态与伪类 ——
   关键帧名会被 scoped 重写，工具类里引用不到，所以动效整条留在 CSS */
.play-panel {
  /* 图表区高度：纵轴、柱状区、空状态与骨架四处共用，改一处四处一起变 */
  --chart-h: 150px;
}

/* 报告预览：竖版海报按宽度缩放居中，导出读的是画布本身，不受这里影响 */
.report-page {
  align-items: center;
}

/* 画布占位：右下角的生成提示要压在它上面，所以这里当定位基准 */
.report-canvas-wrap {
  position: relative;
  display: flex;
  justify-content: center;
  width: 100%;
}

/* 底图生成中的提示：浮在海报顶部，不挡住导出按钮 */
.report-backdrop-hint {
  position: absolute;
  top: 14px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 12px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--bg-modal);
  color: var(--text-dim);
  font-size: 12.5px;
  pointer-events: none;
}

.report-spinner {
  width: 12px;
  height: 12px;
  border: 2px solid var(--accent-soft);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: report-spin 0.9s linear infinite;
}

@keyframes report-spin {
  to {
    transform: rotate(360deg);
  }
}

.report-canvas {
  display: block;
  width: 100%;
  max-width: 620px;
  height: auto;
  border: 1px solid var(--border);
  border-radius: 12px;
}

/* 报告前置弹窗里的渲染进度：与其它窗口同一条 8px 口径 */
.progress-track {
  height: 8px;
  margin: 6px 0;
  border-radius: 999px;
  background: var(--bg-hover);
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
  transition: width 0.15s var(--ease-out);
}

/* 有失败时把这一个数字标红 */
.summary-num.danger {
  color: var(--red);
}

/* 标题栏的全局 / 单实例切换键：停在单实例时点亮，一眼看出当前不是全局口径。
   底色比幽灵键的悬停底更重，所以悬停要另给一条，不然按下去像没反应 */
.stats-view-btn.is-on {
  color: var(--accent);
  background: var(--accent-soft);
}

.stats-view-btn.is-on:hover {
  background: color-mix(in srgb, var(--accent) 22%, transparent);
}

/* 纵轴三格要跟柱状区对齐：底部让出横轴标签那一行（15px 高 + 6px 间距），
   不让「0h」落到日期标签下面。柱状区与骨架都是 flex-1，所以这里只补这一条 */
.chart-y {
  padding-bottom: 21px;
}

/* 网格虚线只有顶边那 1px：项目没引 Tailwind 的 preflight，只写 border-t 工具类的话
   另外三条边还是默认的 3px 虚线，会在这根细线下面再叠一根粗虚线（看着像两条叠在一起） */
.chart-lines > span {
  border-top: 1px dashed var(--border);
}

/* 刻度要对准落脚点：虚线在柱状区的顶 / 中线，基线是柱子的底边。标签按"行盒"排，
   首尾两个各要挪半行，文字中线才压得上，不然「10h」低半行、「0h」高半行，看着像线画歪了 */
.chart-y > span:first-child {
  transform: translateY(-50%);
}

.chart-y > span:last-child {
  transform: translateY(50%);
}

/* 单实例视图里点哪一行就切到哪个实例：整行可点，选中行给一层强调底 */
.stats-row {
  cursor: pointer;
  transition: background-color 0.12s var(--ease-out);
}

.stats-row:hover {
  background-color: var(--bg-hover);
}

.stats-row.row-active {
  background-color: var(--accent-soft);
}

/* 柱子只留动画与过渡：几何与底色在模板的工具类上，.empty 态要盖过它们所以留着 */
.chart-bar {
  transform-origin: bottom center;
  animation: stats-bar-rise 0.3s var(--ease-out) backwards;
  transition: height 0.3s var(--ease-out), background-color 0.12s;
}

/* 双击柱子能钻到那一天，给个手型 */
.chart-bar:not(.empty) {
  cursor: pointer;
}

.chart-bar:not(.empty):hover {
  background: var(--accent-hover);
}

/* 没记录的那天留一条基线 */
.chart-bar.empty {
  height: 2px;
  background: var(--border);
  border-radius: 1px;
}

/* 首尾日期标签贴边：居中会让第一个字探出左边、最后一个被右边界裁掉。
   取消居中的位移要写 translate —— Tailwind v4 的 -translate-x-1/2 走的是 translate 属性，
   只写 transform: none 取消不掉，标签会整体左移半个宽度，最左边那个被 overflow 裁成半截（"23"） */
.chart-x span:first-child i {
  left: 0;
  translate: none;
}

.chart-x span:last-child i {
  left: auto;
  right: 0;
  translate: none;
}

/* 三个环错开淡入：同一实例在三个环里颜色一样，一起出现会糊成一片 */
.ring-row > * {
  animation: stats-ring-in 0.3s var(--ease-out) backwards;
}

.ring-row > *:nth-child(2) {
  animation-delay: 60ms;
}

.ring-row > *:nth-child(3) {
  animation-delay: 120ms;
}

/* 图例末三列右对齐，跟着表头一起 */
.legend-head > span:not(:first-child),
.legend-item > span:not(:first-child) {
  text-align: right;
}

.legend-item {
  animation: stats-fade-in 0.18s var(--ease-out) backwards;
}

.legend-item .danger {
  color: var(--red);
}

/* 环骨架：先落位，再开始呼吸；动画属性会被 .ring-row > * 覆盖，所以整条留在这里 */
.sk-ring {
  display: block;
  width: 96px;
  height: 96px;
  border-radius: 50%;
  background: transparent;
  border: 16px solid var(--bg-hover);
  animation:
    stats-ring-in 0.3s var(--ease-out) backwards,
    sk-pulse 1.2s ease-in-out 0.3s infinite;
}

/* ---------- 动效关键帧 ---------- */

/* 柱子从底部长出来 */
@keyframes stats-bar-rise {
  from {
    transform: scaleY(0);
    opacity: 0.4;
  }

  to {
    transform: scaleY(1);
    opacity: 1;
  }
}

/* 环与图例的淡入 */
@keyframes stats-ring-in {
  from {
    opacity: 0;
    transform: scale(0.92);
  }

  to {
    opacity: 1;
    transform: scale(1);
  }
}

@keyframes stats-fade-in {
  from {
    opacity: 0;
  }

  to {
    opacity: 1;
  }
}
</style>
