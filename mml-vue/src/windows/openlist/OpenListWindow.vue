<script setup lang="ts">
// OpenList 下载源窗口：选服务器 → 浏览目录 → 下载；压缩包交给「添加实例」导入。
import { computed, nextTick, onMounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import { commands, type OneDriveAccountDto, type OpenListNodeDto, type OpenListRecordDto, type OpenListServerDto } from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { formatSize, formatTime } from "../../lib/format";
import { showToast } from "../../lib/toast";
import { openWindow } from "../windowManager";
import { useWindowRefresh } from "../../composables/useWindowRefresh";

defineEmits<{ (e: "close"): void }>();

const servers = ref<OpenListServerDto[]>([]);
const accounts = ref<OneDriveAccountDto[]>([]);
const serverId = ref("");

/** 服务器与 OneDrive 账户并列成一个来源列表，id 带前缀区分协议。 */
const sources = computed(() => [
  ...servers.value.map((item) => ({
    id: `ol:${item.id}`,
    kind: "openlist" as const,
    name: item.name,
  })),
  ...accounts.value.map((item) => ({
    id: `od:${item.id}`,
    kind: "onedrive" as const,
    name: item.name || item.email,
  })),
]);
const source = computed(() => sources.value.find((item) => item.id === serverId.value));
const path = ref("/");
const nodes = ref<OpenListNodeDto[]>([]);
const busy = ref(false);
const error = ref("");
const loading = ref(false);
const recordOpen = ref(false);
const recordName = ref("");
const recordBusy = ref(false);
const recordsOpen = ref(false);
const recordsLoading = ref(false);
const records = ref<OpenListRecordDto[]>([]);

const parentPath = computed(() => {
  const parts = path.value.split("/").filter(Boolean);
  parts.pop();
  return "/" + parts.join("/");
});

async function loadServers() {
  try {
    [servers.value, accounts.value] = await Promise.all([
      commands.settings.openlistServers(),
      commands.settings.onedriveAccounts(),
    ]);
  } catch (reason) {
    error.value = tErr(reason);
  }
  if (!sources.value.some((item) => item.id === serverId.value)) {
    serverId.value = sources.value[0]?.id ?? "";
  }
}

/** 当前来源的原始 id，去掉 ol:/od: 前缀。 */
function rawId() {
  return serverId.value.slice(3);
}

/** 首次进入时建好 /mml，并默认落在它里面；只读账号回落到根目录。 */
async function ensureRoot() {
  if (!serverId.value) {
    path.value = "/";
    return;
  }
  try {
    const ok = source.value?.kind === "onedrive"
      ? await commands.onedrive.ensureRoot(rawId())
      : await commands.openlist.ensureRoot(rawId());
    path.value = ok ? "/mml" : "/";
  } catch {
    path.value = "/";
  }
}

async function loadPath() {
  if (!serverId.value) {
    nodes.value = [];
    return;
  }
  loading.value = true;
  error.value = "";
  try {
    const result = source.value?.kind === "onedrive"
      ? await commands.onedrive.list(rawId(), path.value)
      : await commands.openlist.list(rawId(), path.value, "");
    nodes.value = result.nodes;
  } catch (reason) {
    nodes.value = [];
    error.value = tErr(reason);
  } finally {
    loading.value = false;
  }
}

async function enter(node: OpenListNodeDto) {
  if (!node.isDir) {
    await download(node);
    return;
  }
  path.value = node.path;
  await loadPath();
}

async function download(node: OpenListNodeDto) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    const file = source.value?.kind === "onedrive"
      ? await commands.onedrive.download(rawId(), node.path)
      : await commands.openlist.download(rawId(), node.path, "");
    if (file.archive) {
      openWindow("add", { drop: { path: file.path, kind: "archive" } });
    } else {
      showToast(t("openlist.downloaded", { name: file.name, path: file.path }));
    }
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    busy.value = false;
  }
}

/** 打开「新建实例」弹窗：顺手清掉上一次浏览 / 下载留下的错误，别让旧提示落进这个弹窗 */
function openRecord() {
  error.value = "";
  recordOpen.value = true;
}

/** 往 /mml/instances.json 追加一条实例记录。 */
async function createRecord() {
  if (!recordName.value.trim() || recordBusy.value) return;
  recordBusy.value = true;
  error.value = "";
  try {
    const record = source.value?.kind === "onedrive"
      ? await commands.onedrive.createInstance(rawId(), recordName.value.trim())
      : await commands.openlist.createInstance(rawId(), recordName.value.trim());
    recordOpen.value = false;
    recordName.value = "";
    showToast(t("openlist.instanceCreated", { name: record.name }));
    await showRecords();
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    recordBusy.value = false;
  }
}

/** 读取 /mml/instances.json 并打开实例列表。 */
async function showRecords() {
  recordsOpen.value = true;
  recordsLoading.value = true;
  error.value = "";
  try {
    records.value = source.value?.kind === "onedrive"
      ? await commands.onedrive.instances(rawId())
      : await commands.openlist.instances(rawId());
  } catch (reason) {
    records.value = [];
    error.value = tErr(reason);
  } finally {
    recordsLoading.value = false;
  }
}

async function up() {
  if (path.value === "/") return;
  path.value = parentPath.value;
  await loadPath();
}

watch(serverId, async () => {
  await ensureRoot();
  await loadPath();
});

/** 新实例弹窗的名字输入框：打开就聚焦，省掉一次点击（弹窗里只有一个输入项） */
const recordInput = ref<HTMLInputElement | null>(null);
watch(recordOpen, async (open) => {
  if (!open) return;
  await nextTick();
  recordInput.value?.focus();
});

useWindowRefresh(async () => {
  await loadServers();
  await loadPath();
});
onMounted(async () => {
  await loadServers();
  await ensureRoot();
  await loadPath();
});
</script>

<template>
  <WindowFrame :title="t('winTitle.openlist')" body-fill @close="$emit('close')">
    <template #head-right>
      <select v-if="sources.length" v-model="serverId" class="field-select head-select" :disabled="busy || loading"
        :aria-label="t('openlist.source')">
        <option v-for="item in sources" :key="item.id" :value="item.id">
          {{ item.name }}{{ item.kind === "onedrive" ? " · OneDrive" : "" }}
        </option>
      </select>
    </template>

    <div class="openlist-window flex min-h-0 flex-1 flex-col gap-3">
      <div v-if="!sources.length" class="flex flex-col items-start gap-2">
        <p class="empty-tip">{{ t("openlist.noServer") }}</p>
        <BaseButton size="sm" @click="openWindow('settings', { tab: 'cloud' })">
          {{ t("openlist.openSettings") }}
        </BaseButton>
      </div>
      <template v-else>
        <div class="flex items-center gap-2">
          <BaseButton size="sm" :disabled="busy || loading || path === '/'" @click="up">
            {{ t("openlist.up") }}
          </BaseButton>
          <input v-model="path" class="field-input min-w-0 flex-1" :disabled="busy || loading" spellcheck="false"
            @keyup.enter="loadPath" />
          <BaseButton size="sm" :disabled="busy || loading" @click="loadPath">{{ t("openlist.refresh") }}</BaseButton>
          <BaseButton size="sm" :disabled="busy || loading" @click="openRecord">{{ t("openlist.newInstance") }}</BaseButton>
          <BaseButton size="sm" :disabled="busy || loading" @click="showRecords">{{ t("openlist.instances") }}</BaseButton>
        </div>

        <div class="openlist-list flex min-h-0 flex-1 flex-col overflow-y-auto rounded-card border border-border">
          <p v-if="loading" class="empty-tip">{{ t("openlist.loading") }}</p>
          <p v-else-if="!nodes.length" class="empty-tip">{{ t("openlist.empty") }}</p>
          <template v-else>
            <button v-for="node in nodes" :key="node.path" type="button" class="openlist-row"
              :disabled="busy" @click="enter(node)">
              <GlyphIcon :name="node.isDir ? 'folder' : 'document'" :size="16" class="shrink-0 text-dim" />
              <span class="min-w-0 flex-1 truncate text-left">{{ node.name }}</span>
              <span class="w-[90px] shrink-0 text-right text-meta text-dim">
                {{ node.isDir ? "" : formatSize(node.size) }}
              </span>
              <span class="w-[150px] shrink-0 text-right text-meta text-dim">
                {{ node.modified ? formatTime(Date.parse(node.modified)) : "" }}
              </span>
            </button>
          </template>
        </div>
      </template>

      <div class="flex items-center justify-between gap-2">
        <span class="field-hint">{{ t("openlist.archiveHint") }}</span>
        <p v-if="busy" class="field-hint" role="status">{{ t("openlist.downloading") }}</p>
      </div>
      <p v-if="error" class="text-ctl text-red" role="alert">{{ error }}</p>
    </div>

    <BaseModal v-if="recordOpen" :title="t('openlist.newInstanceTitle')" :close-disabled="recordBusy"
      @close="recordOpen = false">
      <p class="modal-text">{{ t("openlist.newInstanceText") }}</p>
      <input ref="recordInput" v-model="recordName" class="field-input" :disabled="recordBusy" maxlength="60"
        :placeholder="t('openlist.instanceNamePlaceholder')" />
      <div class="modal-actions">
        <BaseButton :disabled="recordBusy" @click="recordOpen = false">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="recordBusy || !recordName.trim()" @click="createRecord">
          {{ t("openlist.create") }}
        </BaseButton>
      </div>
      <p v-if="error" class="text-ctl text-red mt-3" role="alert">{{ error }}</p>
    </BaseModal>

    <BaseModal v-if="recordsOpen" :title="t('openlist.instancesTitle')" @close="recordsOpen = false">
      <p v-if="recordsLoading" class="empty-tip">{{ t("openlist.loading") }}</p>
      <p v-else-if="!records.length" class="empty-tip">{{ t("openlist.instancesEmpty") }}</p>
      <div v-else class="flex flex-col gap-2">
        <article v-for="record in records" :key="record.uuid"
          class="flex flex-col gap-1 rounded-card border border-border p-3">
          <strong>{{ record.name }}</strong>
          <span class="text-meta text-dim [overflow-wrap:anywhere]">{{ record.uuid }}</span>
          <span class="text-meta text-dim">{{ formatTime(Date.parse(record.created)) }}</span>
        </article>
      </div>
      <p v-if="error" class="text-ctl text-red mt-3" role="alert">{{ error }}</p>
    </BaseModal>
  </WindowFrame>
</template>

<style scoped>
.openlist-window {
  padding: 14px 16px 16px;
}

/* 背景图模式下窗口根是透明的：列表只有描边没有底色，行文字直接压在图上读不了 */
html.has-bg .openlist-list {
  background: var(--bg);
}

.openlist-row {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 8px 10px;
  border: 0;
  border-bottom: 1px solid var(--border);
  background: transparent;
  color: var(--text);
  font-size: var(--ctl-font);
  cursor: pointer;
}

.openlist-row:last-child {
  border-bottom: 0;
}

.openlist-row:hover {
  background: var(--bg-hover);
}

.openlist-row:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.head-select {
  max-width: 220px;
}
</style>
