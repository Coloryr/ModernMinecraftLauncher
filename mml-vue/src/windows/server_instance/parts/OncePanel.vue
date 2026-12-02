<script setup lang="ts">
// 一次更新：按轮次单独下发的文件，不参与普通比对与删除
import { inject } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import NumberStepper from "../../../components/ui/NumberStepper.vue";
import { t } from "../../../lib/i18n";
import { ServerInstanceKey } from "../context";

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const { updateOnce, busy, pickOnceFile } = ctx;

/** 追加一条一次更新 */
function addOnce() {
  updateOnce.value.push({ file: "", generation: 1, enabled: true });
}

/** 删除第 i 条一次更新 */
function removeOnce(index: number) {
  updateOnce.value.splice(index, 1);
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
  </section>
</template>
