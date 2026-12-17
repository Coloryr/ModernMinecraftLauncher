<script setup lang="ts">
// 服务器添加 / 编辑表单弹窗
//
// 只管排版与输入：草稿对象与保存逻辑在 ServerPane（它是列表的拥有者），
// 保存中不关弹窗 —— 失败提示已由调用方弹出，输入内容留着让用户改。
//
// 这是个**输入类**弹窗：`closable=false` 去掉右上角 ✕ —— 误触一下就白填了，
// 要取消只能点左下角的「取消」。点遮罩不关是所有弹窗的统一行为，见 BaseModal
import BaseButton from "../../../components/ui/BaseButton.vue";
import BaseModal from "../../../components/ui/BaseModal.vue";
import BaseSwitch from "../../../components/ui/BaseSwitch.vue";
import { t } from "../../../lib/i18n";
import type { ServerFormDraft } from "../types";

const props = defineProps<{
  /** 表单草稿；`edit` 为真时按原 name/ip 定位改那一条 */
  form: ServerFormDraft;
  /** 正在保存：按钮置灰，防连点 */
  busy: boolean;
}>();
const emit = defineEmits<{
  (e: "update:form", value: ServerFormDraft): void;
  /** 提交表单，保存逻辑在 ServerPane */
  (e: "submit"): void;
  /** 取消，收起弹窗 */
  (e: "close"): void;
}>();

function updateForm<K extends keyof ServerFormDraft>(key: K, value: ServerFormDraft[K]) {
  emit("update:form", { ...props.form, [key]: value });
}
</script>

<template>
  <BaseModal :title="form.edit ? t('resource.serverEdit') : t('resource.serverAdd')" :closable="false"
    @close="emit('close')">
    <!-- 名称 / 地址两行：标签列只按这两行的宽度算，不让编辑时多出的开关行把输入框推远 -->
    <div class="form-grid grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-2.5">
      <label class="field-label" for="resource-server-name">{{ t("resource.serverName") }}</label>
      <!-- 输入框直接用全局 .field-input：原先这一份把控件外观（底 / 边 / 圆角 / 内边距 / 字号）
           在模板里重抄了一遍，缺悬停与禁用态，和同窗口其它输入框长得不一样 -->
      <input id="resource-server-name" :value="form.name" class="field-input" type="text"
        @input="updateForm('name', ($event.target as HTMLInputElement).value)" />
      <label class="field-label" for="resource-server-ip">{{ t("resource.serverIp") }}</label>
      <input id="resource-server-ip" :value="form.ip" class="field-input" type="text"
        @input="updateForm('ip', ($event.target as HTMLInputElement).value)" />
    </div>
    <!-- 接受材质是客户端选项，只在编辑已有条目时出现（新增走客户端默认） -->
    <div v-if="form.edit" class="form-switch-row">
      <span class="field-label">{{ t("resource.acceptTextures") }}</span>
      <BaseSwitch :model-value="form.acceptTextures" :aria-label="t('resource.acceptTextures')"
        @update:model-value="updateForm('acceptTextures', $event)" />
    </div>
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="emit('close')">{{ t("resource.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="busy" @click="emit('submit')">
        {{ busy ? t("actions.saving") : t("resource.save") }}
      </BaseButton>
    </div>
  </BaseModal>
</template>

<!-- 弹窗内容是 Teleport 到 body 的，不在 .resource-layout 里，所以样式一律取全局类。
     控件外观（.field-input 的悬停 / 聚焦 / 禁用态）只在 controls.css 定义一份，这里不再自画 -->
<style scoped>
/* .field-label 自带 12/6 的上下外边距（controls.css 的无层规则），在栅格里会和 gap-y
   叠成三段间距；这里归零，行距只由 .form-grid 的 gap 给 */
.form-grid .field-label {
  margin: 0;
}

/* 开关行紧跟在标签后面，不单独占一列把上面输入框的标签列撑宽 */
.form-switch-row {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
}

.form-switch-row .field-label {
  margin: 0;
}
</style>
