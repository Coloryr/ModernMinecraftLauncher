<script setup lang="ts">
// 设置分组：标题（带强调色竖条）+ 搜索锚点 + 命中高亮
//
// 「恢复默认」不在这里：整页共用一个按钮，见 SettingsWindow 内容区右上角，
// 免得分组级与整页级两个入口并存、用户分不清该点哪个。
import { t } from "../../../lib/i18n";

defineProps<{
  /** 分组 id，与搜索索引、恢复默认的派发键一致 */
  id: string;
  /** 标题文案键；不传则不渲染标题，用于整页只有一个隐式分组的标签 */
  titleKey?: string;
  /** 高亮脉冲（设置项搜索命中后跳过来时用） */
  flash?: boolean;
}>();

/**
 * 具名插槽
 *
 * - `action`: 标题行右侧的操作按钮，如云同步的「添加云同步服务器」；不传就不占位
 */
</script>

<template>
  <section :id="`set-${id}`" class="setting-group" :class="{ flash }">
    <div v-if="titleKey" class="group-head">
      <h3 class="group-title flex min-w-0 items-center gap-2 text-[13.5px] font-bold">{{ t(titleKey) }}</h3>
      <div v-if="$slots.action" class="flex shrink-0 items-center gap-2">
        <slot name="action" />
      </div>
    </div>
    <slot />
  </section>
</template>

<style scoped>
/* 高亮只画轮廓，不改盒模型：改 padding / margin 会让 scrollIntoView 后页面跳一下 */
.setting-group.flash {
  border-radius: 10px;
  outline: 2px solid var(--accent-border);
  outline-offset: 4px;
  animation: setting-flash 0.8s var(--ease-out);
}

@keyframes setting-flash {
  0% { outline-color: var(--accent); }
  100% { outline-color: var(--accent-border); }
}
</style>
