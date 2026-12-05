<script setup lang="ts">
// 全局错误弹窗：所有错误提示统一在这里显示（App.vue 挂载一次），见 lib/errorDialog
import { computed } from "vue";
import { t } from "../../lib/i18n";
import { dismissError, errorDialogs } from "../../lib/errorDialog";
import BaseButton from "./BaseButton.vue";
import BaseModal from "./BaseModal.vue";

/** 当前显示的那一条：队列里的第一条 */
const current = computed(() => errorDialogs.value[0] ?? null);

/** 确认：关掉当前这条，队列里的下一条顶上来 */
function confirm() {
  if (current.value) dismissError(current.value.id);
}
</script>

<template>
  <BaseModal v-if="current" :title="t('common.error')" :closable="false" @close="confirm">
    <p class="modal-text error-dialog-text">{{ current.msg }}</p>
    <div class="modal-actions">
      <BaseButton variant="primary" @click="confirm">{{ t("actions.confirm") }}</BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
/* 错误原文可能带换行与长路径：按原样换行，长串就地断开，不把弹窗撑宽 */
.error-dialog-text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
