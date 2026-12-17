<script setup lang="ts">
// 一次更新：列表只读展示条目的关键信息，添加 / 编辑走弹窗，删除仍直接在行尾操作
import { inject, ref } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import { t } from "../../../lib/i18n";
import { useRowKeys } from "../../../composables/useRowKeys";
import { ServerInstanceKey } from "../context";
import type { OnceEntry } from "../useServerInstance";
import OnceEntryModal from "./OnceEntryModal.vue";

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const { updateOnce, busy, addOnceEntry, removeOnceEntry } = ctx;

/** 一次更新的行 key 不能用索引，见 useRowKeys */
const { keys: onceKeys, drop: dropOnceKey } = useRowKeys(updateOnce);

/** 正在弹窗里编辑的条目；新增时先追加空行，取消再从列表移除 */
const editing = ref<{ index: number; isNew: boolean; snapshot: OnceEntry | null } | null>(null);

/** 打开新增弹窗：先追加空的默认条目，弹窗直接改这一条 */
function openAdd() {
  if (busy.value) return;
  addOnceEntry();
  editing.value = { index: updateOnce.value.length - 1, isNew: true, snapshot: null };
}

/** 打开编辑弹窗：记下原值，取消时还原 */
function openEdit(index: number) {
  const source = updateOnce.value[index];
  if (!source || busy.value) return;
  editing.value = { index, isNew: false, snapshot: { ...source } };
}

/** 取消弹窗：新增的去掉空行，编辑中的还原快照 */
function cancelEdit() {
  const current = editing.value;
  if (!current) return;
  if (current.isNew) {
    removeOnceEntry(current.index);
    dropOnceKey(current.index);
  } else if (current.snapshot) {
    updateOnce.value[current.index] = current.snapshot;
  }
  editing.value = null;
}

/** 确认弹窗：修改已经直接写回条目 */
function confirmEdit() {
  editing.value = null;
}

/** 删掉一条，同时把它的行 key 去掉 */
function removeEntry(index: number) {
  if (busy.value) return;
  removeOnceEntry(index);
  dropOnceKey(index);
}

/** 动作文案：添加文件 / 删除文件 */
function actionLabel(entry: OnceEntry): string {
  return entry.action === "add" ? t("serverInstance.customAdd") : t("serverInstance.customDelete");
}

/** 列表「内容」列摘要：来源 / 压缩包 / 可选；删除条目给出校验方式 */
function summaryOf(entry: OnceEntry): string {
  if (entry.action === "delete") {
    const sha1 = !!entry.sha1.trim();
    const sha256 = !!entry.sha256.trim();
    if (sha1 && sha256) return t("serverInstance.onceVerifyBoth");
    if (sha1) return t("serverInstance.onceVerifySha1");
    if (sha256) return t("serverInstance.onceVerifySha256");
    return t("serverInstance.onceVerifyNone");
  }
  const parts = [
    entry.mode === "local"
      ? t("serverInstance.onceFromLocal")
      : entry.mode === "content"
        ? t("serverInstance.onceFromContent")
        : t("serverInstance.onceFromFile"),
  ];
  if (entry.archive) parts.push(t("serverInstance.onceArchive"));
  if (entry.optional) parts.push(t("serverInstance.colOptional"));
  return parts.join(" · ");
}
</script>

<template>
  <section class="si-section stretch flex min-h-0 flex-1 flex-col gap-2 overflow-hidden">
    <p class="page-hint">{{ t("serverInstance.secOnceHint") }}</p>
    <div class="si-section-head flex items-center gap-2">
      <span class="si-counter shrink-0 whitespace-nowrap text-meta text-dim [font-variant-numeric:tabular-nums]">
        {{ t("serverInstance.onceCount", { n: updateOnce.length }) }}
      </span>
      <BaseButton size="sm" :disabled="busy" @click="openAdd">
        {{ t("serverInstance.addOnce") }}
      </BaseButton>
    </div>
    <p v-if="!updateOnce.length" class="empty-tip">{{ t("serverInstance.onceEmpty") }}</p>
    <div v-else class="si-table-card si-once-list">
      <div class="si-once-head-row">
        <span>{{ t("serverInstance.onceAction") }}</span>
        <span>{{ t("serverInstance.onceFile") }}</span>
        <span>{{ t("serverInstance.onceSummary") }}</span>
        <span>{{ t("serverInstance.onceGeneration") }}</span>
        <span>{{ t("serverInstance.onceStatus") }}</span>
        <span class="si-head-action">{{ t("serverInstance.colActions") }}</span>
      </div>
      <div v-for="(entry, index) in updateOnce" :key="onceKeys[index]" class="si-once-row">
        <span>
          <span class="si-once-action-tag" :class="entry.action">{{ actionLabel(entry) }}</span>
        </span>
        <span class="si-cell-name si-once-path" :title="entry.path">{{ entry.path || "—" }}</span>
        <span class="si-once-summary" :title="summaryOf(entry)">{{ summaryOf(entry) }}</span>
        <span class="si-once-gen">{{ entry.generation }}</span>
        <span class="si-once-state" :class="{ off: !entry.enabled }">
          {{ entry.enabled ? t("serverInstance.onceEnabled") : t("serverInstance.onceDisabled") }}
        </span>
        <span class="si-once-ops">
          <button type="button" class="ui-btn-icon si-once-edit" :disabled="busy"
            v-tip="t('serverInstance.onceEdit')" :aria-label="t('serverInstance.onceEdit')"
            @click="openEdit(index)">
            <GlyphIcon name="pencil" :size="14" />
          </button>
          <button type="button" class="ui-btn-icon si-once-del" :disabled="busy"
            v-tip="t('resource.delete')" :aria-label="t('resource.delete')"
            @click="removeEntry(index)">
            <GlyphIcon name="trash" :size="14" />
          </button>
        </span>
      </div>
    </div>
    <OnceEntryModal v-if="editing" :index="editing.index" :is-new="editing.isNew"
      @cancel="cancelEdit" @confirm="confirmEdit" />
  </section>
</template>
