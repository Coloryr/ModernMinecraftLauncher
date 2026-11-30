<script setup lang="ts" generic="T extends string">
// 左侧标签栏：设置窗口、联机大厅与服务器实例生成窗口共用
//
// 图标 + 标题 + 一行说明，选中项背后一块会滑动的高亮；条目文案由调用方翻译好传进来，
// 这里不认任何 i18n 键，换个窗口也能直接用。
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import GlyphIcon from "./GlyphIcon.vue";
import type { GlyphName } from "./glyphs";

/** 标签栏的一项 */
interface RailItem {
  /** 条目 id，即 v-model 的值 */
  id: T;
  /** 标题，调用方已 `t()` 好的成品 */
  label: string;
  /** 标题下的说明，调用方已 `t()` 好的成品；不传就只显示标题 */
  desc?: string;
  /** 图标名，取自 GlyphIcon */
  icon: GlyphName;
  /** 是否禁用这一项；缺省为可用，禁用项点不动、也不参与悬停反馈 */
  disabled?: boolean;
}

const props = defineProps<{
  /** 条目清单，顺序即显示顺序 */
  items: RailItem[];
  /** 当前选中的条目 */
  modelValue: T;
}>();

const emit = defineEmits<{
  /** 切换条目，v-model 的回写 */
  (e: "update:modelValue", v: T): void;
}>();

/** 导航容器，用来量当前选中项的尺寸与位置 */
const rootEl = ref<HTMLElement | null>(null);
/** 选中项背后的色块，按真实按钮的位置与高度摆放 */
const thumbStyle = ref<Record<string, string>>({
  width: "0px",
  height: "0px",
  transform: "translate(0, 0)",
});
/** 首次量完再显示，避免从左上角滑到选中项那一下 */
const thumbReady = ref(false);
let resizeObserver: ResizeObserver | null = null;

/** 把色块移到当前选中的条目下面 */
function updateThumb() {
  const root = rootEl.value;
  if (!root) return;
  const index = props.items.findIndex((item) => item.id === props.modelValue);
  const button = root.querySelectorAll<HTMLElement>(".tab-item")[index];
  if (!button) {
    thumbReady.value = false;
    return;
  }
  thumbStyle.value = {
    width: `${button.offsetWidth}px`,
    height: `${button.offsetHeight}px`,
    transform: `translate(${button.offsetLeft}px, ${button.offsetTop}px)`,
  };
  if (!thumbReady.value) {
    // 先让 transition:none 的初始帧落进 DOM，下一帧再开启过渡
    requestAnimationFrame(() => {
      thumbReady.value = true;
    });
  }
}

watch(
  () => props.modelValue,
  () => {
    void nextTick(updateThumb);
  },
);
watch(
  () => props.items,
  () => {
    void nextTick(updateThumb);
  },
  { deep: true },
);

onMounted(() => {
  void nextTick(updateThumb);
  if (typeof ResizeObserver !== "undefined" && rootEl.value) {
    resizeObserver = new ResizeObserver(() => updateThumb());
    resizeObserver.observe(rootEl.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  resizeObserver = null;
});
</script>

<template>
  <nav ref="rootEl" class="tab-rail relative w-44 shrink-0 flex flex-col gap-1 py-3.5 pl-4 pr-2.5 border-r border-border bg-side"
    :class="{ ready: thumbReady }" role="tablist" aria-orientation="vertical">
    <span class="tab-thumb absolute top-0 left-0 z-0 rounded-card bg-accent-soft opacity-0 pointer-events-none"
      :style="thumbStyle" aria-hidden="true"></span>
    <button v-for="item in items" :key="item.id" type="button" role="tab"
      class="tab-item relative z-[1] flex items-center gap-2.5 px-3 py-[9px] border-0 rounded-card bg-transparent text-dim cursor-pointer text-left transition-[background-color,color] duration-[120ms]"
      :class="{ active: modelValue === item.id }" :aria-selected="modelValue === item.id"
      :disabled="item.disabled" @click="emit('update:modelValue', item.id)">
      <span class="tab-icon shrink-0 flex">
        <GlyphIcon :name="item.icon" :size="16" />
      </span>
      <span class="tab-text flex flex-col leading-[1.3] min-w-0">
        <span class="tab-title text-title font-semibold">{{ item.label }}</span>
        <span v-if="item.desc"
          class="tab-desc text-caption text-dim opacity-80 whitespace-nowrap overflow-hidden text-ellipsis">{{ item.desc }}</span>
      </span>
    </button>
  </nav>
</template>

<style scoped>
/* 排版都在模板的工具类上；这里只留状态：选中色块的滑动过渡、悬停 / 选中 / 焦点 */

/* 选中色块：切换条目时在导航里上下滑动 */
.tab-rail.ready .tab-thumb {
  opacity: 1;
  transition:
    transform 0.18s var(--ease-out),
    width 0.18s var(--ease-out),
    height 0.18s var(--ease-out);
}

.tab-item:hover:not(.active):not(:disabled) {
  background: var(--bg-card);
  color: var(--text);
}

/* 禁用项（如正在生成时的「开始生成」）：还能看见但不能切过去。
   选中项不加透明度，否则当前页看着像被关掉了 */
.tab-item:disabled {
  cursor: default;
}

.tab-item:disabled:not(.active) {
  opacity: 0.55;
}

.tab-item:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.tab-item.active {
  background: transparent;
  color: var(--accent);
}

/* 第一次量完之前没有色块，给选中项一个背景兜底 */
.tab-rail:not(.ready) .tab-item.active {
  background: var(--accent-soft);
}
</style>
