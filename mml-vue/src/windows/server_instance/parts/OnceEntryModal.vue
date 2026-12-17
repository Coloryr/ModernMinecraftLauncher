<script setup lang="ts">
// 一次更新条目的添加 / 编辑弹窗
//
// 新增时列表先追加一条空草稿（pickOnceFile / pickOnceLocalFile 按下标回写），取消由 OncePanel 移除；
// 编辑直接写回 updateOnce 当前条目，取消时 OncePanel 用打开前的快照还原。
import { computed, inject } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import BaseModal from "../../../components/ui/BaseModal.vue";
import NumberStepper from "../../../components/ui/NumberStepper.vue";
import SegmentedTabs from "../../../components/ui/SegmentedTabs.vue";
import { t } from "../../../lib/i18n";
import { ServerInstanceKey } from "../context";
import type { OnceEntry } from "../useServerInstance";

const props = defineProps<{
  /** 正在编辑的条目下标 */
  index: number;
  /** 是否新增：只影响标题 */
  isNew: boolean;
}>();
const emit = defineEmits<{
  /** 取消关闭，父层负责还原快照或移除新增草稿 */
  (e: "cancel"): void;
  /** 确认保存，草稿已写回列表 */
  (e: "confirm"): void;
}>();

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const { busy, updateOnce, pickOnceFile, pickOnceLocalFile } = ctx;

const entry = computed<OnceEntry>(() => updateOnce.value[props.index]!);

/** 添加文件时的内容来源 */
const modeOptions = computed(() => [
  { value: "file", label: t("serverInstance.onceFromFile") },
  { value: "local", label: t("serverInstance.onceFromLocal") },
  { value: "content", label: t("serverInstance.onceFromContent") },
]);

/** 压缩包只能取文件：没有「写入内容」这一档 */
const archiveModeOptions = computed(() => [
  { value: "file", label: t("serverInstance.onceFromFile") },
  { value: "local", label: t("serverInstance.onceFromLocal") },
]);

/** 切换压缩包：勾上时清掉可选与内容模式，压缩包不走写入内容、也不装停用副本 */
function setArchive(target: OnceEntry, on: boolean) {
  target.archive = on;
  if (!on) return;
  target.optional = false;
  if (target.mode === "content") target.mode = "file";
}
</script>

<template>
  <BaseModal :title="isNew ? t('serverInstance.onceAddTitle') : t('serverInstance.onceEditTitle')" :width="560"
    :closable="false" @close="emit('cancel')">
    <div class="once-form">
      <!-- 动作与轮次同一行，标签在左、控件在右，弹窗保持矮于窗口最大高度 -->
      <div class="once-row">
        <span class="once-label">{{ t("serverInstance.onceAction") }}</span>
        <div class="once-inline">
          <select v-model="entry.action" class="field-select once-action" :disabled="busy">
            <option value="add">{{ t("serverInstance.customAdd") }}</option>
            <option value="delete">{{ t("serverInstance.customDelete") }}</option>
          </select>
          <span class="once-sub-label">{{ t("serverInstance.onceGeneration") }}</span>
          <NumberStepper v-model="entry.generation" :min="1" :max="9999" :disabled="busy" />
        </div>
      </div>
      <div class="once-row">
        <span class="once-label">{{ t("serverInstance.onceFile") }}</span>
        <div class="once-path">
          <input v-model="entry.path" class="field-input" spellcheck="false"
            :placeholder="t('serverInstance.customPath')" :disabled="busy" />
          <BaseButton size="sm" :disabled="busy" @click="pickOnceFile(index)">
            {{ t("serverInstance.oncePick") }}
          </BaseButton>
        </div>
      </div>
      <div class="once-switches">
        <label class="si-check-label">
          <input v-model="entry.enabled" type="checkbox" class="si-box" :disabled="busy" />
          {{ t("serverInstance.onceEnabled") }}
        </label>
        <template v-if="entry.action === 'add'">
          <label class="si-check-label">
            <input :checked="entry.archive" type="checkbox" class="si-box" :disabled="busy"
              @change="setArchive(entry, ($event.target as HTMLInputElement).checked)" />
            {{ t("serverInstance.onceArchive") }}
          </label>
          <label v-if="!entry.archive" class="si-check-label">
            <input v-model="entry.optional" type="checkbox" class="si-box" :disabled="busy" />
            {{ t("serverInstance.colOptional") }}
          </label>
        </template>
      </div>
      <template v-if="entry.action === 'add'">
        <div class="once-row">
          <span class="once-label">{{ t("serverInstance.onceSource") }}</span>
          <SegmentedTabs v-model="entry.mode" :options="entry.archive ? archiveModeOptions : modeOptions"
            :disabled="busy" />
        </div>
        <!-- 说明只在可选时可填；没勾可选时保留已填内容、不让改 -->
        <div v-if="!entry.archive" class="once-row">
          <span class="once-label">{{ t("serverInstance.fieldText") }}</span>
          <input v-model="entry.desc" class="field-input" spellcheck="false"
            :disabled="busy || !entry.optional" :placeholder="t('serverInstance.onceDescPlaceholder')" />
        </div>
        <div v-if="entry.archive" class="once-row">
          <span class="once-label">{{ t("serverInstance.onceUnpack") }}</span>
          <div class="once-path">
            <input v-model="entry.unpack" class="field-input" spellcheck="false"
              :placeholder="t('serverInstance.onceUnpackPlaceholder')" :disabled="busy" />
            <label class="si-check-label">
              <input v-model="entry.over" type="checkbox" class="si-box" :disabled="busy" />
              {{ t("serverInstance.onceOver") }}
            </label>
          </div>
        </div>
        <div v-if="entry.mode === 'local'" class="once-row">
          <span class="once-label">{{ t("serverInstance.onceFromLocal") }}</span>
          <div class="once-path">
            <input class="field-input" :value="entry.local" readonly
              :placeholder="t('serverInstance.onceLocalPlaceholder')" :title="entry.local" />
            <BaseButton size="sm" :disabled="busy" @click="pickOnceLocalFile(index)">
              {{ t("serverInstance.oncePickLocal") }}
            </BaseButton>
          </div>
        </div>
        <div v-if="entry.mode === 'content'" class="once-row">
          <span class="once-label">{{ t("serverInstance.onceFromContent") }}</span>
          <textarea v-model="entry.text" class="field-input si-once-content" :disabled="busy" spellcheck="false"
            :placeholder="t('serverInstance.customContentHint')"></textarea>
        </div>
      </template>
      <template v-else>
        <div class="once-row">
          <span class="once-label">{{ t("serverInstance.onceVerifySha1") }}</span>
          <input v-model="entry.sha1" class="field-input" spellcheck="false"
            :placeholder="t('serverInstance.onceHashPlaceholder')" :disabled="busy" />
        </div>
        <div class="once-row">
          <span class="once-label">{{ t("serverInstance.onceVerifySha256") }}</span>
          <input v-model="entry.sha256" class="field-input" spellcheck="false"
            :placeholder="t('serverInstance.onceHashPlaceholder')" :disabled="busy" />
        </div>
      </template>
    </div>
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="emit('cancel')">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="busy" @click="emit('confirm')">
        {{ t("serverInstance.onceSave") }}
      </BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
/* 弹窗在 body 下，样式走 scoped */
.once-form {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.once-row {
  display: grid;
  grid-template-columns: 96px minmax(0, 1fr);
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.once-label {
  color: var(--text-dim);
  font-size: 12.5px;
  line-height: 1.5;
}

.once-inline {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.once-action {
  flex: 1 1 180px;
  max-width: 240px;
  min-width: 0;
}

.once-sub-label {
  flex: none;
  color: var(--text-dim);
  font-size: 11.5px;
  white-space: nowrap;
}

.once-path {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.once-path .field-input {
  flex: 1;
  min-width: 0;
}

.once-switches {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 16px;
  padding-left: 106px;
}

.once-row .si-once-content {
  width: 100%;
  min-width: 0;
}
</style>
