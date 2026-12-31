<script setup lang="ts">
// 添加实例 · 实例重名确认弹窗
// 后端创建流程会暂停等这条答复：取消 / 重命名 / 覆盖都在这一页选完
import { t } from "../../../lib/i18n";
import type { NameConflictAnswer } from "../../../lib/bindings";
import BaseModal from "../../../components/ui/BaseModal.vue";
import BaseButton from "../../../components/ui/BaseButton.vue";

defineProps<{
  /** 冲突的实例名，弹窗正文里用 */
  name: string;
}>();

const emit = defineEmits<{
  /** 重名处理选择：cancel 取消，rename 自动重命名，overwrite 覆盖原实例 */
  (e: "answer", v: NameConflictAnswer): void;
}>();
</script>

<template>
  <BaseModal :title="t('add.nameConflictTitle')" :closable="false" @close="emit('answer', 'cancel')">
    <p class="modal-text">{{ t("add.nameConflictOverwrite") }}</p>
    <p class="modal-detail">{{ name }}</p>
    <div class="modal-actions">
      <BaseButton @click="emit('answer', 'cancel')">{{ t("add.cancel") }}</BaseButton>
      <BaseButton variant="primary" @click="emit('answer', 'rename')">{{ t("actions.rename") }}</BaseButton>
      <BaseButton variant="danger" @click="emit('answer', 'overwrite')">
        {{ t("add.nameConflictOverwriteAction") }}
      </BaseButton>
    </div>
  </BaseModal>
</template>
