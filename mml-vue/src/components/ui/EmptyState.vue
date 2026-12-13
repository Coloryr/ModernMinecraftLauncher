<script setup lang="ts">
// 空状态卡：铺满内容区的虚线卡 + 图标底 + 标题 + 一行说明（+ 操作插槽）
//
// 与方块列表的渲染失败卡、云同步窗口的空状态同一套观感：
// 84px 图标底、18px 标题、13px 说明，外框 1px 虚线强调色。
// 尺寸全在这里定，窗口只负责给出高度与内边距。
import GlyphIcon from "./GlyphIcon.vue";
import type { GlyphName } from "./glyphs";

withDefaults(
  defineProps<{
    /** 图标名，取 glyphs.ts 里的键 */
    icon: GlyphName;
    /** 标题：一句话说明现在是什么状态 */
    title: string;
    /** 说明：怎么继续做，可省略 */
    hint?: string;
  }>(),
  { hint: "" },
);
</script>

<template>
  <div class="empty-state">
    <div class="empty-state-icon">
      <GlyphIcon :name="icon" :size="40" />
    </div>
    <h2 class="empty-state-title">{{ title }}</h2>
    <p v-if="hint" class="empty-state-hint">{{ hint }}</p>
    <slot />
  </div>
</template>

<style scoped>
.empty-state {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 24px 20px;
  border: 1px dashed var(--accent-border);
  border-radius: 12px;
  background: var(--bg-card);
  text-align: center;
}

.empty-state-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 84px;
  height: 84px;
  margin-bottom: 8px;
  border-radius: 12px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.empty-state-title {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
}

.empty-state-hint {
  margin: 0;
  max-width: 420px;
  font-size: 13px;
  line-height: 1.6;
  color: var(--text-dim);
}
</style>
