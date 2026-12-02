<script setup lang="ts">
// 存档云同步窗口：标题栏选服务器与实例，内容区同步实例配置、存档与备份。
import { onMounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import InstanceSelect from "../../components/InstanceSelect.vue";
import { api } from "../../lib/api";
import { commands, type CloudServerDto, type InstanceInfoDto } from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { openWindow, targetUuid } from "../windowManager";
import { useInstanceChange } from "../../composables/useInstanceChange";
import { useWindowRefresh } from "../../composables/useWindowRefresh";
import CloudPanel from "./CloudPanel.vue";

defineEmits<{ (e: "close"): void }>();

const instances = ref<InstanceInfoDto[]>([]);
const servers = ref<CloudServerDto[]>([]);
const uuid = ref(targetUuid() ?? "");
const serverId = ref("");
const busy = ref(false);
const error = ref("");
const panelKey = ref(0);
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
  if (!servers.value.some((server) => server.id === serverId.value)) {
    serverId.value = servers.value[0]?.id ?? "";
  }
  if (uuid.value) {
    try {
      const config = await commands.resource.cloudGetConfig(uuid.value, null);
      if (!serverId.value) serverId.value = config.serverId || servers.value[0]?.id || "";
    } catch {
      serverId.value = servers.value[0]?.id || "";
    }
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
onMounted(load);
</script>

<template>
  <WindowFrame :title="t('winTitle.cloud')" body-fill @close="$emit('close')">
    <template #head-right>
      <select v-if="servers.length" v-model="serverId" class="field-select head-select" :disabled="busy"
        :aria-label="t('cloud.serverSelect')">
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
      <CloudPanel v-else-if="uuid && serverId" :key="panelKey" :uuid="uuid" :server-id="serverId"
        @busy="busy = $event" />
      <p v-else class="empty-tip">{{ t("cloud.noInstance") }}</p>
      <p v-if="error" class="cloud-error text-ctl text-red" role="alert">{{ error }}</p>
    </div>
  </WindowFrame>
</template>

<style scoped>
.cloud-window {
  padding: 14px 16px 16px;
}

.head-select {
  max-width: 200px;
}
</style>
