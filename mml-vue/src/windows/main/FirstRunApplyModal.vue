<script setup lang="ts">
// 首启最后一步：在用户按下「完成」后才真正执行前面选择好的旧数据处理。
// 按 ColorMC → .minecraft 的顺序跑，显示进度；只有兼容模式才需要重启，其它情况直接完成。
import { computed, onMounted, ref } from "vue";
import { commands } from "../../lib/bindings";
import { api, onColormcProgress, onMinecraftProgress } from "../../lib/api";
import { t, tErr } from "../../lib/i18n";
import { showError } from "../../lib/errorDialog";
import { loadGuiConfig, saveGuiConfig } from "../../lib/guiConfig";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import type { FirstRunOldDataPlan } from "./firstRunPlan";

const props = defineProps<{
  /** 用户在向导里收集的旧数据处理方案 */
  plan: FirstRunOldDataPlan;
}>();

const emit = defineEmits<{
  /** 文件迁移 / 导入结束，主窗口刷新实例、分组与账户 */
  (e: "updated"): void;
  /** 用户选择稍后重启，关闭结果弹窗 */
  (e: "close"): void;
}>();

/** 是否仍在处理任务 */
const busy = ref(true);
/** 当前阶段文案 */
const stage = ref("");
/** 当前处理的文件 / 版本详情 */
const detail = ref("");
/** 0–100；-1 表示总数未知 */
const percent = ref(-1);
/** 完成后的结果摘要，一行一个 */
const results = ref<string[]>([]);
/** 是否有操作失败，用于完成文案 */
const hasFailed = ref(false);
/** 只有 .minecraft 兼容模式需要重启生效；导入 / ColorMC 迁移都是直接生效 */
const needsRestart = computed(() => props.plan.minecraft?.mode === "compat");

/** 进度条宽度文案；总数未知时返回 undefined 让 .is-roll 自己滚动 */
function barStyle() {
  return percent.value < 0 ? undefined : { width: `${percent.value}%` };
}

/** 执行 ColorMC 的复制 / 移动迁移；不迁移时只落提示标记 */
async function runColorMc() {
  const color = props.plan.colorMc;
  if (!color) return;
  if (color.mode === "skip") {
    try {
      await api.skipColorMc();
    } catch {
      /* 标记写不上不挡完成，下次启动顶多再问一次 */
    }
    return;
  }
  stage.value = t(color.mode === "copy" ? "firstRunApply.colorMcCopy" : "firstRunApply.colorMcMove");
  percent.value = -1;
  detail.value = "";
  const unlisten = await onColormcProgress((p) => {
    stage.value = t(`colormc.stage.${p.stage}`);
    detail.value = p.text;
    percent.value = p.total > 0 ? Math.min(100, Math.round((p.done / p.total) * 100)) : -1;
  });
  try {
    const report = await api.migrateColorMc(color.info.path, color.mode);
    results.value.push(t("colormc.entriesDone", { n: report.entries }));
    if (report.accounts) results.value.push(t("colormc.accountsDone", { n: report.accounts }));
    if (report.failed.length) {
      hasFailed.value = true;
      results.value.push(t("colormc.failedHead", { n: report.failed.length }) + report.failed.join(t("common.listSep")));
    }
  } catch (e) {
    hasFailed.value = true;
    showError(tErr(e));
  } finally {
    unlisten();
  }
}

/** 执行 .minecraft 的导入或兼容模式；导入模式逐个版本创建独立实例 */
async function runMinecraft() {
  const mc = props.plan.minecraft;
  if (!mc) return;
  if (mc.mode === "compat") {
    stage.value = t("firstRunApply.compatSaving");
    percent.value = -1;
    detail.value = mc.info.path;
    try {
      const cfg = await loadGuiConfig();
      await saveGuiConfig({
        experimental: { ...cfg?.experimental, minecraftFolderCompat: true },
        mcFolder: mc.info.path,
      });
      try {
        await api.skipMinecraft();
      } catch {
        /* 标记写不上不挡兼容配置保存 */
      }
      results.value.push(t("firstRunApply.compatSaved"));
    } catch (e) {
      hasFailed.value = true;
      showError(tErr(e));
    }
    return;
  }

  stage.value = t("firstRunApply.minecraftImporting");
  percent.value = -1;
  detail.value = "";
  const unlisten = await onMinecraftProgress((p) => {
    detail.value = p.text;
    percent.value = p.total > 0 ? Math.min(100, Math.round((p.done / p.total) * 100)) : -1;
  });
  try {
    for (const version of mc.versions) {
      stage.value = t("firstRunApply.minecraftImportingVersion", { version });
      percent.value = -1;
      detail.value = "";
      try {
        const result = await api.importMinecraft(mc.info.path, version, null);
        results.value.push(`${result.name} · ${t("minecraft.done", { n: result.files })}`);
        if (result.failed.length) {
          hasFailed.value = true;
          results.value.push(t("minecraft.failed", { n: result.failed.length }));
        }
      } catch (e) {
        hasFailed.value = true;
        showError(`${version}${t("common.detailSep")}${tErr(e)}`);
      }
    }
  } finally {
    unlisten();
  }
}

/** 按方案顺序执行全部任务 */
async function run() {
  try {
    await runColorMc();
    await runMinecraft();
  } catch (e) {
    hasFailed.value = true;
    showError(tErr(e));
  } finally {
    busy.value = false;
    emit("updated");
  }
}

/** 立即重启启动器 */
async function restart() {
  try {
    await commands.windows.restartApp();
  } catch (e) {
    showError(tErr(e));
  }
}

onMounted(() => void run());
</script>

<template>
  <BaseModal :title="t('firstRunApply.title')" :width="480" :closable="false">
    <div v-if="busy">
      <p class="apply-stage">{{ stage }}</p>
      <div class="apply-track">
        <div class="apply-fill" :class="{ 'is-roll': percent < 0 }" :style="barStyle()" />
      </div>
      <p class="apply-detail">{{ detail }}</p>
    </div>
    <template v-else>
      <p class="apply-stage">{{ hasFailed ? t("firstRunApply.partial") : t("firstRunApply.done") }}</p>
      <p v-for="line in results" :key="line" class="apply-detail">{{ line }}</p>
      <template v-if="needsRestart">
        <p class="apply-question">{{ t("firstRunApply.restartQuestion") }}</p>
        <div class="modal-actions">
          <BaseButton @click="emit('close')">{{ t("firstRunApply.later") }}</BaseButton>
          <BaseButton variant="primary" @click="restart">{{ t("firstRunApply.restartNow") }}</BaseButton>
        </div>
      </template>
      <div v-else class="modal-actions">
        <BaseButton variant="primary" @click="emit('close')">{{ t("actions.close") }}</BaseButton>
      </div>
    </template>
  </BaseModal>
</template>

<style scoped>
.apply-stage {
  margin: 0 0 10px;
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.apply-track {
  height: 8px;
  margin-bottom: 8px;
  border-radius: 999px;
  background: var(--bg-hover);
  overflow: hidden;
}

.apply-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
  transition: width 0.15s var(--ease-out);
}

.apply-fill.is-roll {
  width: 40%;
  animation: progress-roll 1.1s var(--ease-in-out) infinite;
}

.apply-detail {
  margin: 0 0 4px;
  min-height: 18px;
  font-size: 11.5px;
  line-height: 1.6;
  color: var(--text-dim);
  word-break: break-all;
}

.apply-question {
  margin: 12px 0 0;
  font-size: 12.5px;
  color: var(--text);
  line-height: 1.6;
}
</style>
