<script setup lang="ts">
// 实例没有自定义图标时的占位图：**全部像素画**
//
// 每个图标就是一张字符网格 + 调色板，渲染时按行合并成色块；没有颜色的字符表示透明。
// - 原版：草方块，16×16 纯平色（只有横向色带，没有噪点）
// - Forge：铁砧；LiteLoader：鸡；自定义：开口扳手；Cleanroom：六边形 R 标，都是 24×24 手画
// - Fabric：官方是 13×14，按原图重采样成 16×16 后清掉混色；保留官方米色，
//   外轮廓用暖棕而不是近黑，浅底上不至于像描了一圈墨
// - NeoForge：官方标志本身就是像素画，按官方 18×16 像素格原样描
// - Quilt：3×3 拼布；OptiFine：红底 OF，都是 16×16
import { computed } from "vue";
import { INSTANCE_ART, pixelArtBlocks } from "../lib/instancePixelArt";

const props = withDefaults(
  defineProps<{
    /** 加载器 id：normal / forge / fabric / quilt / neoforge / optifine / cleanroom / liteloader / custom */
    loader?: string;
    /** 边长，单位 px */
    size?: number;
  }>(),
  { loader: "", size: 48 },
);

/** 当前图标；认不出的加载器统一画扳手 */
const art = computed(() => INSTANCE_ART[props.loader] ?? INSTANCE_ART.custom);

/** 网格尺寸：viewBox 用它，非正方形时按比例居中 */
const box = computed(() => art.value.rows[0].length + " " + art.value.rows.length);

/** 按行合并同色格子，少画一堆 rect */
const blocks = computed(() => pixelArtBlocks(art.value));
</script>

<template>
  <svg class="inst-ph" :viewBox="'0 0 ' + box" shape-rendering="crispEdges" stroke="none" aria-hidden="true">
    <!-- 每块向外扩 0.02：相邻色块互相压住一点，缩放时缝里不会透出底色 -->
    <rect v-for="(b, i) in blocks" :key="i" :x="b.x - 0.02" :y="b.y - 0.02" :width="b.w + 0.04"
      height="1.04" :fill="b.fill" />
  </svg>
</template>

<style scoped>
/* 铺满父容器（实例图标那块），圆角与裁切由父级负责 */
.inst-ph {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
}
</style>