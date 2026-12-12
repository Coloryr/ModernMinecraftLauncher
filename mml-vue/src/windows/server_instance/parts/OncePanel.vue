<script setup lang="ts">
// 一次更新：添加 / 删除客户端文件的单次操作，按轮次下发；
// 添加可以取实例里的文件，也可以直接写内容，删除可以带校验哈希
import { computed, inject } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import NumberStepper from "../../../components/ui/NumberStepper.vue";
import SegmentedTabs from "../../../components/ui/SegmentedTabs.vue";
import { t } from "../../../lib/i18n";
import { useRowKeys } from "../../../composables/useRowKeys";
import { ServerInstanceKey } from "../context";
import type { OnceEntry } from "../useServerInstance";

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const { updateOnce, busy, pickOnceFile, pickOnceLocalFile, addOnceEntry, removeOnceEntry } = ctx;

/** 一次更新的条目也可编辑，行 key 不能用索引，见 useRowKeys */
const { keys: onceKeys, drop: dropOnceKey } = useRowKeys(updateOnce);

/** 删掉一条，同时把它的行 key 去掉；新增走 addOnceEntry，key 由长度对齐补上 */
function removeEntry(index: number) {
  removeOnceEntry(index);
  dropOnceKey(index);
}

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

/**
 * 切换压缩包：勾上时清掉可选与内容模式，压缩包不走写入内容、也不装停用副本
 *
 * - `entry`: 当前条目
 * - `on`: 勾选后的状态
 */
function setArchive(entry: OnceEntry, on: boolean) {
  entry.archive = on;
  if (!on) return;
  entry.optional = false;
  if (entry.mode === "content") entry.mode = "file";
}
</script>

<template>
  <section class="si-section flex flex-col">
    <section class="page-group">
      <p class="page-hint">{{ t("serverInstance.secOnceHint") }}</p>

      <!-- 一条一张卡：第一行是动作、路径、轮次与开关，第二行是内容来源或校验哈希 -->
      <div v-for="(entry, index) in updateOnce" :key="onceKeys[index]" class="si-once-card">
        <div class="si-once-head">
          <select v-model="entry.action" class="field-select si-once-action" :disabled="busy">
            <option value="add">{{ t("serverInstance.customAdd") }}</option>
            <option value="delete">{{ t("serverInstance.customDelete") }}</option>
          </select>
          <input v-model="entry.path" class="field-input si-once-path" spellcheck="false"
            :placeholder="t('serverInstance.customPath')" :disabled="busy" />
          <BaseButton size="sm" :disabled="busy" @click="pickOnceFile(index)">
            {{ t("serverInstance.oncePick") }}
          </BaseButton>
          <span class="si-meta-label">{{ t("serverInstance.onceGeneration") }}</span>
          <NumberStepper v-model="entry.generation" :min="1" :max="9999" :disabled="busy" />
          <label class="si-check-label">
            <input v-model="entry.enabled" type="checkbox" class="si-box" :disabled="busy" />
            {{ t("serverInstance.onceEnabled") }}
          </label>
          <label v-if="entry.action === 'add'" class="si-check-label">
            <input :checked="entry.archive" type="checkbox" class="si-box" :disabled="busy"
              @change="setArchive(entry, ($event.target as HTMLInputElement).checked)" />
            {{ t("serverInstance.onceArchive") }}
          </label>
          <label v-if="entry.action === 'add' && !entry.archive" class="si-check-label">
            <input v-model="entry.optional" type="checkbox" class="si-box" :disabled="busy" />
            {{ t("serverInstance.colOptional") }}
          </label>
          <button class="si-remove" :disabled="busy" v-tip="t('serverInstance.remove')"
            :aria-label="t('serverInstance.remove')" @click="removeEntry(index)">
            <GlyphIcon name="trash" :size="14" />
          </button>
        </div>

        <!-- 添加：从实例取文件、选本机文件，或直接写内容 -->
        <div v-if="entry.action === 'add'" class="si-once-body">
          <SegmentedTabs v-model="entry.mode"
            :options="entry.archive ? archiveModeOptions : modeOptions" :disabled="busy" />
          <!-- 说明只在可选时可填；没勾可选时保持已填的内容，只是不能再改 -->
          <input v-if="!entry.archive" v-model="entry.desc" class="field-input si-once-desc"
            spellcheck="false" :disabled="busy || !entry.optional"
            :placeholder="t('serverInstance.onceDescPlaceholder')" />
          <!-- 压缩包：解压到哪，以及解压前是否删掉旧目录 -->
          <div v-if="entry.archive" class="si-once-unpack">
            <span class="si-meta-label">{{ t("serverInstance.onceUnpack") }}</span>
            <input v-model="entry.unpack" class="field-input" spellcheck="false"
              :placeholder="t('serverInstance.onceUnpackPlaceholder')" :disabled="busy" />
            <label class="si-check-label">
              <input v-model="entry.over" type="checkbox" class="si-box" :disabled="busy" />
              {{ t("serverInstance.onceOver") }}
            </label>
          </div>
          <div v-if="entry.mode === 'local'" class="si-once-local">
            <input class="field-input" :value="entry.local" readonly
              :placeholder="t('serverInstance.onceLocalPlaceholder')"
              :title="entry.local" />
            <BaseButton size="sm" :disabled="busy" @click="pickOnceLocalFile(index)">
              {{ t("serverInstance.oncePickLocal") }}
            </BaseButton>
          </div>
          <textarea v-if="entry.mode === 'content'" v-model="entry.text"
            class="field-input si-once-content" :disabled="busy" spellcheck="false"
            :placeholder="t('serverInstance.customContentHint')"></textarea>
        </div>

        <!-- 删除：可选校验哈希，对不上就保留客户端文件 -->
        <div v-else class="si-once-body">
          <div class="si-once-hashes">
            <label class="si-once-hash-field">
              <span class="si-meta-label">{{ t("serverInstance.onceSha1") }}</span>
              <input v-model="entry.sha1" class="field-input" spellcheck="false"
                :placeholder="t('serverInstance.onceHashPlaceholder')" :disabled="busy" />
            </label>
            <label class="si-once-hash-field">
              <span class="si-meta-label">{{ t("serverInstance.onceSha256") }}</span>
              <input v-model="entry.sha256" class="field-input" spellcheck="false"
                :placeholder="t('serverInstance.onceHashPlaceholder')" :disabled="busy" />
            </label>
          </div>
        </div>
      </div>

      <p v-if="!updateOnce.length" class="empty-tip">{{ t("serverInstance.onceEmpty") }}</p>
      <BaseButton size="sm" :disabled="busy" @click="addOnceEntry">
        {{ t("serverInstance.addOnce") }}
      </BaseButton>
    </section>
  </section>
</template>
