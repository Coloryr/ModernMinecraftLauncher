<script setup lang="ts">
// 首次启动 · 旧数据处理向导：先问 ColorMC（不迁移/复制/移动），下一步再问 .minecraft
// （兼容模式或导入模式，导入模式可多选版本）。这里只收集选择，不执行操作；
// 等主页面设置的「完成」按下后才统一执行，再询问是否立即重启。
import { computed, ref } from "vue";
import type { ColorMcInfoDto, MinecraftInfoDto } from "../../lib/bindings";
import { t } from "../../lib/i18n";
import BaseModal from "../../components/ui/BaseModal.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import type { FirstRunColorMcMode, FirstRunOldDataPlan } from "./firstRunPlan";

const props = defineProps<{
  /** ColorMC 探测结果；null = 本机没有或已经问过 */
  colormc: ColorMcInfoDto | null;
  /** .minecraft 探测结果；null = 本机没有或已经问过 */
  minecraft: MinecraftInfoDto | null;
}>();

/** `next` 把当前旧数据处理方案交给主窗口，在首启最后一步才执行 */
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
const mcMode = ref<"import" | "compat">("import");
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

/** 下一步是否可点：导入模式至少要选一个版本 */
const canNext = computed(
  () => step.value === "colormc" || mcMode.value === "compat" || selectedVersions.value.length > 0,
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

/** 整个旧数据步骤都跳过：已探测到的来源都落跳过标记，之后不再询问 */
function skipOldData() {
  const plan: FirstRunOldDataPlan = {
    colorMc: props.colormc ? { info: props.colormc, mode: "skip" } : null,
    minecraft: props.minecraft ? { info: props.minecraft, mode: "skip", versions: [] } : null,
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

      <!-- 第二步：.minecraft 数据处理方式 -->
      <section v-else-if="step === 'minecraft' && props.minecraft" class="old-section">
        <div class="old-head">
          <span class="old-name">{{ t("minecraft.section") }}</span>
          <span class="old-meta">{{ t("minecraft.versions", { n: versions.length }) }}</span>
        </div>
        <div class="src">{{ props.minecraft.path }}</div>
        <p class="old-question">{{ t("minecraft.modeTitle") }}</p>
        <div class="mc-mode-grid" role="radiogroup" :aria-label="t('minecraft.modeTitle')">
          <button type="button" class="mc-mode-card" :class="{ active: mcMode === 'compat' }" role="radio"
            :aria-checked="mcMode === 'compat'" @click="mcMode = 'compat'">
            <GlyphIcon class="mc-mode-icon" name="folder" :size="16" />
            <span class="mc-mode-text">
              <span class="mc-mode-name">{{ t("minecraft.modeCompat") }}</span>
              <span class="mc-mode-desc">{{ t("minecraft.compatDesc") }}</span>
            </span>
          </button>
          <button type="button" class="mc-mode-card" :class="{ active: mcMode === 'import' }" role="radio"
            :aria-checked="mcMode === 'import'" @click="mcMode = 'import'">
            <GlyphIcon class="mc-mode-icon" name="copy" :size="16" />
            <span class="mc-mode-text">
              <span class="mc-mode-name">{{ t("minecraft.modeImport") }}</span>
              <span class="mc-mode-desc">{{ t("minecraft.importDesc") }}</span>
            </span>
          </button>
        </div>

        <template v-if="mcMode === 'import'">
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
          <p class="warn">{{ t("minecraft.hint") }}</p>
        </template>
        <p v-else class="warn">{{ t("minecraft.compatRestartHint") }}</p>
      </section>

      <div class="modal-actions old-actions">
        <BaseButton variant="plain" class="old-skip" @click="skipOldData">{{ t("oldData.skip") }}</BaseButton>
        <BaseButton variant="primary" :disabled="!canNext" @click="next">{{ t("firstRunLang.next") }}</BaseButton>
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

.mc-mode-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  margin-top: 8px;
}

.mc-mode-card {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--bg-card);
  color: var(--text-dim);
  font-family: inherit;
  text-align: left;
  cursor: pointer;
  transition: border-color 0.12s, background 0.12s;
}

.mc-mode-card:hover {
  border-color: var(--accent-border);
  background: var(--bg-hover);
}

.mc-mode-card.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.mc-mode-icon {
  flex-shrink: 0;
  margin-top: 1px;
}

.mc-mode-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.mc-mode-name {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text);
}

.mc-mode-card.active .mc-mode-name {
  color: var(--accent);
}

.mc-mode-desc {
  font-size: 11.5px;
  line-height: 1.6;
  color: var(--text-dim);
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

.old-actions .old-skip {
  margin-right: auto;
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
