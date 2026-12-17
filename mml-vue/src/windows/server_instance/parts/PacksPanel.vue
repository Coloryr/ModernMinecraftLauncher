<script setup lang="ts">
import { computed, inject, ref } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import SearchBox from "../../../components/ui/SearchBox.vue";
import SegmentedTabs from "../../../components/ui/SegmentedTabs.vue";
import VirtualList from "../../../components/ui/VirtualList.vue";
import { t } from "../../../lib/i18n";
import type { ExportEntryDto } from "../../../lib/bindings";
import { ServerInstanceKey } from "../context";
import { MOD_ROW_H } from "../useServerInstance";
import ServerEntryMetaModal from "./ServerEntryMetaModal.vue";

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const {
  packs,
  packsShown,
  packQuery,
  packView,
  packGroups,
  pickedPacks,
  pickAllPacks,
  toggled,
  busy,
  loading,
  refreshPacks,
  packIdTypeOf,
  setPackIdType,
  optionalPackOf,
  togglePackOptional,
  modTextOf,
  setModText,
  changedPaths,
  baseName,
  addedPacks,
  removedPacks,
  modifiedPacks,
} = ctx;

/** 已删除的资源包：上次生成有、这次列表里没有；按搜索词过滤后排在表格末尾 */
const removedShown = computed(() => {
  const query = packQuery.value.trim().toLowerCase();
  return [...removedPacks.value]
    .map((path) => ({ path, name: baseName(path) }))
    .filter((row) => !query || row.path.toLowerCase().includes(query))
    .sort((a, b) => a.path.localeCompare(b.path));
});
/** 视图切换：普通表格 / 修改按变化 */
const viewOptions = computed(() => [
  { value: "normal", label: t("serverInstance.viewNormal"), icon: "list" },
  { value: "group", label: t("serverInstance.viewGroup"), icon: "grid" },
]);
/** 编号与下载地址弹窗正在编辑的行；null = 没开 */
const metaRow = ref<ExportEntryDto | null>(null);
</script>

<template>
<section class="si-section stretch flex min-h-0 flex-1 flex-col gap-2 overflow-hidden">
  <div class="si-section-head flex items-center gap-2">
    <span class="si-head-tools">
      <span class="si-search">
        <SearchBox v-model="packQuery" :placeholder="t('serverInstance.packSearch')" width="100%" />
      </span>
      <SegmentedTabs v-model="packView" :options="viewOptions" />
    </span>
    <BaseButton size="sm" :disabled="busy" @click="pickAllPacks(true)">
      {{ t("serverInstance.pickAll") }}
    </BaseButton>
    <BaseButton size="sm" :disabled="busy" @click="pickAllPacks(false)">
      {{ t("serverInstance.pickNone") }}
    </BaseButton>
    <button class="ui-btn-icon" :disabled="busy || loading"
      v-tip="t('serverInstance.refresh')" :aria-label="t('serverInstance.refresh')"
      @click="refreshPacks">
      <GlyphIcon name="refresh" :size="14" />
    </button>
  </div>
  <!-- 分组：按 新增 / 修改 / 删除 回顾，只读 -->
  <div v-if="packView === 'group'" class="si-table-card si-group-card">
    <p v-if="!packGroups.some((group) => group.rows.length)" class="empty-tip">
      {{ t("serverInstance.configNoChange") }}
    </p>
    <template v-for="group in packGroups" :key="group.key">
      <div v-if="group.rows.length">
        <div class="si-group-head" :class="`is-${group.key}`">
          {{ t(`serverInstance.group.${group.key}`) }}
          <span class="si-group-count">{{ group.rows.length }}</span>
        </div>
        <div v-for="row in group.rows" :key="row.path" class="si-group-row">
          <span>{{ row.name }}</span>
          <span class="si-group-path">{{ row.path }}</span>
        </div>
      </div>
    </template>
  </div>
  <div v-else class="si-table-card">
    <VirtualList class="si-mod-table" :count="packsShown.length + removedShown.length" :row-h="MOD_ROW_H" :row-gap="0">
      <template #header>
        <div class="si-mod-head">
          <span>{{ t("serverInstance.colSync") }}</span>
          <span>{{ t("serverInstance.colOptional") }}</span>
          <span>{{ t("serverInstance.colFile") }}</span>
          <span>{{ t("serverInstance.colText") }}</span>
          <span>{{ t("serverInstance.colIdType") }}</span>
          <span class="si-head-action">{{ t("serverInstance.colActions") }}</span>
        </div>
      </template>
      <template #default="{ start, end }">
        <p v-if="!packsShown.length && !removedShown.length" class="empty-tip">
          {{ packs.length ? t("serverInstance.packSearchEmpty") : t("serverInstance.noPacks") }}
        </p>
        <div v-for="row in packsShown.slice(start, end)" :key="row.path" class="si-mod-row si-pack-row"
          :class="{
            'is-changed': changedPaths.has(row.path),
            'is-added': addedPacks.has(row.path),
            'is-modified': modifiedPacks.has(row.path),
          }">
          <span class="si-cell-check">
            <input type="checkbox" class="si-box" :checked="pickedPacks.has(row.path)" :disabled="busy"
              @change="pickedPacks = toggled(pickedPacks, row.path)" />
          </span>
          <span class="si-cell-check">
            <input type="checkbox" class="si-box" :checked="optionalPackOf(row.path)" :disabled="busy"
              :title="t('serverInstance.optionalHint')" @change="togglePackOptional(row.path)" />
          </span>
          <span class="si-cell-name" :title="row.path">
            <em v-if="addedPacks.has(row.path)" class="si-mark add">+</em>
            <em v-else-if="modifiedPacks.has(row.path)" class="si-mark mod">·</em>
            {{ baseName(row.path) }}
          </span>
          <input class="field-input si-cell-control" :value="modTextOf(row.path)"
            :disabled="busy || !optionalPackOf(row.path)" spellcheck="false"
            :placeholder="t('serverInstance.cellTextPack')" :title="modTextOf(row.path)"
            @input="setModText(row.path, $event)" />
          <select class="field-select si-cell-control si-id-type" :value="packIdTypeOf(row.path, row.customId)"
            :disabled="busy" :aria-label="t('serverInstance.colIdType')" @change="setPackIdType(row.path, $event)">
            <option value="online">{{ t("serverInstance.idType.online") }}</option>
            <option value="custom">{{ t("serverInstance.idType.custom") }}</option>
          </select>
          <span class="si-cell-action">
            <button type="button" class="ui-btn-icon si-meta-btn" :disabled="busy"
              v-tip="t('serverInstance.editMeta')" :aria-label="t('serverInstance.editMeta')"
              @click="metaRow = row">
              <GlyphIcon name="sliders" :size="14" />
            </button>
          </span>
        </div>
        <!-- 上次生成有、这次已经删掉的资源包：跟现有条目排在同一张表里，只读 -->
        <div v-for="row in removedShown.slice(Math.max(0, start - packsShown.length), Math.max(0, end - packsShown.length))"
          :key="'removed:' + row.path" class="si-mod-row is-removed">
          <span></span>
          <span></span>
          <span class="si-cell-name" :title="row.path"><em class="si-mark del">-</em>{{ row.name }}</span>
          <span class="si-cell-empty">{{ t("serverInstance.removed") }}</span>
          <span></span>
          <span></span>
        </div>
      </template>
    </VirtualList>
  </div>
  <ServerEntryMetaModal v-if="metaRow" kind="pack" :row="metaRow" @close="metaRow = null" />
</section>
</template>
