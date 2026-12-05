<script setup lang="ts">
// 方块列表 · 添加玩家皮肤：输入正版用户名或 UUID（同名覆盖）
import { ref } from "vue";
import { t } from "../../../lib/i18n";
import { useModalKeys } from "../../../composables/useModalKeys";
import BaseModal from "../../../components/ui/BaseModal.vue";
import BaseButton from "../../../components/ui/BaseButton.vue";

const props = defineProps<{
  /** 提交中：禁用输入与按钮，Esc 也不关 */
  busy: boolean;
}>();

const emit = defineEmits<{
  /** 提交输入的用户名或 UUID，父级负责校验与落盘 */
  (e: "submit", input: string): void;
  /** 请求关闭弹窗，提交中不会触发 */
  (e: "close"): void;
}>();

/** 输入的用户名或 UUID，提交时去掉前后空白 */
const input = ref("");

useModalKeys((e) => {
  if (e.key === "Escape" && !props.busy) emit("close");
});

/** 提交输入；空输入或提交中时不发 */
function submit() {
  const value = input.value.trim();
  if (!value || props.busy) return;
  emit("submit", value);
}
</script>

<template>
  <BaseModal :title="t('blocks.addSkin')" :closable="false" @close="!busy && emit('close')">
    <label class="field-label" for="skin-add-input">{{ t("blocks.skinInput") }}</label>
    <!-- autofocus：弹窗只有这一格，打开就能敲 -->
    <input id="skin-add-input" v-model="input" class="field-input" autofocus
      :placeholder="t('blocks.skinInputHint')" spellcheck="false" autocomplete="off" :disabled="busy"
      @keyup.enter="submit" />

    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="emit('close')">{{ t("blocks.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="busy || !input.trim()" @click="submit">
        {{ busy ? t("blocks.skinAdding") : t("blocks.addSkin") }}
      </BaseButton>
    </div>
  </BaseModal>
</template>
