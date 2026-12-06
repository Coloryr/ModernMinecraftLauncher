<script setup lang="ts">
// OpenList 下载源窗口：选服务器 → 浏览目录 → 下载；压缩包交给「添加实例」导入。
import { computed, onMounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import { commands, type OneDriveAccountDto, type OpenListNodeDto, type OpenListServerDto } from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { formatSize, formatTime } from "../../lib/format";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";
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
const loading = ref(false);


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
    showError(tErr(reason));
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
  try {
    const result = source.value?.kind === "onedrive"
      ? await commands.onedrive.list(rawId(), path.value)
      : await commands.openlist.list(rawId(), path.value, "");
    nodes.value = result.nodes;
  } catch (reason) {
    nodes.value = [];
    showError(tErr(reason));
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
    showError(tErr(reason));
  } finally {
    busy.value = false;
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

    <!-- 内边距交给 WindowFrame 的 .frame-body（22 / 26），与其它窗口同一档 -->
    <div class="flex min-h-0 flex-1 flex-col gap-3">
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

      <!-- 下载期间给一条状态：按钮会锁住，没有这条就只剩界面没反应 -->
      <p v-if="busy" class="field-hint" role="status">{{ t("openlist.downloading") }}</p>
    </div>
  </WindowFrame>
</template>

<style scoped>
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

/* 来源下拉只放服务器名 / 邮箱，比标题栏默认的 280 窄一档，别挤占标题。
   宽度特例写在窗口自己的样式里，见 styles/titlebar.css 的约定 */
.head-select {
  max-width: 220px;
}
</style>
