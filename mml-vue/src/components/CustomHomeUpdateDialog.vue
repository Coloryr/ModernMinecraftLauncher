<script setup lang="ts">
// 自定义主页面网络升级弹窗：更新说明 + 下载进度，完成后再提示重启
//
// 状态在 lib/customHomeUpdate.ts；后端进度事件只发给发起升级的窗口，
// 所以这个弹窗挂在 App.vue 根上，主窗口启动检查与设置页手动检查共用一份。
import { computed } from "vue";
import { t } from "../lib/i18n";
import { formatSize } from "../lib/format";
import BaseButton from "./ui/BaseButton.vue";
import BaseModal from "./ui/BaseModal.vue";
import {
  closeCustomHomeUpdate,
  customHomeUpdate,
  customHomeUpdateCountdown,
  customHomeUpdatePercent,
  customHomeUpdateRolling,
  restartLauncherForHomeUpdate,
  retryCustomHomeUpdate,
} from "../lib/customHomeUpdate";

/** 下载中：不能关弹窗，也不能点上传这类中断流程的按钮 */
const downloading = computed(() => customHomeUpdate.phase === "downloading");
/** 百分比取整，进度条与文字共用 */
const percent = computed(() => Math.round(customHomeUpdatePercent.value));
</script>

<template>
  <BaseModal v-if="customHomeUpdate.visible" :title="t('customHomeUpdate.title')" :width="480"
    :closable="!downloading" @close="closeCustomHomeUpdate">
    <div class="home-update flex flex-col gap-3">
      <p class="home-update-state text-title font-semibold">
        <template v-if="downloading">
          {{ customHomeUpdateRolling ? t("customHomeUpdate.downloadingUnknown") : t("customHomeUpdate.downloading") }}
        </template>
        <template v-else-if="customHomeUpdate.phase === 'done'">{{ t("customHomeUpdate.done") }}</template>
        <template v-else>{{ t("customHomeUpdate.failed") }}</template>
      </p>
      <p v-if="customHomeUpdate.version" class="text-meta text-dim">
        {{ t("customHomeUpdate.version", { version: customHomeUpdate.version }) }}
      </p>

      <!-- 更新说明由服务器的清单给；没有说明就不画这一段 -->
      <section v-if="customHomeUpdate.notes.length" class="home-update-notes">
        <h4 class="home-update-notes-title text-body font-semibold">{{ t("customHomeUpdate.notes") }}</h4>
        <ul class="home-update-note-list">
          <li v-for="(note, index) in customHomeUpdate.notes" :key="index">{{ note }}</li>
        </ul>
      </section>

      <template v-if="downloading">
        <div class="progress-track" role="progressbar" aria-valuemin="0" aria-valuemax="100"
          :aria-valuenow="percent">
          <div class="progress-fill" :class="{ 'is-roll': customHomeUpdateRolling }"
            :style="customHomeUpdateRolling ? undefined : { width: percent + '%' }" />
        </div>
        <p class="text-meta text-dim">
          <template v-if="customHomeUpdateRolling">
            {{ t("customHomeUpdate.progressUnknown", { done: formatSize(customHomeUpdate.downloaded) }) }}
          </template>
          <template v-else>
            {{ t("customHomeUpdate.progress", { percent, done: formatSize(customHomeUpdate.downloaded), total: formatSize(customHomeUpdate.total) }) }}
          </template>
        </p>
      </template>

      <p v-else-if="customHomeUpdate.phase === 'done'" class="text-body text-dim">
        <template v-if="customHomeUpdateCountdown > 0">
          {{ t("customHomeUpdate.restartCountdown", { seconds: customHomeUpdateCountdown }) }}
        </template>
        <template v-else>{{ t("customHomeUpdate.restartHint") }}</template>
      </p>
      <p v-else class="home-update-error text-body">{{ customHomeUpdate.error }}</p>

      <div v-if="!downloading" class="modal-actions">
        <template v-if="customHomeUpdate.phase === 'done'">
          <BaseButton variant="primary" @click="restartLauncherForHomeUpdate">
            {{ t("customHomeUpdate.restartNow") }}
          </BaseButton>
          <BaseButton @click="closeCustomHomeUpdate">{{ t("customHomeUpdate.later") }}</BaseButton>
        </template>
        <template v-else>
          <BaseButton variant="primary" @click="retryCustomHomeUpdate">
            {{ t("customHomeUpdate.retry") }}
          </BaseButton>
          <BaseButton @click="closeCustomHomeUpdate">{{ t("actions.close") }}</BaseButton>
        </template>
      </div>
    </div>
  </BaseModal>
</template>

<style scoped>
.home-update-notes {
  max-height: 180px;
  overflow-y: auto;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-hover);
}

.home-update-notes-title {
  margin: 0 0 6px;
  color: var(--text);
}

.home-update-note-list {
  margin: 0;
  padding-left: 18px;
  color: var(--text-dim);
  font-size: 12.5px;
  line-height: 1.6;
}

.home-update-error {
  color: var(--red);
  white-space: pre-wrap;
  word-break: break-word;
}

/* 进度条本体与其余弹窗同一档：8px 高、胶囊、强调色渐变 */
.progress-track {
  height: 8px;
  border-radius: 999px;
  background: var(--bg-hover);
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent-grad);
  transition: width 0.3s;
}
</style>
