<script setup lang="ts">
// 设置窗口 · OpenList 下载源：管理服务器与账号
import { onMounted, ref } from "vue";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseModal from "../../../../components/ui/BaseModal.vue";
import { commands, type OpenListServerDto } from "../../../../lib/bindings";
import { t, tErr } from "../../../../lib/i18n";
import { showToast } from "../../../../lib/toast";
import { openWindow } from "../../../windowManager";
import SettingsGroup from "../SettingsGroup.vue";

defineProps<{
  /** 搜索命中后的分组高亮 */
  flashGroup?: string;
}>();

const servers = ref<OpenListServerDto[]>([]);
const name = ref("");
const server = ref("");
const username = ref("");
const password = ref("");
const token = ref("");
const busy = ref(false);
const error = ref("");
const removing = ref<OpenListServerDto | null>(null);

async function load() {
  try {
    servers.value = await commands.settings.openlistServers();
  } catch (reason) {
    error.value = tErr(reason);
  }
}

async function add() {
  if (!server.value.trim() || busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await commands.settings.openlistAddServer(
      name.value.trim(),
      server.value.trim(),
      username.value.trim(),
      password.value,
      token.value.trim(),
    );
    name.value = "";
    server.value = "";
    username.value = "";
    password.value = "";
    token.value = "";
    await load();
    showToast(t("winSettings.openlistAdded"));
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    busy.value = false;
  }
}

async function test(item: OpenListServerDto) {
  busy.value = true;
  error.value = "";
  try {
    await commands.openlist.test(item.id);
    showToast(t("winSettings.openlistOk"));
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    busy.value = false;
  }
}

async function remove() {
  const item = removing.value;
  if (!item) return;
  busy.value = true;
  error.value = "";
  try {
    await commands.settings.openlistRemoveServer(item.id);
    removing.value = null;
    await load();
    showToast(t("winSettings.openlistRemoved"));
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    busy.value = false;
  }
}

onMounted(load);
</script>

<template>
  <SettingsGroup id="openlist" title-key="winSettings.secOpenlist" :flash="flashGroup === 'openlist'">
    <p class="field-hint mb-3">{{ t("winSettings.openlistHint") }}</p>
    <div class="flex max-w-[560px] flex-col gap-2">
      <label class="field-label" for="openlist-name">{{ t("winSettings.openlistName") }}</label>
      <input id="openlist-name" v-model="name" class="field-input" :disabled="busy" maxlength="40"
        :placeholder="t('winSettings.openlistNamePlaceholder')" />
      <label class="field-label" for="openlist-server">{{ t("winSettings.openlistServer") }}</label>
      <input id="openlist-server" v-model="server" class="field-input" :disabled="busy" spellcheck="false"
        placeholder="https://openlist.example.com" />
      <label class="field-label" for="openlist-token">{{ t("winSettings.openlistToken") }}</label>
      <input id="openlist-token" v-model="token" class="field-input" :disabled="busy" spellcheck="false"
        autocomplete="off" :placeholder="t('winSettings.openlistTokenHint')" />
      <p class="field-hint">{{ t("winSettings.openlistAuthHint") }}</p>
      <div class="grid-2">
        <div class="flex flex-col gap-2">
          <label class="field-label" for="openlist-user">{{ t("winSettings.openlistUser") }}</label>
          <input id="openlist-user" v-model="username" class="field-input" :disabled="busy" autocomplete="off"
            :placeholder="t('winSettings.openlistGuest')" />
        </div>
        <div class="flex flex-col gap-2">
          <label class="field-label" for="openlist-pass">{{ t("winSettings.openlistPassword") }}</label>
          <input id="openlist-pass" v-model="password" class="field-input" :disabled="busy" type="password"
            autocomplete="off" />
        </div>
      </div>
      <div class="flex flex-wrap gap-2">
        <BaseButton :disabled="busy || !server.trim()" @click="add">
          {{ t("winSettings.openlistAdd") }}
        </BaseButton>
        <BaseButton :disabled="busy || !servers.length" @click="openWindow('openlist')">
          {{ t("winSettings.openlistBrowse") }}
        </BaseButton>
      </div>
    </div>

    <div class="mt-4 flex flex-col gap-2">
      <p v-if="!servers.length" class="empty-tip">{{ t("winSettings.openlistEmpty") }}</p>
      <article v-for="item in servers" :key="item.id"
        class="flex items-center gap-3 rounded-card border border-border p-3">
        <div class="min-w-0 flex-1">
          <strong class="block truncate">{{ item.name }}</strong>
          <p class="field-hint [overflow-wrap:anywhere]">{{ item.server }}</p>
          <p class="field-hint">
            {{ item.username || t("winSettings.openlistGuest") }}
            <span v-if="item.hasToken"> · {{ t("winSettings.openlistTokenSet") }}</span>
          </p>
        </div>
        <BaseButton size="sm" :disabled="busy" @click="test(item)">{{ t("winSettings.openlistTest") }}</BaseButton>
        <BaseButton size="sm" variant="danger" :disabled="busy" @click="removing = item">
          {{ t("winSettings.openlistRemove") }}
        </BaseButton>
      </article>
    </div>

    <p v-if="error" class="error-text mt-3" role="alert">{{ error }}</p>
  </SettingsGroup>

  <BaseModal v-if="removing" :title="t('winSettings.openlistRemoveTitle')" :close-disabled="busy"
    @close="removing = null">
    <p class="modal-text">{{ t("winSettings.openlistRemoveText", { name: removing.name }) }}</p>
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="removing = null">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="danger" :disabled="busy" @click="remove">{{ t("winSettings.openlistRemove") }}</BaseButton>
    </div>
  </BaseModal>
</template>
