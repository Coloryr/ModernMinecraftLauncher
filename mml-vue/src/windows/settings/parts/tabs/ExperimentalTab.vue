<script setup lang="ts">
// 设置窗口 · 实验性功能页：管理员启动、资源映射与 .minecraft 文件夹兼容已接线；URI / 沙盒启动尚未实现，开关禁用。
// 客户端设置被锁定时，开关同样隐藏，这一页只剩解锁入口。
import { computed, onMounted } from "vue";
import { t } from "../../../../lib/i18n";
import { isSourceBuild } from "../../../../lib/buildInfo";
import {
  attachMapping,
  mapping as mappingResources,
  progress as mapProgress,
  result as mapResult,
  startMapping,
} from "../../../../lib/resourceMap";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseSwitch from "../../../../components/ui/BaseSwitch.vue";
import { openWindow } from "../../../../windows/windowManager";
import SettingsGroup from "../SettingsGroup.vue";
import type { useSettingsClient } from "../../composables/useSettingsClient";

const props = defineProps<{
  /** 客户端设置的状态与保存方法，实验性开关与锁定状态都在它上面 */
  settings: ReturnType<typeof useSettingsClient>;
  /** 本次设置窗口是否已解锁客户端设置 */
  clientUnlocked: boolean;
  /** 需要高亮脉冲的分组 id（搜索命中） */
  flashGroup?: string;
}>();

const emit = defineEmits<{
  /** 请求输入密码解锁客户端设置，弹框由设置窗口统一管 */
  (e: "unlock"): void;
}>();

const { client, experimental, applyExperimental, mcFolder, pickMcFolder, clearMcFolder } = props.settings;

/** 开关属于锁定范围：锁着且本次未解锁时整组隐藏，只留解锁入口 */
const locked = computed(() => client.value.lockClient && !props.clientUnlocked);

// 存量映射的状态放在 lib/resourceMap 里：切到别的设置页再回来，组件会重建，
// 状态留在组件里的话进度条就没了

/** 处理进度百分比 */
const mapPercent = computed(() => {
  const total = mapProgress.value?.total ?? 0;
  if (total <= 0) return 0;
  return Math.min(100, ((mapProgress.value?.done ?? 0) / total) * 100);
});

/** 总数还不知道（0 / 0）：进度条走无限滚动 */
const mapRolling = computed(() => (mapProgress.value?.total ?? 0) <= 0);

/** 处理中的 done/total 文字 */
const mapProgressText = computed(() =>
  t("winSettings.resourceLinkProgress", {
    done: mapProgress.value?.done ?? 0,
    total: mapProgress.value?.total ?? 0,
  }),
);

// 窗口重新打开时任务可能还在跑：把状态接回来，进度条立刻续上
onMounted(() => void attachMapping());

/** 上一次处理的统计文字 */
const mapState = computed(() =>
  mapResult.value
    ? t("winSettings.resourceLinkMapDone", {
        instances: mapResult.value.instances,
        mapped: mapResult.value.mapped,
        failed: mapResult.value.failed,
        skipped: mapResult.value.skipped,
      })
    : "",
);
</script>

<template>
  <SettingsGroup v-if="!locked" id="experimental" title-key="winSettings.secExperimental"
    :flash="flashGroup === 'experimental'">
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.launcherAdmin") }}</span>
      </div>
      <BaseSwitch v-model="experimental.launcherAdmin" @update:model-value="applyExperimental" />
    </div>
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.instanceAdmin") }}</span>
      </div>
      <BaseSwitch v-model="experimental.instanceAdmin" @update:model-value="applyExperimental" />
    </div>
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.resourceLink") }}</span>
        <span class="switch-state">{{ t("winSettings.resourceLinkDesc") }}</span>
      </div>
      <BaseSwitch v-model="experimental.resourceLink" @update:model-value="applyExperimental" />
    </div>
    <template v-if="experimental.resourceLink">
      <div class="map-actions flex items-center flex-wrap gap-2">
        <BaseButton size="sm" variant="accent" :disabled="mappingResources" @click="startMapping">
          {{ mappingResources ? t("winSettings.resourceLinkMapping") : t("winSettings.resourceLinkMap") }}
        </BaseButton>
        <BaseButton size="sm" @click="openWindow('downloaded_resources')">{{ t("winSettings.resourceLinkList") }}</BaseButton>
        <span v-if="mapState" class="map-state text-meta text-dim">{{ mapState }}</span>
      </div>
      <div v-if="mappingResources" class="map-progress flex items-center gap-2">
        <div class="map-progress-track flex-1 h-2 bg-card border border-border rounded-pill overflow-hidden">
          <div class="map-progress-fill h-full bg-accent transition-[width] duration-150" :class="{ 'is-roll': mapRolling }"
            :style="mapRolling ? undefined : { width: mapPercent + '%' }" />
        </div>
        <span class="map-state text-meta text-dim">{{ mapProgressText }}</span>
      </div>
      <p class="field-desc">{{ t("winSettings.resourceLinkMapHint") }}</p>
    </template>

    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.minecraftFolderCompat") }}</span>
        <span class="switch-state">{{ t("winSettings.minecraftFolderCompatDesc") }}</span>
      </div>
      <BaseSwitch v-model="experimental.minecraftFolderCompat" @update:model-value="applyExperimental" />
    </div>
    <template v-if="experimental.minecraftFolderCompat">
      <label class="field-label" for="set-mc-folder">{{ t("winSettings.minecraftFolderPath") }}</label>
      <div class="path-row">
        <input id="set-mc-folder" class="field-input flex-1 min-w-0" :value="mcFolder" readonly
          :placeholder="t('winSettings.minecraftFolderAuto')" />
        <BaseButton size="sm" @click="pickMcFolder">{{ t("winSettings.minecraftFolderPick") }}</BaseButton>
        <BaseButton v-if="mcFolder" size="sm" @click="clearMcFolder">{{ t("winSettings.minecraftFolderClear") }}</BaseButton>
      </div>
      <p class="field-desc">{{ t("winSettings.minecraftFolderHint") }}</p>
    </template>

    <!-- 还没实现的开关：只在测试版露出，正式版不显示；保留配置字段等实现后直接接上 -->
    <template v-if="isSourceBuild">
      <div class="switch-row dim">
        <div class="switch-text">
          <span class="switch-label">{{ t("winSettings.uriLaunch") }}</span>
        </div>
        <BaseSwitch v-model="experimental.uriLaunch" disabled />
      </div>
      <div class="switch-row dim">
        <div class="switch-text">
          <span class="switch-label">{{ t("winSettings.sandboxLaunch") }}</span>
        </div>
        <BaseSwitch v-model="experimental.sandboxLaunch" disabled />
      </div>
    </template>
  </SettingsGroup>

  <!-- 锁定客户端设置：那一页在锁定时隐藏，解锁入口放这里 -->
  <SettingsGroup v-if="client.lockClient" id="clientLock" title-key="winSettings.secClientLock"
    :flash="flashGroup === 'clientLock'">
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.clientLockOn") }}</span>
        <span v-if="clientUnlocked" class="switch-state">{{ t("winSettings.clientLockUnlocked") }}</span>
      </div>
      <BaseButton v-if="!clientUnlocked" size="sm" @click="emit('unlock')">
        {{ t("winSettings.clientLockUnlock") }}
      </BaseButton>
    </div>
  </SettingsGroup>
</template>
