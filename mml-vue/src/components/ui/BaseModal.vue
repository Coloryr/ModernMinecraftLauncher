<script setup lang="ts">
// 统一弹窗：标题 + 内容插槽 + 关闭（没有右上角 ×，关闭统一走页脚的取消 / 关闭按钮）
//
// 只在**所属页面处于前台**时渲染，见 lib/pageActive.ts：常驻主页面被 KeepAlive 停用时
// 页面 DOM 被挪走，可本弹窗是 `Teleport to="body"` 的 —— 不挡住的话它会留在别的页面上。
// 其它页面离开即卸载，Teleport 随组件一起删掉。
import { nextTick, onMounted, ref } from "vue";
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
    /** 已废弃：右上角关闭按钮已移除（关闭统一走页脚按钮），保留字段兼容旧调用 */
    closable?: boolean;
    /** 已废弃：随右上角关闭按钮一起移除，保留字段兼容旧调用 */
    closeDisabled?: boolean;
    /** 遮罩从自绘标题栏下方开始，让标题栏（可拖动 / 窗口按钮）保持可操作。
     *  默认开启：所有弹窗都不应挡住标题栏 */
    belowTitlebar?: boolean;
    /** 面板附加类名，用于个别弹窗调整面板内边距 / 滚动条位置 */
    panelClass?: string;
  }>(),
  {
    title: "",
    width: 420,
    fixedHeight: "",
    closable: true,
    closeDisabled: false,
    belowTitlebar: true,
    panelClass: "",
  },
);

// 关闭由使用方的页脚按钮自己处理状态；@close 只为兼容旧监听保留声明
defineEmits<{
  /** 请求关闭（已不再由 × 触发，保留事件声明兼容旧监听） */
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
        <div ref="panel" class="modal" :class="[{ 'fixed-h': !!props.fixedHeight }, props.panelClass]"
          :style="{ width: width + 'px', height: props.fixedHeight || undefined }">
          <div v-if="title" class="modal-head">
            <h3>{{ title }}</h3>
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
  z-index: 200;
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
     左右内边距各减 9px：15 + 9 = 设计上的 24px，内容区位置不变 */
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

</style>
