<script setup lang="ts">
// 设置窗口 · OpenList 下载源：管理服务器与账号
import { onMounted, onUnmounted, ref } from "vue";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseModal from "../../../../components/ui/BaseModal.vue";
import { commands, type OneDriveAccountDto, type OneDriveLoginDto, type OpenListServerDto } from "../../../../lib/bindings";
import { api } from "../../../../lib/api";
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
const accounts = ref<OneDriveAccountDto[]>([]);
const removingAccount = ref<OneDriveAccountDto | null>(null);
const login = ref<OneDriveLoginDto | null>(null);
const loginBusy = ref(false);
let pollTimer: ReturnType<typeof setTimeout> | undefined;

async function load() {
  try {
    servers.value = await commands.settings.openlistServers();
  } catch (reason) {
    error.value = tErr(reason);
  }
  try {
    accounts.value = await commands.settings.onedriveAccounts();
  } catch {
    accounts.value = [];
  }
}

/** 开始微软设备码登录，然后按微软给的间隔轮询。 */
async function beginOneDrive() {
  if (loginBusy.value) return;
  loginBusy.value = true;
  error.value = "";
  try {
    login.value = await commands.onedrive.beginLogin();
    schedulePoll(login.value.interval);
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    loginBusy.value = false;
  }
}

function schedulePoll(seconds: number) {
  if (pollTimer) clearTimeout(pollTimer);
  pollTimer = setTimeout(() => void pollOneDrive(seconds), Math.max(1, seconds) * 1000);
}

async function pollOneDrive(interval: number) {
  const current = login.value;
  if (!current) return;
  try {
    const result = await commands.onedrive.pollLogin(current.flow);
    if (result.status === "done") {
      login.value = null;
      await load();
      showToast(t("winSettings.onedriveAdded"));
    } else if (result.status === "expired") {
      login.value = null;
      error.value = t("winSettings.onedriveExpired");
    } else {
      schedulePoll(result.status === "slow" ? interval + 5 : interval);
    }
  } catch (reason) {
    error.value = tErr(reason);
  }
}

async function removeAccount() {
  const item = removingAccount.value;
  if (!item) return;
  loginBusy.value = true;
  try {
    await commands.settings.onedriveRemove(item.id);
    removingAccount.value = null;
    await load();
    showToast(t("winSettings.onedriveRemoved"));
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    loginBusy.value = false;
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
onUnmounted(() => {
  if (pollTimer) clearTimeout(pollTimer);
});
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
        <BaseButton :disabled="busy || (!servers.length && !accounts.length)" @click="openWindow('openlist')">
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

    <div class="mt-6 flex flex-col gap-2">
      <div class="flex items-center justify-between gap-2">
        <strong>{{ t("winSettings.secOneDrive") }}</strong>
        <BaseButton size="sm" :disabled="loginBusy" @click="beginOneDrive">
          {{ t("winSettings.onedriveAdd") }}
        </BaseButton>
      </div>
      <p class="field-hint">{{ t("winSettings.onedriveHint") }}</p>
      <p v-if="!accounts.length" class="empty-tip">{{ t("winSettings.onedriveEmpty") }}</p>
      <article v-for="item in accounts" :key="item.id"
        class="flex items-center gap-3 rounded-card border border-border p-3">
        <div class="min-w-0 flex-1">
          <strong class="block truncate">{{ item.name }}</strong>
          <p class="field-hint [overflow-wrap:anywhere]">{{ item.email }}</p>
        </div>
        <BaseButton size="sm" variant="danger" :disabled="loginBusy" @click="removingAccount = item">
          {{ t("winSettings.onedriveRemove") }}
        </BaseButton>
      </article>
    </div>

    <p v-if="error" class="error-text mt-3" role="alert">{{ error }}</p>
  </SettingsGroup>

  <BaseModal v-if="login" :title="t('winSettings.onedriveLoginTitle')" :close-disabled="loginBusy"
    @close="login = null">
    <p class="modal-text">{{ t("winSettings.onedriveLoginText") }}</p>
    <p class="onedrive-code">{{ login.code }}</p>
    <div class="modal-actions">
      <BaseButton :disabled="loginBusy" @click="api.openUrl(login.url)">
        {{ t("winSettings.onedriveOpen") }}
      </BaseButton>
      <BaseButton :disabled="loginBusy" @click="login = null">{{ t("actions.cancel") }}</BaseButton>
    </div>
    <p class="field-hint mt-3">{{ t("winSettings.onedriveWaiting") }}</p>
  </BaseModal>

  <BaseModal v-if="removingAccount" :title="t('winSettings.onedriveRemoveTitle')" :close-disabled="loginBusy"
    @close="removingAccount = null">
    <p class="modal-text">{{ t("winSettings.onedriveRemoveText", { name: removingAccount.name }) }}</p>
    <div class="modal-actions">
      <BaseButton :disabled="loginBusy" @click="removingAccount = null">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="danger" :disabled="loginBusy" @click="removeAccount">
        {{ t("winSettings.onedriveRemove") }}
      </BaseButton>
    </div>
  </BaseModal>

  <BaseModal v-if="removing" :title="t('winSettings.openlistRemoveTitle')" :close-disabled="busy"
    @close="removing = null">
    <p class="modal-text">{{ t("winSettings.openlistRemoveText", { name: removing.name }) }}</p>
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="removing = null">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="danger" :disabled="busy" @click="remove">{{ t("winSettings.openlistRemove") }}</BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
.onedrive-code {
  margin: 12px 0;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-raised);
  color: var(--accent);
  font-size: 18px;
  letter-spacing: 3px;
  text-align: center;
}
</style>
