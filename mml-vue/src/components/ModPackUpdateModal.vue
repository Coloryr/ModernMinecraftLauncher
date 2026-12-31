<script setup lang="ts">
// 整合包 / 服务器包更新的确认窗：把更新信息摆出来，用户点了确认才开更新
//
// 入口在**实例设置**面板（InstanceMetaPanel），不在资源管理窗口 —— 升级动的是整个实例。
// 更新本身在后端跑（挂在共享的整合包任务表上），进度与取消在标题栏 / 整合包任务里，
// 这里只负责"确认"这一步。
import { computed, ref, watch } from "vue";
import { formatIsoTime } from "../lib/format";
import { t } from "../lib/i18n";
import BaseButton from "./ui/BaseButton.vue";
import BaseModal from "./ui/BaseModal.vue";
import type { ModPackUpdateDto } from "../lib/bindings";

const props = defineProps<{
  /** 检查结果，调用方只在 `hasUpdate` 为真时打开 */
  result: ModPackUpdateDto;
}>();

const emit = defineEmits<{
  /** 关掉，不更新 */
  (e: "close"): void;
  /** 确认更新，载荷是要升到的那份文件编号 */
  (e: "update", fileId: string): void;
}>();

/** 这次更新的是在线服务器包：版本按"本地包版本 → 发布地址上的包版本"显示 */
const serverPack = computed(() => props.result.source === "serverpack");

/** 服务器包的清单差异有没有内容：三个计数全 0 时不显示那一行 */
const changed = computed(
  () => props.result.addedFiles + props.result.removedFiles + props.result.changedFiles > 0,
);

/** 确认窗里可选的一个更新目标 */
interface TargetOption {
  /** same = 该游戏版本的最新版，latest = 全平台最新版 */
  kind: "same" | "latest";
  /** 目标文件编号 */
  fileId: string;
  /** 版本名 */
  version: string;
  /** 文件名 */
  file: string;
  /** 发布时间，ISO 8601 */
  date: string;
  /** 该文件标注的适用游戏版本 */
  gameVersions: string[];
}

/** 当前能升到的候选版本：同游戏版本最新版排前面，其次才是可能跨游戏版本的全平台最新版 */
const options = computed<TargetOption[]>(() => {
  if (serverPack.value) return [];
  const list: TargetOption[] = [];
  const same = props.result.sameGameVersion;
  if (same && same.fileId !== props.result.fileId) {
    list.push({
      kind: "same",
      fileId: same.fileId,
      version: same.version,
      file: same.file,
      date: same.date,
      gameVersions: same.gameVersions,
    });
  }
  if (
    props.result.newFileId &&
    props.result.newFileId !== props.result.fileId &&
    props.result.newFileId !== same?.fileId
  ) {
    list.push({
      kind: "latest",
      fileId: props.result.newFileId,
      version: props.result.newVersion,
      file: props.result.newFile,
      date: props.result.date,
      gameVersions: props.result.newGameVersions,
    });
  }
  return list;
});

/** 选中的目标文件编号；默认选更安全的同游戏版本最新版（没有时选最新版） */
const chosen = ref("");

watch(
  options,
  (list) => {
    if (!list.some((item) => item.fileId === chosen.value)) {
      chosen.value = list[0]?.fileId ?? "";
    }
  },
  { immediate: true },
);

/** 当前游戏版本已经是最新版：这时同版本选项为空，只留可能跨游戏版本的最新版 */
const sameGameVersionInstalled = computed(
  () => !serverPack.value && props.result.sameGameVersion?.fileId === props.result.fileId,
);

/** 确认更新：平台整合包用所选候选的文件编号，服务器包沿用旧的目标字段 */
function confirmUpdate() {
  if (serverPack.value) {
    emit("update", props.result.newFileId);
    return;
  }
  if (chosen.value) emit("update", chosen.value);
}
</script>

<template>
  <BaseModal :title="t(serverPack ? 'resource.serverPackUpdateTitle' : 'resource.modpackUpdateTitle')" :closable="false"
    @close="emit('close')">
    <!-- 实例名是这一窗的主角：居中、大一号，不加"实例："之类的引导词 -->
    <p class="pack-name">{{ props.result.instanceName }}</p>
    <template v-if="serverPack">
      <p class="pack-version">
        {{
          t("update.serverPackVersion", {
            from: props.result.fileId || "-",
            to: props.result.newVersion || "-",
          })
        }}
      </p>
      <p v-if="changed" class="pack-changes">
        {{
          t("update.changes", {
            added: props.result.addedFiles,
            removed: props.result.removedFiles,
            changed: props.result.changedFiles,
          })
        }}
      </p>
    </template>
    <template v-else>
      <p class="pack-current">
        {{ t("update.modpackCurrentGameVersion", { version: props.result.currentGameVersion || "-" }) }}
      </p>
      <p class="pack-choose-title">{{ t("update.modpackChooseVersion") }}</p>
      <div class="pack-choices" role="radiogroup" :aria-label="t('update.modpackChooseVersion')">
        <label v-for="option in options" :key="option.fileId" class="pack-choice"
          :class="{ 'is-selected': chosen === option.fileId }">
          <input v-model="chosen" type="radio" class="pack-radio" name="modpack-update-target"
            :value="option.fileId" />
          <span class="pack-choice-body">
            <span class="pack-choice-title">
              {{ t(option.kind === "same" ? "update.modpackSameVersion" : "update.modpackLatestVersion") }}
            </span>
            <span class="pack-choice-version">{{ option.version || option.file }}</span>
            <span v-if="option.date" class="pack-choice-meta">
              {{ t("resource.modpackNewDate", { date: formatIsoTime(option.date) }) }}
            </span>
            <span v-if="option.kind === 'same'" class="pack-choice-meta">
              {{ t("update.modpackSameVersionHint", { version: props.result.currentGameVersion || "-" }) }}
            </span>
            <span v-else-if="option.gameVersions.length" class="pack-choice-warn">
              {{ t("update.modpackLatestVersionHint", { version: option.gameVersions.join(" / ") }) }}
            </span>
          </span>
        </label>
      </div>
      <p v-if="sameGameVersionInstalled" class="pack-hint">{{ t("update.modpackSameVersionCurrent") }}</p>
      <p v-else-if="!props.result.sameGameVersion" class="pack-hint">
        {{ t("update.modpackNoSameVersion", { version: props.result.currentGameVersion || "-" }) }}
      </p>
    </template>
    <div class="modal-actions">
      <BaseButton @click="emit('close')">{{ t("resource.cancel") }}</BaseButton>
      <!-- 与模组更新弹窗的确认按钮同一档（primary），别在同一个窗口里两套 -->
      <BaseButton variant="primary" :disabled="!serverPack && !chosen" @click="confirmUpdate">
        {{ t(serverPack ? "resource.serverPackUpdate" : "update.modpackUpdateSelected") }}
      </BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
/* 三行信息：实例 / 版本 / 差异（平台包第二行是发布时间），从主到次 */
.pack-name,
.pack-version,
.pack-date,
.pack-changes {
  margin: 0;
  line-height: 1.6;
}

/* 实例名居中、按 heading 档：它是"更新哪个实例"的唯一答案，与下面的版本行分得开 */
.pack-name {
  margin-bottom: 6px;
  text-align: center;
  font-size: 15px;
  font-weight: 600;
  color: var(--text);
}

.pack-version {
  font-size: 13px;
  color: var(--text);
}

.pack-date,
.pack-changes {
  font-size: 11.5px;
  color: var(--text-dim);
}

.pack-changes {
  margin-top: 4px;
}

.pack-current {
  margin: 0 0 8px;
  font-size: 11.5px;
  color: var(--text-dim);
}

.pack-choose-title {
  margin: 0 0 6px;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text);
}

.pack-choices {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.pack-choice {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background-color: var(--bg-card);
  cursor: pointer;
}

.pack-choice.is-selected {
  border-color: var(--accent);
  background-color: var(--accent-soft);
}

.pack-radio {
  margin: 2px 0 0;
  accent-color: var(--accent);
  flex-shrink: 0;
}

.pack-choice-body {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.pack-choice-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text);
}

.pack-choice-version {
  font-size: 13px;
  color: var(--text);
}

.pack-choice-meta,
.pack-choice-warn {
  font-size: 11.5px;
  color: var(--text-dim);
}

.pack-choice-warn {
  color: var(--yellow);
}

.pack-hint {
  margin: 8px 0 0;
  font-size: 11.5px;
  color: var(--text-dim);
}
</style>
