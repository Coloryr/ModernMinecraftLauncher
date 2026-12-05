<script setup lang="ts">
// 实例云同步窗口：标题栏选服务器与实例，内容区同步实例配置、存档与备份。
import { computed, onMounted, ref, watch } from "vue";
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
/** 能跑实例同步的服务器：MML、OpenList 与 OneDrive */
const syncServers = computed(() => servers.value);
/** 当前选中服务器的类型，给面板决定要不要显示暂停、备份这些 MML 专属操作 */
const selectedKind = computed(
  () => servers.value.find((server) => server.id === serverId.value)?.kind ?? "mml",
);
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
    servers.value = await commands.settings.cloudServers();
  } catch (reason) {
    error.value = tErr(reason);
  }
  if (!uuid.value || !instances.value.some((item) => item.uuid === uuid.value)) {
    uuid.value = instances.value[0]?.uuid ?? "";
  }
  // 选中的服务器被删掉时先清空，交给下面按绑定补回来
  if (!syncServers.value.some((server) => server.id === serverId.value)) {
    serverId.value = "";
  }
  // 有绑定时恢复上次用的服务器；绑定指向的服务器也没了就继续往下回落
  if (uuid.value && !serverId.value) {
    try {
      const bound = await commands.cloud.boundServer(uuid.value);
      const item = syncServers.value.find((server) => server.id === bound);
      if (item) {
        serverId.value = item.id;
      }
    } catch {
      // 读取绑定失败时按未绑定处理
    }
  }
  // 还是没有可用选中项时回落到第一台；一台都没有就保持空，由模板给添加入口
  if (!serverId.value) {
    serverId.value = syncServers.value[0]?.id ?? "";
  }
  ready = true;
  await bind();
}

/** 换服务器或实例时写入绑定，面板按新的组合重建。 */
async function bind() {
  if (!ready || !uuid.value || !serverId.value) return;
  if (!syncServers.value.some((server) => server.id === serverId.value)) return;
  busy.value = true;
  error.value = "";
  try {
    await commands.cloud.selectServer(uuid.value, serverId.value);
    // 选中项在 load 里被换掉也要重建：面板不能留着上一台服务器的容量与存档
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
  <WindowFrame class="cloud-frame" :title="t('winTitle.cloud')" body-fill body-flush @close="$emit('close')">
    <template #head-right>
      <select v-if="servers.length" v-model="serverId" class="field-select head-select" :disabled="busy"
        :aria-label="t('cloud.serverSelect')">
        <option v-if="!serverId" value="" disabled>{{ t("cloud.serverPlaceholder") }}</option>
        <option v-for="server in servers" :key="server.id" :value="server.id">
          {{ server.name }}
        </option>
      </select>
      <InstanceSelect v-if="instances.length" class="head-select" :instances="instances" :model-value="uuid" :disabled="busy"
        :placeholder="t('cloud.instanceSelect')" :menu-min-width="280" @update:model-value="uuid = $event ?? ''" />
    </template>

    <div class="cloud-window flex min-h-0 flex-1 flex-col">
      <div v-if="!syncServers.length" class="cloud-empty flex flex-col items-start gap-2">
        <p class="empty-tip">{{ t("cloud.noServer") }}</p>
        <BaseButton size="sm" @click="openWindow('settings', { tab: 'cloud' })">{{ t("cloud.openSettings") }}</BaseButton>
      </div>
      <p v-else-if="!uuid" class="cloud-empty empty-tip">{{ t("cloud.noInstance") }}</p>
      <p v-else-if="!serverId" class="cloud-empty empty-tip">{{ t("cloud.noServerSelected") }}</p>
      <CloudPanel v-else :key="panelKey" :uuid="uuid" :server-id="serverId" :kind="selectedKind"
        @busy="busy = $event" />
      <p v-if="error" class="cloud-empty cloud-error text-ctl text-red" role="alert">{{ error }}</p>
    </div>
  </WindowFrame>
</template>

<style scoped>
/* 背景图模式下外壳整窗透明（同设置窗口）：底色只补在内容区，
   标题栏与左侧标签栏保持半透明。没有可同步的服务器 / 实例时，内容区整块都是这些提示，
   所以给它们也补同一层 --bg */
html.has-bg .cloud-empty {
  background: var(--bg);
}

/* 材质模式同理：不让提示文字直接压在云母 / 亚克力上 */
html.has-material .cloud-empty {
  background: color-mix(in srgb, var(--bg) var(--window-alpha, 85%), transparent);
}

.cloud-empty {
  padding: 22px 26px;
}

.head-select {
  /* 服务器是原生 select、实例是 InstanceSelect 按钮，两者都按同一固定宽度排 */
  width: 200px;
  min-width: 0;
  flex: 0 1 200px;
}
</style>
