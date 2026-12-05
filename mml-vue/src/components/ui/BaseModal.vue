<script setup lang="ts">
// 统一弹窗：标题 + 内容插槽 + 关闭
//
// 只在**所属页面处于前台**时渲染，见 lib/pageActive.ts：单窗口模式下 App.vue 把窗口组件
// KeepAlive 缓存，切走只是停用，页面 DOM 被挪走，可本弹窗是 `Teleport to="body"` 的 ——
// 不挡住的话它会留在别的页面上照常显示、还能点，而点下去的执行上下文是原页面。
// "是否继续添加"的"否"就这么把启动器关掉过。状态在父组件里，回到那一页它自然还在。
import { nextTick, onMounted, ref } from "vue";
import GlyphIcon from "./GlyphIcon.vue";
import { usePageActive } from "../../lib/pageActive";

const props = withDefaults(
  defineProps<{
    /** 标题；空串则不画标题栏，右上角关闭按钮也跟着没有 */
    title?: string;
    /** 面板宽度，单位 px */
    width?: number;
    /** 锁死面板高度，CSS 长度如 "520px"。给定时面板竖直方向不再随内容变化：
     *  内容区吃掉剩余高度、内部自己滚，下载弹窗的线程表一直在增删行，不锁会一直抽动；
     *  不传则按内容自适应 */
    fixedHeight?: string;
    /** 是否画右上角关闭按钮 */
    closable?: boolean;
    /** 关闭按钮是否禁用：按钮还在，只是点不动。上传这类"开始后不能中断"的流程用 */
    closeDisabled?: boolean;
    /** 遮罩从自绘标题栏下方开始，让标题栏（可拖动 / 窗口按钮）保持可操作。
     *  默认开启：所有弹窗都不应挡住标题栏 */
    belowTitlebar?: boolean;
  }>(),
  {
    title: "",
    width: 420,
    fixedHeight: "",
    closable: true,
    closeDisabled: false,
    belowTitlebar: true,
  },
);

const emit = defineEmits<{
  /** 请求关闭；由右上角 ✕ 或弹窗自己的按钮发出，点遮罩不会发这条 */
  (e: "close"): void;
}>();

/** 所属页面是否在前台；隐藏时连遮罩一起收掉，别盖到别的页面上 */
const active = usePageActive();

/** 弹窗面板，用来找第一个可输入的控件 */
const panel = ref<HTMLElement | null>(null);

/**
 * 打开后把焦点交给第一个输入控件
 *
 * 有输入框的弹窗不该让用户先点一下才能打字。调用方自己的聚焦跑在这之后，
 * 想聚焦别的元素时覆盖即可；已经有人把焦点放进弹窗时这里不再抢。
 */
onMounted(async () => {
  await nextTick();
  const box = panel.value;
  if (!box || box.contains(document.activeElement)) return;
  box
    .querySelector<HTMLElement>(
      'input:not([type="checkbox"]):not([type="radio"]):not([type="hidden"]):not([disabled]), textarea:not([disabled]), select:not([disabled])',
    )
    ?.focus();
});
</script>

<template>
  <Teleport to="body">
    <!-- 点遮罩空白处**不关**：误触一下就把弹窗收掉太容易丢东西，关它走右上角 ✕ 或弹窗自己的按钮 -->
    <Transition name="modal">
      <div v-if="active" class="modal-mask" :class="{ 'below-titlebar': props.belowTitlebar }">
        <div ref="panel" class="modal" :class="{ 'fixed-h': !!props.fixedHeight }"
          :style="{ width: width + 'px', height: props.fixedHeight || undefined }">
          <div v-if="title" class="modal-head">
            <h3>{{ title }}</h3>
            <button v-if="closable" class="modal-x" :disabled="closeDisabled" @click="emit('close')">
              <GlyphIcon name="close" :size="14" />
            </button>
          </div>
          <div class="modal-body">
            <slot />
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
/* 弹窗进出：遮罩淡入淡出，面板轻微缩放。只动 opacity / transform，不触发布局 */
.modal-enter-active,
.modal-leave-active {
  transition: opacity 0.18s var(--ease-out);
}

.modal-enter-active .modal,
.modal-leave-active .modal {
  transition: transform 0.18s var(--ease-out);
}

.modal-enter-from,
.modal-leave-to {
  opacity: 0;
}

/* 退场这 180ms 里遮罩还在，别让它继续接点击 */
.modal-leave-active {
  pointer-events: none;
}

.modal-enter-from .modal,
.modal-leave-to .modal {
  transform: scale(0.96);
}

.modal-mask {
  position: fixed;
  inset: 0;
  background: var(--overlay);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 100;
}

/* 避开自绘标题栏：遮罩从标题栏下沿开始，标题栏仍可拖动 / 点窗口按钮 */
.modal-mask.below-titlebar {
  top: var(--titlebar-h);
}

.modal {
  max-width: 92vw;
  max-height: 85vh;
  /* 钉成常驻滚动槽：WebKit 的 scrollbar-gutter 只在溢出时占位，不钉住短弹窗的内边距
     会从 15 + 9 = 24px 掉回 15px，见 styles/scrollbar.css 的 WebKit 例外 */
  overflow-y: scroll;
  /* 滚动条槽位**两侧都留**：只留右侧时，内容整体左移一截，`padding` 虽然左右对称，
     看着却是右边宽（见 styles/scrollbar.css 的 9px）。槽位常驻，所以滚动条出现 /
     消失时内容不会横向跳。
     左右内边距因此各减 9px：15 + 9 = 设计上的 24px，内容区仍在原来的位置，
     只是把原先白占的右侧槽位补回来 */
  scrollbar-gutter: stable both-edges;
  /* 专用底色而不是 --bg-card：弹窗面板比普通表面实一些，见 themes.css 的 --bg-modal */
  background: var(--bg-modal);
  border: 1px solid var(--border);
  border-radius: 14px;
  padding: 22px 15px;
  box-shadow: var(--shadow-lg);
}

/* 锁死高度：fixedHeight 传了值。面板大小不再随内容变，内容区吃掉剩余高度、内部自己滚。
   只在这一种形态下开 flex —— 平时保持块级布局，免得相邻外边距不再合并、
   把各弹窗的间距改掉。max-height 仍然生效：窗口太矮时按 85vh 封顶，同样与内容无关 */
.modal.fixed-h {
  display: flex;
  flex-direction: column;
}

.modal.fixed-h .modal-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.modal-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 8px;
}

.modal-head h3 {
  font-size: 17px;
}

.modal-x {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  /* 与全 app 的图标按钮同尺寸 */
  width: var(--ctl-h);
  height: var(--ctl-h);
  border: none;
  background: transparent;
  color: var(--text-dim);
  font-size: 14px;
  cursor: pointer;
  padding: 0;
  border-radius: var(--ctl-radius);
  line-height: 1;
}

.modal-x:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text);
}

/* 禁用态：按钮留在原位，只是点不动，别让人以为卡住了 */
.modal-x:disabled {
  opacity: 0.45;
  cursor: default;
}

</style>
