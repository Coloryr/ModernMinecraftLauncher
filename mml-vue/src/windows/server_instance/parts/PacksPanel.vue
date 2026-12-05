<script setup lang="ts">
import { computed, inject } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import VirtualList from "../../../components/ui/VirtualList.vue";
import { t } from "../../../lib/i18n";
import { ServerInstanceKey } from "../context";
import { MOD_ROW_H } from "../useServerInstance";

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const {
  packs,
  pickedPacks,
  pickAllPacks,
  toggled,
  busy,
  loading,
  refreshPacks,
  packPidOf,
  packFidOf,
  packUrlOf,
  setPackId,
  setPackUrl,
  packIdTypeOf,
  isPackCustomType,
  optionalPackOf,
  togglePackOptional,
  modTextOf,
  setModText,
  setPackIdType,
  lockedProjectIds,
  changedPaths,
  baseName,
  packChanges,
  addedPacks,
  removedPacks,
  modifiedPacks,
} = ctx;

/** 已删除的资源包：上次生成有、这次列表里没有；排在表格末尾 */
const removedShown = computed(() =>
  [...removedPacks.value]
    .map((path) => ({ path, name: baseName(path) }))
    .sort((a, b) => a.path.localeCompare(b.path)),
);
</script>

<template>
<section class="si-section stretch flex min-h-0 flex-1 flex-col gap-2 overflow-hidden">
  <div class="si-section-head flex items-center gap-2">
    <span class="si-counter shrink-0 text-meta text-dim [font-variant-numeric:tabular-nums]">{{ pickedPacks.size }} / {{ packs.length }}</span>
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
  <div v-if="packChanges" class="si-changes">
    <span class="si-change add" :title="packChanges.added.join('\n')">+{{ addedPacks.size }}</span>
    <span class="si-change del" :title="packChanges.removed.join('\n')">-{{ removedPacks.size }}</span>
    <span class="si-change mod" :title="packChanges.modified.join('\n')">·{{ modifiedPacks.size }}</span>
  </div>
  <div class="si-table-card">
    <VirtualList class="si-mod-table" :count="packs.length + removedShown.length" :row-h="MOD_ROW_H" :row-gap="0">
      <template #header>
        <div class="si-mod-head">
          <span>{{ t("serverInstance.colSync") }}</span>
          <span>{{ t("serverInstance.colOptional") }}</span>
          <span>{{ t("serverInstance.colFile") }}</span>
          <span>{{ t("serverInstance.colText") }}</span>
          <span>{{ t("serverInstance.colIdType") }}</span>
          <span>{{ t("serverInstance.colProject") }}</span>
          <span>{{ t("serverInstance.colFileId") }}</span>
          <span>{{ t("serverInstance.colUrl") }}</span>
          <span>{{ t("serverInstance.colSha1") }}</span>
        </div>
      </template>
      <template #default="{ start, end }">
        <p v-if="!packs.length && !removedShown.length" class="empty-tip">{{ t("serverInstance.noPacks") }}</p>
        <div v-for="row in packs.slice(start, end)" :key="row.path" class="si-mod-row si-pack-row"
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
            :disabled="busy" @change="setPackIdType(row.path, $event)">
            <option value="online">{{ t("serverInstance.idType.online") }}</option>
            <option value="custom">{{ t("serverInstance.idType.custom") }}</option>
          </select>
          <div class="si-cell-id">
            <input class="field-input si-cell-control si-id-input" :value="packPidOf(row.path)"
              :disabled="busy || (isPackCustomType(row.path, row.customId) && lockedProjectIds.has(row.path))"
              :title="isPackCustomType(row.path, row.customId) && lockedProjectIds.has(row.path)
                ? t('serverInstance.projectIdLocked') : undefined"
              spellcheck="false" @input="setPackId(row.path, 'pid', $event)" />
          </div>
          <div class="si-cell-id">
            <input class="field-input si-cell-control si-id-input" :value="packFidOf(row.path)"
              :disabled="busy" spellcheck="false"
              @input="setPackId(row.path, 'fid', $event)" />
          </div>
          <input class="field-input si-cell-control" :value="packUrlOf(row.path)" :disabled="busy"
            spellcheck="false" :placeholder="t('serverInstance.cellUrl')"
            @input="setPackUrl(row.path, $event)" />
          <span class="si-cell-hash" :title="row.sha1">{{ row.sha1 || "—" }}</span>
        </div>
        <!-- 上次生成有、这次已经删掉的资源包：跟现有条目排在同一张表里，只读 -->
        <div v-for="row in removedShown.slice(Math.max(0, start - packs.length), Math.max(0, end - packs.length))"
          :key="'removed:' + row.path" class="si-mod-row is-removed">
          <span></span>
          <span></span>
          <span class="si-cell-name" :title="row.path"><em class="si-mark del">-</em>{{ row.name }}</span>
          <span class="si-cell-empty">{{ t("serverInstance.removed") }}</span>
          <span></span>
          <span></span>
          <span></span>
          <span></span>
          <span class="si-cell-hash">—</span>
        </div>
      </template>
    </VirtualList>
  </div>
</section>
</template>
