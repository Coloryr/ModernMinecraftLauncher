<script setup lang="ts">
// 首次启动 · 旧数据处理向导：先问 ColorMC（不迁移/复制/移动），下一步再问 .minecraft
// （兼容模式 / 导入模式 / 不导入三个页签，导入模式可多选版本）。这里只收集选择，不执行操作；
// 首启时等主页面设置的「完成」按下后才执行；已有配置的老用户点下一步后直接执行。
import { computed, ref } from "vue";
import type { ColorMcInfoDto, MinecraftInfoDto } from "../../lib/bindings";
import { t } from "../../lib/i18n";
import BaseModal from "../../components/ui/BaseModal.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import SegmentedTabs from "../../components/ui/SegmentedTabs.vue";
import type { FirstRunColorMcMode, FirstRunOldDataPlan } from "./firstRunPlan";

const props = defineProps<{
  /** ColorMC 探测结果；null = 本机没有或已经问过 */
  colormc: ColorMcInfoDto | null;
  /** .minecraft 探测结果；null = 本机没有或已经问过 */
  minecraft: MinecraftInfoDto | null;
}>();

/** `next` 把当前旧数据处理方案交给主窗口，由主窗口决定何时执行 */
const emit = defineEmits<{ (e: "next", plan: FirstRunOldDataPlan): void }>();

/** 当前向导步骤：只有检测到的来源才进入步骤列表 */
type Step = "colormc" | "minecraft";
const step = ref<Step>(props.colormc ? "colormc" : "minecraft");
/** 当前是第几步 / 总步数，只用于步骤提示 */
const stepIndex = computed(() => (step.value === "colormc" ? 1 : props.colormc ? 2 : 1));
const stepCount = computed(() => (props.colormc ? 1 : 0) + (props.minecraft ? 1 : 0));

/** ColorMC 处理方式，默认不迁移，避免误搬数据 */
const colorMode = ref<FirstRunColorMcMode>("skip");
/** 三个单选项 */
const colorOptions = computed(() => [
  { value: "skip" as const, label: t("colormc.skip"), desc: t("colormc.skipDesc") },
  { value: "copy" as const, label: t("colormc.copy"), desc: t("colormc.copyDesc") },
  { value: "move" as const, label: t("colormc.move"), desc: t("colormc.moveDesc") },
]);

/** .minecraft 处理方式：默认沿用导入模式 */
const mcMode = ref<"import" | "compat" | "skip">("import");
/** 三个页签：兼容模式 / 导入模式 / 不导入 */
const mcTabs = computed(() => [
  { value: "compat", label: t("minecraft.modeCompat"), icon: "folder" },
  { value: "import", label: t("minecraft.modeImport"), icon: "copy" },
  { value: "skip", label: t("minecraft.skip") },
]);
/** SegmentedTabs 的 v-model 只发 string，这里收窄回联合类型 */
function pickMcMode(value: string) {
  if (value === "compat" || value === "import" || value === "skip") mcMode.value = value;
}
/** .minecraft 版本列表 */
const versions = computed(() => props.minecraft?.versions ?? []);
/** 导入模式选中的版本，默认选最后一个（与旧单选默认一致），可继续多选 */
const selectedVersions = ref<string[]>(
  versions.value.length ? [versions.value[versions.value.length - 1].id] : [],
);
const allSelected = computed(
  () => versions.value.length > 0 && selectedVersions.value.length === versions.value.length,
);

/** 全选 / 取消全选 */
function toggleAll() {
  selectedVersions.value = allSelected.value ? [] : versions.value.map((item) => item.id);
}

/** 最后一步选了兼容模式时，这个按钮会保存配置并重启，文案直接写明白 */
const nextLabel = computed(() =>
  step.value === "minecraft" && mcMode.value === "compat"
    ? "firstRunApply.restartNow"
    : "firstRunLang.next",
);

/** 下一步是否可点：导入模式至少要选一个版本 */
const canNext = computed(
  () =>
    step.value === "colormc" ||
    mcMode.value !== "import" ||
    selectedVersions.value.length > 0,
);

/** 下一步：ColorMC 之后进 .minecraft，最后一个步骤之后把方案交主窗口 */
function next() {
  if (!canNext.value) return;
  if (step.value === "colormc" && props.minecraft) {
    step.value = "minecraft";
    return;
  }
  const plan: FirstRunOldDataPlan = {
    colorMc: props.colormc ? { info: props.colormc, mode: colorMode.value } : null,
    minecraft: props.minecraft
      ? {
          info: props.minecraft,
          mode: mcMode.value,
          versions: mcMode.value === "import" ? [...selectedVersions.value] : [],
        }
      : null,
  };
  emit("next", plan);
}

/** 版本对应的加载器显示文案 */
function loaderText(loader: string): string {
  return t(`add.loader.${loader}`);
}
</script>

<template>
  <BaseModal :title="t('oldData.title')" :width="560" :closable="false">
    <div class="old-modal">
      <div class="old-topline">
        <p class="old-hint">{{ t("oldData.hint") }}</p>
        <span class="old-step">{{ t("firstRun.step", { n: stepIndex, total: stepCount }) }}</span>
      </div>

      <!-- 第一步：ColorMC 数据处理方式，三选一 -->
      <section v-if="step === 'colormc' && props.colormc" class="old-section">
        <div class="old-head">
          <span class="old-name">ColorMC</span>
          <span class="old-meta">{{ t(`colormc.from.${props.colormc.from}`) }} · {{ t("colormc.instances", { n: props.colormc.instances }) }}</span>
        </div>
        <div class="src">{{ props.colormc.path }}</div>
        <p class="warn">{{ t("colormc.hint") }}</p>
        <p class="old-question">{{ t("colormc.modeTitle") }}</p>
        <div class="mc-choice-list" role="radiogroup" :aria-label="t('colormc.modeTitle')">
          <label v-for="opt in colorOptions" :key="opt.value" class="mc-choice" :class="{ active: colorMode === opt.value }">
            <input v-model="colorMode" type="radio" name="colormc-mode" :value="opt.value" />
            <span class="mc-choice-text">
              <span class="mc-choice-name">{{ opt.label }}</span>
              <span class="mc-choice-desc">{{ opt.desc }}</span>
            </span>
          </label>
        </div>
      </section>

      <!-- 第二步：.minecraft 数据处理方式，三页签 -->
      <section v-else-if="step === 'minecraft' && props.minecraft" class="old-section">
        <div class="old-head">
          <span class="old-name">{{ t("minecraft.section") }}</span>
          <span class="old-meta">{{ t("minecraft.versions", { n: versions.length }) }}</span>
        </div>
        <div class="src">{{ props.minecraft.path }}</div>
        <p class="old-question">{{ t("minecraft.modeTitle") }}</p>
        <SegmentedTabs class="mc-tabs" :model-value="mcMode" :options="mcTabs" @update:model-value="pickMcMode" />

        <template v-if="mcMode === 'compat'">
          <p class="warn">
            <strong>{{ t("minecraft.compatExperimental") }}</strong>{{ t("minecraft.compatDesc") }}
          </p>
          <p class="warn is-danger">{{ t("minecraft.compatWarning") }}</p>
        </template>
        <template v-else-if="mcMode === 'import'">
          <div class="mc-ver-head">
            <span class="field-label">{{ t("minecraft.versionPick") }}</span>
            <button type="button" class="mc-link" @click="toggleAll">
              {{ allSelected ? t("minecraft.unselectAll") : t("minecraft.selectAll") }}
            </button>
          </div>
          <div class="mc-version-list">
            <label v-for="item in versions" :key="item.id" class="mc-version-row" :class="{ active: selectedVersions.includes(item.id) }">
              <input v-model="selectedVersions" type="checkbox" :value="item.id" />
              <span class="mc-version-name">{{ item.id }}</span>
              <span class="old-loader">{{ loaderText(item.loader) }}</span>
            </label>
          </div>
        </template>
      </section>

      <div class="modal-actions old-actions">
        <BaseButton variant="primary" :disabled="!canNext" @click="next">{{ t(nextLabel) }}</BaseButton>
      </div>
    </div>
  </BaseModal>
</template>

<style scoped>
.old-hint {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-dim);
}

.old-topline {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 10px;
}

.old-step {
  flex-shrink: 0;
  font-size: 11.5px;
  color: var(--text-dim);
}

.old-head {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-bottom: 4px;
}

.old-name {
  font-size: 13px;
  font-weight: 700;
}

.old-meta,
.old-loader {
  flex-shrink: 0;
  font-size: 11.5px;
  color: var(--text-dim);
}

.src {
  font-family: "Cascadia Code", Consolas, monospace;
  font-size: 12.5px;
  color: var(--text);
  word-break: break-all;
}

.warn {
  margin: 10px 0 0;
  color: var(--text-dim);
  font-size: 12.5px;
  line-height: 1.6;
}

.warn.is-danger {
  color: var(--red);
}

.old-question {
  margin: 10px 0 0;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text);
}

.mc-choice-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 8px;
}

.mc-choice {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-card);
  cursor: pointer;
  transition: border-color 0.12s, background 0.12s;
}

.mc-choice:hover {
  border-color: var(--accent-border);
  background: var(--bg-hover);
}

.mc-choice.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.mc-choice input {
  margin: 3px 0 0;
  flex-shrink: 0;
  accent-color: var(--accent);
}

.mc-choice-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.mc-choice-name {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text);
}

.mc-choice.active .mc-choice-name {
  color: var(--accent);
}

.mc-choice-desc {
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--text-dim);
}

.mc-tabs {
  align-self: flex-start;
  margin-top: 8px;
}

.mc-ver-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 8px;
}

.mc-link {
  border: none;
  padding: 0;
  background: transparent;
  color: var(--accent);
  font-size: 11.5px;
  font-family: inherit;
  cursor: pointer;
}

.mc-version-list {
  /* 超过 5 行在列表内部滚动，不撑高弹窗；不用 scrollbar-gutter 预留槽位，
     否则选中行的底色会在右侧留出白条，跟圆角列表框错位 */
  max-height: 144px;
  margin-top: 4px;
  border: 1px solid var(--border);
  border-radius: 10px;
  overflow-y: auto;
  background: var(--bg-card);
}

.old-modal > .modal-actions {
  margin-top: 10px;
}

.mc-version-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 28px;
  padding: 2px 10px;
  cursor: pointer;
}

.mc-version-row + .mc-version-row {
  border-top: 1px solid var(--border);
}

.mc-version-row:hover,
.mc-version-row.active {
  background: var(--bg-hover);
}

.mc-version-row input {
  flex-shrink: 0;
  accent-color: var(--accent);
}

.mc-version-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  font-size: 12.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
