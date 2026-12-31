<script setup lang="ts">
// 替换版本弹窗：列出这个模组在平台上的版本，点一条就把当前 jar 换成那一份
//
// 只负责拉列表与选择：过滤口径（当前实例的游戏版本 + 加载器）与真正换文件都在 ModPane ——
// 取数走它传进来的 `load`，选中后抛回 `pick`，换文件复用「更新下载」那一条链路。
import { computed, onMounted, ref } from "vue";
import { t, tErr } from "../../../../lib/i18n";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseModal from "../../../../components/ui/BaseModal.vue";
import type { FileListDto, FileListItemDto, ModItemDto } from "../../../../lib/bindings";
import { formatSize } from "../../../../lib/format";
import { isoDate } from "../../types";

const props = defineProps<{
  /** 要换版本的那个模组 */
  target: ModItemDto;
  /** 取某一页版本；入参是目标模组与页码，从 0 起，失败抛错 */
  load: (item: ModItemDto, page: number) => Promise<FileListDto>;
}>();

const emit = defineEmits<{
  /** 关掉弹窗 */
  (e: "close"): void;
  /** 选中某一版：把那条文件抛回 ModPane */
  (e: "pick", chosen: FileListItemDto): void;
}>();

/** 后端文件列表每页 50 条，与资源窗口 / 项目详情同一口径 */
const PAGE_SIZE = 50;

/** CurseForge 当前页的版本，翻页向后端取新的一页 */
const list = ref<FileListItemDto[]>([]);
/** Modrinth 一次返回全部版本，留在本地切片翻页 */
const allFiles = ref<FileListItemDto[]>([]);
/** 项目版本总数，总页数由它算 */
const total = ref(0);
/** 已取到第几页，从 0 起 */
const page = ref(0);
/** 正在取：首屏与翻页共用 */
const loading = ref(false);
/** 出错文案；非空时列表位置只显示它 */
const error = ref("");

/** Modrinth 一次拿全部版本，翻页只换本地切片；CurseForge 才向后端要下一页 */
const isModrinth = computed(() => props.target.source === "modrinth");

/** 总页数，至少一页 */
const pageCount = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)));

/** 这一页要显示的版本，按平台返回顺序，一般是新的在前 */
const pageFiles = computed(() =>
  isModrinth.value
    ? allFiles.value.slice(page.value * PAGE_SIZE, (page.value + 1) * PAGE_SIZE)
    : list.value,
);

/**
 * 取一页
 *
 * - `next`: 目标页，从 0 起
 */
async function loadPage(next: number) {
  if (loading.value) return;
  loading.value = true;
  error.value = "";
  try {
    const res = await props.load(props.target, next);
    total.value = res.count || res.list.length;
    if (isModrinth.value) allFiles.value = res.list;
    else list.value = res.list;
    page.value = next;
  } catch (e) {
    error.value = tErr(e);
  } finally {
    loading.value = false;
  }
}

onMounted(() => loadPage(0));

/**
 * 翻页：Modrinth 本地切片，CurseForge 向后端取目标页
 *
 * - `delta`: -1 上一页、1 下一页
 */
function turnPage(delta: number) {
  const next = page.value + delta;
  if (next < 0 || next >= pageCount.value || loading.value) return;
  if (isModrinth.value) page.value = next;
  else void loadPage(next);
}

/** 实例当前正在用这一份，换成它没意义 */
function isUsed(item: FileListItemDto): boolean {
  return item.isDownload;
}

/** 点一行：当前正在用的那一份不给换 */
function pick(item: FileListItemDto) {
  if (isUsed(item)) return;
  emit("pick", item);
}

</script>

<template>
  <BaseModal :title="t('resource.replaceVersion')" :width="560" fixed-height="520px" :closable="false"
    @close="emit('close')">
    <p class="rep-title m-0 break-all text-title font-semibold text-fg">{{ target.name || target.file }}</p>
    <p v-if="target.version" class="rep-sub mb-0 mt-[3px] text-body text-dim">{{ t("resource.updateCurrent", { version: target.version }) }}</p>

    <p v-if="error" class="error-text">{{ error }}</p>
    <div v-else-if="!pageFiles.length" class="empty-tip replace-wait" role="status">
      {{ loading ? t("resource.replaceWait") : t("resource.replaceEmpty") }}
      <span v-if="loading" class="loading-bar" aria-hidden="true" />
    </div>

    <div v-else class="rep-list mr-[-8px] mt-3 flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-2">
      <button v-for="item in pageFiles" :key="item.source.fid" class="rep-row flex w-full cursor-pointer items-start gap-2.5 rounded-ctl border border-border bg-card px-2.5 py-2 text-left text-fg transition-all duration-150 [font-family:inherit] enabled:hover:border-accent enabled:hover:bg-accent-soft"
        :class="{ 'rep-row-current cursor-default opacity-60': isUsed(item) }" :disabled="isUsed(item)" @click="pick(item)">
        <span class="rep-body flex min-w-0 flex-col">
          <span class="rep-head flex flex-wrap items-baseline gap-x-2.5 gap-y-[3px]">
            <span class="rep-name break-all text-body font-semibold text-fg">{{ item.name }}</span>
            <span v-if="item.downloadNow" class="rep-tag is-downloading">{{ t("resource.updateDownloading") }}</span>
            <span v-else-if="isUsed(item)" class="rep-tag is-used">{{ t("resource.replaceUsed") }}</span>
            <span v-else-if="item.isDownloaded" class="rep-tag is-downloaded">{{ t("resource.replaceDownloaded") }}</span>
          </span>
          <span class="rep-meta mt-[3px] flex flex-wrap gap-x-2.5 gap-y-[3px] text-meta text-dim">
            <span v-if="item.time">{{ t("resource.updateDate", { date: isoDate(item.time) }) }}</span>
            <span v-if="item.size > 0">{{ formatSize(item.size) }}</span>
          </span>
        </span>
      </button>
    </div>

    <!-- 翻页固定在弹窗左下角，取消仍在右下角 -->
    <div class="modal-actions rep-foot">
      <div v-if="!error && pageCount > 1" class="rep-pager flex items-center gap-2">
        <button class="page-btn" :disabled="page === 0 || loading" @click="turnPage(-1)">
          {{ t("modpack.prevPage") }}
        </button>
        <span class="page-num">{{ page + 1 }} / {{ pageCount }} · {{ t("modpack.totalItems", { n: total }) }}</span>
        <button class="page-btn" :disabled="page >= pageCount - 1 || loading" @click="turnPage(1)">
          {{ t("modpack.nextPage") }}
        </button>
      </div>
      <BaseButton class="rep-cancel" @click="emit('close')">{{ t("resource.cancel") }}</BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
/* 弹窗在 body 下，样式走 scoped（与 ModUpdateModal / ModDepsPage 同一处理）。
   排版全在模板上的工具类里；这里只留这条对 BaseModal 内 .modal-body 子元素的规则，
   让加载 / 出错提示吃掉剩余高度，动作按钮才贴底。 */

.modal-body>.empty-tip,
.modal-body>.error-text {
  flex: 1;
}

/* 取版本列表时的等待提示：文案与滚动加载条上下居中 */
.replace-wait {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}

/* 翻页靠左下角，取消仍贴右边；.modal-actions 默认整排右对齐，这里改成两端 */
.rep-foot {
  align-items: center;
  justify-content: flex-start;
}

.rep-cancel {
  margin-left: auto;
}

/* 三种下载状态各用一色：下载中用黄，已使用用主题强调色，已下载用绿 */
.rep-tag {
  border: 1px solid;
  border-radius: 6px;
  padding: 0 6px;
  font-size: 11.5px;
  font-weight: 600;
}

.rep-tag.is-downloading {
  color: var(--yellow);
  border-color: color-mix(in srgb, var(--yellow) 40%, transparent);
  background: color-mix(in srgb, var(--yellow) 12%, transparent);
}

.rep-tag.is-used {
  color: var(--accent);
  border-color: var(--accent-border);
  background: var(--accent-soft);
}

.rep-tag.is-downloaded {
  color: var(--green);
  border-color: color-mix(in srgb, var(--green) 40%, transparent);
  background: color-mix(in srgb, var(--green) 12%, transparent);
}
</style>
