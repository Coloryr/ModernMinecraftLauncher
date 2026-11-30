<script setup lang="ts">
// 同步设置：清单源 / 下载镜像 / 分片门限 / 一次更新
//
// 都只是生成选项，生成时写进 server.json 的对应字段；本页不碰协议文件本身。
import { inject } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import NumberStepper from "../../../components/ui/NumberStepper.vue";
import { t } from "../../../lib/i18n";
import { ServerInstanceKey } from "../context";

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const { sources, mirrors, chunkThreshold, chunkSize, updateOnce, busy, pickOnceFile } = ctx;

/** 追加一条空白清单源 */
function addSource() {
  sources.value.push("");
}

/** 删除第 i 条清单源 */
function removeSource(index: number) {
  sources.value.splice(index, 1);
}

/** 追加一条空白镜像 */
function addMirror() {
  mirrors.value.push({ from: "", to: "" });
}

/** 删除第 i 条镜像 */
function removeMirror(index: number) {
  mirrors.value.splice(index, 1);
}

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
      <h3 class="page-group-title">{{ t("serverInstance.secSources") }}</h3>
      <p class="page-hint">{{ t("serverInstance.secSourcesHint") }}</p>
      <div v-for="(_, index) in sources" :key="index" class="si-row">
        <input v-model="sources[index]" class="field-input" spellcheck="false"
          :placeholder="t('serverInstance.sourcePlaceholder')" :disabled="busy" />
        <button class="si-remove" :disabled="busy" v-tip="t('serverInstance.remove')"
          :aria-label="t('serverInstance.remove')" @click="removeSource(index)">
          <GlyphIcon name="trash" :size="14" />
        </button>
      </div>
      <BaseButton size="sm" :disabled="busy" @click="addSource">
        {{ t("serverInstance.addSource") }}
      </BaseButton>
    </section>

    <section class="page-group">
      <h3 class="page-group-title">{{ t("serverInstance.secMirrors") }}</h3>
      <p class="page-hint">{{ t("serverInstance.secMirrorsHint") }}</p>
      <div v-for="(_, index) in mirrors" :key="index" class="si-row si-mirror-row">
        <input v-model="mirrors[index].from" class="field-input" spellcheck="false"
          :placeholder="t('serverInstance.mirrorFrom')" :disabled="busy" />
        <input v-model="mirrors[index].to" class="field-input" spellcheck="false"
          :placeholder="t('serverInstance.mirrorTo')" :disabled="busy" />
        <button class="si-remove" :disabled="busy" v-tip="t('serverInstance.remove')"
          :aria-label="t('serverInstance.remove')" @click="removeMirror(index)">
          <GlyphIcon name="trash" :size="14" />
        </button>
      </div>
      <BaseButton size="sm" :disabled="busy" @click="addMirror">
        {{ t("serverInstance.addMirror") }}
      </BaseButton>
    </section>

    <section class="page-group">
      <h3 class="page-group-title">{{ t("serverInstance.secChunks") }}</h3>
      <div class="si-row">
        <span class="field-label">{{ t("serverInstance.chunkThreshold") }}</span>
        <NumberStepper v-model="chunkThreshold" :min="0" :max="4096" :disabled="busy" />
        <span class="field-label">{{ t("serverInstance.chunkSize") }}</span>
        <NumberStepper v-model="chunkSize" :min="1" :max="8" :disabled="busy" />
      </div>
      <p class="page-hint">{{ t("serverInstance.chunkThresholdHint") }}</p>
    </section>

    <section class="page-group">
      <h3 class="page-group-title">{{ t("serverInstance.secOnce") }}</h3>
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
