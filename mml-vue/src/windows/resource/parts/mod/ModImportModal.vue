<script setup lang="ts">
// 资源管理 · 模组拖入扫描结果：列出简单扫描出的候选 jar，勾选后交给窗口导入
//
// 只负责画与勾选：扫描与导入都在 ResourceWindow 里，结果通过 props 传入。
// 默认勾选可读取的候选，坏 jar 不可选；已存在同名或文件带禁用后缀只标出来，不阻止导入。
import { computed, ref } from "vue";
import { t } from "../../../../lib/i18n";
import { formatSize } from "../../../../lib/format";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseModal from "../../../../components/ui/BaseModal.vue";
import VirtualList from "../../../../components/ui/VirtualList.vue";
import type { ModImportCandidateDto } from "../../../../lib/bindings";

const props = defineProps<{
  /** 简单扫描出的候选 jar */
  candidates: ModImportCandidateDto[];
  /** 正在导入，按钮统一置灰 */
  busy: boolean;
}>();

const emit = defineEmits<{
  /** 关闭并丢弃本次扫描结果 */
  (e: "close"): void;
  /** 导入勾选的候选键 */
  (e: "import", keys: string[]): void;
}>();

/** 勾选中的候选键；坏 jar 不能导入，默认不选 */
const checked = ref<Set<string>>(
  new Set(props.candidates.filter((item) => !item.broken).map((item) => item.key)),
);

/** 这一条勾着没 */
function isChecked(item: ModImportCandidateDto): boolean {
  return checked.value.has(item.key);
}

/** 勾选 / 取消这一条 */
function toggle(item: ModImportCandidateDto) {
  if (item.broken) return;
  const next = new Set(checked.value);
  if (next.has(item.key)) next.delete(item.key);
  else next.add(item.key);
  checked.value = next;
}

/** 可导入的候选数 */
const usableCount = computed(() => props.candidates.filter((item) => !item.broken).length);

/** 可导入的候选全勾了 */
const allChecked = computed(
  () => usableCount.value > 0 && checked.value.size === usableCount.value,
);

/** 勾了一部分：全选框显示半选 */
const someChecked = computed(() => checked.value.size > 0 && !allChecked.value);

/** 全选 / 全不选：只算可导入的候选 */
function toggleAll() {
  checked.value = allChecked.value
    ? new Set()
    : new Set(props.candidates.filter((item) => !item.broken).map((item) => item.key));
}

/** 点导入：按候选列表顺序把勾中的键抛回窗口 */
function confirm() {
  const keys = props.candidates.filter((item) => isChecked(item)).map((item) => item.key);
  if (keys.length) emit("import", keys);
}

/** 候选的显示名：元数据缺名字时回退 modid，再回退文件名 */
function titleOf(item: ModImportCandidateDto): string {
  return item.name || item.modId || item.file;
}

/** 加载器显示名，按内核给的 id 查 i18n；认不出的原样显示 */
function loaderLabel(id: string): string {
  return t(`resource.loader.${id}`);
}

/** 来源列：文件夹 / 压缩包用相对来源路径，单个 jar 只显示文件名 */
function originOf(item: ModImportCandidateDto): string {
  return item.origin || item.file;
}
</script>

<template>
  <BaseModal :title="t('resource.modImportTitle')" :width="680" fixed-height="540px" :closable="false"
    @close="emit('close')">
    <p class="m-0 text-body text-dim">{{ t("resource.modImportHint") }}</p>

    <template v-if="!candidates.length">
      <p class="empty-tip s-lg flex-1">{{ t("resource.modImportEmpty") }}</p>
    </template>
    <template v-else>
      <div class="imp-toolbar mb-2 mt-2.5 flex items-center justify-between gap-2.5">
        <label class="flex cursor-pointer items-center gap-2 text-body text-fg">
          <input type="checkbox" class="m-0 h-4 w-4 shrink-0 cursor-pointer accent-accent"
            :checked="allChecked" :indeterminate="someChecked" :disabled="busy" @change="toggleAll" />
          <span>{{ t("resource.selectAll") }}</span>
        </label>
        <span class="text-meta text-dim">{{ t("resource.selectedCount", { n: checked.size }) }}</span>
      </div>

      <div class="imp-head flex shrink-0 items-baseline gap-2.5 px-2.5 text-meta text-dim">
        <span class="w-4 shrink-0"></span>
        <span class="flex-[1.4_1_0%] min-w-0">{{ t("resource.modImportColMod") }}</span>
        <span class="flex-[0.7_1_0%] min-w-0">{{ t("resource.modImportScanVersion") }}</span>
        <span class="flex-[1.2_1_0%] min-w-0">{{ t("resource.modImportScanOrigin") }}</span>
        <span class="w-14 shrink-0 text-right">{{ t("resource.modImportColSize") }}</span>
      </div>

      <VirtualList class="imp-list mr-[-8px] mt-1 flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-2"
        :count="candidates.length" :row-gap="8" measure-row>
        <template #default="{ start, end }">
          <label v-for="item in candidates.slice(start, end)" :key="item.key"
            class="imp-row flex cursor-pointer items-center gap-2.5 rounded-ctl border border-border bg-card px-2.5 py-2"
            :class="{ 'imp-row-on': isChecked(item), 'imp-row-broken': item.broken, 'cursor-default': item.broken }"
            :title="originOf(item)">
            <input type="checkbox" class="m-0 h-4 w-4 shrink-0 accent-accent"
              :class="item.broken ? 'cursor-default' : 'cursor-pointer'" :checked="isChecked(item)" :disabled="item.broken"
              @change="toggle(item)" />
            <span class="flex min-w-0 flex-[1.4_1_0%] flex-col gap-1">
              <span class="imp-name break-all text-body font-semibold text-fg">{{ titleOf(item) }}</span>
              <span class="imp-sub flex flex-wrap items-baseline gap-x-2 gap-y-1 text-meta text-dim">
                <span class="break-all">{{ item.file }}</span>
                <span v-if="item.modId" class="break-all">{{ item.modId }}</span>
                <span v-for="loader in item.loaders" :key="loader" class="imp-tag text-caption">{{ loaderLabel(loader) }}</span>
              </span>
            </span>
            <span class="imp-ver min-w-0 flex-[0.7_1_0%] break-all text-meta text-dim">
              {{ item.version || "—" }}
            </span>
            <span class="imp-origin min-w-0 flex-[1.2_1_0%] break-all text-meta text-dim">{{ originOf(item) }}</span>
            <span class="flex w-14 shrink-0 flex-col items-end gap-1">
              <span class="text-meta text-dim whitespace-nowrap">{{ item.size > 0 ? formatSize(item.size) : "" }}</span>
              <span v-if="item.broken" class="imp-tag is-broken text-caption">{{ t("resource.modImportBroken") }}</span>
              <span v-else-if="item.disabled" class="imp-tag is-warn text-caption">{{ t("resource.modImportDisabled") }}</span>
              <span v-if="item.conflict" class="imp-tag is-conflict text-caption">{{ t("resource.modImportConflict") }}</span>
            </span>
          </label>
        </template>
      </VirtualList>
    </template>

    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="emit('close')">{{ t("resource.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="busy || !checked.size" @click="confirm">
        {{ t("resource.modImportDo", { count: checked.size }) }}
      </BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
/* 选中的候选项：底色与描边走 CSS；模板上的 bg-card / border-border 工具类会压过条件工具类 */
.imp-row-on {
  background: var(--accent-soft);
  border-color: var(--accent-border);
}

/* 坏 jar 不可选，压暗但保留文件名方便辨认 */
.imp-row-broken {
  opacity: 0.7;
}

/* 加载器 / 状态小标签：字号走 text-caption，胶囊圆角 */
.imp-tag {
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 0 6px;
  color: var(--text-dim);
  white-space: nowrap;
}

.imp-tag.is-broken {
  color: var(--red);
  border-color: var(--red);
}

.imp-tag.is-warn {
  color: var(--yellow);
  border-color: var(--yellow);
}

.imp-tag.is-conflict {
  color: var(--accent);
  border-color: var(--accent-border);
}

/* 行头与列表右侧都让出 8px 滚动槽，列线才对得齐 */
.imp-head {
  padding-right: 16px;
}
</style>
