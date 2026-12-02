<script setup lang="ts">
// 实例云同步窗口：标题栏选服务器与实例，内容区同步实例配置、存档与备份。
import { onMounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import InstanceSelect from "../../components/InstanceSelect.vue";
import { api, onCloudServerChange } from "../../lib/api";
import { commands, type CloudServerDto, type InstanceInfoDto } from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { openWindow, targetUuid } from "../windowManager";
import { useInstanceChange } from "../../composables/useInstanceChange";
import { useWindowRefresh } from "../../composables/useWindowRefresh";
import { useUnlisteners } from "../../composables/useUnlisteners";
import CloudPanel from "./CloudPanel.vue";

defineEmits<{ (e: "close"): void }>();

const instances = ref<InstanceInfoDto[]>([]);
const servers = ref<CloudServerDto[]>([]);
const uuid = ref(targetUuid() ?? "");
const serverId = ref("");
const busy = ref(false);
const error = ref("");
const panelKey = ref(0);
const { track } = useUnlisteners();
let ready = false;

async function load() {
  try {
    instances.value = await api.getInstances();
  } catch (reason) {
    console.error("[CloudWindow] 读取实例失败", reason);
  }
  try {
    // 云同步目前只接 MML 服务器；OpenList / OneDrive 条目留给文件源窗口
    servers.value = (await commands.settings.cloudServers()).filter((item) => item.kind === "mml");
  } catch (reason) {
    error.value = tErr(reason);
  }
  if (!uuid.value || !instances.value.some((item) => item.uuid === uuid.value)) {
    uuid.value = instances.value[0]?.uuid ?? "";
  }
  // 选中的服务器被删掉时不再回落到第一台：先锁住内容，等用户重新选
  if (!servers.value.some((server) => server.id === serverId.value)) {
    serverId.value = "";
  }
  // 有绑定时恢复上次用的服务器；没有绑定就停在未选择状态
  if (uuid.value && !serverId.value) {
    try {
      const bound = await commands.resource.cloudBoundServer(uuid.value);
      if (bound && servers.value.some((server) => server.id === bound)) {
        serverId.value = bound;
      }
    } catch {
      // 读取绑定失败时保持未选择
    }
  }
  // 只有一台服务器时直接选中，省得还要先点一次下拉
  const only = servers.value.length === 1 ? servers.value[0] : undefined;
  if (uuid.value && !serverId.value && only) {
    serverId.value = only.id;
  }
  ready = true;
  await bind();
}

/** 换服务器或实例时写入绑定，面板按新的组合重建。 */
async function bind() {
  if (!ready || !uuid.value || !serverId.value) return;
  busy.value = true;
  error.value = "";
  try {
    await commands.resource.cloudSelectServer(uuid.value, serverId.value);
    panelKey.value += 1;
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    busy.value = false;
  }
}

async function refreshInstances() {
  instances.value = await api.getInstances();
  if (!instances.value.some((item) => item.uuid === uuid.value)) {
    uuid.value = instances.value[0]?.uuid ?? "";
  }
}

useInstanceChange(refreshInstances);
useWindowRefresh(load);
watch([uuid, serverId], bind);
onMounted(() => {
  track(onCloudServerChange(() => void load()));
  void load();
});
</script>

<template>
  <WindowFrame class="cloud-frame" :title="t('winTitle.cloud')" body-fill @close="$emit('close')">
    <template #head-right>
      <select v-if="servers.length" v-model="serverId" class="field-select head-select" :disabled="busy"
        :aria-label="t('cloud.serverSelect')">
        <option v-if="!serverId" value="" disabled>{{ t("cloud.serverPlaceholder") }}</option>
        <option v-for="server in servers" :key="server.id" :value="server.id">{{ server.name }}</option>
      </select>
      <InstanceSelect v-if="instances.length" class="head-select" :instances="instances" :model-value="uuid" :disabled="busy"
        :placeholder="t('cloud.instanceSelect')" :menu-min-width="280" @update:model-value="uuid = $event ?? ''" />
    </template>

    <div class="cloud-window flex min-h-0 flex-1 flex-col gap-3">
      <div v-if="!servers.length" class="flex flex-col items-start gap-2">
        <p class="empty-tip">{{ t("cloud.noServer") }}</p>
        <BaseButton size="sm" @click="openWindow('settings', { tab: 'cloud' })">{{ t("cloud.openSettings") }}</BaseButton>
      </div>
      <p v-else-if="!uuid" class="empty-tip">{{ t("cloud.noInstance") }}</p>
      <p v-else-if="!serverId" class="empty-tip">{{ t("cloud.noServerSelected") }}</p>
      <CloudPanel v-else :key="panelKey" :uuid="uuid" :server-id="serverId" @busy="busy = $event" />
      <p v-if="error" class="cloud-error text-ctl text-red" role="alert">{{ error }}</p>
    </div>
  </WindowFrame>
</template>

<style scoped>
/* 背景图模式下子窗口整窗透明：这一页是实例 / 存档清单与表单，
   直接压在图上读不了；补回单层 --bg，与设置、导出、日志窗口同一口径 */
html.has-bg .window-frame.cloud-frame {
  background: var(--bg);
}

.cloud-window {
  padding: 14px 16px 16px;
}

.head-select {
  max-width: 200px;
}
</style>
