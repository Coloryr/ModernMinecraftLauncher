<script setup lang="ts">
// 设置窗口 · 云同步：管理已添加的云同步服务器
//
// 服务器由服务端生成的连接链接添加，链接里带地址与两把密钥；
// 添加后存档云同步窗口就能在标题栏选中它。
import { onMounted, ref } from "vue";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseModal from "../../../../components/ui/BaseModal.vue";
import { commands, type CloudServerDto } from "../../../../lib/bindings";
import { t, tErr } from "../../../../lib/i18n";
import { showToast } from "../../../../lib/toast";
import SettingsGroup from "../SettingsGroup.vue";

defineProps<{
  /** 搜索命中后的分组高亮 */
  flashGroup?: string;
}>();

const servers = ref<CloudServerDto[]>([]);
const name = ref("");
const link = ref("");
const busy = ref(false);
const error = ref("");
const removing = ref<CloudServerDto | null>(null);

async function load() {
  try {
    servers.value = await commands.settings.cloudServers();
  } catch (reason) {
    error.value = tErr(reason);
  }
}

async function add() {
  if (!link.value.trim() || busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await commands.settings.cloudAddServer(name.value.trim(), link.value.trim());
    name.value = "";
    link.value = "";
    await load();
    showToast(t("winSettings.cloudAdded"));
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    busy.value = false;
  }
}

async function remove() {
  const server = removing.value;
  if (!server) return;
  busy.value = true;
  error.value = "";
  try {
    await commands.settings.cloudRemoveServer(server.id);
    removing.value = null;
    await load();
    showToast(t("winSettings.cloudRemoved"));
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    busy.value = false;
  }
}

/** 密钥只露前几位；完整值在配置里，界面不展开。 */
function mask(key: string): string {
  return key.length > 12 ? key.slice(0, 8) + "…" + key.slice(-4) : key;
}

onMounted(load);
</script>

<template>
  <SettingsGroup id="cloud" title-key="winSettings.secCloud" :flash="flashGroup === 'cloud'">
    <p class="field-hint mb-3">{{ t("winSettings.cloudHint") }}</p>
    <div class="cloud-form flex max-w-[560px] flex-col gap-2">
      <label class="field-label" for="cloud-name">{{ t("winSettings.cloudName") }}</label>
      <input id="cloud-name" v-model="name" class="field-input" :disabled="busy" maxlength="40"
        :placeholder="t('winSettings.cloudNamePlaceholder')" />
      <label class="field-label" for="cloud-link">{{ t("winSettings.cloudLink") }}</label>
      <input id="cloud-link" v-model="link" class="field-input" :disabled="busy" spellcheck="false"
        :placeholder="t('winSettings.cloudLinkPlaceholder')" />
      <BaseButton class="self-start" :disabled="busy || !link.trim()" @click="add">
        {{ t("winSettings.cloudAdd") }}
      </BaseButton>
    </div>

    <div class="cloud-list mt-4 flex flex-col gap-2">
      <p v-if="!servers.length" class="empty-tip">{{ t("winSettings.cloudEmpty") }}</p>
      <article v-for="server in servers" :key="server.id"
        class="cloud-server flex items-center gap-3 rounded-card border border-border p-3">
        <div class="min-w-0 flex-1">
          <strong class="block truncate">{{ server.name }}</strong>
          <p class="field-hint [overflow-wrap:anywhere]">{{ server.server }}</p>
          <p class="field-hint">{{ t("winSettings.cloudClientKey") }}：{{ mask(server.clientKey) }}</p>
        </div>
        <BaseButton size="sm" variant="danger" :disabled="busy" @click="removing = server">
          {{ t("winSettings.cloudRemove") }}
        </BaseButton>
      </article>
    </div>

    <p v-if="error" class="error-text mt-3" role="alert">{{ error }}</p>
  </SettingsGroup>

  <BaseModal v-if="removing" :title="t('winSettings.cloudRemoveTitle')" :close-disabled="busy"
    @close="removing = null">
    <p class="modal-text">{{ t("winSettings.cloudRemoveText", { name: removing.name }) }}</p>
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="removing = null">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="danger" :disabled="busy" @click="remove">{{ t("winSettings.cloudRemove") }}</BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
.cloud-server {
  background: var(--bg-side);
}
</style>
