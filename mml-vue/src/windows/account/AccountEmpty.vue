<script setup lang="ts">
// 账户空状态：占满视图内容区，避免只剩顶部一行提示
import BaseButton from "../../components/ui/BaseButton.vue";
import { t } from "../../lib/i18n";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";

withDefaults(
  defineProps<{
    /** 主文案 */
    title: string;
    /** 补充说明；筛选无结果时不传 */
    hint?: string;
    /** 是否给「添加账户」按钮：筛选无结果时不给，加一个也找不到原本要的那条 */
    showAdd?: boolean;
  }>(),
  { showAdd: false },
);

const emit = defineEmits<{
  /** 点「添加账户」：由所属窗口打开添加弹窗 */
  (e: "add"): void;
}>();
</script>

<template>
  <div class="acc-empty flex min-h-0 flex-1 flex-col items-center justify-center gap-2 rounded-panel border border-dashed border-accent-border bg-side px-6 py-8 text-center text-dim" role="status">
    <div class="empty-mark flex h-[58px] w-[58px] items-center justify-center rounded-full bg-accent-soft text-accent">
            <GlyphIcon name="user" :size="28" />
    </div>
    <p class="empty-title m-0 text-heading font-semibold text-fg">{{ title }}</p>
    <p v-if="hint" class="empty-hint m-0 max-w-[320px] text-body leading-[1.6]">{{ hint }}</p>
    <BaseButton v-if="showAdd" variant="primary" class="empty-add mt-2" @click="emit('add')">
            <GlyphIcon name="plus" :size="14" />
      {{ t("account.addTitle") }}
    </BaseButton>
  </div>
</template>
