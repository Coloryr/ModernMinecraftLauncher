<script setup lang="ts">
// 实例云同步窗口：标题栏选服务器与实例，内容区同步实例配置、存档与备份。
import { computed, onMounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import InstanceSelect from "../../components/InstanceSelect.vue";
import { api, onCloudServerChange } from "../../lib/api";
import { commands, type CloudServerDto, type InstanceInfoDto } from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { showError } from "../../lib/errorDialog";
import { openWindow, targetUuid } from "../windowManager";
import { useInstanceChange } from "../../composables/useInstanceChange";
import { useWindowRefresh } from "../../composables/useWindowRefresh";
import { useUnlisteners } from "../../composables/useUnlisteners";
import { KEYS, readJson, writeJson } from "../../lib/storage";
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
const panelKey = ref(0);
/** 每台实例上次在窗口里选的服务器：选择不改绑定，不记一份每次都会回到绑定那台 */
const picks = ref<Record<string, string | undefined>>({ ...readJson<Record<string, string>>(KEYS.cloudServerPick) });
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
    showError(tErr(reason));
  }
  if (!uuid.value || !instances.value.some((item) => item.uuid === uuid.value)) {
    uuid.value = instances.value[0]?.uuid ?? "";
  }
  // 选中的服务器被删掉时先清空，交给下面重新解析
  if (!syncServers.value.some((server) => server.id === serverId.value)) {
    serverId.value = "";
  }
  if (!serverId.value) await resolveServer();
  ready = true;
  await bind();
}

/**
 * 解析这台实例该用哪台服务器
 *
 * 顺序：窗口里上次选的那台 → 实例的绑定 → 第一台服务器。
 * 选择本身不写绑定，所以"上次选的"必须单独记，否则每次打开都会按绑定跳回去。
 */
async function resolveServer() {
  if (!uuid.value) {
    serverId.value = "";
    return;
  }
  const remembered = picks.value[uuid.value];
  const picked = syncServers.value.find((server) => server.id === remembered);
  if (picked) {
    serverId.value = picked.id;
    return;
  }
  try {
    const bound = await commands.cloud.boundServer(uuid.value);
    const item = syncServers.value.find((server) => server.id === bound);
    if (item) {
      serverId.value = item.id;
      return;
    }
  } catch {
    // 读取绑定失败时按未绑定处理
  }
  serverId.value = syncServers.value[0]?.id ?? "";
}

/** 记下这台实例这次选的服务器 */
function remember(server: string) {
  if (!uuid.value || !server) return;
  picks.value = { ...picks.value, [uuid.value]: server };
  writeJson(KEYS.cloudServerPick, picks.value);
}

/** 换服务器或实例时写入绑定，面板按新的组合重建。 */
async function bind() {
  if (!ready || !uuid.value || !serverId.value) return;
  if (!syncServers.value.some((server) => server.id === serverId.value)) return;
  busy.value = true;
  try {
    await commands.cloud.selectServer(uuid.value, serverId.value);
    remember(serverId.value);
    // 选中项在 load 里被换掉也要重建：面板不能留着上一台服务器的容量与存档
    panelKey.value += 1;
  } catch (reason) {
    showError(tErr(reason));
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
// 换实例：先清掉上一台的选中，再按这台实例记住的服务器重新解析
watch(uuid, async () => {
  if (!ready) return;
  serverId.value = "";
  await resolveServer();
});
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
