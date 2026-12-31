<script setup lang="ts">
// 截图分类：网格 + 大图预览
//
// 预览是**本分类自己的视图状态**：打开哪张、删掉后要不要跟着关掉，所以留在这一层，
// 不往上塞进窗口级 composable；删除 / 清空的确认走共用的 ops。
// 放大效果用共用的 `ImagePreview`，与「下载整合包」项目详情同一套。
//
// 多选与右键菜单与其它分类同一套（见 useRowSelect / RowMenu），只是这一分类是自绘的
// 网格而不是列表行：勾选框浮在格子左上角，点格子在多选状态下才是加选，见 onCellClick。
// 格子上的悬停删除按钮已撤掉 —— 单行动作统一走右键菜单。
import { computed, onBeforeUnmount, onMounted, onUnmounted, ref, watch } from "vue";
import AsyncImage from "../../../components/ui/AsyncImage.vue";
import ImagePreview from "../../../components/ui/ImagePreview.vue";
import EmptyState from "../../../components/ui/EmptyState.vue";
import { t } from "../../../lib/i18n";
import { showToast } from "../../../lib/toast";
import { showError } from "../../../lib/errorDialog";

import { previewOriginOf, type PreviewOrigin } from "../../../lib/previewOrigin";
import { clearScreenshots, deleteScreenshot } from "../../../lib/api";
import ContentHead from "./ContentHead.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import RowMenu, { type RowMenuItem } from "../../../components/ui/RowMenu.vue";
import { useRowSelect } from "../composables/useRowSelect";
import { createListScroll, visibleWindow } from "../../../composables/useVirtualRows";
import type { useResourceData } from "../composables/useResourceData";
import type { useResourceOps } from "../composables/useResourceOps";
import type { ScreenshotItemDto } from "../../../lib/bindings";

/** 格子最小宽度，单位 px；与 `.shot-grid` 的 minmax 同源 */
const SHOT_MIN_W = 150;
/** 格子间距，单位 px；与 `.shot-grid` 的 gap 同源 */
const SHOT_GAP = 10;

const props = defineProps<{
  /** 数据层，截图列表、加载态与截图地址从这里取 */
  data: ReturnType<typeof useResourceData>;
  /** 共用操作层，确认弹窗与打开目录从这里取 */
  ops: ReturnType<typeof useResourceOps>;
}>();

const { shots, instanceUuid, loading, listReady, switching, shotUrl } = props.data;
const { busy, act, askConfirm, askDelete, openFolder } = props.ops;

/** 滚动容器：截图列表这一个滚动区 */
const listEl = ref<HTMLElement | null>(null);
/** 网格本身：它的内容宽度决定一排几个，顶边决定窗口从哪儿算 */
const gridEl = ref<HTMLElement | null>(null);

const scroll = createListScroll();

/** 网格内容宽度，单位 px；列数由它算 */
const gridWidth = ref(0);

/** 一排几个：与 `.shot-grid` 的 `repeat(auto-fill, minmax(150px, 1fr))` 同一算法 */
const columns = computed(() => {
  const width = gridWidth.value;
  if (width <= 0) return 1;
  return Math.max(1, Math.floor((width + SHOT_GAP) / (SHOT_MIN_W + SHOT_GAP)));
});

/** 一排占的高度，单位 px：格子被拉成一列那么宽，里面是 16:9 的图，外加上下各 1px 边框
    （全局 `box-sizing: border-box`，所以图宽是列宽减 2px） */
const rowH = computed(() => {
  const width = gridWidth.value;
  const colW = (width - (columns.value - 1) * SHOT_GAP) / columns.value;
  return Math.max(1, colW - 2) * (9 / 16) + 2;
});

/** 总共几排 */
const totalRows = computed(() => Math.ceil(shots.value.length / columns.value));

/** 当前该渲染哪几排；没量到元素时整屏都渲染，别把格子藏没了 */
const win = computed(() => {
  const el = gridEl.value;
  const container = scroll.container.value;
  if (!el || !container || !shots.value.length) {
    return { start: 0, end: totalRows.value, padTop: 0, padBottom: 0 };
  }
  const rootTop =
    el.getBoundingClientRect().top - container.getBoundingClientRect().top + container.scrollTop;
  return visibleWindow({
    scrollTop: scroll.top.value,
    viewHeight: scroll.height.value,
    rootTop,
    count: totalRows.value,
    rowH: rowH.value,
    gap: SHOT_GAP,
  });
});

/** 要渲染的格子下标区间：整排对齐，免得半排格子缺一半 */
const from = computed(() => win.value.start * columns.value);
const to = computed(() => Math.min(win.value.end * columns.value, shots.value.length));

/** 上下留白：藏起来的排数按估值撑高，滚动条长度与位置不变 */
const padTop = computed(() => win.value.padTop);
const padBottom = computed(() => win.value.padBottom);

let gridObserver: ResizeObserver | null = null;

/** 网格出现 / 换一个时重新量宽度：列数由它算 */
watch(
  gridEl,
  (el) => {
    gridObserver?.disconnect();
    gridWidth.value = el?.clientWidth ?? 0;
    if (el) {
      gridObserver = new ResizeObserver(() => {
        gridWidth.value = el.clientWidth;
      });
      gridObserver.observe(el);
    }
  },
  { immediate: true, flush: "post" },
);

onMounted(() => scroll.attach(listEl.value));
onBeforeUnmount(() => gridObserver?.disconnect());

/** 当前预览的截图，`null` 表示没开大图 */
const preview = ref<ScreenshotItemDto | null>(null);

/** 大图地址，空串 = 收起。组件常驻、靠这个空串收起来，关闭时才有退场动画 */
const previewSrc = computed(() => (preview.value ? shotUrl(preview.value) : ""));

/** 展开起点：被点的那张缩略图的位置，大图从那儿飞过去；null = 直接淡入 */
const previewOrigin = ref<PreviewOrigin | null>(null);

/**
 * Esc 关掉大图
 *
 * `ImagePreview` 自己不处理 Esc，上层可能还有别的 Esc 语义，见那个组件的说明；
 * 所以这里挂一份，且只在开着预览时才挂监听。
 */
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") preview.value = null;
}

watch(preview, (val) => {
  if (val) window.addEventListener("keydown", onKey);
  else window.removeEventListener("keydown", onKey);
});

onUnmounted(() => window.removeEventListener("keydown", onKey));

function remove(item: ScreenshotItemDto) {
  askDelete(item.name, async () => {
    await deleteScreenshot(instanceUuid.value, item.name);
    // 删的正是开着的那张：顺手把大图关掉
    if (preview.value?.name === item.name) preview.value = null;
  });
}

function clearAll() {
  askConfirm(t("resource.clear"), t("resource.clearConfirm"), async () => {
    await clearScreenshots(instanceUuid.value);
    preview.value = null;
  });
}

// ---------- 多选 ----------

/** 选中键用**文件名**：删除按它定位，也是这一行唯一的身份字段 */
const {
  selected,
  anchorKey,
  count,
  isSelected,
  toggle,
  onRowClick,
  clear,
} = useRowSelect<ScreenshotItemDto>({
  keyOf: (item) => item.name,
  order: () => shots.value,
});

/** 选中的截图 */
const selectedItems = computed(() => shots.value.filter(isSelected));

/**
 * 点格子
 *
 * 多选状态下点格子 = 加选，与其它分类一致；否则维持原行为：开大图
 *
 * - `payload.event`: 原始点击事件，取 `shiftKey` 判整段选择
 * - `payload.item`: 点到的这一张
 */
function onCellClick(payload: { event: MouseEvent; item: ScreenshotItemDto }) {
  if (payload.event.shiftKey || count.value) {
    onRowClick(payload);
    return;
  }
  previewOrigin.value = previewOriginOf(payload.event.currentTarget as Element | null);
  preview.value = payload.item;
}

/** 批量删除；删完选中项已不在列表里，直接清空选择 */
function batchRemove() {
  const picked = selectedItems.value;
  if (!picked.length) return;
  const names = picked.map((item) => item.name);
  askConfirm(
    t("resource.delete"),
    picked.length === 1
      ? t("resource.batchDeleteConfirmSingle", { name: names[0] })
      : t("resource.batchDeleteConfirmMultiple", { n: picked.length }),
    async () => {
      await act(async () => {
        for (const item of picked) await deleteScreenshot(instanceUuid.value, item.name);
      });
      // 大图开着的那张可能就在这一批里
      if (preview.value && picked.some((item) => item.name === preview.value?.name)) {
        preview.value = null;
      }
      clear();
    },
    // act 内部已经重拉过列表了，这里别再拉一遍
    { reload: false, list: picked.length > 1 ? names : undefined },
  );
}

// ---------- 右键菜单 ----------

/** 打开着的菜单；`item` 为 `null` 表示批量菜单 */
const rowMenu = ref<{
  x: number;
  y: number;
  title?: string;
  items: RowMenuItem[];
  item: ScreenshotItemDto | null;
} | null>(null);

/** 单行菜单项 */
function itemMenuItems(): RowMenuItem[] {
  return [
    { id: "rename", label: t("resource.rename"), separated: true },
    { id: "copy", label: t("resource.copyShot") },
    { id: "open-folder", label: t("resource.openFolder") },
    { id: "remove", label: t("resource.delete"), danger: true, separated: true },
  ];
}

/** 打开右键菜单 */
function openMenu(payload: { event: MouseEvent; item: ScreenshotItemDto }) {
  const x = payload.event.clientX;
  const y = payload.event.clientY;

  // 有选中项时，右键 = **批量动作**
  const picked = selectedItems.value;
  if (picked.length) {
    rowMenu.value = {
      x,
      y,
      title: t("resource.selectedCount", { n: picked.length }),
      items: [{ id: "remove", label: t("resource.delete"), danger: true }],
      item: null,
    };
    return;
  }

  rowMenu.value = { x, y, items: itemMenuItems(), item: payload.item };
}

/**
 * 复制这张截图到剪贴板
 *
 * 截图走 `mml-image` 协议（响应带 CORS 头），取回 blob 交给 Clipboard API 即可；
 * Chromium 只允许写 png，截图正好都是 png，别的格式按失败处理。
 *
 * - `item`: 要复制的截图
 */
async function copyShot(item: ScreenshotItemDto) {
  try {
    const res = await fetch(shotUrl(item));
    if (!res.ok) throw new Error(String(res.status));
    const blob = await res.blob();
    if (blob.type !== "image/png") throw new Error(blob.type);
    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
    showToast(t("resource.shotCopied"));
  } catch {
    showError(t("resource.shotCopyFail"));
  }
}

/** 菜单动作分发 */
function onMenuPick(id: string) {
  const menu = rowMenu.value;
  if (!menu) return;

  if (!menu.item) {
    if (id === "remove") batchRemove();
    return;
  }

  const item = menu.item;
  switch (id) {
    case "rename":
      props.ops.askRename("screenshots", item.name);
      break;
    case "copy":
      void copyShot(item);
      break;
    case "open-folder":
      openFolder("screenshots", item.name);
      break;
    case "remove":
      remove(item);
      break;
  }
}
</script>

<template>
  <!-- 列表还是上一份快照时整组操作一起禁掉，不必每颗各写一遍"等数据就绪" -->
  <ContentHead :data="data" :busy="busy" :actions-disabled="!listReady || switching">
    <!-- 有选中项时顶栏换成批量操作条，与其它分类同一口径 -->
    <template #actions>
      <template v-if="count">
        <span class="row-selected-count">{{ t("resource.selectedCount", { n: count }) }}</span>
        <button class="mini-btn danger" :disabled="busy" @click="batchRemove">
          {{ t("resource.delete") }}
        </button>
        <button class="mini-btn" :disabled="busy" @click="clear">
          {{ t("resource.clearSelection") }}
        </button>
      </template>
      <!-- 删除全部截图：只留图标，说明放提示里；没有截图时禁掉而不是藏起来，
           按钮位置固定，空白页上也找得到它 -->
      <!-- 一条截图都没有时禁用；列表没就绪那一段由整组禁用兜住，见上面的 actionsDisabled -->
      <button v-else class="mini-btn icon-btn head-btn danger" :disabled="busy || !shots.length"
        v-tip="shots.length ? t('resource.clearAllShots') : ''" :aria-label="t('resource.clear')"
        @click="clearAll">
        <GlyphIcon name="trash" :size="14" />
        <span class="head-btn-text">{{ t("resource.clear") }}</span>
      </button>
    </template>
  </ContentHead>

  <div ref="listEl" class="shot-list">
    <!-- 截图可能上千张：只渲染视口附近那几排格子，其余用上下内边距撑住高度 -->
    <div v-if="shots.length" ref="gridEl" class="shot-grid grid gap-2.5 [grid-template-columns:repeat(auto-fill,minmax(150px,1fr))]"
      :style="{ paddingTop: padTop + 'px', paddingBottom: padBottom + 'px' }">
      <div v-for="item in shots.slice(from, to)" :key="item.name" class="shot-cell relative overflow-hidden rounded-[9px] border border-border bg-card" :class="{
        'row-selected': isSelected(item),
        'row-anchor': anchorKey === item.name,
        'row-selecting': selected.size > 0,
      }" @click="onCellClick({ event: $event, item })" @contextmenu.prevent="openMenu({ event: $event, item })">
        <!-- 勾选框是进入多选的入口：点它不能顺带开大图，所以整块 stop -->
        <label class="shot-check" @click.stop>
          <input type="checkbox" class="row-select" :checked="isSelected(item)" @pointerdown.stop
            @change.stop="toggle(item)" @click.stop />
        </label>
        <AsyncImage class="shot-img block w-full cursor-zoom-in object-cover [aspect-ratio:16/9]" :src="shotUrl(item)" :alt="item.name" :title="item.name" />
      </div>
    </div>
    <div v-else-if="!loading" class="cat-empty">
      <EmptyState icon="image" :title="t('resource.screenshotsEmptyTitle')" :hint="t('resource.screenshotsEmptyHint')" />
    </div>
  </div>

  <!-- 行右键菜单：单行与批量共用，菜单项见 itemMenuItems -->
  <RowMenu v-if="rowMenu" :x="rowMenu.x" :y="rowMenu.y" :items="rowMenu.items" :title="rowMenu.title" @pick="onMenuPick"
    @close="rowMenu = null" />

  <!--
    大图预览：与「下载整合包」项目详情的截图**同一套观感**，共用 ImagePreview ——
    全屏浮层 + 滚轮缩放 + 放大后拖动平移 + 点空白关闭；两个操作放在浮层底部的槽里
  -->
  <ImagePreview :src="previewSrc" :origin="previewOrigin" @close="preview = null">
    <template v-if="preview">
      <button class="mini-btn preview-btn" @click="copyShot(preview)">
        {{ t("resource.copyShot") }}
      </button>
      <button class="mini-btn preview-btn" @click="openFolder('screenshots', preview.name)">
        {{ t("resource.openFolder") }}
      </button>
      <button class="mini-btn preview-btn danger" @click="remove(preview)">
        {{ t("resource.delete") }}
      </button>
    </template>
  </ImagePreview>
</template>

<!-- 浮层里的按钮是 Teleport 到 body 的，`.resource-layout` 前缀够不着，所以自带 scoped 样式。
     只挂 `.preview-btn`：scoped 样式会作用到本组件模板里的所有节点，包括顶栏那几个
     共用 `.mini-btn` 的按钮 —— 否则禁用态也会跟着有悬停变色 -->
<style scoped>
.preview-btn {
  height: var(--ctl-h);
  padding: 0 12px;
  border-radius: var(--ctl-radius);
  border: 1px solid var(--on-accent-border);
  background: var(--overlay);
  color: var(--on-accent-strong);
  /* 与 .mini-btn 同一档字号与字重：浮层里这几颗和列表顶栏那些是同一排按钮 */
  font-size: var(--ctl-font);
  font-weight: 600;
  font-family: inherit;
  cursor: pointer;
  transition: all 0.12s;
}

.preview-btn:hover {
  border-color: var(--on-accent);
  color: var(--on-accent);
}

.preview-btn.danger:hover {
  border-color: var(--red);
  color: var(--red);
}
</style>
