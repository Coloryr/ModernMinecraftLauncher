<script setup lang="ts">
// 设置窗口 · 云同步：管理已添加的云服务器（MML / OpenList / OneDrive / Google Drive）
//
// 各类共用一份列表，存在账户目录的 cloud.json；添加时按类型弹不同表单，
// OneDrive 走微软设备码登录，Google Drive 走浏览器 OAuth 授权，登录成功由后端写入列表。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useModalKeys } from "../../../../composables/useModalKeys";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseModal from "../../../../components/ui/BaseModal.vue";
import GlyphIcon from "../../../../components/ui/GlyphIcon.vue";
import type { GlyphName } from "../../../../components/ui/glyphs";
import {
  commands,
  type CloudServerDto,
  type CloudServerStatusDto,
  type GoogleLoginDto,
  type OneDriveLoginDto,
} from "../../../../lib/bindings";
import { formatSize } from "../../../../lib/format";
import { api } from "../../../../lib/api";
import { copyText } from "../../../../lib/clipboard";
import { t, tErr } from "../../../../lib/i18n";
import { showToast } from "../../../../lib/toast";
import { showError } from "../../../../lib/errorDialog";
import { openWindow } from "../../../windowManager";
import SettingsGroup from "../SettingsGroup.vue";

defineProps<{
  /** 搜索命中后的分组高亮 */
  flashGroup?: string;
}>();

type Kind = "mml" | "openlist" | "onedrive" | "google";

const servers = ref<CloudServerDto[]>([]);
const statuses = ref(new Map<string, CloudServerStatusDto>());
const checking = ref(false);
const addOpen = ref(false);
const kind = ref<Kind>("mml");
const busy = ref(false);
const removing = ref<CloudServerDto | null>(null);
const renaming = ref<CloudServerDto | null>(null);
const renameName = ref("");

// MML：名称可选，key 是 mmlcloud:// 连接链接
const mmlName = ref("");
const mmlKey = ref("");

// OpenList：地址与登录凭据
const olName = ref("");
const olServer = ref("");
const olToken = ref("");
const olUser = ref("");
const olPass = ref("");

// OneDrive：设备码登录
const login = ref<OneDriveLoginDto | null>(null);
let pollTimer: ReturnType<typeof setTimeout> | undefined;

// Google Drive：OAuth 桌面客户端凭据 + 浏览器授权
const ggClientId = ref("");
const ggClientSecret = ref("");
/** 编译时是否注入了默认 OAuth 客户端，注入后不必手填凭据 */
const googleBuiltin = ref(false);
const googleLogin = ref<GoogleLoginDto | null>(null);
let googlePollTimer: ReturnType<typeof setTimeout> | undefined;

const kinds = computed(() => [
  { value: "mml" as const, label: t("winSettings.cloudKindMml") },
  { value: "openlist" as const, label: t("winSettings.cloudKindOpenlist") },
  { value: "onedrive" as const, label: t("winSettings.cloudKindOnedrive") },
  { value: "google" as const, label: t("winSettings.cloudKindGoogle") },
]);

/** 必填项没填时把添加键置灰：submit 里直接 return 会让点击毫无反馈 */
const canSubmit = computed(() => {
  if (kind.value === "mml") return !!mmlKey.value.trim();
  if (kind.value === "openlist") return !!olServer.value.trim();
  if (kind.value === "google") {
    return googleBuiltin.value || (!!ggClientId.value.trim() && !!ggClientSecret.value.trim());
  }
  return true;
});

/**
 * 读取服务器列表与状态
 *
 * - `force`: 重新检测容量与连接；false 时只补还没结果的服务器
 */
async function load(force = false) {
  try {
    servers.value = await commands.settings.cloudServers();
  } catch (reason) {
    showError(tErr(reason));
    return;
  }
  await loadStatuses(force);
}

/**
 * 逐台检查连接状态与容量
 *
 * - `force`: 重新检测；false 时后端只检测还没有结果的服务器
 */
async function loadStatuses(force = false) {
  if (!servers.value.length) {
    statuses.value = new Map();
    return;
  }
  checking.value = true;
  try {
    const list = await commands.settings.cloudServerStatuses(force);
    statuses.value = new Map(list.map((item) => [item.id, item]));
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    checking.value = false;
  }
}

/** 取某台服务器本轮检查结果 */
function statusOf(id: string): CloudServerStatusDto | undefined {
  return statuses.value.get(id);
}

/** 容量占用；OpenList / OneDrive 没有配额接口时显示破折号 */
function capacityOf(server: CloudServerDto): string {
  const status = statusOf(server.id);
  if (!status?.hasCapacity || !status.quota) return "—";
  return `${formatSize(status.used)} / ${formatSize(status.quota)}`;
}

/** 服务器检测失败时的本地化原因，悬停提示用 */
function errorTip(id: string): string {
  const error = statusOf(id)?.error;
  return error ? tErr(error) : "";
}

/** 可用状态：连不上、空间已满、正常 */
function availableOf(server: CloudServerDto): { text: string; tone: string } {
  const status = statusOf(server.id);
  if (checking.value) return { text: t("winSettings.cloudChecking"), tone: "" };
  if (!status) return { text: t("winSettings.cloudUnknown"), tone: "" };
  if (!status.online) return { text: t("winSettings.cloudUnavailable"), tone: "is-fail" };
  if (status.hasCapacity && status.quota > 0 && status.used >= status.quota) {
    return { text: t("winSettings.cloudFull"), tone: "is-warn" };
  }
  return { text: t("winSettings.cloudAvailable"), tone: "is-ok" };
}

/** 链接状态：连得上 / 连不上 */
function linkOf(server: CloudServerDto): { text: string; tone: string } {
  const status = statusOf(server.id);
  if (checking.value) return { text: t("winSettings.cloudChecking"), tone: "" };
  if (!status) return { text: t("winSettings.cloudUnknown"), tone: "" };
  return status.online
    ? { text: t("winSettings.cloudLinked"), tone: "is-ok" }
    : { text: t("winSettings.cloudLinkFailed"), tone: "is-fail" };
}

/** 添加弹窗的类型下拉：打开即聚焦，键盘用户不用先 Tab 过去 */
const addKindSelect = ref<HTMLSelectElement | null>(null);
watch(addOpen, async (open) => {
  if (!open) return;
  await nextTick();
  addKindSelect.value?.focus();
});

// BaseModal 不处理键盘：弹窗开着时 Esc 等价于取消，正在提交则不动
useModalKeys((e) => {
  if (e.key !== "Escape" || busy.value) return;
  if (addOpen.value) {
    closeAdd();
  } else if (removing.value) {
    removing.value = null;
  } else if (renaming.value) {
    renaming.value = null;
  } else if (login.value) {
    stopLogin();
  } else if (googleLogin.value) {
    stopGoogleLogin();
  }
});

/** 打开添加弹窗，清掉上一次的输入 */
function openAdd() {
  kind.value = "mml";
  mmlName.value = "";
  mmlKey.value = "";
  olName.value = "";
  olServer.value = "";
  olToken.value = "";
  olUser.value = "";
  olPass.value = "";
  ggClientId.value = "";
  ggClientSecret.value = "";
  addOpen.value = true;
}

/** 关掉添加弹窗并停掉登录轮询 */
function closeAdd() {
  addOpen.value = false;
  stopLogin();
  stopGoogleLogin();
}

function stopLogin() {
  if (pollTimer) {
    clearTimeout(pollTimer);
    pollTimer = undefined;
  }
  login.value = null;
}

function stopGoogleLogin() {
  if (googlePollTimer) {
    clearTimeout(googlePollTimer);
    googlePollTimer = undefined;
  }
  googleLogin.value = null;
}

/** 按当前类型提交；OneDrive 走登录 */
async function submit() {
  if (busy.value) return;
  busy.value = true;
  try {
    if (kind.value === "mml") {
      if (!mmlKey.value.trim()) return;
      await commands.settings.cloudAddServer(mmlName.value.trim(), mmlKey.value.trim());
    } else if (kind.value === "openlist") {
      if (!olServer.value.trim()) return;
      await commands.settings.openlistAddServer(
        olName.value.trim(),
        olServer.value.trim(),
        olUser.value.trim(),
        olPass.value,
        olToken.value.trim(),
      );
    } else if (kind.value === "google") {
      if (!googleBuiltin.value && (!ggClientId.value.trim() || !ggClientSecret.value.trim())) return;
      await beginGoogleLogin();
      return;
    } else {
      await beginLogin();
      return;
    }
    await load();
    addOpen.value = false;
    showToast(t("winSettings.cloudAdded"));
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    busy.value = false;
  }
}

/** 打开微软登录页；先复制设备码，登录页里粘贴即可 */
async function openLoginPage() {
  const current = login.value;
  if (!current) return;
  if (current.code && (await copyText(current.code))) {
    showToast(t("winSettings.onedriveCodeCopied"));
  }
  await api.openUrl(current.url);
}

/** 发起微软设备码登录，然后按微软给的间隔轮询 */
async function beginLogin() {
  login.value = await commands.onedrive.beginLogin();
  addOpen.value = false;
  schedulePoll(login.value.interval);
}

/** 重新打开 Google 授权页（用户可能关掉了标签页，或浏览器没有自动弹出） */
async function openGooglePage() {
  const current = googleLogin.value;
  if (current) await api.openUrl(current.url);
}

/** 发起 Google 浏览器授权，然后每秒轮询是否完成 */
async function beginGoogleLogin() {
  googleLogin.value = await commands.google.beginLogin(
    googleBuiltin.value ? "" : ggClientId.value.trim(),
    googleBuiltin.value ? "" : ggClientSecret.value.trim(),
  );
  addOpen.value = false;
  try {
    await api.openUrl(googleLogin.value.url);
  } catch {
    // 浏览器没打开时弹窗里还有「打开授权页」按钮
  }
  scheduleGooglePoll();
}

function scheduleGooglePoll() {
  if (googlePollTimer) clearTimeout(googlePollTimer);
  googlePollTimer = setTimeout(() => void pollGoogleLogin(), 1000);
}

async function pollGoogleLogin() {
  const current = googleLogin.value;
  if (!current) return;
  try {
    const result = await commands.google.pollLogin(current.flow);
    if (googleLogin.value?.flow !== current.flow) return;
    if (result.status === "done") {
      stopGoogleLogin();
      await load();
      showToast(t("winSettings.cloudAdded"));
    } else if (result.status === "expired") {
      stopGoogleLogin();
      showError(t("winSettings.googleExpired"));
    } else {
      scheduleGooglePoll();
    }
  } catch (reason) {
    if (googleLogin.value?.flow !== current.flow) return;
    stopGoogleLogin();
    showError(tErr(reason));
  }
}

function schedulePoll(seconds: number) {
  if (pollTimer) clearTimeout(pollTimer);
  pollTimer = setTimeout(() => void pollLogin(seconds), Math.max(1, seconds) * 1000);
}

async function pollLogin(interval: number) {
  const current = login.value;
  if (!current) return;
  try {
    const result = await commands.onedrive.pollLogin(current.flow);
    if (result.status === "done") {
      stopLogin();
      await load();
      showToast(t("winSettings.cloudAdded"));
    } else if (result.status === "expired") {
      stopLogin();
      showError(t("winSettings.onedriveExpired"));
    } else {
      schedulePoll(result.status === "slow" ? interval + 5 : interval);
    }
  } catch (reason) {
    showError(tErr(reason));
  }
}

async function remove() {
  const server = removing.value;
  if (!server) return;
  busy.value = true;
  try {
    await commands.settings.cloudRemoveServer(server.id);
    removing.value = null;
    await load();
    showToast(t("winSettings.cloudRemoved"));
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    busy.value = false;
  }
}

/** 打开重命名弹窗，填入当前名字 */
function openRename(server: CloudServerDto) {
  renameName.value = server.name;
  renaming.value = server;
}

/** 空名与没改动都不提交 */
const canRename = computed(() => {
  const name = renameName.value.trim();
  return !!name && name !== renaming.value?.name;
});

async function rename() {
  const server = renaming.value;
  if (!server || !canRename.value || busy.value) return;
  busy.value = true;
  try {
    await commands.settings.cloudRenameServer(server.id, renameName.value.trim());
    renaming.value = null;
    await load();
    showToast(t("winSettings.cloudRenamed"));
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    busy.value = false;
  }
}

/** 类型图标：MML 云同步 / OpenList / OneDrive */
function kindIcon(value: string): GlyphName {
  return value === "openlist" ? "folder" : value === "onedrive" || value === "google" ? "cloud" : "server";
}

/** 类型标签 */
function kindLabel(value: string): string {
  return value === "openlist"
    ? t("winSettings.cloudKindOpenlist")
    : value === "onedrive"
      ? t("winSettings.cloudKindOnedrive")
      : value === "google"
        ? t("winSettings.cloudKindGoogle")
        : t("winSettings.cloudKindMml");
}

/**
 * 打开文件源窗口，并预选这一台服务器 / 账户
 *
 * 窗口默认落在第一项（OpenList 排在 OneDrive 前面），不带参数时点 OneDrive 也会进 OpenList。
 *
 * - `server`: 列表里的那一项
 */
function openFileSource(server: CloudServerDto) {
  const prefix = server.kind === "onedrive" ? "od" : server.kind === "google" ? "gg" : "ol";
  void openWindow("openlist", { source: prefix + ":" + server.id });
}

/** 列表第二行：MML / OpenList 显示地址，OneDrive / Google Drive 显示邮箱 */
function detailOf(server: CloudServerDto): string {
  if (server.kind === "onedrive" || server.kind === "google") return server.email;
  return server.server;
}

/** 读取当前构建是否带了默认 OAuth 客户端；没带就继续让用户手填 */
async function loadGoogleBuiltin() {
  try {
    googleBuiltin.value = await commands.google.hasBuiltinClient();
  } catch {
    googleBuiltin.value = false;
  }
}

onMounted(() => {
  void loadGoogleBuiltin();
  void load();
});
onUnmounted(() => {
  stopLogin();
  stopGoogleLogin();
});
</script>

<template>
  <SettingsGroup id="cloud" :flash="flashGroup === 'cloud'">
    <div class="cloud-toolbar flex items-center justify-end gap-2 mt-3">
      <BaseButton size="sm" :disabled="checking" @click="load(true)">
        <GlyphIcon name="refresh" :size="13" :class="{ 'is-spinning': checking }" />
        {{ t("winSettings.cloudRefresh") }}
      </BaseButton>
      <BaseButton size="sm" :disabled="busy" @click="openAdd">
        {{ t("winSettings.cloudAddServer") }}
      </BaseButton>
    </div>

    <div class="cloud-list flex flex-col gap-2">
      <p v-if="!servers.length" class="empty-tip">{{ t("winSettings.cloudEmpty") }}</p>
      <article v-for="server in servers" :key="server.id"
        class="cloud-server flex items-center gap-3 rounded-card border border-border p-3">
        <span class="cloud-kind shrink-0" role="img" :aria-label="kindLabel(server.kind)"
          v-tip="kindLabel(server.kind)">
          <GlyphIcon :name="kindIcon(server.kind)" :size="15" />
        </span>
        <div class="min-w-0 flex-1">
          <div class="flex min-w-0 items-center gap-2">
            <!-- 名字与地址都允许压缩：flex 子项默认 min-width:auto，不补 min-w-0 时长名字会把地址顶出卡片 -->
            <strong class="min-w-0 truncate" :title="server.name">{{ server.name }}</strong>
            <span class="cloud-address truncate" :title="detailOf(server)">{{ detailOf(server) }}</span>
          </div>
          <dl class="cloud-stats">
            <div>
              <dt>{{ t("winSettings.cloudCapacity") }}</dt>
              <dd>{{ capacityOf(server) }}</dd>
            </div>
            <div>
              <dt>{{ t("winSettings.cloudAvailableLabel") }}</dt>
              <dd :class="availableOf(server).tone">{{ availableOf(server).text }}</dd>
            </div>
            <div>
              <dt>{{ t("winSettings.cloudLinkLabel") }}</dt>
              <dd :class="linkOf(server).tone" :title="errorTip(server.id)">
                {{ linkOf(server).text }}
              </dd>
            </div>
          </dl>
        </div>
        <button v-if="server.kind !== 'mml'" class="ui-btn-icon" :disabled="busy"
          v-tip="t('winSettings.openlistBrowse')" :aria-label="t('winSettings.openlistBrowse')"
          @click="openFileSource(server)">
          <GlyphIcon name="folder" :size="15" />
        </button>
        <button class="ui-btn-icon" :disabled="busy" v-tip="t('winSettings.cloudRename')"
          :aria-label="t('winSettings.cloudRename')" @click="openRename(server)">
          <GlyphIcon name="pencil" :size="15" />
        </button>
        <button class="ui-btn-icon" :disabled="busy" v-tip="t('winSettings.cloudRemove')"
          :aria-label="t('winSettings.cloudRemove')" @click="removing = server">
          <GlyphIcon name="trash" :size="15" />
        </button>
      </article>
    </div>

  </SettingsGroup>

  <BaseModal v-if="addOpen" :title="t('winSettings.cloudAddServer')" :closable="false"
    @close="closeAdd">
    <div class="flex flex-col gap-2">
      <label class="field-label" for="cloud-kind">{{ t("winSettings.cloudKind") }}</label>
      <select id="cloud-kind" ref="addKindSelect" v-model="kind" class="field-select" :disabled="busy">
        <option v-for="item in kinds" :key="item.value" :value="item.value">{{ item.label }}</option>
      </select>

      <template v-if="kind === 'mml'">
        <label class="field-label" for="cloud-mml-name">{{ t("winSettings.cloudName") }}</label>
        <input id="cloud-mml-name" v-model="mmlName" class="field-input" :disabled="busy" maxlength="40"
          :placeholder="t('winSettings.cloudNamePlaceholder')" />
        <label class="field-label" for="cloud-mml-key">{{ t("winSettings.cloudMmlKey") }}</label>
        <input id="cloud-mml-key" v-model="mmlKey" class="field-input" :disabled="busy" spellcheck="false"
          :placeholder="t('winSettings.cloudMmlKeyPlaceholder')" />
      </template>

      <template v-else-if="kind === 'openlist'">
        <label class="field-label" for="cloud-ol-name">{{ t("winSettings.cloudName") }}</label>
        <input id="cloud-ol-name" v-model="olName" class="field-input" :disabled="busy" maxlength="40"
          :placeholder="t('winSettings.cloudNamePlaceholder')" />
        <label class="field-label" for="cloud-ol-server">{{ t("winSettings.openlistServer") }}</label>
        <input id="cloud-ol-server" v-model="olServer" class="field-input" :disabled="busy" spellcheck="false"
          placeholder="https://openlist.example.com" />
        <label class="field-label" for="cloud-ol-token">{{ t("winSettings.openlistToken") }}</label>
        <input id="cloud-ol-token" v-model="olToken" class="field-input" :disabled="busy" spellcheck="false"
          autocomplete="off" :placeholder="t('winSettings.openlistTokenHint')" />
        <div class="field-row-2">
          <div class="flex flex-col gap-2">
            <label class="field-label" for="cloud-ol-user">{{ t("winSettings.openlistUser") }}</label>
            <input id="cloud-ol-user" v-model="olUser" class="field-input" :disabled="busy" autocomplete="off"
              :placeholder="t('winSettings.openlistGuest')" />
          </div>
          <div class="flex flex-col gap-2">
            <label class="field-label" for="cloud-ol-pass">{{ t("winSettings.openlistPassword") }}</label>
            <input id="cloud-ol-pass" v-model="olPass" class="field-input" :disabled="busy" type="password"
              autocomplete="off" />
          </div>
        </div>
      </template>

      <template v-else-if="kind === 'google'">
        <template v-if="!googleBuiltin">
          <p class="modal-text">{{ t("winSettings.cloudGoogleHint") }}</p>
          <label class="field-label" for="cloud-gg-id">{{ t("winSettings.cloudGoogleClientId") }}</label>
          <input id="cloud-gg-id" v-model="ggClientId" class="field-input" :disabled="busy" spellcheck="false"
            autocomplete="off" :placeholder="t('winSettings.cloudGoogleClientIdHint')" />
          <label class="field-label" for="cloud-gg-secret">{{ t("winSettings.cloudGoogleClientSecret") }}</label>
          <input id="cloud-gg-secret" v-model="ggClientSecret" class="field-input" :disabled="busy" type="password"
            autocomplete="off" :placeholder="t('winSettings.cloudGoogleClientSecretHint')" />
          <p class="field-hint">{{ t("winSettings.cloudGoogleCredentialHint") }}</p>
        </template>
      </template>

      <template v-else>
        <p class="modal-text">{{ t("winSettings.cloudOnedriveHint") }}</p>
      </template>

    </div>
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="closeAdd">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="busy || !canSubmit" @click="submit">
        {{ kind === "onedrive" ? t("winSettings.cloudOnedriveLogin") : kind === "google" ? t("winSettings.cloudGoogleLogin") : t("winSettings.cloudAdd") }}
      </BaseButton>
    </div>
  </BaseModal>

  <BaseModal v-if="googleLogin" :title="t('winSettings.googleLoginTitle')" :close-disabled="busy"
    @close="stopGoogleLogin">
    <p class="modal-text">{{ t("winSettings.googleLoginText") }}</p>
    <div class="modal-actions">
      <BaseButton variant="primary" :disabled="busy" @click="openGooglePage">
        {{ t("winSettings.googleOpen") }}
      </BaseButton>
      <BaseButton :disabled="busy" @click="stopGoogleLogin">{{ t("actions.cancel") }}</BaseButton>
    </div>
    <p class="field-hint mt-3">{{ t("winSettings.googleWaiting") }}</p>
  </BaseModal>

  <BaseModal v-if="login" :title="t('winSettings.onedriveLoginTitle')" :close-disabled="busy"
    @close="stopLogin">
    <p class="modal-text">{{ t("winSettings.onedriveLoginText") }}</p>
    <p class="onedrive-code">{{ login.code }}</p>
    <div class="modal-actions">
      <BaseButton variant="primary" :disabled="busy" @click="openLoginPage">
        {{ t("winSettings.onedriveOpen") }}
      </BaseButton>
      <BaseButton :disabled="busy" @click="stopLogin">{{ t("actions.cancel") }}</BaseButton>
    </div>
    <p class="field-hint mt-3">{{ t("winSettings.onedriveWaiting") }}</p>
  </BaseModal>

  <BaseModal v-if="removing" :title="t('winSettings.cloudRemoveTitle')" :close-disabled="busy"
    @close="removing = null">
    <p class="modal-text">{{ t("winSettings.cloudRemoveText") }}</p>
    <p class="modal-detail">{{ removing.name }}</p>
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="removing = null">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="danger" :disabled="busy" @click="remove">{{ t("winSettings.cloudRemove") }}</BaseButton>
    </div>
  </BaseModal>

  <BaseModal v-if="renaming" :title="t('winSettings.cloudRenameTitle')" :close-disabled="busy"
    @close="renaming = null">
    <div class="flex flex-col gap-2">
      <label class="field-label" for="cloud-rename">{{ t("winSettings.cloudName") }}</label>
      <input id="cloud-rename" v-model="renameName" class="field-input" :disabled="busy" maxlength="40"
        :placeholder="t('winSettings.cloudNamePlaceholder')" @keydown.enter="rename" />
    </div>
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="renaming = null">{{ t("actions.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="busy || !canRename" @click="rename">
        {{ t("winSettings.save") }}
      </BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
.cloud-server {
  background: var(--bg-side);
}

.cloud-kind {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border: 1px solid var(--border);
  border-radius: 8px;
  color: var(--text-dim);
}

.cloud-address {
  min-width: 0;
  font-size: 11.5px;
  color: var(--text-dim);
}

.cloud-stats {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 16px;
  margin-top: 4px;
  font-size: 11.5px;
}

.cloud-stats div {
  display: flex;
  gap: 6px;
}

.cloud-stats dt {
  color: var(--text-dim);
}

.cloud-stats dd {
  margin: 0;
}

.cloud-stats dd.is-ok {
  color: var(--green);
}

.cloud-stats dd.is-warn {
  color: var(--yellow);
}

.cloud-stats dd.is-fail {
  color: var(--red);
}

.onedrive-code {
  /* 全局禁用了选中，设备码要能手动拖选复制 */
  user-select: text;
  -webkit-user-select: text;
  cursor: text;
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
