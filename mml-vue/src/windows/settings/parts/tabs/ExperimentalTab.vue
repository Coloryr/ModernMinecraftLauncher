<script setup lang="ts">
// 设置窗口 · 启动器功能页：启动器功能（管理员启动、资源映射开关）与实验性功能（.minecraft 文件夹兼容等）分组展示；映射操作在本地文件页；URI / 沙盒启动尚未实现，开关禁用。
// 客户端设置被锁定时，开关同样隐藏，这一页只剩解锁入口。
import { computed } from "vue";
import { t } from "../../../../lib/i18n";
import { isSourceBuild } from "../../../../lib/buildInfo";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseSwitch from "../../../../components/ui/BaseSwitch.vue";
import SettingsGroup from "../SettingsGroup.vue";
import McpSettings from "../McpSettings.vue";
import type { useSettingsClient } from "../../composables/useSettingsClient";

const props = defineProps<{
  /** 客户端设置的状态与保存方法，启动器功能 / 实验性开关与锁定状态都在它上面 */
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
/** 兼容模式下资源映射不可用：开关显示关闭并禁用 */
const resourceLinkOn = computed(() => experimental.value.resourceLink && !experimental.value.minecraftFolderCompat);

/** 切换资源映射开关；兼容模式下不响应 */
function setResourceLink(on: boolean) {
  if (experimental.value.minecraftFolderCompat) return;
  experimental.value.resourceLink = on;
  void applyExperimental();
}

</script>

<template>
  <SettingsGroup v-if="!locked" id="launcherFeatures" title-key="winSettings.secLauncherFeatures"
    :flash="flashGroup === 'launcherFeatures'">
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
        <span class="switch-state">{{ experimental.minecraftFolderCompat ? t("err.compatOff") : t("winSettings.resourceLinkDesc") }}</span>
      </div>
      <BaseSwitch :model-value="resourceLinkOn" :disabled="experimental.minecraftFolderCompat"
        @update:model-value="setResourceLink" />
    </div>
  </SettingsGroup>

  <SettingsGroup v-if="!locked" id="experimental" title-key="winSettings.secExperimental"
    :flash="flashGroup === 'experimental'">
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

  <McpSettings v-if="!locked" :flash-group="flashGroup" />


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
