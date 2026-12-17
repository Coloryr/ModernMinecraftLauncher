<script setup lang="ts">
// 模组 / 资源包的编号与下载地址弹窗：主表只留常用列，项目编号、文件编号、下载地址与哈希放这里编辑
//
// 编辑直接写回 ServerPane 的草稿状态（与原来行内直接改是同一份数据），所以只有「确定」一个关闭动作。
import { computed, inject } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import BaseModal from "../../../components/ui/BaseModal.vue";
import { t } from "../../../lib/i18n";
import type { ExportEntryDto } from "../../../lib/bindings";
import { ServerInstanceKey } from "../context";
import type { IdType } from "../useServerInstance";

const props = defineProps<{
  /** 这行属于模组还是资源包，两套编号映射各自独立 */
  kind: "mod" | "pack";
  /** 对应列表行，路径用来定位，customId 用作编号类型缺省值 */
  row: ExportEntryDto;
}>();
const emit = defineEmits<{
  /** 关掉弹窗 */
  (e: "close"): void;
}>();

const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const {
  busy, baseName, lockedProjectIds,
  modIdTypeOf, packIdTypeOf, modPidOf, packPidOf, modFidOf, packFidOf, urlOf, packUrlOf,
  setModIdType, setPackIdType, setModId, setPackId, setModUrl, setPackUrl,
} = ctx;

const isMod = computed(() => props.kind === "mod");
const idType = computed<IdType>(() =>
  isMod.value ? modIdTypeOf(props.row.path, props.row.customId) : packIdTypeOf(props.row.path, props.row.customId),
);
const pid = computed(() => (isMod.value ? modPidOf(props.row.path) : packPidOf(props.row.path)));
const fid = computed(() => (isMod.value ? modFidOf(props.row.path) : packFidOf(props.row.path)));
const url = computed(() => (isMod.value ? urlOf(props.row.path) : packUrlOf(props.row.path)));
/** 自定义编号且已经生成过：项目编号锁定 */
const pidLocked = computed(() => idType.value === "custom" && lockedProjectIds.value.has(props.row.path));

/** 改编号类型 */
function onIdType(event: Event) {
  const value = (event.target as HTMLSelectElement).value as IdType;
  if (isMod.value) setModIdType(props.row.path, value);
  else setPackIdType(props.row.path, value);
}

/** 改项目编号 / 文件编号 */
function onId(field: "pid" | "fid", event: Event) {
  const value = (event.target as HTMLInputElement).value;
  if (isMod.value) setModId(props.row.path, field, value);
  else setPackId(props.row.path, field, value);
}

/** 改下载地址 */
function onUrl(event: Event) {
  const value = (event.target as HTMLInputElement).value;
  if (isMod.value) setModUrl(props.row.path, value);
  else setPackUrl(props.row.path, value);
}
</script>

<template>
  <BaseModal :title="t('serverInstance.metaTitle')" :width="500" :closable="false" @close="emit('close')">
    <p class="meta-file">{{ baseName(row.path) }}</p>
    <p class="meta-path">{{ row.path }}</p>
    <div class="meta-grid">
      <label class="meta-field">
        <span class="field-label">{{ t("serverInstance.colIdType") }}</span>
        <select class="field-select" :value="idType" :disabled="busy" @change="onIdType">
          <option value="online">{{ t("serverInstance.idType.online") }}</option>
          <option value="custom">{{ t("serverInstance.idType.custom") }}</option>
        </select>
      </label>
      <label class="meta-field" :title="t('serverInstance.colProject')">
        <span class="field-label">{{ t("serverInstance.colProject") }}</span>
        <input class="field-input" :value="pid" :disabled="busy || pidLocked" spellcheck="false"
          :title="pidLocked ? t('serverInstance.projectIdLocked') : undefined" @input="onId('pid', $event)" />
      </label>
      <label class="meta-field" :title="t('serverInstance.colFileId')">
        <span class="field-label">{{ t("serverInstance.colFileId") }}</span>
        <input class="field-input" :value="fid" :disabled="busy" spellcheck="false"
          @input="onId('fid', $event)" />
      </label>
      <label class="meta-field" :title="t('serverInstance.colUrl')">
        <span class="field-label">{{ t("serverInstance.colUrl") }}</span>
        <input class="field-input" :value="url" :disabled="busy" spellcheck="false"
          :placeholder="t('serverInstance.cellUrl')" @input="onUrl" />
      </label>
      <div class="meta-field meta-field-wide">
        <span class="field-label">{{ t("serverInstance.colSha1") }}</span>
        <p class="meta-hash">{{ row.sha1 || "—" }}</p>
      </div>
    </div>
    <div class="modal-actions">
      <BaseButton variant="primary" @click="emit('close')">{{ t("actions.confirm") }}</BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
/* 弹窗在 body 下，样式走 scoped；排版只有这两列字段栅格与只读哈希 */
.meta-file {
  margin: 0;
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.meta-path {
  margin: 4px 0 12px;
  color: var(--text-dim);
  font-size: 11.5px;
  word-break: break-all;
}

.meta-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px 12px;
}

.meta-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.meta-field .field-label {
  margin: 0;
}

.meta-field-wide {
  grid-column: 1 / -1;
}

.meta-hash {
  margin: 0;
  color: var(--text-dim);
  font-family: "Cascadia Code", Consolas, monospace;
  font-size: 11.5px;
  line-height: 1.6;
  overflow-wrap: anywhere;
}
</style>
