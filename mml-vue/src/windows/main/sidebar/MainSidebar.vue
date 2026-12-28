<script setup lang="ts">
// 主窗口侧栏：搜索 / 分组列表（拖拽排序）
// 状态与交互全部通过 props / emits 与 MainWindow 联通；分组 / 列表的切换入口在设置窗口「界面 → 主窗口」
//
// 实例列表走虚拟滚动（components/ui/VirtualList）：实例上百时只渲染视口附近那几行。
// 行高按行种钉死（分组标题 / 添加 / 实例各一档，见 ROW_H_*），窗口与滚动条长度都按常量算。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import DragGhost from "../../../components/ui/DragGhost.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import HighlightText from "../../../components/ui/HighlightText.vue";
import VirtualList from "../../../components/ui/VirtualList.vue";
import InstanceIcon from "../../../components/InstanceIcon.vue";
import { animations } from "../../../lib/appearance";
import { preloadInstanceIcons } from "../../../lib/instanceIconCache";
import { t } from "../../../lib/i18n";
import type { InstanceInfoDto } from "../../../lib/bindings";
import type { DragCandidate, GroupView } from "../types";

const props = defineProps<{
  /** 搜索框当前文本，受控 */
  searchText: string;
  /** 全部分组，含空分组；用来区分"一个实例都没有"与"搜索没结果"两种空态 */
  groups: GroupView[];
  /** 过滤后的分组，分组列表实际渲染的就是它 */
  filteredGroups: GroupView[];
  /** 是否正在搜索；搜索时分组默认全部展开，但允许在本次搜索里手动再收起 */
  searching: boolean;
  /** 当前选中实例 */
  selected: InstanceInfoDto | null;
  /** 是否处于多选模式 */
  multiSelect: boolean;
  /** 多选模式下已勾选的实例 uuid */
  selectedIds: Set<string>;
  /** 本次拖拽的候选；null 表示没在拖 */
  dragActive: DragCandidate | null;
  /** 正在拖的实例 uuid；那一行不渲染，位置交给插入占位 */
  draggingUuid: string | null;
  /** 跟手浮起副本（被抓住的实例 / 分组 + 指针位置）；null 表示没在拖 */
  ghost: { item: DragCandidate; x: number; y: number } | null;
  /** 分组是否收起 */
  isCollapsed: (id: string) => boolean;
  /** 实例行或分组标题按下，交给父组件起拖拽 */
  onDragPointerDown: (e: PointerEvent, cand: DragCandidate) => void;
  /** 点击实例行 */
  onInstClick: (inst: InstanceInfoDto, event?: MouseEvent) => void;
  /** 右键实例行 */
  onInstContext: (e: MouseEvent, inst: InstanceInfoDto) => void;
  /** 右键分组标题 */
  onGroupContext: (e: MouseEvent, groupId: string) => void;
  /** 点击分组标题，切换收起 / 展开 */
  onGroupTitleClick: (id: string) => void;
  /** 组内该下标处是否显示实例插入占位 */
  isInstInsert: (groupId: string, idx: number) => boolean;
  /** 分组末尾是否显示实例插入占位 */
  isInstInsertEnd: (groupId: string) => boolean;
  /** 该下标处是否显示分组插入占位 */
  isGroupInsert: (index: number) => boolean;
  /** 侧栏是否已经向右占满，右侧详情区收起 */
  maximized?: boolean;
}>();

/** 侧栏动作，一律抛给主窗口执行 */
const emit = defineEmits<{
  /** 搜索框文本变化 */
  (e: "update:searchText", v: string): void;
  /** 添加实例 */
  (e: "add-instance"): void;
  /** 添加分组 */
  (e: "add-group"): void;
  /** 收起整个侧栏 */
  (e: "collapse"): void;
  /** 向右占满 / 收回 */
  (e: "toggle-maximize"): void;
}>();

/** 搜索框输入：把最新文本抛给父组件的 `v-model` */
function onSearchInput(e: Event) {
  emit("update:searchText", (e.target as HTMLInputElement).value);
}

// ---------------- 分组收起 / 展开动画 ----------------

/** 正在做动画的分组：uuid → 内容高度比例，1 完整展开、0 完全收起 */
const groupScales = ref<Record<string, number>>({});
/** 有动画在跑的分组 uuid：rows 只认"在不在"，不跟每帧比例走，避免每帧重建行表 */
const animatingGroups = ref<Set<string>>(new Set());
/** 每个分组动画的起止值与开始时间 */
const groupAnimJobs = new Map<string, { from: number; to: number; start: number }>();
let groupAnimFrame = 0;

/** 搜索期间用户手动收起的分组：只影响本次搜索，搜索结束后清空 */
const searchCollapsed = ref<Set<string>>(new Set());

/**
 * 分组当前是否收起
 *
 * 搜索时分组的默认状态是展开（好看见命中结果），这时点标题只改本次搜索的临时状态，不动持久记录。
 *
 * - `id`: 分组 uuid
 */
function groupCollapsed(id: string): boolean {
  return props.searching ? searchCollapsed.value.has(id) : props.isCollapsed(id);
}

/**
 * 点分组标题：搜索时切换本次搜索的临时收起，其余交给主窗口切持久状态
 *
 * - `id`: 分组 uuid
 */
function toggleGroup(id: string) {
  if (!props.searching) {
    props.onGroupTitleClick(id);
    return;
  }
  const next = new Set(searchCollapsed.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  searchCollapsed.value = next;
}

// 退出搜索后临时收起作废，回到持久状态
watch(
  () => props.searching,
  (on) => {
    if (!on) searchCollapsed.value = new Set();
  },
);

/**
 * 某个分组的实例列表是否展开
 *
 * 收起动画期间虽然状态已经是收起，也要继续渲染组内行，等高度动画走完再卸掉；
 * 拖拽实例 / 多选时强制展开。
 */
function isGroupOpen(id: string) {
  return (
    animatingGroups.value.has(id) ||
    !groupCollapsed(id) ||
    props.multiSelect ||
    props.dragActive?.kind === "instance"
  );
}

/**
 * 开始一个分组的收起 / 展开动画
 *
 * - `id`: 分组 uuid
 * - `collapsed`: 目标状态，true 收起、false 展开
 */
function animateGroup(id: string, collapsed: boolean) {
  const to = collapsed ? 0 : 1;
  // 关了界面动画就瞬时完成：收起靠状态把行卸掉，展开直接按完整高度铺开
  if (!animations.value) {
    stopGroupAnim(id);
    return;
  }
  const from = groupScales.value[id] ?? (collapsed ? 1 : 0);
  if (from === to) {
    stopGroupAnim(id);
    return;
  }
  const actives = new Set(animatingGroups.value);
  actives.add(id);
  animatingGroups.value = actives;
  groupScales.value = { ...groupScales.value, [id]: from };
  groupAnimJobs.set(id, { from, to, start: performance.now() });
  if (!groupAnimFrame) groupAnimFrame = requestAnimationFrame(stepGroupAnim);
}

/**
 * 动画帧：把每个任务的比例推进一帧，走完的从动画现场里摘掉
 *
 * - `now`: rAF 给的时间戳，单位 ms
 */
function stepGroupAnim(now: number) {
  groupAnimFrame = 0;
  const scales = { ...groupScales.value };
  const done: string[] = [];
  for (const [id, job] of groupAnimJobs) {
    const t = Math.min(1, (now - job.start) / GROUP_ANIM_MS);
    // easeOutCubic：收起时先快后慢，与旧版 grid 过渡的观感接近
    const eased = 1 - Math.pow(1 - t, 3);
    scales[id] = job.from + (job.to - job.from) * eased;
    if (t >= 1) done.push(id);
  }
  for (const id of done) groupAnimJobs.delete(id);
  if (done.length) {
    const actives = new Set(animatingGroups.value);
    for (const id of done) {
      actives.delete(id);
      delete scales[id];
    }
    animatingGroups.value = actives;
  }
  groupScales.value = scales;
  if (groupAnimJobs.size) groupAnimFrame = requestAnimationFrame(stepGroupAnim);
}

/**
 * 结束某个分组的动画，直接落到"没有动画"的状态
 *
 * - `id`: 分组 uuid
 */
function stopGroupAnim(id: string) {
  groupAnimJobs.delete(id);
  if (animatingGroups.value.has(id)) {
    const actives = new Set(animatingGroups.value);
    actives.delete(id);
    animatingGroups.value = actives;
  }
  if (id in groupScales.value) {
    const scales = { ...groupScales.value };
    delete scales[id];
    groupScales.value = scales;
  }
  if (!groupAnimJobs.size && groupAnimFrame) {
    cancelAnimationFrame(groupAnimFrame);
    groupAnimFrame = 0;
  }
}

/** 清掉所有分组动画现场：强制展开、关闭界面动画或窗口卸载时用 */
function clearGroupAnims() {
  groupAnimJobs.clear();
  animatingGroups.value = new Set();
  groupScales.value = {};
  if (groupAnimFrame) {
    cancelAnimationFrame(groupAnimFrame);
    groupAnimFrame = 0;
  }
}

// ---------------- 虚拟列表的行表 ----------------

/** 分组标题行高度，单位 px；与 CSS 的 .vrow-group 同源 */
const ROW_H_GROUP = 48;
/** 实例行 / 添加行 / 实例插入占位的高度，单位 px；与 CSS 的 .vrow-inst 等同源 */
const ROW_H_INST = 60;
/** 占满时一行里实例行之间的水平间距，单位 px */
const GRID_GAP = 8;
/** 占满时每列的最小宽度，单位 px；921px 宽的窗口也要能排下三列 */
const GRID_MIN = 280;
/** 分组收起 / 展开的高度动画时长，单位 ms；沿用旧版过渡的 0.22s */
const GROUP_ANIM_MS = 220;
/** 侧栏列表的顶部内边距，单位 px；与 .sidebar-list 的 padding-top 同源 */
const LIST_PAD_TOP = 2;

/** 占满时的一格：添加行、实例行、拖拽落点占位 */
type GridCell =
  | { kind: "add" }
  | { kind: "instance"; idx: number; inst: InstanceInfoDto; last?: boolean };

/** 虚拟列表的一行 */
type Row =
  | { kind: "group"; key: string; gi: number; group: GroupView }
  | { kind: "ghost-group"; key: string; gi: number }
  | { kind: "add"; key: string; gi: number; groupId: string }
  | { kind: "inst"; key: string; gi: number; group: GroupView; idx: number; inst: InstanceInfoDto }
  | { kind: "ghost-inst"; key: string; gi: number; groupId: string }
  | { kind: "grid"; key: string; gi: number; groupId: string; cells: GridCell[]; dropEnd?: boolean };

/** 滚动容器（VirtualList 的根），按行滚动都通过它 */
const listRef = ref<{
  el: HTMLElement | null;
  scrollToIndex: (index: number, align?: "nearest" | "center", topInset?: number) => void;
} | null>(null);

/** 滚动容器去掉左右内边距后的宽度，单位 px；占满时的列数按它算 */
const contentWidth = ref(0);
/** 列数专用的宽度：最大化动画期间冻住，动画落定后一次性跟上 */
const layoutWidth = ref(0);
/** 动画落定后的"是否最大化"：最少列数只在落定后生效 */
const layoutMaximized = ref(!!props.maximized);
/** 最大化 / 收回动画的收尾定时器；非空表示宽度正在变 */
let settleTimer: number | null = null;
/** 换列定时器：淡到最暗时把列数换好，恰好在动画结束时淡回 1 */
let swapTimer: number | null = null;

/** 换列时的压暗态：整段宽度动画里列表暗到 0.3，落定后换列再淡回 */
const layoutFading = ref(false);


/** 占满时每行放几列：按未占满时一行约 300px 的宽度切 */
const columns = computed(() => {
  // 最大化时一行至少三个（窗口再窄也压成三列）；未最大化时按宽度能排几个是几个
  const least = layoutMaximized.value ? 3 : 1;
  return Math.max(least, Math.floor((layoutWidth.value + GRID_GAP) / (GRID_MIN + GRID_GAP)));
});

/** 占满时多列行的网格样式：列数必须与脚本切行的口径一致 */
const gridStyle = computed(() => ({
  gridTemplateColumns: `repeat(${columns.value}, minmax(0, 1fr))`,
  gap: `${GRID_GAP}px`,
}));

/**
 * 动画结束后的列表内容宽度
 *
 * 换列必须在动画结束前完成，才能让透明度正好在结束时回到 1，所以先按最终宽度算好列数；
 * 占满时侧栏铺满主区域，未占满时是 300，描边按当前实际值量（占满会去掉右边框）。
 *
 * - `max`: 动画结束后是否占满
 *
 * # 返回值
 *
 * 内容宽度，单位像素
 */
function targetContentWidth(max: boolean): number {
  const el = listRef.value?.el ?? null;
  if (!el) return contentWidth.value;
  const cs = getComputedStyle(el);
  const pad = (parseFloat(cs.paddingLeft) || 0) + (parseFloat(cs.paddingRight) || 0);
  const side = el.closest(".sidebar") as HTMLElement | null;
  const sideStyle = side ? getComputedStyle(side) : null;
  const border = sideStyle
    ? (parseFloat(sideStyle.borderLeftWidth) || 0) + (parseFloat(sideStyle.borderRightWidth) || 0)
    : 0;
  const slot = max ? (el.closest(".main")?.clientWidth ?? contentWidth.value) : 300;
  return Math.max(0, Math.round(slot - border - pad));
}

/** 量一次滚动容器去掉内边距后的内容宽度 */
function measureWidth() {
  const el = listRef.value?.el ?? null;
  if (!el) return;
  const cs = getComputedStyle(el);
  const pad = (parseFloat(cs.paddingLeft) || 0) + (parseFloat(cs.paddingRight) || 0);
  contentWidth.value = Math.max(0, el.clientWidth - pad);
  // 动画期间宽度一路在变：跟着量的话列数会 1→2→3 逐个跳，卡片跟着重排
  if (settleTimer === null) layoutWidth.value = contentWidth.value;
}

// 最大化 / 收回是宽度过渡（0.3s）：先淡到最暗，透明时换列，再淡回 1 —— 0.3s 时正好回到 1
watch(
  () => props.maximized,
  (max) => {
    if (settleTimer !== null) window.clearTimeout(settleTimer);
    if (swapTimer !== null) window.clearTimeout(swapTimer);
    const target = !!max;
    const changed = layoutMaximized.value !== target;
    if (changed) {
      layoutFading.value = true;
      swapTimer = window.setTimeout(() => {
        swapTimer = null;
        // 此刻最暗：按最终宽度把列数一次换好，动画结束时不用再改列
        layoutWidth.value = targetContentWidth(target);
        layoutMaximized.value = target;
        layoutFading.value = false;
      }, 40);
    }
    settleTimer = window.setTimeout(() => {
      // 动画结束：量一次实际宽度（只更新 contentWidth，不改列数，免得最后再跳一下）
      measureWidth();
      settleTimer = null;
    }, 340);
  },
);

const widthObserver = new ResizeObserver(() => measureWidth());
onMounted(() => measureWidth());

/** 分组拖拽浮层的左缘：贴列表内容区，而不是以指针为中心 */
const groupGhostX = computed(() => {
  const el = listRef.value?.el;
  if (!el) return 0;
  const padding = parseFloat(getComputedStyle(el).paddingLeft) || 0;
  return el.getBoundingClientRect().left + padding;
});

// 折叠分组里的实例行还没挂载，先把图标取进缓存；
// 第一次展开时直接命中，不再先闪一下字母占位
watch(
  () => props.groups,
  (groups) => {
    preloadInstanceIcons(groups.flatMap((group) => group.items.map((item) => item.uuid)));
  },
  { immediate: true },
);

/** 侧栏列表当前滚动位置，单位 px；只给粘滞头算位置，不做成响应式 */
let listScrollTop = 0;
/** 当前粘在列表顶部的分组下标，-1 表示不显示 */
const stickyIndex = ref(-1);
/** 当前绑定的滚动容器，换容器时要摘掉旧的 scroll 监听 */
let listEl: HTMLElement | null = null;

/**
 * 按当前滚动位置与行高重算粘滞分组
 *
 * 只有下标真的变化时才改 ref：滚动事件很密，每帧都换新值会让整列跟着重渲染。
 * 已经收起的分组不挂粘滞头 —— 组里没有可滚的内容。
 */
function updateStickyIndex() {
  let next = -1;
  const list = rows.value;
  const heights = rowHeights.value;
  if (list.length) {
    const top = listScrollTop;
    let y = LIST_PAD_TOP;
    let active: { gi: number; headerTop: number; collapsed: boolean } | null = null;
    for (let i = 0; i < list.length; i += 1) {
      const row = list[i];
      if (row.kind === "group" && y <= top + 0.5) {
        active = { gi: row.gi, headerTop: y, collapsed: !isGroupOpen(row.group.id) };
      }
      y += heights[i] ?? 0;
    }
    if (active && !active.collapsed && top > active.headerTop + 0.5) next = active.gi;
  }
  if (stickyIndex.value !== next) stickyIndex.value = next;
}

/** 列表滚动：只同步位置，滚动本身由 VirtualList 处理 */
function onListScroll() {
  listScrollTop = listEl?.scrollTop ?? 0;
  updateStickyIndex();
}

/**
 * 粘滞头在滚动容器外，滚轮落在这里时手动把滚动交给列表
 *
 * - `e`: 滚轮事件
 */
function onStickyWheel(e: WheelEvent) {
  if (!listEl) return;
  listEl.scrollTop += e.deltaY;
}

onUnmounted(() => {
  listEl?.removeEventListener("scroll", onListScroll);
  widthObserver.disconnect();
  clearGroupAnims();
  if (settleTimer !== null) window.clearTimeout(settleTimer);
});

// 挂载后滚动容器才出现，盯住它挂滚动监听
watch(
  () => listRef.value?.el ?? null,
  (el) => {
    if (listEl) listEl.removeEventListener("scroll", onListScroll);
    widthObserver.disconnect();
    listEl = el;
    if (!el) return;
    el.addEventListener("scroll", onListScroll, { passive: true });
    widthObserver.observe(el);
    measureWidth();
    listScrollTop = el.scrollTop;
    updateStickyIndex();
  },
  { flush: "post" },
);

/**
 * 把一串格子按当前列数切成若干多列行
 *
 * - `cells`: 这一组的格子，添加行在第一个
 * - `key`: 行的 key 前缀，用分组 uuid
 * - `gi`: 分组下标
 *
 * # 返回值
 *
 * 见 [`Row`] 里的 grid 行
 */
function chunkGridCells(
  cells: GridCell[],
  key: string,
  gi: number,
): Extract<Row, { kind: "grid" }>[] {
  const out: Extract<Row, { kind: "grid" }>[] = [];
  const cols = Math.max(1, columns.value);
  for (let i = 0; i < cells.length; i += cols) {
    out.push({
      kind: "grid",
      key: `r-${key}-${i}`,
      gi,
      groupId: key,
      cells: cells.slice(i, i + cols),
    });
  }
  return out;
}

/**
 * 分组列表的行表：分组标题 + 添加行 + 实例行
 *
 * 收起的组只留标题行；向右占满时组内仍是实例行，只是按容器宽度一行排多个。
 */
const rows = computed<Row[]>(() => {
  const out: Row[] = [];
  props.filteredGroups.forEach((g, gi) => {
    if (props.isGroupInsert(gi)) out.push({ kind: "ghost-group", key: "gg-" + gi, gi });
    out.push({ kind: "group", key: "g-" + g.id, gi, group: g });
    if (!isGroupOpen(g.id)) return;
    // 占满时整组按容器宽度切成多列行，每列仍是原来的实例行；
    // 用 layoutMaximized 而不是 props：换列要等透明度到 0，不能在点下去的一瞬间就换
    if (layoutMaximized.value) {
      // 占满时**不抽掉被拖的格子、也不插占位格**：多列行按格子数切行，
      // 格子一增一减就整体换行，指针下的格子跟着变，落点会来回跳。
      // 这里保持格子表不动，落点只画在目标格边上。
      const cells: GridCell[] = [];
      if (!props.multiSelect) cells.push({ kind: "add" });
      g.items.forEach((inst, idx) => {
        cells.push({ kind: "instance", idx, inst, last: idx === g.items.length - 1 });
      });
      const chunks = chunkGridCells(cells, g.id, gi);
      if (props.isInstInsertEnd(g.id) && chunks.length) chunks[chunks.length - 1].dropEnd = true;
      out.push(...chunks);
      return;
    }
    if (!props.multiSelect) out.push({ kind: "add", key: "a-" + g.id, gi, groupId: g.id });
    g.items.forEach((inst, idx) => {
      // 正在拖的实例行不渲染，位置由插入占位显示
      if (inst.uuid === props.draggingUuid) return;
      if (props.isInstInsert(g.id, idx)) {
        out.push({ kind: "ghost-inst", key: "pi-" + g.id + "-" + idx, gi, groupId: g.id });
      }
      out.push({ kind: "inst", key: "i-" + inst.uuid, gi, group: g, idx, inst });
    });
    if (props.isInstInsertEnd(g.id)) {
      out.push({ kind: "ghost-inst", key: "pe-" + g.id, gi, groupId: g.id });
    }
  });
  if (props.isGroupInsert(props.filteredGroups.length)) {
    out.push({ kind: "ghost-group", key: "gg-end", gi: props.filteredGroups.length });
  }
  return out;
});

/**
 * 一行在完整展开时的高度，单位 px
 *
 * - `row`: 行表里的一行
 *
 * # 返回值
 *
 * 与 CSS 里该行种的固定高度一致
 */
function baseRowHeight(row: Row): number {
  if (row.kind === "grid") return ROW_H_INST;
  if (row.kind === "group" || row.kind === "ghost-group") return ROW_H_GROUP;
  return ROW_H_INST;
}

/**
 * 一行当前的高度比例：动画期间只缩组内内容，分组标题行保持原高
 *
 * - `row`: 行表里的一行
 *
 * # 返回值
 *
 * 1 表示按完整高度；0–1 表示正在收起 / 展开
 */
function rowScale(row: Row): number {
  if (row.kind === "group" || row.kind === "ghost-group") return 1;
  const id = props.filteredGroups[row.gi]?.id;
  return id ? (groupScales.value[id] ?? 1) : 1;
}

/**
 * 动画期间给行加的内联高度
 *
 * 虚拟列表按 `rowHeights` 算窗口，DOM 行必须同步缩到同一高度，否则滚动条长度与实际内容对不上。
 *
 * - `row`: 行表里的一行
 *
 * # 返回值
 *
 * 内联样式；不在动画中时返回 undefined，交给 CSS 的固定高度
 */
function rowStyle(row: Row): Record<string, string> | undefined {
  const scale = rowScale(row);
  if (scale >= 1) return undefined;
  return {
    height: baseRowHeight(row) * scale + "px",
    overflow: "hidden",
    opacity: String(scale),
  };
}

/** 每行当前高度，单位 px；顺序与 rows 一致，变高虚拟列表按它算窗口 */
const rowHeights = computed(() =>
  rows.value.map((row) => baseRowHeight(row) * rowScale(row)),
);

/** 各分组当前是否收起，按 uuid 索引；分组增删不会误触发别的组 */
const collapseState = computed<Record<string, boolean>>(() => {
  const map: Record<string, boolean> = {};
  for (const group of props.groups) {
    map[group.id] = props.isCollapsed(group.id);
  }
  return map;
});

/** 搜索 / 多选 / 拖实例时强制展开，此时统一不播收起展开动画 */
const forcedGroupOpen = computed(
  () => props.searching || props.multiSelect || props.dragActive?.kind === "instance",
);

watch(collapseState, (now, before) => {
  if (!before || forcedGroupOpen.value) return;
  for (const [id, collapsed] of Object.entries(now)) {
    if (before[id] === undefined || before[id] === collapsed) continue;
    animateGroup(id, collapsed);
  }
  // 分组被删掉时，把还没走完的动画现场一起清掉
  for (const id of [...groupAnimJobs.keys()]) {
    if (!(id in now)) stopGroupAnim(id);
  }
});

watch(forcedGroupOpen, (forced) => {
  if (forced) clearGroupAnims();
});

watch(animations, (on) => {
  if (!on) clearGroupAnims();
});

/** 粘滞分组头对应的分组；下标不变时对象引用也不变 */
const stickyGroup = computed<GroupView | null>(() => {
  const index = stickyIndex.value;
  return index >= 0 ? (props.filteredGroups[index] ?? null) : null;
});

watch(
  [rows, rowHeights, collapseState, () => props.filteredGroups],
  () => updateStickyIndex(),
);

/** 待滚进视野的实例：目标分组正在做高度动画时行高每帧都在变，等动画落定再算位置 */
let revealJob: { uuid: string; align: "nearest" | "center" } | null = null;

/**
 * 实例在行表里的下标
 *
 * - `uuid`: 实例 uuid
 *
 * # 返回值
 *
 * 行号；不在行表里（分组收起 / 搜索过滤掉）时为 -1
 */
function rowIndexOfInstance(uuid: string): number {
  // 占满时实例在多列行里，按"这一行里有它"找行号
  return rows.value.findIndex((row) =>
    row.kind === "inst"
      ? row.inst.uuid === uuid
      : row.kind === "grid" &&
      row.cells.some((cell) => cell.kind === "instance" && cell.inst.uuid === uuid),
  );
}

/** 滚到待定位的实例；目标分组还在高度动画里就先记着，落定后再滚 */
function applyReveal() {
  if (!revealJob || animatingGroups.value.size) return;
  const { uuid, align } = revealJob;
  const index = rowIndexOfInstance(uuid);
  // 动画结束时列表可能已经变了：找不到就丢掉，不能留到下一次滚动再跳
  revealJob = null;
  // 向上滚时多让出吸顶分组头的高度，否则目标行正好被它盖住
  if (index >= 0) listRef.value?.scrollToIndex(index, align, align === "nearest" ? ROW_H_GROUP : 0);
}

// 展开动画落定后再算位置：动画期间行高是缩着的，此刻滚只会算到分组标题附近
watch(animatingGroups, (animating) => {
  if (!animating.size) void nextTick(applyReveal);
});

/**
 * 把某个实例滚进视野
 *
 * 虚拟列表里被藏起来的行没有 DOM，scrollIntoView 找不到，所以按行表下标滚；
 * 目标分组正在展开 / 收起时等动画落定再滚。
 *
 * - `uuid`: 实例 uuid；行表里没有时什么都不做
 * - `align`: `nearest` 只在看不见时滚，`center` 居中
 */
function scrollToInstance(uuid: string, align: "nearest" | "center" = "center") {
  revealJob = { uuid, align };
  applyReveal();
}

/**
 * 把某个分组标题滚进视野
 *
 * - `groupId`: 分组 uuid；行表里没有时什么都不做
 * - `align`: `nearest` 只在看不见时滚，`center` 居中
 */
function scrollToGroup(groupId: string, align: "nearest" | "center" = "center") {
  const index = rows.value.findIndex((row) => row.kind === "group" && row.group.id === groupId);
  if (index >= 0) listRef.value?.scrollToIndex(index, align);
}

/**
 * 多列行里的实例按下：与普通实例行一样交给拖拽，多选开关由 useInstanceDrag 自己判断
 *
 * - `e`: 指针按下事件
 * - `inst`: 被按住的实例
 */
function onGridPointerDown(e: PointerEvent, inst: InstanceInfoDto) {
  props.onDragPointerDown(e, { kind: "instance", instance: inst });
}

defineExpose({ scrollToInstance, scrollToGroup });
</script>

<template>
  <aside class="sidebar flex min-h-0 w-full min-w-0 flex-col border-r border-border bg-side" :class="{ 'is-max': maximized }">
    <!-- 搜索框与收起按钮同一行：侧栏顶部只占一行，下面整段留给列表 -->
    <div class="sidebar-head flex items-center gap-2 pb-2.5 pl-[var(--side-pad-x)] pr-[var(--side-pad-x)] pt-3">
      <div class="search-box">
        <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5"
          stroke-linecap="round">
          <circle cx="11" cy="11" r="7" />
          <path d="m20 20-3.5-3.5" />
        </svg>
        <input :value="searchText" class="search-input" :placeholder="t('search.placeholder')" spellcheck="false"
          @input="onSearchInput" />
        <button v-if="searchText" class="input-clear" :aria-label="t('common.clearSearch')"
          @click="emit('update:searchText', '')">
          <GlyphIcon name="close" :size="12" />
        </button>
      </div>

      <!-- 向右占满：把详情区让出来给实例列表；多选时锁死在这一档 -->
      <button class="icon-btn" :class="{ on: maximized }" :disabled="multiSelect"
        v-tip="multiSelect ? t('sidebar.maximizeLocked') : (maximized ? t('sidebar.restore') : t('sidebar.maximize'))"
        :aria-label="maximized ? t('sidebar.restore') : t('sidebar.maximize')" @click="emit('toggle-maximize')">
        <GlyphIcon :name="maximized ? 'restore' : 'maximize'" :size="16" />
      </button>

      <button class="icon-btn" v-tip="t('sidebar.collapse')" :aria-label="t('sidebar.collapse')" @click="emit('collapse')">
        <GlyphIcon name="chevron-left" :size="16" />
      </button>
    </div>

    <!-- 虚拟列表外包一层：粘滞分组头绝对定位在列表顶部，不跟着列表滚走 -->
    <div class="sidebar-list-wrap relative flex min-h-0 flex-1 flex-col">
      <!-- 分组列表的虚拟列表：行表由脚本按分组铺好，这里只按行种画 -->
      <VirtualList ref="listRef" class="sidebar-list group-list"
        :class="{ 'is-fading': layoutFading }"
        :count="rows.length" :heights="rowHeights" :row-gap="0">
        <template #default="{ start, end }">
          <template v-for="row in rows.slice(start, end)" :key="row.key">
            <!-- 分组标题：收起 / 展开只影响行表里有没有组内那几行 -->
            <div v-if="row.kind === 'group'" class="vrow vrow-group" :data-group="row.group.id" :data-gi="row.gi">
              <div class="group-title-row flex w-full items-center gap-1.5" @contextmenu.prevent="onGroupContext($event, row.group.id)"
                @pointerdown="onDragPointerDown($event, { kind: 'group', groupId: row.group.id, groupName: row.group.name })">
                <button class="group-title" v-tip="t('group.collapse')" @click="toggleGroup(row.group.id)">
                  <svg class="group-chevron" :class="{ collapsed: groupCollapsed(row.group.id) }" viewBox="0 0 24 24"
                    width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5">
                    <path d="m6 9 6 6 6-6" />
                  </svg>
                  <span>
                    <HighlightText :text="row.group.name" :query="searchText" />
                  </span>
                  <span class="group-count ml-auto rounded-pill border border-border bg-card px-2 py-0 text-meta font-medium text-dim">{{ row.group.items.length }}</span>
                </button>
              </div>
            </div>

            <!-- 分组拖拽插入占位 -->
            <div v-else-if="row.kind === 'ghost-group'" class="vrow vrow-group">
              <div class="drop-ghost-group">
                <span class="drop-ghost-group-name">{{ dragActive?.groupName }}</span>
              </div>
            </div>

            <!-- 添加实例：与实例行同尺寸，多选时整行不进行表 -->
            <div v-else-if="row.kind === 'add'" class="vrow vrow-add" :data-group="row.groupId" :style="rowStyle(row)">
              <button class="add-inst-row" :disabled="dragActive?.kind === 'instance'" @click="emit('add-instance')">
                <span class="add-inst-icon">
                  <GlyphIcon name="plus" :size="18" />
                </span>
                <span class="add-inst-text">{{ t("list.add") }}</span>
              </button>
            </div>

            <!-- 实例拖拽插入占位（淡化的实例，位于鼠标对应位置） -->
            <div v-else-if="row.kind === 'ghost-inst'" class="vrow vrow-ghost-inst" :data-group="row.groupId"
              :style="rowStyle(row)">
              <div class="drop-ghost-row">
                <InstanceIcon :name="dragActive?.instance?.name ?? ''" :uuid="dragActive?.instance?.uuid ?? '0'"
                  :loader="dragActive?.instance?.loader ?? ''" :size="38"
                  :running="dragActive?.instance?.running ?? false" />
                <span class="inst-name">{{ dragActive?.instance?.name ?? "" }}</span>
              </div>
            </div>

            <!-- 多列行：向右占满时一组实例仍用原来的行外观，一行排多个 -->
            <div v-else-if="row.kind === 'grid'" class="vrow vrow-grid" :class="{ 'drop-end': row.dropEnd }"
              :style="rowStyle(row)">
              <div class="inst-grid grid w-full items-stretch" :style="gridStyle">
                <template v-for="(cell, ci) in row.cells" :key="ci">
                  <button v-if="cell.kind === 'add'" class="add-inst-row"
                    :disabled="dragActive?.kind === 'instance'" @click="emit('add-instance')">
                    <span class="add-inst-icon">
                      <GlyphIcon name="plus" :size="18" />
                    </span>
                    <span class="add-inst-text">{{ t("list.add") }}</span>
                  </button>
                  <!-- 占满时的格子与列表行是同一个角色：键盘也要能选中，故带 role / tabindex -->
                  <div v-else class="inst-row" role="button" tabindex="0" :data-uuid="cell.inst.uuid" :data-idx="cell.idx"
                    :data-group="row.groupId" :class="{
                      active: selected?.uuid === cell.inst.uuid,
                      'multi-checked': multiSelect && selectedIds.has(cell.inst.uuid),
                      running: cell.inst.running,
                      'is-dragging': cell.inst.uuid === draggingUuid,
                      'insert-before': isInstInsert(row.groupId, cell.idx),
                      'insert-after': cell.last && isInstInsertEnd(row.groupId),
                    }" @pointerdown="onGridPointerDown($event, cell.inst)"
                    @click="onInstClick(cell.inst, $event)" @keydown.enter.prevent="onInstClick(cell.inst)"
                    @keydown.space.prevent="onInstClick(cell.inst)"
                    @contextmenu.prevent="onInstContext($event, cell.inst)">
                    <span v-if="multiSelect" class="row-check" :class="{ on: selectedIds.has(cell.inst.uuid) }">
                      <GlyphIcon name="check" :size="12" />
                    </span>
                    <InstanceIcon :name="cell.inst.name" :uuid="cell.inst.uuid" :loader="cell.inst.loader"
                      :size="38" :running="cell.inst.running" />
                    <span v-if="cell.inst.loader !== 'normal'" class="loader-text"
                      :class="`loader-${cell.inst.loader}`">{{ t(`add.loader.${cell.inst.loader}`) }}</span>
                    <span class="inst-name">
                      <HighlightText :text="cell.inst.name" :query="searchText" />
                    </span>
                    <span v-if="cell.inst.running" class="run-dot" v-tip="t('launch.running')"></span>
                  </div>
                </template>
              </div>
            </div>

            <!-- 实例行 -->
            <div v-else class="vrow vrow-inst" :data-group="row.group.id" :style="rowStyle(row)">
              <div class="inst-row" role="button" tabindex="0" :data-uuid="row.inst.uuid" :data-idx="row.idx" :data-group="row.group.id" :class="{
                active: selected?.uuid === row.inst.uuid,
                'multi-checked': multiSelect && selectedIds.has(row.inst.uuid),
                running: row.inst.running,
              }" @pointerdown="onDragPointerDown($event, { kind: 'instance', instance: row.inst })"
                @click="onInstClick(row.inst, $event)" @keydown.enter.prevent="onInstClick(row.inst)" @keydown.space.prevent="onInstClick(row.inst)" @contextmenu.prevent="onInstContext($event, row.inst)">
                <span v-if="multiSelect" class="row-check" :class="{ on: selectedIds.has(row.inst.uuid) }">
                  <GlyphIcon name="check" :size="12" />
                </span>
                <InstanceIcon :name="row.inst.name" :uuid="row.inst.uuid" :loader="row.inst.loader" :size="38"
                  :running="row.inst.running" />
                <span v-if="row.inst.loader !== 'normal'" class="loader-text" :class="`loader-${row.inst.loader}`">{{
                  t(`add.loader.${row.inst.loader}`) }}</span>
                <span class="inst-name">
                  <HighlightText :text="row.inst.name" :query="searchText" />
                </span>
                <span v-if="row.inst.running" class="run-dot" v-tip="t('launch.running')"></span>
              </div>
            </div>
          </template>

          <!-- 空态与「添加分组」跟在最后一行后面，不参与窗口计算 -->
          <div v-if="groups.length === 0" class="empty-tip">{{ t("list.empty") }}</div>
          <div v-else-if="filteredGroups.length === 0" class="empty-tip">{{ t("search.empty") }}</div>
          <button class="add-row-btn add-group-row" :disabled="dragActive?.kind === 'instance'"
            @click="emit('add-group')">
            <GlyphIcon name="plus" :size="14" />
            <span>{{ t("group.addGroup") }}</span>
          </button>
        </template>
      </VirtualList>

      <!-- 粘滞分组头：行被虚拟化卸载后仍要能看见当前分组，交互与普通标题一致 -->
      <div v-if="stickyGroup" class="group-sticky" :data-group="stickyGroup.id" :data-gi="stickyIndex"
        @contextmenu.prevent="onGroupContext($event, stickyGroup.id)" @wheel.prevent="onStickyWheel"
        @pointerdown="onDragPointerDown($event, { kind: 'group', groupId: stickyGroup.id, groupName: stickyGroup.name })">
        <button class="group-title" v-tip="t('group.collapse')" @click="toggleGroup(stickyGroup.id)">
          <svg class="group-chevron" :class="{ collapsed: groupCollapsed(stickyGroup.id) }" viewBox="0 0 24 24" width="13"
            height="13" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="m6 9 6 6 6-6" />
          </svg>
          <span>
            <HighlightText :text="stickyGroup.name" :query="searchText" />
          </span>
          <span class="group-count ml-auto rounded-pill border border-border bg-card px-2 py-0 text-meta font-medium text-dim">{{ stickyGroup.items.length }}</span>
        </button>
      </div>
    </div>

    <!-- 跟手浮起副本：被抓住的实例 / 分组，跟着指针走 -->
    <DragGhost v-if="ghost" :x="ghost.item.kind === 'group' ? groupGhostX : ghost.x"
      :y="ghost.y" :width="ghost.item.kind === 'group' ? contentWidth || 300 : undefined">
      <InstanceIcon v-if="ghost.item.kind === 'instance'" :name="ghost.item.instance?.name ?? ''"
        :uuid="ghost.item.instance?.uuid ?? '0'" :loader="ghost.item.instance?.loader ?? ''" :size="32"
        :running="ghost.item.instance?.running ?? false" />
      <GlyphIcon v-else name="folder" :size="16" />
      <span>
        {{ ghost.item.kind === "instance" ? (ghost.item.instance?.name ?? "") : (ghost.item.groupName ?? "") }}
      </span>
    </DragGhost>

  </aside>
</template>

<style scoped>
/* 侧栏外壳：宽度 / 底色 / 描边 / 纵向 flex 都在模板上（flex min-h-0 w-full min-w-0 flex-col
   border-r border-border bg-side）。宽度始终跟着槽位走：占满时槽位是 flex 增长的，收起时也能连续
   缩回去，不会在 .is-max 被摘掉的瞬间把内容从整宽拍回 300px。这里只剩左右内边距这一个口径 ——
   搜索行与分组列表共用，两处各写一个数时搜索框 / 收起按钮与下面的实例对不齐 */
.sidebar {
  /* 取值以顶部那一行为准：收起按钮到右边的距离 */
  --side-pad-x: 12px;
}

/* 换列：宽度用 ease-out 时，0.3s 动画在约 40ms 走到一半 —— 淡出也卡这个时刻，
   此时透明度正好 0 并换列，再在剩下的 0.26s 里淡回 1，与宽度动画同时结束 */
.sidebar-list {
  transition: opacity 0.26s var(--ease-out);
}

.sidebar-list.is-fading {
  opacity: 0;
  transition-duration: 0.04s;
}


/* 顶部留白写成无层规则：模板上的 pt-3 在 @layer utilities 里，压不过无层同名声明 */
.sidebar-head {
  padding-top: 12px;
}

/* 占满：宽度跟着槽位走，两侧边框都不要 —— 这时它已经铺到窗口边缘 */
.sidebar.is-max {
  border-right: none;
  border-left: none;
}

.main.side-right .sidebar {
  border-right: none;
  border-left: 1px solid var(--border);
}

.main.side-right .sidebar.is-max {
  border-left: none;
}

/* 搜索框 + 收起按钮同一行：行内间距走模板上的工具类，搜索框自己不留外边距 */

/* 实例搜索框：吃掉按钮之外的那一段宽度 */
.search-box {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 10px;
  height: var(--ctl-h);
  border-radius: var(--ctl-radius);
  border: 1px solid var(--border);
  /* 背景图模式下 --bg-card 是半透明的，输入框跟 .field-input 一样取不透明底，否则文字压在图上 */
  background: var(--bg-solid, var(--bg-card));
  color: var(--text-dim);
}

/* 与 .field-input 同一套反馈：悬停淡淡一档 */
.search-box:hover {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
}

.search-box:focus-within {
  border-color: var(--accent);
}

.search-input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 12.5px;
  outline: none;
  font-family: inherit;
}

.search-input::placeholder {
  color: var(--text-dim);
}

/* 与主窗口的 .icon-btn 同一副外观；方形键里的图标必须居中，
   少了这三条会按行盒基线摆放，图标整体偏下 2px */
.icon-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: var(--ctl-h);
  height: var(--ctl-h);
  border-radius: var(--ctl-radius);
  border: 1px solid var(--border);
  background: var(--bg-card);
  color: var(--text);
  font-size: 16px;
  line-height: 1;
  cursor: pointer;
  transition: all 0.15s;
  flex-shrink: 0;
}

.icon-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  border-color: var(--accent);
}

/* 占满态：这一枚是"点一下就收回"，用强调色标出当前状态 */
.icon-btn.on {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent);
}

.icon-btn:disabled {
  opacity: 0.45;
  cursor: default;
}

/* ----- 虚拟列表 ----- */

/* 虚拟列表外包一层：粘滞分组头相对它定位（relative），列表自己滚；布局在模板上 */

/* 滚动与"只渲染视口附近那几行"由 VirtualList 负责，这里只管左右内边距 */
.sidebar-list.vlist {
  flex: 1;
  scrollbar-gutter: stable;
  /* WebKit 的 scrollbar-gutter 只在真的溢出时才占位：实例少、列表不滚时右边只剩补偿后的 3px，
     行会贴到右边框。钉成常驻滚动槽，两个引擎都稳定占 9px，左右才一直是 12px */
  overflow-y: scroll;
  padding: 2px var(--side-pad-x) 14px;
  /* 与 scrollbar-gutter 成对：减掉常驻的那 9px，行才是左右各 12px，见 styles/scrollbar.css */
  padding-right: calc(var(--side-pad-x) - 9px);
}

/* 粘滞分组头：盖住已经滚出视口的分组标题；右侧让开常驻滚动条，内容与列表对齐 */
.group-sticky {
  position: absolute;
  top: 0;
  left: 0;
  right: 9px;
  height: 48px;
  display: flex;
  align-items: center;
  padding-left: var(--side-pad-x);
  padding-right: calc(var(--side-pad-x) - 9px);
  background: var(--bg-side);
  box-shadow: 0 1px 0 var(--border);
  z-index: 2;
}

/* 毛玻璃：透明高斯模糊开着时，粘滞头改成 80% 底色 + 背景模糊，
   底下滚过的实例透出来糊一层。**不要求背景图** —— 它背后就是列表内容，
   没有图也有东西可糊；背景图模式下 --bg-side 本身半透明，折完再透一档。
   模糊比全局毛玻璃表的 14px 小一档：这一条只有 48px 高，糊太狠会连分组名一起发虚 */
html.bg-frosted .group-sticky {
  background: color-mix(in srgb, var(--bg-side) 80%, transparent);
  -webkit-backdrop-filter: blur(12px) saturate(1.06);
  backdrop-filter: blur(12px) saturate(1.06);
}

/* 每种虚拟行的高度都钉死：窗口与滚动条长度按这些常量算，改这里要同时改脚本的 ROW_H_* */
.vrow {
  flex-shrink: 0;
}

/* 分组标题行：标题上下各留一点空，分组之间才分得开 */
.vrow-group {
  height: 48px;
  display: flex;
  align-items: center;
}

/* 实例行 / 添加行 / 实例插入占位：56 的行身 + 4 的行距 */
.vrow-inst,
.vrow-add,
.vrow-ghost-inst {
  height: 60px;
}

.vrow-inst .inst-row,
.vrow-add .add-inst-row,
.vrow-ghost-inst .drop-ghost-row {
  height: 56px;
}

/* 多列行：占满时一行排多个，每个仍是原来的实例行（行高与脚本的 ROW_H 常量绑定，留在 CSS） */
.vrow-grid {
  position: relative;
  height: 60px;
}

/* 拖动落点：多列行不改格子数，只在目标格边上画一条强调色线。
   原来的占位格会让整组换行、指针下的格子来回变，看着就是疯狂闪烁 */
.inst-grid .inst-row.insert-before::before,
.inst-grid .inst-row.insert-after::after {
  content: "";
  position: absolute;
  top: 6px;
  bottom: 6px;
  width: 3px;
  border-radius: 2px;
  background: var(--accent);
}

.inst-grid .inst-row.insert-before::before {
  left: -5px;
}

.inst-grid .inst-row.insert-after::after {
  right: -5px;
}

/* 被拖的那一格留在原位（不抽掉才不换行），压暗表示它正在被搬 */
.inst-grid .inst-row.is-dragging {
  opacity: 0.35;
}

/* 落到整组末尾：最后一行的下沿再画一条，最后一行不满时也看得出来 */
.inst-grid .inst-row.insert-after::after,
.vrow-grid.drop-end::after {
  background: var(--accent);
}

.vrow-grid.drop-end::after {
  content: "";
  position: absolute;
  left: 4px;
  right: 4px;
  bottom: -3px;
  height: 2px;
  border-radius: 1px;
}

/* 网格容器本身在模板上（grid w-full items-stretch） */

.inst-grid .inst-row,
.inst-grid .add-inst-row {
  width: 100%;
  min-width: 0;
  height: 56px;
}

/* 分组标题行：排列在模板上（flex w-full items-center gap-1.5） */

.group-title {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  font-weight: 700;
  color: var(--text-dim);
  padding: 8px 6px;
  border: none;
  background: transparent;
  cursor: pointer;
  letter-spacing: 0.5px;
  font-family: inherit;
  border-radius: 8px;
  transition: background 0.12s;
  text-align: left;
}

.group-title:hover {
  background: var(--bg-hover);
  color: var(--text);
}

/* 分组名是用户填的，可以很长：不给收缩与省略号就会把计数和箭头挤出侧栏 */
.group-title > span:first-of-type {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.group-chevron {
  transition: transform 0.15s;
  flex-shrink: 0;
}

.group-chevron.collapsed {
  transform: rotate(-90deg);
}

/* 分组计数胶囊：外观在模板上（ml-auto rounded-pill border border-border bg-card px-2 text-meta） */

/* 添加实例行（与实例行同尺寸，位于实例上方）。
   边框也占布局位置：内边距减掉那 1px，内容左右 / 上下才和**不带边框**的实例行对齐 */
.add-inst-row {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 8px 11px;
  border: 1px dashed var(--accent-border);
  border-radius: 10px;
  background: var(--bg-raised);
  color: var(--accent);
  font-size: 13px;
  font-family: inherit;
  cursor: pointer;
  transition: all 0.12s;
}

/* 默认态就用主题色，和绿色系的「添加分组」区分开 */
.add-inst-row:not(:disabled) .add-inst-icon {
  background: var(--accent-soft);
  color: var(--accent);
}

.add-inst-row:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}

/* 拖拽实例时禁用：变灰、禁止光标 */
.add-inst-row:disabled {
  cursor: not-allowed;
  border-color: var(--border);
  color: var(--text-dim);
  background: var(--bg);
  opacity: 0.55;
}

.add-inst-row:disabled .add-inst-icon {
  background: var(--bg-hover);
  color: var(--text-dim);
}

/* 添加分组行（列表底部）：外观走全局 .add-row-btn，这里只管与上方实例列表的间距 */
.add-group-row {
  margin-top: 6px;
}

.add-inst-icon {
  width: 38px;
  height: 38px;
  border-radius: 10px;
  background: var(--bg-hover);
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 20px;
  flex-shrink: 0;
}

.add-inst-row:hover:not(:disabled) .add-inst-icon {
  background: var(--accent-soft);
}

.inst-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 12px;
  border-radius: 10px;
  cursor: grab;
  transition: background 0.12s;
}

.inst-row:active {
  cursor: grabbing;
}

/* 拖拽插入占位（淡化的实例 / 分组）。
   pointer-events: none 是必须的：落点靠 elementFromPoint 命中，占位自己接事件就选不中底下的行 */
.drop-ghost-row {
  display: flex;
  align-items: center;
  gap: 10px;
  /* 同 .add-inst-row：内边距减掉边框那 1.5px，占位与它替换的实例行逐像素对齐
     （否则拖动时整列会上下跳一下） */
  padding: 7.5px 10.5px;
  border-radius: 10px;
  border: 1.5px dashed var(--accent-border);
  background: var(--accent-soft);
  color: var(--text-dim);
  font-size: 13px;
  opacity: 0.75;
  pointer-events: none;
}

.drop-ghost-group {
  width: 100%;
  box-sizing: border-box;
  /* 同上：减掉边框宽度，分组名与实例行的内容左缘对齐 */
  padding: 7.5px 10.5px;
  border: 1.5px dashed var(--accent-border);
  border-radius: 10px;
  background: var(--accent-soft);
  color: var(--text-dim);
  font-size: 13px;
  font-weight: 700;
  opacity: 0.75;
  pointer-events: none;
}

.inst-row:hover {
  background: var(--bg-hover);
}

/* 行可 Tab 进入（列表行 role=button，占满时的行同款），焦点要看得见 */
.inst-row:focus-visible {
  outline: 1px solid var(--accent);
  outline-offset: -1px;
}

.inst-row.active {
  background: var(--accent-soft);
  outline: 1px solid var(--accent-border);
}

.inst-name {
  font-size: 13px;
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  flex: 1;
}


/* 运行中的绿点：贴行右缘并**脱离文档流**。
   留在流里它会占一格（名字可用宽度跟着缩），行高也随它参与计算 */
.inst-row.running .run-dot {
  position: absolute;
  top: 50%;
  right: 12px;
  transform: translateY(-50%);
}

/* 给绿点让出位置：长名字的省略号不会压到它 */
.inst-row.running .inst-name {
  padding-right: 17px;
}

.run-dot {
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: var(--green);
  box-shadow: 0 0 6px var(--green);
  flex-shrink: 0;
}

/* 多选勾选 */
/* outline 画在元素外沿，收起动画期间行容器是 overflow: hidden，会被裁掉，故统一向内收 1px */
.inst-row.active,
.inst-row.multi-checked {
  outline-offset: -1px;
}

/* 占满时每行仍是 .inst-row，只是按容器宽度一行排多个（见模板的 .inst-grid），
   这里不再有单独的平铺卡片外观 */

/* 加载器角标：字号取 caption 档 */
.loader-text {
  font-size: 10.5px;
  padding: 1px 7px;
  border-radius: 8px;
  /* 实心色（同账户窗口的「当前」角标）：选中态用的是**淡**强调色底 --accent-soft，
     角标若也用淡底，就和"已选中"的行底色混在一起分不出来了。
     底色由下面的 per-loader 类给；这里是兜底（未知加载器） */
  background: var(--accent);
  color: var(--on-accent);
  white-space: nowrap;
  flex-shrink: 0;
  line-height: 1.6;
}

/* 6 种加载器各一色：蓝 / 黄 / 紫 / 青 / 橙 / 玫红（色相彼此拉开，一眼能分）。
   黄是浅底 → 配深字；其余深底配白字。
   类名必须与模板里的 `loader-${inst.loader}` 一致（loader-forge / loader-fabric …） */
.loader-text.loader-forge {
  /* 蓝 */
  background: var(--loader-forge);
  color: var(--on-accent);
}

.loader-text.loader-fabric {
  /* 黄（压深到能配白字的金褐） */
  background: var(--loader-fabric);
  color: var(--on-accent);
}

.loader-text.loader-quilt {
  /* 紫 */
  background: var(--loader-quilt);
  color: var(--on-accent);
}

.loader-text.loader-neoforge {
  /* 青 */
  background: var(--loader-neoforge);
  color: var(--on-accent);
}

.loader-text.loader-cleanroom {
  background: var(--loader-cleanroom);
  /* 橙 */
  color: var(--on-accent);
}

.loader-text.loader-liteloader {
  background: var(--loader-liteloader);
  /* 玫红 */
  color: var(--on-accent);
}
</style>
<style scoped src="../../../styles/parts/instance-check.css"></style>
