<script setup lang="ts">
// 日志来源选择：按「最新 / 崩溃 / 历史」分组的标题栏下拉
//
// 原生 select 的 optgroup 不能折叠，也放不下搜索与日期筛选，所以换成自绘浮层：
// 分组标题可收起，搜索框按文件名过滤，两个日期框只筛历史和崩溃日志。
// 浮层挂到 body，父级滚动容器不会裁剪；坐标由 place() 按触发按钮现算。
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import BaseDatePicker from "../../components/ui/BaseDatePicker.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import SearchBox from "../../components/ui/SearchBox.vue";
import { t } from "../../lib/i18n";
import { groupLogFiles, logFileDay, type LogSourceGroups } from "../../lib/logSources";

/** 分组键，与 groupLogFiles 返回的字段一致 */
type GroupKey = keyof LogSourceGroups;

/** 浮层里三组的显示顺序：最新 → 崩溃 → 历史 */
const GROUP_KEYS: GroupKey[] = ["latest", "crash", "history"];

/** 分组标题的翻译键 */
const GROUP_LABEL_KEYS: Record<GroupKey, string> = {
  latest: "logWindow.sourceLatest",
  crash: "logWindow.sourceCrash",
  history: "logWindow.sourceHistory",
};

/** 下拉里的一个日志来源选项 */
interface SourceOption {
  /** 日志绝对路径；空串表示实时运行日志 */
  value: string;
  /** 列表里显示的文件名，运行日志用本地化文案 */
  label: string;
}

/** 一个分组及其过滤后可选项 */
interface SourceSection {
  /** 分组键 */
  key: GroupKey;
  /** 当前语言的分组标题 */
  label: string;
  /** 组内可选项，非空 */
  items: SourceOption[];
}

const props = defineProps<{
  /** 全部日志文件绝对路径，即 log_get_files 的返回 */
  files: string[];
  /** 选中的来源；空串表示实时运行日志 */
  modelValue: string;
}>();

const emit = defineEmits<{
  /** v-model 回写：新选中的来源，空串表示实时运行日志 */
  (e: "update:modelValue", value: string): void;
}>();

/** 浮层与窗口边缘的最小距离，单位 px */
const EDGE = 8;
/** 浮层与触发按钮之间的缝隙，单位 px */
const GAP = 4;
/** 下拉最小宽度，单位 px：容得下搜索框与两个日期框 */
const MENU_MIN_W = 380;
/** 下方至少还能放这么高才继续向下弹，单位 px */
const DROP_MIN = 180;

/** 浮层是否展开 */
const open = ref(false);
/** 文件名搜索词 */
const query = ref("");
/** 起始日期，YYYY-MM-DD；空串表示不限 */
const fromDate = ref("");
/** 结束日期，YYYY-MM-DD；空串表示不限 */
const toDate = ref("");
/** 各分组是否折叠；首次打开全部展开 */
const collapsed = reactive<Record<GroupKey, boolean>>({ latest: false, crash: false, history: false });
/** 键盘高亮项的 value；null 表示没有 */
const active = ref<string | null>(null);
/** 浮层 fixed 坐标，挂到 body 后现算 */
const menuStyle = ref<Record<string, string>>({});

const rootEl = ref<HTMLDivElement | null>(null);
const btnEl = ref<HTMLButtonElement | null>(null);
const menuEl = ref<HTMLElement | null>(null);
const listEl = ref<HTMLElement | null>(null);
const searchRef = ref<{ focus: () => void } | null>(null);

/** 取绝对路径里的文件名 */
function labelOf(path: string): string {
  return path.replace(/\\/g, "/").split("/").pop() ?? path;
}

/** 关闭态触发按钮上的文字 */
const currentLabel = computed(() =>
  props.modelValue === "" ? t("logWindow.runLog") : labelOf(props.modelValue),
);

/** 是否设置了任何过滤条件（搜索 / 起始日期 / 结束日期） */
const hasFilter = computed(() =>
  query.value.trim() !== "" || fromDate.value !== "" || toDate.value !== "",
);

/** 按搜索与日期筛过、仍可选项的分组，顺序即 GROUP_KEYS */
const visibleSections = computed<SourceSection[]>(() => {
  const grouped = groupLogFiles(props.files);
  const q = query.value.trim().toLowerCase();
  const dateOn = fromDate.value !== "" || toDate.value !== "";
  const inRange = (path: string) => {
    const day = logFileDay(path);
    if (day === null) return false;
    if (fromDate.value !== "" && day < fromDate.value) return false;
    if (toDate.value !== "" && day > toDate.value) return false;
    return true;
  };
  const sections: SourceSection[] = [];
  for (const key of GROUP_KEYS) {
    const label = t(GROUP_LABEL_KEYS[key]);
    let items: SourceOption[] = grouped[key].map((path) => ({ value: path, label: labelOf(path) }));
    if (key === "latest") {
      items.unshift({ value: "", label: t("logWindow.runLog") });
    } else if (dateOn) {
      items = items.filter((item) => inRange(item.value));
    }
    // 搜索命中分组标题时保留整组，否则逐项按文件名过滤
    if (q && !label.toLowerCase().includes(q)) {
      items = items.filter((item) => item.label.toLowerCase().includes(q));
    }
    if (items.length) sections.push({ key, label, items });
  }
  return sections;
});

/** 当前展开着的可选项；键盘上下移动只走这些，折叠组不参与 */
const visibleOptions = computed<SourceOption[]>(() =>
  visibleSections.value.flatMap((section) => (collapsed[section.key] ? [] : section.items)),
);

/** 浮层顶端能到的最低处：压在标题栏下面，别盖住窗口拖动区 */
function topLimit(): number {
  const raw = getComputedStyle(document.documentElement).getPropertyValue("--titlebar-h");
  const bar = parseFloat(raw);
  return EDGE + (Number.isFinite(bar) ? bar : 0);
}

/** 按触发按钮的位置算浮层坐标并封顶高度，浮层自己滚出余量 */
function place() {
  const btn = btnEl.value;
  const menu = menuEl.value;
  if (!btn || !menu) return;
  const rect = btn.getBoundingClientRect();
  const width = Math.min(Math.max(rect.width, MENU_MIN_W), window.innerWidth - EDGE * 2);
  let left = rect.left;
  if (left + width > window.innerWidth - EDGE) left = rect.right - width;
  left = Math.max(EDGE, Math.min(left, window.innerWidth - width - EDGE));
  const list = listEl.value;
  // 被 max-height 裁掉的那截加回来，才是"不限高时"的整高
  const hidden = list ? Math.max(0, list.scrollHeight - list.clientHeight) : 0;
  const natural = menu.offsetHeight + hidden;
  if (natural <= 0) return;
  const below = window.innerHeight - rect.bottom - GAP - EDGE;
  const minTop = topLimit();
  const above = rect.top - GAP - minTop;
  // 下面能露出 DROP_MIN 就不往上翻：整高放不下时向下滚动，更符合预期
  const up = below < DROP_MIN && above > below;
  const maxHeight = Math.max(160, Math.min(natural, up ? above : below));
  menuStyle.value = {
    left: `${left}px`,
    width: `${width}px`,
    maxHeight: `${maxHeight}px`,
    ...(up
      ? { bottom: `${window.innerHeight - rect.top + GAP}px` }
      : { top: `${rect.bottom + GAP}px` }),
  };
}

/** 把键盘高亮项滚进视野 */
function revealActive() {
  menuEl.value?.querySelector<HTMLElement>(".source-option.is-active")?.scrollIntoView({ block: "nearest" });
}

/** 打开 / 收起浮层 */
async function toggle() {
  if (open.value) {
    close(true);
    return;
  }
  const rect = btnEl.value?.getBoundingClientRect();
  if (rect) {
    menuStyle.value = {
      left: `${rect.left}px`,
      top: `${rect.bottom + GAP}px`,
      width: `${Math.max(rect.width, MENU_MIN_W)}px`,
    };
  }
  open.value = true;
  await nextTick();
  place();
  active.value = visibleOptions.value.some((option) => option.value === props.modelValue)
    ? props.modelValue
    : visibleOptions.value[0]?.value ?? null;
  await nextTick();
  revealActive();
  searchRef.value?.focus();
}

/**
 * 收起浮层
 *
 * - `restoreFocus`: 选完 / 按 Esc 时把焦点还给触发按钮；点外面收起时不抢焦点
 */
function close(restoreFocus = false) {
  if (!open.value) return;
  open.value = false;
  if (restoreFocus) btnEl.value?.focus({ preventScroll: true });
}

/** 选中一个日志来源 */
function pick(value: string) {
  emit("update:modelValue", value);
  close(true);
}

/** 展开 / 收起一个分组 */
function toggleGroup(key: GroupKey) {
  collapsed[key] = !collapsed[key];
}

/** 清空搜索与日期筛选 */
function resetFilters() {
  query.value = "";
  fromDate.value = "";
  toDate.value = "";
}

/** 键盘上下移动高亮项 */
function moveActive(delta: number) {
  const options = visibleOptions.value;
  if (!options.length) return;
  const at = options.findIndex((option) => option.value === active.value);
  const next = at < 0 ? 0 : (at + delta + options.length) % options.length;
  active.value = options[next].value;
  revealActive();
}

/** 浮层内的键盘：上下选、回车确认、Esc 收起 */
function onMenuKeydown(e: KeyboardEvent) {
  if (e.isComposing || e.keyCode === 229) return;
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === "Escape") {
    e.stopPropagation();
    close(true);
    return;
  }
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    e.stopPropagation();
    moveActive(e.key === "ArrowDown" ? 1 : -1);
    searchRef.value?.focus();
    return;
  }
  if (e.key === "Enter") {
    // 按钮自己处理回车（选中、折叠、日期、清除筛选）
    if (e.target instanceof HTMLButtonElement) return;
    e.preventDefault();
    e.stopPropagation();
    const option = visibleOptions.value.find((item) => item.value === active.value);
    if (option) pick(option.value);
  }
}

/** 焦点不在浮层里时的 Esc：日历弹层开着先让它收，下一次才收来源浮层 */
function onDocKeydown(e: KeyboardEvent) {
  if (e.key !== "Escape" || !open.value) return;
  if (document.querySelector(".dp-pop")) return;
  close(true);
}

/** 点浮层外面收起；浮层挂在 body 上，根元素、浮层与日历弹层都要判 */
function onDocPointerDown(e: PointerEvent) {
  if (!open.value) return;
  const target = e.target as Node | null;
  if (!target) return;
  if (rootEl.value?.contains(target) || menuEl.value?.contains(target)) return;
  if (target instanceof Element && target.closest(".dp-pop")) return;
  close();
}

/** 页面滚动时收起：fixed 坐标不会跟着内容走；浮层与日历自己内部滚不算 */
function onScroll(e: Event) {
  if (!open.value) return;
  const target = e.target;
  if (target instanceof Node && menuEl.value?.contains(target)) return;
  if (target instanceof Element && target.closest(".dp-pop")) return;
  close();
}

/** 窗口大小变了：重新摆位，不用收起来 */
function onResize() {
  if (open.value) place();
}

/** 过滤条件变了：匹配项可能落在折叠组里，全部展开再重排高亮 */
function onFilterChange() {
  if (!open.value) return;
  collapsed.latest = false;
  collapsed.crash = false;
  collapsed.history = false;
  active.value = visibleOptions.value[0]?.value ?? null;
  void nextTick(revealActive);
}

watch([query, fromDate, toDate], onFilterChange);

// 收起组或列表刷新后，高亮项可能已被滤掉：挪到第一个可见项
watch(visibleOptions, (options) => {
  if (!open.value) return;
  if (!options.some((option) => option.value === active.value)) {
    active.value = options[0]?.value ?? null;
  }
});

onMounted(() => {
  document.addEventListener("pointerdown", onDocPointerDown, true);
  document.addEventListener("keydown", onDocKeydown);
  window.addEventListener("scroll", onScroll, true);
  window.addEventListener("resize", onResize);
});

onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", onDocPointerDown, true);
  document.removeEventListener("keydown", onDocKeydown);
  window.removeEventListener("scroll", onScroll, true);
  window.removeEventListener("resize", onResize);
});
</script>

<template>
  <div ref="rootEl" class="log-source-select">
    <button ref="btnEl" type="button" class="field-select source-btn" :class="{ open }"
      :title="currentLabel" :aria-label="t('logWindow.sourceTip')" aria-haspopup="listbox"
      :aria-expanded="open" aria-keyshortcuts="Enter Space" @click="toggle">
      <span class="source-label">{{ currentLabel }}</span>
    </button>

    <Teleport to="body">
      <Transition name="drop">
        <div v-if="open" ref="menuEl" class="source-menu" :style="menuStyle"
          :aria-label="t('logWindow.sourceTip')" @keydown="onMenuKeydown">
          <div class="picker-filters">
            <SearchBox ref="searchRef" v-model="query" width="100%"
              :placeholder="t('logWindow.searchSource')">
              <!-- 输入框右端的 X：清的是搜索与日期这一整组筛选条件，不是只清搜索词 -->
              <template #drop>
                <button v-if="hasFilter" type="button" class="input-clear filter-clear"
                  :aria-label="t('logWindow.filterReset')" v-tip="t('logWindow.filterReset')"
                  @click="resetFilters">
                  <GlyphIcon name="close" :size="12" />
                </button>
              </template>
            </SearchBox>
            <div class="date-fields" :title="t('logWindow.dateFilterHint')">
              <div class="date-cell">
                <BaseDatePicker v-model="fromDate" :max="toDate" :aria-label="t('logWindow.dateFrom')"
                  :placeholder="t('logWindow.dateFrom')" />
              </div>
              <span class="date-sep" aria-hidden="true">–</span>
              <div class="date-cell">
                <BaseDatePicker v-model="toDate" :min="fromDate" :aria-label="t('logWindow.dateTo')"
                  :placeholder="t('logWindow.dateTo')" />
              </div>
            </div>
          </div>

          <div ref="listEl" class="source-list">
            <p v-if="!visibleSections.length" class="source-empty">{{ t("logWindow.noMatch") }}</p>
            <section v-for="section in visibleSections" :key="section.key" class="source-section">
              <button type="button" class="group-head" :aria-expanded="!collapsed[section.key]"
                :aria-controls="'log-source-group-' + section.key" @click="toggleGroup(section.key)">
                <GlyphIcon class="group-chevron" :class="{ collapsed: collapsed[section.key] }"
                  name="chevron-down" :size="13" />
                <span class="group-name">{{ section.label }}</span>
                <span class="group-count">{{ section.items.length }}</span>
              </button>
              <div v-show="!collapsed[section.key]" :id="'log-source-group-' + section.key" class="group-items">
                <button v-for="option in section.items" :key="option.value" type="button"
                  class="source-option"
                  :class="{ 'is-selected': option.value === modelValue, 'is-active': option.value === active }"
                  :title="option.label" :aria-selected="option.value === modelValue"
                  @mouseenter="active = option.value" @click="pick(option.value)">
                  {{ option.label }}
                </button>
              </div>
            </section>
          </div>
        </div>
      </Transition>
    </Teleport>
  </div>
</template>

<style scoped>
.log-source-select {
  position: relative;
}

/* 触发按钮借 .field-select 的外观，这里只补 flex 对齐与单行省略 */
.source-btn {
  display: flex;
  align-items: center;
  width: 100%;
  gap: 8px;
  text-align: left;
  overflow: hidden;
  white-space: nowrap;
}

.source-btn.open {
  border-color: var(--accent);
}

.source-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 浮层：fixed 坐标由 place() 现算；挂到 body 后不受父级 overflow 裁切。
   层级 250：挂 body 的弹层，要盖过模态里的控件，低于全局提示 */
.source-menu {
  position: fixed;
  z-index: 250;
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px;
  overflow: hidden;
  background: var(--bg-modal);
  border: 1px solid var(--border);
  border-radius: 12px;
  box-shadow: var(--shadow-lg);
}

.picker-filters {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 2px 2px 4px;
}

/* SearchBox 自带的清空只清搜索词；这里统一用输入框右端同一枚 X 清整组筛选，
   内置那枚隐藏，免得两个 X 挨在一起 */
.picker-filters :deep(.sb-clear) {
  display: none;
}

.filter-clear {
  position: absolute;
  top: 50%;
  right: 6px;
  transform: translateY(-50%);
}

.date-fields {
  display: flex;
  align-items: center;
  gap: 6px;
}

.date-cell {
  flex: 1;
  min-width: 0;
}

.date-sep {
  flex: none;
  color: var(--text-dim);
  font-size: 12.5px;
}

/* 列表是浮层里唯一可滚的地方，滚动不把余量传给页面 */
.source-list {
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 2px;
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-gutter: stable;
}

.source-section {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

/* 分组标题即折叠开关；箭头向下为展开、朝右为收起 */
.group-head {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  height: 28px;
  padding: 0 6px;
  border: none;
  border-radius: var(--ctl-radius);
  background: transparent;
  color: var(--text-dim);
  font-family: inherit;
  font-size: 11.5px;
  font-weight: 600;
  text-align: left;
  cursor: pointer;
}

.group-head:hover {
  background: var(--bg-hover);
}

.group-chevron {
  flex: none;
  transition: transform 0.15s var(--ease-in-out);
}

.group-chevron.collapsed {
  transform: rotate(-90deg);
}

.group-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.group-count {
  margin-left: auto;
  color: var(--text-dim);
  font-size: 10.5px;
  font-weight: 400;
  font-variant-numeric: tabular-nums;
}

.group-items {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.source-option {
  width: 100%;
  padding: 4px 8px;
  border: none;
  border-radius: var(--ctl-radius);
  background: transparent;
  color: var(--text);
  font-family: inherit;
  font-size: 12.5px;
  line-height: 20px;
  text-align: left;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  cursor: pointer;
}

.source-option:hover,
.source-option.is-active {
  background: var(--bg-hover);
}

.source-option.is-selected {
  background: var(--accent-soft);
  outline: 1px solid var(--accent-border);
  outline-offset: -1px;
}

.source-empty {
  padding: 16px 10px;
  color: var(--text-dim);
  font-size: 12.5px;
  text-align: center;
}
</style>
