<script setup lang="ts">
// 发现旧数据：ColorMC 与官方启动器 .minecraft 分两个页签，两个任务的进度统一画在弹窗下方一块里
//
// 两页各自独立：谁没问过就显示谁（"问过了"标记在后端，见 windows/colormc 与
// windows/minecraft），答完一页另一页照常操作；用 v-show 保持挂载，切页不打断任务。
// 关掉整个弹窗不算回答，下次还问；两页都选了不导入 / 不迁移时没有别的事要问，自动收起。
import { computed, reactive, ref } from "vue";
import type { ColorMcInfoDto, MinecraftInfoDto } from "../../lib/bindings";
import { t } from "../../lib/i18n";
import BaseModal from "../../components/ui/BaseModal.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import SegmentedTabs from "../../components/ui/SegmentedTabs.vue";
import ColorMcMigrateSection from "./ColorMcMigrateSection.vue";
import MinecraftImportSection from "./MinecraftImportSection.vue";

const props = defineProps<{
  /** ColorMC 探测结果；null = 本机没有或已经问过 */
  colormc: ColorMcInfoDto | null;
  /** .minecraft 探测结果；null = 本机没有或已经问过 */
  minecraft: MinecraftInfoDto | null;
}>();

/** `done` 表示有一节搬完了数据，主窗口据此重拉实例 / 分组 / 账户 */
const emit = defineEmits<{ (e: "close"): void; (e: "done"): void }>();

/** 正在搬数据的节数：两节可以同时跑，按计数算，不能用一个布尔 */
const busySections = ref(0);

/** 各页是否选了跳过；都跳过了才自动收起弹窗 */
const skipped = ref({ colormc: false, minecraft: false });

/** 页签：两个来源各一页 */
type OldDataTab = "colormc" | "minecraft";
/** 当前页签：默认第一个有数据的来源 */
const tab = ref<OldDataTab>(props.colormc ? "colormc" : "minecraft");
/** 本机同时有两种旧数据才需要画页签，只有一个时不画 */
const hasBoth = computed(() => props.colormc !== null && props.minecraft !== null);
/** 页签选项 */
const tabOptions = computed(() => {
  const options: Array<{ value: string; label: string }> = [];
  if (props.colormc) options.push({ value: "colormc", label: "ColorMC" });
  if (props.minecraft) options.push({ value: "minecraft", label: t("minecraft.section") });
  return options;
});

/** 一页正在跑的任务进度（共享进度区画） */
interface OldTaskProgress {
  /** 阶段文案 */
  stage: string;
  /** 0–100；-1 表示不确定进度 */
  percent: number;
  /** 已完成条目数 */
  done: number;
  /** 总条目数，0 表示未知 */
  total: number;
  /** 当前处理的条目 */
  text: string;
}
/** 两个来源的最新进度快照；null = 没在跑 */
const tasks = reactive<Record<OldDataTab, OldTaskProgress | null>>({ colormc: null, minecraft: null });

/** 正在跑的任务：两个都在跑就两条一起显示在同一个弹窗里 */
const runningTasks = computed(() =>
  (["colormc", "minecraft"] as const)
    .filter((id) => tasks[id] !== null)
    .map((id) => ({
      id,
      name: id === "colormc" ? "ColorMC" : t("minecraft.section"),
      ...(tasks[id] as OldTaskProgress),
    })),
);

/**
 * 收一页任务的进度快照
 *
 * - `which`: 哪一个来源
 * - `value`: 快照；null 表示这一页不在跑了
 */
function onProgress(which: OldDataTab, value: OldTaskProgress | null) {
  tasks[which] = value;
}

/** 有任务在跑时不许关弹窗 */
const busy = computed(() => busySections.value > 0);

/**
 * 子节报告忙碌状态
 *
 * - `value`: 是否正在搬数据
 */
function onBusy(value: boolean) {
  busySections.value = Math.max(0, busySections.value + (value ? 1 : -1));
}

/**
 * 一节选了跳过
 *
 * - `which`: 哪一节，取 `colormc` / `minecraft`
 *
 * 本机没有别的待答节时一并收起弹窗；另一节还在就让用户接着答。
 */
function onSkip(which: "colormc" | "minecraft") {
  skipped.value[which] = true;
  const colormcLeft = props.colormc !== null && !skipped.value.colormc;
  const minecraftLeft = props.minecraft !== null && !skipped.value.minecraft;
  if (!colormcLeft && !minecraftLeft) {
    emit("close");
    return;
  }
  // 当前页跳过了，就切到还没答的那页
  if (which === "colormc" && minecraftLeft) tab.value = "minecraft";
  else if (which === "minecraft" && colormcLeft) tab.value = "colormc";
}
</script>

<template>
  <!-- 右上角不画 ✕：关闭入口只留底部那个 -->
  <BaseModal :title="t('oldData.title')" :width="560" :closable="false" @close="emit('close')">
    <div class="old-modal">
      <p class="old-hint">{{ t("oldData.hint") }}</p>

      <!-- 两个来源分页签；只有一个来源时不必画页签 -->
      <SegmentedTabs v-if="hasBoth" v-model="tab" :options="tabOptions" class="old-tabs" />

      <!-- v-show 保持挂载：切页不打断正在跑的迁移 / 导入 -->
      <ColorMcMigrateSection v-if="props.colormc" v-show="tab === 'colormc'" :info="props.colormc"
        @done="emit('done')" @busy="onBusy" @skip="onSkip('colormc')"
        @progress="onProgress('colormc', $event)" />
      <MinecraftImportSection v-if="props.minecraft" v-show="tab === 'minecraft'" :info="props.minecraft"
        @done="emit('done')" @busy="onBusy" @skip="onSkip('minecraft')"
        @progress="onProgress('minecraft', $event)" />

      <!-- 共享进度区：两个任务都在跑就两条都显示在同一个弹窗里，与当前页签无关 -->
      <div v-if="runningTasks.length" class="old-progress">
        <div v-for="task in runningTasks" :key="task.id" class="old-task">
          <div class="old-task-head">
            <span class="old-name">{{ task.name }}</span>
            <span class="old-meta">{{ task.stage }}</span>
          </div>
          <div class="bar" :class="{ indet: task.percent < 0 }">
            <div class="bar-fill" :style="task.percent < 0 ? undefined : { width: task.percent + '%' }" />
          </div>
          <div class="run-info">
            <span v-if="task.total > 0">{{ task.done }} / {{ task.total }}</span>
            <span class="cur">{{ task.text }}</span>
          </div>
        </div>
      </div>

      <div class="modal-actions">
        <BaseButton :disabled="busy" @click="emit('close')">{{
          t("oldData.close") }}</BaseButton>
      </div>
    </div>
  </BaseModal>
</template>

<style scoped>
.old-hint {
  margin: 0 0 12px;
  font-size: 12.5px;
  color: var(--text-dim);
}

/* 来源页签：紧贴上面一行说明，左对齐；两页内容从页签下方开始 */
.old-tabs {
  align-self: flex-start;
  margin-bottom: 12px;
}

/* 两页共用的外观：定义在弹窗这一层、用 :deep 穿透到子组件 ——
   同一套卡片样式在 ColorMC 与 .minecraft 各写一份就会走样，见 AGENTS §16.4。
   两页靠 v-show 切换，同时只显示一页，节本身不再画分隔线与留白 */
.old-modal :deep(.old-section) {
  padding: 0;
  border-top: none;
}

.old-modal :deep(.old-head) {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 4px;
}

.old-modal :deep(.old-name) {
  font-size: 13px;
  font-weight: 700;
}

.old-modal :deep(.old-meta) {
  font-size: 11.5px;
  color: var(--text-dim);
}

/* 来源路径：等宽 + 任意位置断行（长路径不该撑破弹窗） */
.old-modal :deep(.src) {
  font-family: "Cascadia Code", Consolas, monospace;
  font-size: 12.5px;
  color: var(--text);
  word-break: break-all;
}

.old-modal :deep(.warn) {
  margin: 10px 0 0;
  color: var(--text-dim);
  font-size: 12.5px;
}

.old-modal :deep(.error) {
  margin: 10px 0 0;
  color: var(--red);
  font-size: 12.5px;
  word-break: break-all;
}

.old-modal :deep(.settled) {
  margin: 8px 0 0;
  font-size: 12.5px;
  color: var(--text-dim);
}

.old-modal :deep(.old-actions) {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 10px;
}

/* 版本 / 实例名两行：标签定宽，控件占满剩余宽度 */
.old-modal :deep(.old-form) {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 8px;
}

.old-modal :deep(.old-form .field-label) {
  flex-shrink: 0;
  width: 52px;
}

.old-modal :deep(.old-form .field-input),
.old-modal :deep(.old-form .field-select) {
  flex: 1;
  min-width: 0;
}

.old-modal :deep(.old-loader) {
  flex-shrink: 0;
  font-size: 11.5px;
  color: var(--text-dim);
}

/* ---------- 共享进度区：两个任务都在跑时上下两条进度并排在同一块里 ---------- */

.old-progress {
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.old-task + .old-task {
  margin-top: 12px;
}

.old-task-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
}

.old-modal .bar {
  height: 6px;
  margin: 10px 0 6px;
  border-radius: 999px;
  overflow: hidden;
  background: var(--bg-hover);
}

.old-modal .bar-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent-grad, var(--accent));
  transition: width 0.15s ease;
}

.old-modal .bar.indet .bar-fill {
  width: 40%;
  animation: old-data-run 1.1s ease-in-out infinite;
}

@keyframes old-data-run {
  0% {
    transform: translateX(-110%);
  }

  100% {
    transform: translateX(260%);
  }
}

.old-modal .run-info {
  display: flex;
  justify-content: space-between;
  gap: 10px;
  font-size: 12.5px;
  color: var(--text-dim);
}

.old-modal .run-info .cur {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* ---------- 结果 ---------- */

.old-modal :deep(.line) {
  font-size: 12.5px;
  line-height: 1.7;
  word-break: break-all;
}

.old-modal :deep(.line.ok) {
  color: var(--text);
}

.old-modal :deep(.line.bad) {
  color: var(--red);
}

.old-modal :deep(.line.warn) {
  color: var(--text-dim);
}

.old-modal :deep(.compat) {
  margin-top: 10px;
}

.old-modal :deep(.compat-head) {
  font-size: 12.5px;
  color: var(--text-dim);
  margin-bottom: 4px;
}

.old-modal :deep(.compat-line) {
  display: flex;
  gap: 8px;
  align-items: baseline;
  margin-bottom: 4px;
}

.old-modal :deep(.tag) {
  flex: none;
  padding: 1px 8px;
  border-radius: 999px;
  font-size: 10.5px;
  background: var(--bg-hover);
  color: var(--text-dim);
  white-space: nowrap;
}

.old-modal :deep(.tag.ok) {
  background: color-mix(in srgb, var(--green) 14%, transparent);
  color: var(--green);
}

.old-modal :deep(.tag.partial) {
  background: color-mix(in srgb, var(--yellow) 16%, transparent);
  color: var(--yellow, var(--text));
}

.old-modal :deep(.names) {
  min-width: 0;
  font-size: 12.5px;
  color: var(--text-dim);
  line-height: 1.7;
}

.old-modal :deep(.names code) {
  font-family: "Cascadia Code", Consolas, monospace;
  margin-right: 8px;
  color: var(--text);
}
</style>
