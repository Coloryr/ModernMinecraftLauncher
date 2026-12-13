<script setup lang="ts">
// 添加实例 · 创建成功后的「是否继续添加」询问
// 点遮罩 / 右上角关闭等同于「取消」（丢下这次的表单直接关窗）
import { t } from "../../../lib/i18n";
import BaseModal from "../../../components/ui/BaseModal.vue";
import BaseButton from "../../../components/ui/BaseButton.vue";

defineProps<{
  /** 刚创建成功的实例名，弹窗正文里用 */
  name: string;
}>();

const emit = defineEmits<{
  /** 继续添加：清空表单接着加下一个 */
  (e: "continue"): void;
  /** 不再添加，直接关窗 */
  (e: "finish"): void;
}>();
</script>

<template>
  <BaseModal :title="t('add.addedTitle')" :closable="false" @close="emit('finish')">
    <p class="modal-text">{{ t("add.askContinue") }}</p>
    <p class="modal-detail">{{ name }}</p>
    <div class="modal-actions">
      <BaseButton @click="emit('finish')">{{ t("add.cancel") }}</BaseButton>
      <BaseButton variant="primary" @click="emit('continue')">{{ t("actions.confirm") }}</BaseButton>
    </div>
  </BaseModal>
</template>
