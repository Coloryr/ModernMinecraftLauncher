<script setup lang="ts">
// 主窗口 / 资源管理 / 设置共用的全局搜索入口
//
// 默认是标题栏里的一枚放大镜图标键：点开后原地展开搜索框，输入内容在下方下拉里列出指令；
// 输入框内右侧还有一枚「在弹窗中搜索」按钮，点它把当前输入带进 GlobalSearchModal 弹窗搜索。
// 在主窗口、资源管理与设置窗口里连续单独按两次 Shift 也会直接打开这个搜索弹窗。
// 三个窗口共用这一份组件，外观与交互不另写第二套。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { t } from "../lib/i18n";
import { filterGlobalCommands, matchedKeywordOf, type GlobalSearchCommand } from "../lib/globalSearch";
import BaseButton from "./ui/BaseButton.vue";
import GlyphIcon from "./ui/GlyphIcon.vue";
import HighlightText from "./ui/HighlightText.vue";
import SearchBox from "./ui/SearchBox.vue";
import GlobalSearchModal from "../windows/main/GlobalSearchModal.vue";
import { createDoubleShiftDetector } from "../lib/doubleShift";
import { usePageActive } from "../lib/pageActive";

const props = withDefaults(
  defineProps<{
    /** 全部可搜索指令，已本地化并按当前窗口上下文构建 */
    commands: GlobalSearchCommand[];
    /** 当前实例名；没有选中实例时为空串 */
    instanceName?: string;
    /** 入口样式：topbar 用主窗口顶栏方形图标键，titlebar 用标题栏 icon-btn-head */
    variant?: "topbar" | "titlebar";
    /** 展开后的输入框宽度，CSS 长度 */
    width?: string;
  }>(),
  {
    instanceName: "",
    variant: "titlebar",
    width: "320px",
  },
);

const emit = defineEmits<{
  /** 搜索界面打开（展开输入框或打开弹窗）时通知父窗口刷新实例上下文 */
  (e: "open"): void;
}>();

/** 搜索界面是否处于活动状态（展开输入框或弹窗打开）；主窗口据此隐藏顶栏右侧图标按钮 */
const searching = defineModel<boolean>("searching", { default: false });

/** 是否已展开为标题栏输入框 */
const expanded = ref(false);
/** 是否打开了弹窗搜索 */
const modalOpen = ref(false);
/** 打开弹窗时带过去的搜索词 */
const modalQuery = ref("");
/** 标题栏输入框里的原始搜索词 */
const query = ref("");
/** 键盘 / 悬停高亮的指令下标，指向筛选后的列表 */
const active = ref(0);
/** 组件根节点，用来判断点击是否落在搜索区域外 */
const rootRef = ref<HTMLElement | null>(null);
/** 展开后把焦点交给输入框 */
const inputRef = ref<InstanceType<typeof SearchBox> | null>(null);
/** 下拉结果容器，键盘移动时把高亮行滚进视口 */
const listRef = ref<HTMLElement | null>(null);
/** 双击 Shift 判定器 */
const doubleShift = createDoubleShiftDetector();
/** 所属页面是否在前台；单窗口模式下常驻主页面在后台不响应快捷键 */
const pageActive = usePageActive();

/** 输入框是否展开（弹窗打开时标题栏输入框收起） */
const boxOpen = computed(() => expanded.value && !modalOpen.value);

/** 外层占位：展开时立刻占到最终输入框宽度（不做宽度动画，避免过渡帧挤到窗口按钮），其余保持图标键宽度；弹窗打开时图标键留在原位显示选中态 */
const rootWidth = computed(() => (boxOpen.value ? props.width : "var(--ctl-h)"));

/** 槽位宽度与占位一致；展开 / 收起只做透明度淡入淡出 */
const slotWidth = computed(() => rootWidth.value);

/** 当前输入命中的指令，保持原有顺序 */
const filtered = computed(() => filterGlobalCommands(props.commands, query.value));

/** 下拉渲染行：命中的指令与只命中别名时要补显示的别名 */
const rows = computed(() =>
  filtered.value.map((command) => ({
    command,
    keyword: matchedKeywordOf(command, query.value),
  })),
);

/** 有输入时才展开下拉；弹窗打开时收起标题栏下拉 */
const showDrop = computed(() => expanded.value && !modalOpen.value && query.value.trim().length > 0);

/** 第一条可执行的指令下标，找不到时回 0 */
function firstEnabledIndex(list: GlobalSearchCommand[]): number {
  const index = list.findIndex((item) => item.enabled);
  return index < 0 ? 0 : index;
}

/** 输入变化时回到第一条可执行结果 */
function onInput(value: string) {
  query.value = value;
  active.value = firstEnabledIndex(filterGlobalCommands(props.commands, value));
}

/** 上下移动高亮，跳过不可执行的指令 */
function move(step: number) {
  const list = filtered.value;
  if (!list.length) return;
  let index = active.value;
  for (let count = 0; count < list.length; count += 1) {
    index = (index + step + list.length) % list.length;
    if (list[index].enabled) {
      active.value = index;
      if (showDrop.value) void scrollActiveIntoView();
      return;
    }
  }
}

/** 鼠标移到某一行：只有可执行的才更新高亮 */
function hover(index: number, command: GlobalSearchCommand) {
  if (command.enabled) active.value = index;
}

/** 把当前高亮行滚进下拉视口；只动下拉自己的 scrollTop，不带动页面 */
async function scrollActiveIntoView() {
  await nextTick();
  const list = listRef.value;
  const el = list?.querySelector<HTMLElement>(`[data-index="${active.value}"]`);
  if (!list || !el) return;
  const listRect = list.getBoundingClientRect();
  const elRect = el.getBoundingClientRect();
  if (elRect.top < listRect.top) list.scrollTop -= listRect.top - elRect.top;
  else if (elRect.bottom > listRect.bottom) list.scrollTop += elRect.bottom - listRect.bottom;
}

/** 收起标题栏输入框并清空本次输入 */
function collapse() {
  expanded.value = false;
  query.value = "";
  active.value = 0;
}

/** 点放大镜：弹窗开着时收起弹窗，否则原地展开标题栏搜索框并聚焦 */
async function openInline() {
  if (modalOpen.value) {
    closeModal();
    return;
  }
  emit("open");
  expanded.value = true;
  await nextTick();
  inputRef.value?.focus();
}

/** 打开搜索弹窗
 *
 * - `text`: 带入弹窗输入框的初始搜索词
 */
function showModal(text: string) {
  modalQuery.value = text;
  modalOpen.value = true;
  expanded.value = false;
  query.value = "";
  active.value = 0;
  doubleShift.reset();
  emit("open");
}

/** 点输入框内的弹窗按钮：把当前输入带进弹窗搜索 */
function openModal() {
  if (!expanded.value) return;
  showModal(query.value.trim());
}

/** 双击 Shift：直接打开搜索弹窗；标题栏输入框已展开时把当前输入带进去 */
function openModalByShortcut() {
  if (modalOpen.value) return;
  showModal(expanded.value ? query.value.trim() : "");
}

/** 关闭弹窗搜索 */
function closeModal() {
  modalOpen.value = false;
  modalQuery.value = "";
  doubleShift.reset();
}

/** 执行指令：先收起搜索界面，再交给指令自己处理错误 */
function execute(command: GlobalSearchCommand | undefined) {
  if (!command || !command.enabled) return;
  collapse();
  void command.run();
}

/** 标题栏输入框键盘：↑/↓ 选择、Enter 执行、Esc 先清输入再收起 */
function onKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    if (query.value) {
      query.value = "";
      active.value = 0;
    } else {
      collapse();
    }
    return;
  }
  if (event.key === "ArrowDown") {
    event.preventDefault();
    move(1);
    return;
  }
  if (event.key === "ArrowUp") {
    event.preventDefault();
    move(-1);
    return;
  }
  if (event.key === "Enter") {
    event.preventDefault();
    execute(rows.value[active.value]?.command);
  }
}

/** 点击搜索区域外时收起标题栏输入框；弹窗打开时由弹窗自己处理 */
function onDocumentPointerDown(event: PointerEvent) {
  if (!expanded.value || modalOpen.value) return;
  const target = event.target as Node | null;
  if (rootRef.value && target && rootRef.value.contains(target)) return;
  collapse();
}

/** 双击 Shift 快捷键：已有弹窗、页面不在前台或正在输入法组合时不触发 */
function onShortcutKeyDown(event: KeyboardEvent) {
  if (event.isComposing || modalOpen.value || !pageActive.value || document.querySelector(".modal-mask")) {
    doubleShift.reset();
    return;
  }
  if (!doubleShift.keydown(event)) return;
  event.preventDefault();
  openModalByShortcut();
}

/** 窗口失焦时丢掉第一次 Shift 的记录，回来再按不接成双击 */
function onShortcutBlur() {
  doubleShift.reset();
}

// 快捷键只在本页面处于前台时挂在 document 上：单窗口模式下主页面被 KeepAlive 停用后要摘掉
watch(
  pageActive,
  (active) => {
    if (active) {
      document.addEventListener("keydown", onShortcutKeyDown, true);
      window.addEventListener("blur", onShortcutBlur);
    } else {
      document.removeEventListener("keydown", onShortcutKeyDown, true);
      window.removeEventListener("blur", onShortcutBlur);
      doubleShift.reset();
    }
  },
  { immediate: true },
);

onMounted(() => {
  document.addEventListener("pointerdown", onDocumentPointerDown, true);
});

onUnmounted(() => {
  document.removeEventListener("pointerdown", onDocumentPointerDown, true);
  document.removeEventListener("keydown", onShortcutKeyDown, true);
  window.removeEventListener("blur", onShortcutBlur);
});

// 指令列表或查询变化后，高亮不能停在不可执行的条目上
watch(
  filtered,
  (list) => {
    if (!list.length) {
      active.value = 0;
      return;
    }
    if (active.value >= list.length || !list[active.value]?.enabled) {
      active.value = firstEnabledIndex(list);
    }
  },
  { immediate: true },
);

// 只在结果集变化（输入 / 指令更新）时把高亮行滚进视口；鼠标悬停只改高亮，不触发滚动
watch(rows, () => {
  if (showDrop.value) void scrollActiveIntoView();
});

watch(
  [expanded, modalOpen],
  ([isExpanded, isModalOpen]) => {
    searching.value = isExpanded || isModalOpen;
  },
  { immediate: true },
);

</script>

<template>
  <div ref="rootRef" class="gs-control" :class="{ 'is-open': boxOpen }" :style="{ width: rootWidth }">
    <div class="gs-slot" :style="{ width: slotWidth }">
      <Transition name="gs-trigger">
        <button v-if="!expanded && props.variant === 'topbar'" key="topbar-trigger" type="button"
          class="topbar-icon-btn" :class="{ pressed: modalOpen }" :aria-pressed="modalOpen"
          v-tip="t('globalSearch.openTip')" :aria-label="t('globalSearch.open')" @click="openInline">
          <GlyphIcon name="search" :size="17" />
        </button>
        <BaseButton v-else-if="!expanded" key="titlebar-trigger" size="sm" :variant="modalOpen ? 'accent' : 'ghost'"
          class="icon-btn-head" :aria-pressed="modalOpen" v-tip="t('globalSearch.openTip')"
          :aria-label="t('globalSearch.open')" @click="openInline">
          <GlyphIcon name="search" :size="15" :weight="1.8" />
        </BaseButton>
      </Transition>

      <SearchBox class="gs-box" :inert="boxOpen ? undefined : true" :model-value="query"
        :placeholder="t('globalSearch.placeholderInline')" width="100%" :clear-label="t('common.clearSearch')"
        @update:model-value="onInput" @keydown="onKey">
        <template #action>
          <button type="button" class="input-clear gs-action" v-tip="t('globalSearch.openModal')"
            :aria-label="t('globalSearch.openModal')" @mousedown.prevent @click="openModal">
            <GlyphIcon name="maximize" :size="12" />
          </button>
        </template>
        <template #drop>
          <div v-if="showDrop" ref="listRef" class="gs-drop" role="listbox" :aria-label="t('globalSearch.open')">
            <button v-for="(row, index) in rows" :key="row.command.id" type="button" role="option" :data-index="index"
              class="gs-item" :class="{ 'is-active': index === active, 'is-disabled': !row.command.enabled }"
              :disabled="!row.command.enabled" :aria-selected="index === active" @mouseenter="hover(index, row.command)"
              @mousedown.prevent @click="execute(row.command)">
              <span class="gs-item-icon">
                <GlyphIcon :name="row.command.icon" :size="15" />
              </span>
              <span class="gs-item-body">
                <span class="gs-item-title">
                  <HighlightText :text="row.command.title" :query="query" />
                </span>
                <span v-if="row.command.subtitle" class="gs-item-sub">
                  <HighlightText :text="row.command.subtitle" :query="query" />
                </span>
                <span v-if="row.keyword" class="gs-item-hit">
                  <span>{{ t("globalSearch.matchedKeyword") }}</span>
                  <HighlightText :text="row.keyword" :query="query" />
                </span>
              </span>
              <span class="gs-item-group">{{ row.command.group }}</span>
            </button>
            <div v-if="!rows.length" class="empty-tip gs-empty">{{ t("globalSearch.empty", { query: query.trim() }) }}</div>
          </div>
        </template>
      </SearchBox>
    </div>

    <GlobalSearchModal v-if="modalOpen" :commands="props.commands" :instance-name="props.instanceName"
      :initial-query="modalQuery" @close="closeModal" />
  </div>
</template>

<style scoped>
.gs-control {
  position: relative;
  display: flex;
  align-items: center;
  flex: 0 0 auto;
  height: var(--ctl-h);
}

/* 槽位右对齐锚定在外层占位右边缘：宽度直接切到最终值，仅输入框做透明度淡入 */
.gs-slot {
  position: absolute;
  top: 50%;
  right: 0;
  transform: translateY(-50%);
  display: flex;
  flex: 0 0 auto;
  justify-content: flex-end;
  align-items: center;
  height: var(--ctl-h);
}

/* 只用透明度：缩放会让 32px 按钮出现时变矮并在恢复高度时看着向上移动 */
.gs-trigger-enter-active,
.gs-trigger-leave-active {
  transition: opacity 0.12s var(--ease-out);
}

.gs-trigger-enter-from,
.gs-trigger-leave-to {
  opacity: 0;
}

/* 展开时图标键立即让位，输入框随后淡入；收起时图标键淡入 */
.gs-trigger-leave-active {
  transition: none;
}

.gs-slot .gs-box {
  position: absolute;
  inset: 0;
  width: 100%;
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  transition:
    opacity 0.15s var(--ease-out),
    visibility 0s linear 0.15s;
}

.gs-control:not(.is-open) .gs-slot .gs-box {
  transition: none;
}

.gs-control.is-open .gs-slot .gs-box {
  opacity: 1;
  visibility: visible;
  pointer-events: auto;
  transition:
    opacity 0.15s var(--ease-out),
    visibility 0s linear 0s;
}

/* 输入框内的弹窗搜索键：与清空键同一枚 20px 图标键，摆在最右侧；清空键挪到它左边 */
.gs-action {
  position: absolute;
  top: 50%;
  right: 6px;
  transform: translateY(-50%);
}

:deep(.search-box.has-action .sb-clear) {
  right: 30px;
}

/* 标题栏下拉：与设置项搜索同一套底色 / 描边 / 阴影，宽度跟随输入框 */
.gs-drop {
  position: absolute;
  z-index: 40;
  top: calc(100% + 6px);
  left: 0;
  right: 0;
  max-height: 320px;
  overflow-y: auto;
  padding: 4px;
  background: var(--bg-solid);
  border: 1px solid var(--border);
  border-radius: 10px;
  box-shadow: var(--shadow-lg);
}

.gs-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 8px 10px;
  border: 0;
  border-radius: var(--ctl-radius);
  background: transparent;
  color: var(--text);
  font-family: inherit;
  font-size: var(--ctl-font);
  text-align: left;
  cursor: pointer;
}

.gs-item:hover:not(:disabled),
.gs-item.is-active {
  background: var(--accent-soft);
}

.gs-item.is-disabled {
  opacity: 0.55;
  cursor: default;
}

.gs-item-icon {
  display: flex;
  flex-shrink: 0;
  color: var(--text-dim);
}

.gs-item.is-active .gs-item-icon,
.gs-item.is-active .gs-item-title {
  color: var(--accent);
}

.gs-item-body {
  display: flex;
  flex: 1 1 auto;
  min-width: 0;
  flex-direction: column;
  gap: 2px;
}

.gs-item-title {
  font-weight: 600;
  font-size: var(--ctl-font);
}

.gs-item-sub,
.gs-item-hit,
.gs-item-group {
  font-size: 11.5px;
  color: var(--text-dim);
}

.gs-item-hit {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.gs-item-group {
  flex-shrink: 0;
  white-space: nowrap;
}

.gs-empty {
  padding: 12px 8px;
}
</style>
