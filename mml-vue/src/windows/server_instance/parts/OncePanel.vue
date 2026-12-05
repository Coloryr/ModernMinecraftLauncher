<script setup lang="ts">
// 一次更新：按轮次单独下发的文件，不参与普通比对与删除；
// 自定义文件也放这里 —— 添加 / 删除都是对客户端文件的单次操作
import { computed, inject, ref } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import NumberStepper from "../../../components/ui/NumberStepper.vue";
import SegmentedTabs from "../../../components/ui/SegmentedTabs.vue";
import { t } from "../../../lib/i18n";
import { ServerInstanceKey } from "../context";

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const { updateOnce, busy, pickOnceFile, customEntries, addCustomEntry, removeCustomEntry } = ctx;

/** 追加一条一次更新 */
function addOnce() {
  updateOnce.value.push({ file: "", generation: 1, enabled: true });
}

/** 删除第 i 条一次更新 */
function removeOnce(index: number) {
  updateOnce.value.splice(index, 1);
}

/** 自定义条目的路径与动作 */
const customPath = ref("");
const customAction = ref<"add" | "delete">("add");
/** 添加方式：从实例选现有文件，或直接写内容 */
const customMode = ref<"file" | "content">("file");
const customContent = ref("");
/** 新条目的轮次：同路径要再下发一次时把它提高 */
const customGeneration = ref(1);
const customModeOptions = computed(() => [
  { value: "file", label: t("serverInstance.customFromFile") },
  { value: "content", label: t("serverInstance.customFromContent") },
]);

/** 加一条自定义条目；成功后清空路径与内容 */
function addCustom() {
  const content =
    customAction.value === "add" && customMode.value === "content" ? customContent.value : null;
  if (!addCustomEntry(customPath.value, customAction.value, content, customGeneration.value)) return;
  customPath.value = "";
  customContent.value = "";
}
</script>

<template>
  <section class="si-section flex flex-col">
    <section class="page-group">
      <p class="page-hint">{{ t("serverInstance.secOnceHint") }}</p>
      <div v-for="(_, index) in updateOnce" :key="index" class="si-row si-once-row">
        <input v-model="updateOnce[index].file" class="field-input" spellcheck="false"
          :placeholder="t('serverInstance.onceFilePlaceholder')" :disabled="busy" />
        <BaseButton size="sm" :disabled="busy" @click="pickOnceFile(index)">
          {{ t("serverInstance.oncePick") }}
        </BaseButton>
        <span class="si-meta-label">{{ t("serverInstance.onceGeneration") }}</span>
        <NumberStepper v-model="updateOnce[index].generation" :min="1" :max="9999" :disabled="busy" />
        <label class="si-check-label">
          <input v-model="updateOnce[index].enabled" type="checkbox" class="si-box" :disabled="busy" />
          {{ t("serverInstance.onceEnabled") }}
        </label>
        <button class="si-remove" :disabled="busy" v-tip="t('serverInstance.remove')"
          :aria-label="t('serverInstance.remove')" @click="removeOnce(index)">
          <GlyphIcon name="trash" :size="14" />
        </button>
      </div>
      <BaseButton size="sm" :disabled="busy" @click="addOnce">
        {{ t("serverInstance.addOnce") }}
      </BaseButton>
    </section>

    <!-- 自定义文件：添加 / 删除客户端上的单个文件，与一次更新同一层操作 -->
    <section class="page-group">
      <h3 class="page-group-title">{{ t("serverInstance.customTitle") }}</h3>
      <p class="page-hint">{{ t("serverInstance.customHint") }}</p>
      <div class="si-row si-custom-add">
        <input v-model="customPath" class="field-input" :disabled="busy" spellcheck="false"
          :placeholder="t('serverInstance.customPath')" @keydown.enter="addCustom" />
        <select v-model="customAction" class="field-select" :disabled="busy">
          <option value="add">{{ t("serverInstance.customAdd") }}</option>
          <option value="delete">{{ t("serverInstance.customDelete") }}</option>
        </select>
        <SegmentedTabs v-if="customAction === 'add'" v-model="customMode" :options="customModeOptions" />
        <span class="si-meta-label">{{ t("serverInstance.onceGeneration") }}</span>
        <NumberStepper v-model="customGeneration" :min="1" :max="9999" :disabled="busy" />
        <BaseButton size="sm" :disabled="busy || !customPath.trim()" @click="addCustom">
          {{ t("serverInstance.customAddBtn") }}
        </BaseButton>
      </div>
      <textarea v-if="customAction === 'add' && customMode === 'content'" v-model="customContent"
        class="field-input si-custom-content" :disabled="busy" spellcheck="false"
        :placeholder="t('serverInstance.customContentHint')"></textarea>
      <p v-if="!customEntries.length" class="empty-tip">{{ t("serverInstance.customEmpty") }}</p>
      <div v-for="(item, index) in customEntries" :key="`${item.action}:${item.path}`"
        class="si-row si-custom-entry">
        <span class="si-name" :title="item.path">{{ item.path }}</span>
        <span class="si-meta-label">{{ t("serverInstance.onceGeneration") }} {{ item.generation }}</span>
        <span v-if="item.content !== null" class="si-tag content">
          {{ t("serverInstance.customContentTag") }}
        </span>
        <span class="si-tag" :class="item.action">
          {{ t(item.action === "add" ? "serverInstance.customAdd" : "serverInstance.customDelete") }}
        </span>
        <button class="si-remove" :disabled="busy" v-tip="t('serverInstance.customRemove')"
          :aria-label="t('serverInstance.customRemove')" @click="removeCustomEntry(index)">
          <GlyphIcon name="close" :size="14" />
        </button>
      </div>
    </section>
  </section>
</template>
