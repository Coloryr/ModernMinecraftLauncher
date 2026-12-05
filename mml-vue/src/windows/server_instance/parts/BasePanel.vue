<script setup lang="ts">
import { computed, inject, onMounted, ref } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import SegmentedTabs from "../../../components/ui/SegmentedTabs.vue";
import { api } from "../../../lib/api";
import { t } from "../../../lib/i18n";
import { ServerInstanceKey } from "../context";
import BaseFileTree from "./BaseFileTree.vue";
const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const {
  baseEntries, pickedBase, baseArchive, baseArchiveType, baseMode,
  pickAllBase, toggleBase, refreshBase, busy, loading, currentUuid,
} = ctx;
/** 压缩包类型 ID；接口读不到时用固定列表兜底，保证下拉不空 */
const packTypes = ref<string[]>([
  "curseforge", "modrinth", "mmc", "hmcl", "hmcl_server", "archive", "launcher_pack",
]);
onMounted(async () => {
  try {
    const list = await api.addGetPackTypes();
    if (list.length) packTypes.value = list;
  } catch {
    // 读不到就用兜底列表
  }
});
/** 基础文件来源：自己打包成 base.zip，或下载网络压缩包建实例 */
const baseModeOptions = computed(() => [
  { value: "package", label: t("serverInstance.baseModePackage") },
  { value: "archive", label: t("serverInstance.baseModeArchive") },
]);
</script>

<template>
<section class="si-section stretch flex min-h-0 flex-1 flex-col gap-2 overflow-hidden">
  <div class="si-row">
    <SegmentedTabs v-model="baseMode" :options="baseModeOptions" :disabled="busy" />
  </div>

  <!-- 网络压缩包：只填地址，客户端下载后按导入压缩包新建实例 -->
  <div v-if="baseMode === 'archive'" class="si-field">
    <label class="field-label" for="si-base-archive">{{ t("serverInstance.baseArchive") }}</label>
    <input id="si-base-archive" v-model="baseArchive" class="field-input" :disabled="busy" spellcheck="false"
      :placeholder="t('serverInstance.baseArchivePlaceholder')" />
    <label class="field-label" for="si-base-archive-type">{{ t("add.packType") }}</label>
    <select id="si-base-archive-type" v-model="baseArchiveType" class="field-select" :disabled="busy">
      <option v-for="p in packTypes" :key="p" :value="p">{{ t(`add.pack.${p}`) }}</option>
    </select>
    <p class="field-hint">{{ t("serverInstance.baseArchiveHint") }}</p>
  </div>

  <!-- 自行打包：勾选实例根目录的文件，打成 base.zip -->
  <template v-else>
    <div class="si-section-head flex items-center gap-2">
      <span class="si-counter shrink-0 text-meta text-dim [font-variant-numeric:tabular-nums]">{{ t("serverInstance.baseCount", { n: pickedBase.size }) }}</span>
      <BaseButton size="sm" :disabled="busy || !baseEntries.length" @click="pickAllBase(true)">
        {{ t("serverInstance.pickAll") }}
      </BaseButton>
      <BaseButton size="sm" :disabled="busy || !baseEntries.length" @click="pickAllBase(false)">
        {{ t("serverInstance.pickNone") }}
      </BaseButton>
      <button class="ui-btn-icon" :disabled="busy || loading"
        v-tip="t('serverInstance.refresh')" :aria-label="t('serverInstance.refresh')"
        @click="refreshBase">
        <GlyphIcon name="refresh" :size="14" />
      </button>
    </div>
    <div v-if="!baseEntries.length" class="empty-tip">{{ t("serverInstance.baseEmpty") }}</div>
    <div v-else class="file-tree-box min-h-0 flex-1 overflow-y-scroll p-1 [scrollbar-gutter:stable]">
      <BaseFileTree :uuid="currentUuid" :root="baseEntries" :picked="pickedBase"
        :disabled="busy" @toggle="toggleBase" />
    </div>
  </template>
</section>
</template>
