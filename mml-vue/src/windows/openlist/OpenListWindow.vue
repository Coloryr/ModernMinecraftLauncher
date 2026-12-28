<script setup lang="ts">
// 文件源窗口：选 OpenList 服务器、OneDrive 或 Google Drive 账户 → 浏览目录 → 下载 / 新建文件夹 /
// 上传 / 重命名 / 删除；压缩包下载后交给「添加实例」导入。写操作按当前目录的 write 标记锁。
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import {
  commands,
  type FileSourceProgressDto,
  type GoogleAccountDto,
  type OneDriveAccountDto,
  type OpenListNodeDto,
  type OpenListServerDto,
} from "../../lib/bindings";
import { FileSourceProgress } from "../../lib/listens";
import { t, tErr } from "../../lib/i18n";
import { formatSize, formatTime } from "../../lib/format";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";
import RowMenu, { type RowMenuItem } from "../../components/ui/RowMenu.vue";
import EmptyState from "../../components/ui/EmptyState.vue";
import { isTauri } from "../../lib/util";
import { openWindow, targetSource } from "../windowManager";
import { useWindowRefresh } from "../../composables/useWindowRefresh";

defineEmits<{ (e: "close"): void }>();

const servers = ref<OpenListServerDto[]>([]);
const accounts = ref<OneDriveAccountDto[]>([]);
const googleAccounts = ref<GoogleAccountDto[]>([]);
const serverId = ref("");

/** 服务器与各网盘账户并列成一个来源列表，id 带前缀区分协议。 */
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
  ...googleAccounts.value.map((item) => ({
    id: `gg:${item.id}`,
    kind: "google" as const,
    name: item.name || item.email,
  })),
]);
const source = computed(() => sources.value.find((item) => item.id === serverId.value));
const path = ref("/");
const nodes = ref<OpenListNodeDto[]>([]);
/** 下载进行中（与写操作一起锁住整屏交互） */
const busy = ref(false);
const loading = ref(false);
/** 当前目录是否可写：OpenList 只读账号 / 受限路径为 false */
const writable = ref(true);
/** 新建文件夹 / 重命名 / 上传 / 删除进行中 */
const acting = ref(false);
/** 任何操作进行中：整屏交互锁住 */
const locked = computed(() => busy.value || acting.value);


const parentPath = computed(() => {
  const parts = path.value.split("/").filter(Boolean);
  parts.pop();
  return "/" + parts.join("/");
});

/** 读取目录时铺几行骨架，单位行 */
const SKELETON_ROWS = 8;

/** 骨架行里文件名那一条的宽度，循环取用，看着不整齐划一 */
const SKELETON_WIDTHS = [46, 62, 38, 55, 70, 44, 58, 50];

/** 本次打开是否已经认过带入的来源参数 */
let sourceApplied = false;

async function loadServers() {
  try {
    [servers.value, accounts.value, googleAccounts.value] = await Promise.all([
      commands.settings.openlistServers(),
      commands.settings.onedriveAccounts(),
      commands.settings.googleAccounts(),
    ]);
  } catch (reason) {
    showError(tErr(reason));
  }
  // 从云同步点某个来源的浏览按钮进来时落到它；没带参数才回落到第一项。
  // 只认一次：之后窗口重新激活也会走到这里，再认一次会把用户手选的来源拽回去
  if (!sourceApplied) {
    sourceApplied = true;
    const wanted = targetSource();
    if (wanted && sources.value.some((item) => item.id === wanted)) {
      serverId.value = wanted;
      return;
    }
  }
  if (!sources.value.some((item) => item.id === serverId.value)) {
    serverId.value = sources.value[0]?.id ?? "";
  }
}

/** 当前来源的原始 id，去掉 ol:/od:/gg: 前缀。 */
function rawId() {
  return serverId.value.slice(3);
}

/** 请求世代：切来源 / 换目录后，旧请求的结果直接丢掉 */
let loadSeq = 0;

/** 本次打开已经确认过根目录的来源 → 进去后该落到的路径 */
const rootPaths = new Map<string, string>();

/** 建好来源的 /mml，返回进入后该落到的路径
 *
 * 只读账号建不了目录时回落到根目录。
 */
async function ensureRoot(): Promise<string> {
  if (!serverId.value) return "/";
  try {
    const kind = source.value?.kind;
    const ok = kind === "onedrive"
      ? await commands.onedrive.ensureRoot(rawId())
      : kind === "google"
        ? await commands.google.ensureRoot(rawId())
        : await commands.openlist.ensureRoot(rawId());
    return ok ? "/mml" : "/";
  } catch {
    return "/";
  }
}

async function loadPath() {
  const mine = ++loadSeq;
  if (!serverId.value) {
    nodes.value = [];
    loading.value = false;
    return;
  }
  loading.value = true;
  try {
    const kind = source.value?.kind;
    const result = kind === "onedrive"
      ? await commands.onedrive.list(rawId(), path.value)
      : kind === "google"
        ? await commands.google.list(rawId(), path.value)
        : await commands.openlist.list(rawId(), path.value, "");
    if (mine !== loadSeq) return;
    nodes.value = result.nodes;
    writable.value = result.write;
  } catch (reason) {
    if (mine !== loadSeq) return;
    nodes.value = [];
    writable.value = false;
    showError(tErr(reason));
  } finally {
    if (mine === loadSeq) loading.value = false;
  }
}

/** 切到当前来源：先出骨架，再建根目录、读目录
 *
 * 建 /mml 要一个网络来回，之前是等它回来才置 loading，切来源时会静着一两秒；
 * 现在进函数就先亮骨架。同一个来源已经确认过根目录的直接复用，不再等这一趟。
 */
async function openSource() {
  const mine = ++loadSeq;
  loading.value = true;
  nodes.value = [];
  const key = serverId.value;
  let start = rootPaths.get(key);
  if (start === undefined) {
    start = await ensureRoot();
    rootPaths.set(key, start);
  }
  if (mine !== loadSeq) return;
  path.value = start;
  // 收尾的 loading 与世代判断都在 loadPath 里：它进来会再 ++loadSeq，这里判不出自己那一代
  await loadPath();
}

async function enter(node: OpenListNodeDto) {
  if (!node.isDir) {
    await download(node);
    return;
  }
  path.value = node.path;
  await loadPath();
}

/** 当前目录下一项的完整路径：写操作的目标都用它拼 */
function childPath(name: string) {
  const base = path.value === "/" ? "" : path.value.replace(/\/+$/, "");
  return `${base}/${name}`;
}

/** 名字弹窗：新建文件夹 mkdir 与重命名 rename 共用，null = 没开 */
const nameAsk = ref<"mkdir" | "rename" | null>(null);
/** 重命名针对的那一项 */
const renameNode = ref<OpenListNodeDto | null>(null);
/** 名字输入框草稿 */
const nameDraft = ref("");
/** 名字输入框元素，打开时聚焦并全选 */
const nameInput = ref<HTMLInputElement | null>(null);
/** 删除确认弹窗针对的那一项 */
const removeNode = ref<OpenListNodeDto | null>(null);
/** 行右键菜单：位置与目标节点 */
const rowMenu = ref<{ x: number; y: number; node: OpenListNodeDto } | null>(null);

/** 名字是否可用：非空且不含路径分隔符 */
const nameValid = computed(() => {
  const value = nameDraft.value.trim();
  return value !== "" && !value.includes("/");
});

/** 新建文件夹：先开名字弹窗 */
function openMkdir() {
  if (!writable.value || locked.value) return;
  renameNode.value = null;
  nameDraft.value = "";
  nameAsk.value = "mkdir";
  void nextTick(() => nameInput.value?.focus());
}

/** 重命名：预填原名并选中主干 */
function openRename(node: OpenListNodeDto) {
  if (!writable.value || locked.value) return;
  renameNode.value = node;
  nameDraft.value = node.name;
  nameAsk.value = "rename";
  void nextTick(() => {
    nameInput.value?.focus();
    nameInput.value?.select();
  });
}

/** 提交名字弹窗：按来源调 OpenList / OneDrive 的新建或重命名 */
async function submitName() {
  if (!nameAsk.value || acting.value || !nameValid.value) return;
  const name = nameDraft.value.trim();
  acting.value = true;
  try {
    if (nameAsk.value === "mkdir") {
      const target = childPath(name);
      const kind = source.value?.kind;
      await (kind === "onedrive"
        ? commands.onedrive.mkdir(rawId(), target)
        : kind === "google"
          ? commands.google.mkdir(rawId(), target)
          : commands.openlist.mkdir(rawId(), target));
      showToast(t("openlist.mkdirDone", { name }));
    } else if (renameNode.value) {
      const node = renameNode.value;
      const kind = source.value?.kind;
      await (kind === "onedrive"
        ? commands.onedrive.rename(rawId(), node.path, name)
        : kind === "google"
          ? commands.google.rename(rawId(), node.path, name)
          : commands.openlist.rename(rawId(), node.path, name));
      showToast(t("openlist.renameDone"));
    }
    nameAsk.value = null;
    renameNode.value = null;
    await loadPath();
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    acting.value = false;
  }
}

/** 上传：选一个或多个本机文件，依次传到当前目录（同名覆盖） */
async function uploadFiles() {
  if (!writable.value || locked.value || !isTauri()) return;
  let picked: string | string[] | null;
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    picked = await open({ title: t("openlist.upload"), multiple: true });
  } catch (reason) {
    showError(tErr(reason));
    return;
  }
  const files = typeof picked === "string" ? [picked] : Array.isArray(picked) ? picked : [];
  if (!files.length) return;
  acting.value = true;
  let done = 0;
  try {
    for (const local of files) {
      const name = local.replace(/\\/g, "/").split("/").pop() ?? "";
      if (!name) continue;
      const target = childPath(name);
      const kind = source.value?.kind;
      await (kind === "onedrive"
        ? commands.onedrive.upload(rawId(), target, local)
        : kind === "google"
          ? commands.google.upload(rawId(), target, local)
          : commands.openlist.upload(rawId(), target, local));
      done += 1;
    }
    if (done) showToast(t("openlist.uploadDone", { n: done }));
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    acting.value = false;
    // 失败时前面可能已经传上去几份，统一刷新一次
    await loadPath();
  }
}

/** 打开删除确认 */
function openRemove(node: OpenListNodeDto) {
  if (!writable.value || locked.value) return;
  removeNode.value = node;
}

/** 确认删除：按来源调 OpenList / OneDrive 的删除 */
async function confirmRemove() {
  const node = removeNode.value;
  if (!node || acting.value) return;
  acting.value = true;
  try {
    const kind = source.value?.kind;
    await (kind === "onedrive"
      ? commands.onedrive.remove(rawId(), node.path)
      : kind === "google"
        ? commands.google.remove(rawId(), node.path)
        : commands.openlist.remove(rawId(), node.path));
    showToast(t("openlist.removeDone", { name: node.name }));
    removeNode.value = null;
    await loadPath();
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    acting.value = false;
  }
}

/** 右键行：打开菜单（只读目录里的文件仍可下载） */
function openRowMenu(event: MouseEvent, node: OpenListNodeDto) {
  if (locked.value) return;
  if (!writable.value && node.isDir) return;
  event.preventDefault();
  rowMenu.value = { x: event.clientX, y: event.clientY, node };
}

/** 行菜单项：下载文件；可写时还有重命名与删除 */
const rowMenuItems = computed<RowMenuItem[]>(() => {
  const node = rowMenu.value?.node;
  if (!node) return [];
  const items: RowMenuItem[] = [];
  if (!node.isDir) items.push({ id: "download", label: t("openlist.download") });
  if (writable.value) {
    items.push({ id: "rename", label: t("openlist.rename") });
    items.push({ id: "remove", label: t("openlist.remove"), danger: true, separated: items.length > 0 });
  }
  return items;
});

/** 行菜单选中分发 */
function onRowPick(id: string) {
  const node = rowMenu.value?.node;
  rowMenu.value = null;
  if (!node) return;
  if (id === "download") void download(node);
  else if (id === "rename") openRename(node);
  else if (id === "remove") openRemove(node);
}

/** 正在获取的文件名；空串表示当前没有下载 */
const fetching = ref("");
/** 下载进度；total 为 0 表示服务器没给文件长度 */
const progress = ref<FileSourceProgressDto | null>(null);

/** 进度百分比；长度未知时为 0 */
const fetchPercent = computed(() => {
  const p = progress.value;
  if (!p || p.total <= 0) return 0;
  return Math.min(100, Math.round((p.received / p.total) * 100));
});

/** 进度条是否走无限滚动：服务器没给文件长度 */
const fetchRolling = computed(() => !progress.value || progress.value.total <= 0);

/** 进度文字：长度已知时是"百分比 · 已收 / 总数"，否则只报已收 */
const fetchText = computed(() => {
  const p = progress.value;
  if (!p || p.total <= 0) {
    return t("openlist.fetchUnknown", { done: formatSize(p?.received ?? 0) });
  }
  return t("openlist.fetchProgress", {
    percent: fetchPercent.value,
    done: formatSize(p.received),
    total: formatSize(p.total),
  });
});

async function download(node: OpenListNodeDto) {
  if (busy.value) return;
  busy.value = true;
  progress.value = { received: 0, total: 0 };
  // 小文件几十毫秒就下完了，弹窗晚一拍再出，免得闪一下
  const showTimer = window.setTimeout(() => {
    fetching.value = node.name;
  }, 250);
  let unlisten: UnlistenFn | null = null;
  try {
    unlisten = await listen<FileSourceProgressDto>(FileSourceProgress, (event) => {
      progress.value = event.payload;
    });
    const kind = source.value?.kind;
    const file = kind === "onedrive"
      ? await commands.onedrive.download(rawId(), node.path)
      : kind === "google"
        ? await commands.google.download(rawId(), node.path)
        : await commands.openlist.download(rawId(), node.path, "");
    if (file.archive) {
      openWindow("add", { drop: { path: file.path, kind: "archive" } });
    } else {
      showToast(t("openlist.downloaded", { name: file.name, path: file.path }));
    }
  } catch (reason) {
    showError(tErr(reason));
  } finally {
    clearTimeout(showTimer);
    unlisten?.();
    busy.value = false;
    fetching.value = "";
    progress.value = null;
  }
}

async function up() {
  if (path.value === "/") return;
  path.value = parentPath.value;
  await loadPath();
}

/** 装配阶段由 onMounted 统一开一次；loadServers 落初值时也会改 serverId，别让这里重复触发 */
let mounted = false;

watch(serverId, () => {
  if (mounted) void openSource();
});

// 单窗口模式下本页被缓存：再点另一个来源的浏览按钮只换参数，靠这里落到新来源
watch(
  () => targetSource(),
  (now) => {
    if (now && sources.value.some((item) => item.id === now)) serverId.value = now;
  },
);

useWindowRefresh(async () => {
  const before = serverId.value;
  await loadServers();
  // 来源被换掉时交给 watch 去开新来源；这里再按旧路径拉一次会拉到新来源的旧目录
  if (serverId.value !== before) return;
  await loadPath();
});
onMounted(async () => {
  await loadServers();
  // 在这之后 serverId 的变化（手选来源、带参数进来）才走 watch
  mounted = true;
  await openSource();
});
</script>

<template>
  <WindowFrame :title="t('winTitle.openlist')" body-fill body-flush @close="$emit('close')" glass-head>
    <template #head-right>
      <select v-if="sources.length" v-model="serverId" class="field-select head-select" :disabled="locked || loading"
        :aria-label="t('openlist.source')">
        <option v-for="item in sources" :key="item.id" :value="item.id">
          {{ item.name }}{{ item.kind === "onedrive" ? " · OneDrive" : item.kind === "google" ? " · Google Drive" : "" }}
        </option>
      </select>
    </template>

    <!-- 整页不滚：路径条固定，滚动交给目录列表；留白与设置窗口同一档 -->
    <div class="openlist-page page-scope">
      <!-- 还没有任何来源：与云同步 / 方块列表同一套虚线空状态卡 -->
      <div v-if="!sources.length" class="openlist-empty">
        <EmptyState icon="cloud" :title="t('openlist.noServerTitle')" :hint="t('openlist.noServerHint')">
          <BaseButton variant="primary" @click="openWindow('settings', { tab: 'cloud' })">
            {{ t("openlist.openSettings") }}
          </BaseButton>
        </EmptyState>
      </div>

      <template v-else>
        <!-- 路径条：路径输入框（返回上一级压在输入框右端）/ 新建文件夹 / 上传 / 刷新；图标键走标题栏同一档外观 -->
        <div class="openlist-bar">
          <div class="openlist-path-wrap">
            <input v-model="path" class="field-input openlist-path" :disabled="locked || loading" spellcheck="false"
              :aria-label="t('openlist.path')" @keyup.enter="loadPath" />
            <BaseButton size="sm" variant="ghost" class="icon-btn-head openlist-up"
              :disabled="locked || loading || path === '/'" v-tip="t('openlist.up')"
              :aria-label="t('openlist.up')" @click="up">
              <GlyphIcon name="arrow-up" :size="15" />
            </BaseButton>
          </div>
          <!-- 写操作按当前目录的 write 标记锁；只读来源给出原因提示 -->
          <BaseButton size="sm" variant="ghost" class="icon-btn-head"
            :disabled="!writable || locked || loading"
            v-tip="writable ? t('openlist.mkdir') : t('openlist.readOnly')"
            :aria-label="t('openlist.mkdir')" @click="openMkdir">
            <GlyphIcon name="folder-plus" :size="15" />
          </BaseButton>
          <BaseButton size="sm" variant="ghost" class="icon-btn-head"
            :disabled="!writable || locked || loading"
            v-tip="writable ? t('openlist.upload') : t('openlist.readOnly')"
            :aria-label="t('openlist.upload')" @click="uploadFiles">
            <GlyphIcon name="export" :size="15" />
          </BaseButton>
          <BaseButton size="sm" variant="ghost" class="icon-btn-head"
            :disabled="locked || loading" v-tip="t('openlist.refresh')"
            :aria-label="t('openlist.refresh')" @click="loadPath">
            <GlyphIcon name="refresh" :size="15" class="openlist-refresh"
              :class="{ 'is-spinning': loading }" />
          </BaseButton>
        </div>

        <!-- 目录列表：表头固定，行区内滚；目录点进去、文件点了直接下载 -->
        <div class="openlist-list">
          <div class="openlist-head" aria-hidden="true">
            <span />
            <span>{{ t("openlist.colName") }}</span>
            <span>{{ t("openlist.colSize") }}</span>
            <span>{{ t("openlist.colTime") }}</span>
          </div>
          <div class="openlist-rows" :aria-busy="loading">
            <!-- 读取中：列表里铺骨架行，行高与真行一致，滚动条位置不动 -->
            <template v-if="loading">
              <div v-for="i in SKELETON_ROWS" :key="i" class="openlist-row is-skeleton" aria-hidden="true">
                <span class="sk openlist-sk-icon" />
                <span class="sk sk-line" :style="{ width: SKELETON_WIDTHS[(i - 1) % SKELETON_WIDTHS.length] + '%' }" />
                <span class="sk sk-line openlist-sk-size" />
                <span class="sk sk-line openlist-sk-time" />
              </div>
            </template>
            <div v-else-if="!nodes.length" class="openlist-state">
              <p class="empty-tip">{{ t("openlist.empty") }}</p>
            </div>
            <template v-else>
              <button v-for="node in nodes" :key="node.path" type="button" class="openlist-row"
                :disabled="locked" @click="enter(node)" @contextmenu.prevent="openRowMenu($event, node)">
                <GlyphIcon :name="node.isDir ? 'folder' : 'document'" :size="16" class="openlist-icon" />
                <span class="openlist-name" :title="node.name">{{ node.name }}</span>
                <span class="openlist-size">{{ node.isDir ? "" : formatSize(node.size) }}</span>
                <span class="openlist-time">{{ node.modified ? formatTime(Date.parse(node.modified)) : "" }}</span>
              </button>
            </template>
          </div>
        </div>

      </template>
    </div>

    <!-- 行右键菜单：文件可下载；可写目录还能重命名与删除 -->
    <RowMenu v-if="rowMenu" :x="rowMenu.x" :y="rowMenu.y" :items="rowMenuItems" @pick="onRowPick"
      @close="rowMenu = null" />

    <!-- 新建文件夹 / 重命名：一个输入框，回车提交 -->
    <BaseModal v-if="nameAsk" :title="nameAsk === 'mkdir' ? t('openlist.mkdirTitle') : t('openlist.renameTitle')"
      :width="420" below-titlebar :closable="false" @close="nameAsk = null">
      <label class="field-label" for="openlist-name-input">{{ t("openlist.name") }}</label>
      <input id="openlist-name-input" ref="nameInput" v-model="nameDraft" class="field-input" spellcheck="false"
        autocomplete="off" :placeholder="t('openlist.namePlaceholder')" :disabled="acting"
        @keydown.enter.prevent="submitName" @keydown.esc.prevent="nameAsk = null" />
      <p v-if="nameDraft.trim() && nameDraft.includes('/')" class="field-hint text-red">
        {{ t("openlist.nameInvalid") }}
      </p>
      <div class="modal-actions">
        <BaseButton :disabled="acting" @click="nameAsk = null">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="primary" :disabled="acting || !nameValid" :loading="acting" @click="submitName">
          {{ nameAsk === "mkdir" ? t("openlist.mkdirAction") : t("openlist.renameAction") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- 删除确认：变量名单独一行 -->
    <BaseModal v-if="removeNode" :title="t('openlist.removeTitle')" :width="420" below-titlebar :closable="false"
      @close="removeNode = null">
      <p class="modal-text">{{ removeNode.isDir ? t("openlist.removeDirHint") : t("openlist.removeFileHint") }}</p>
      <p class="modal-detail">{{ removeNode.name }}</p>
      <div class="modal-actions">
        <BaseButton :disabled="acting" @click="removeNode = null">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="danger" :disabled="acting" :loading="acting" @click="confirmRemove">
          {{ t("openlist.removeAction") }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- 获取文件：文件名 + 进度条；下载期间不给关，命令返回后自己消失 -->
    <BaseModal v-if="fetching" :title="t('openlist.fetchTitle')" :width="440" :closable="false">
      <div class="openlist-fetch">
        <p class="modal-text">{{ fetching }}</p>
        <div class="progress-track" role="progressbar" aria-valuemin="0" aria-valuemax="100"
          :aria-valuenow="fetchPercent">
          <div class="progress-fill" :class="{ 'is-roll': fetchRolling }"
            :style="fetchRolling ? undefined : { width: fetchPercent + '%' }" />
        </div>
        <p class="openlist-fetch-meta">{{ fetchText }}</p>
      </div>
    </BaseModal>
  </WindowFrame>
</template>

<style scoped>
/* 整页不滚：路径条固定，滚动交给目录列表 */
.openlist-page {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  gap: 14px;
  /* 与设置窗口右栏同一档留白；这里没有整页滚动条，左右都取 26 */
  padding: 22px 26px;
}

/* 空状态铺满整个内容区：EmptyState 自己居中虚线卡 */
.openlist-empty {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
}

/* 路径条：输入框铺满、刷新在右；返回上一级压在输入框右端内部 */
.openlist-bar {
  display: flex;
  flex: none;
  align-items: center;
  gap: 8px;
}

/* 给压右端的上级键做定位参照；输入框撑满外壳 */
.openlist-path-wrap {
  position: relative;
  display: flex;
  flex: 1 1 auto;
  min-width: 0;
}

/* 右侧给上级键让位：32px 图标键 + 4px 留白 */
.openlist-path {
  min-width: 0;
  padding-right: calc(var(--ctl-h) + 4px);
  font-family: var(--font-mono);
  font-size: 11.5px;
}

.openlist-up {
  position: absolute;
  top: 50%;
  right: 0;
  transform: translateY(-50%);
}

/* 读目录时刷新键转圈：与其它窗口的刷新键同一档 */
.openlist-refresh.is-spinning {
  animation: openlist-spin 0.8s linear infinite;
}

@keyframes openlist-spin {
  to {
    transform: rotate(360deg);
  }
}

/* 目录列表：表头固定，行区内滚；底色与圆角按面板一档 */
.openlist-list {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--bg-card);
}

.openlist-head,
.openlist-row {
  display: grid;
  grid-template-columns: 16px minmax(0, 1fr) 90px 150px;
  align-items: center;
  gap: 10px;
}

.openlist-head {
  flex: none;
  padding: 8px 14px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-side);
  color: var(--text-dim);
  font-size: 11.5px;
  /* 与行区同一条滚动条槽位：表头不滚，也要让出 9px 才能和行对齐，
     见 styles/scrollbar.css */
  overflow: hidden;
  scrollbar-gutter: stable;
}

.openlist-head > :nth-child(3),
.openlist-head > :nth-child(4),
.openlist-size,
.openlist-time {
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.openlist-rows {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  /* 槽位钉成常驻（WebKit 的 scrollbar-gutter 只对真溢出兑现），
     骨架与真内容来回切时行宽不跳，见 styles/scrollbar.css */
  overflow-y: scroll;
  scrollbar-gutter: stable;
}

/* 骨架行：列宽与真行一致，读取中列表不换形态 */
.openlist-row.is-skeleton,
.openlist-row.is-skeleton:hover {
  background: transparent;
  cursor: default;
}

.openlist-sk-icon {
  width: 16px;
  height: 16px;
  border-radius: 4px;
}

.openlist-sk-size {
  width: 60%;
  justify-self: end;
}

.openlist-sk-time {
  width: 70%;
  justify-self: end;
}

/* 加载 / 空目录：在行区里居中，不把表头挤走 */
.openlist-state {
  display: flex;
  flex: 1;
  align-items: center;
  justify-content: center;
}

.openlist-row {
  flex: none;
  width: 100%;
  padding: 8px 14px;
  border: 0;
  border-bottom: 1px solid var(--border);
  background: transparent;
  color: var(--text);
  font-family: inherit;
  font-size: var(--ctl-font);
  text-align: left;
  cursor: pointer;
}

.openlist-row:last-child {
  border-bottom: 0;
}

.openlist-row:hover:not(:disabled) {
  background: var(--bg-hover);
}

.openlist-row:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.openlist-icon {
  color: var(--text-dim);
}

.openlist-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.openlist-size,
.openlist-time {
  color: var(--text-dim);
  font-size: 11.5px;
}

/* 获取文件弹窗：文件名、进度条与一行数字，与其它弹窗的节奏一致 */
.openlist-fetch {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

/* 进度条与其它弹窗同一档：8px 高、胶囊、强调色渐变 */
.openlist-fetch .progress-track {
  height: 8px;
  border-radius: 999px;
  background: var(--bg-hover);
  overflow: hidden;
}

.openlist-fetch .progress-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent-grad);
  transition: width 0.3s;
}

.openlist-fetch-meta {
  margin: 0;
  font-size: 11.5px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

/* 来源下拉只放服务器名 / 邮箱，比标题栏默认的 280 窄一档，别挤占标题。
   宽度特例写在窗口自己的样式里，见 styles/titlebar.css 的约定 */
.head-select {
  max-width: 220px;
}
</style>
