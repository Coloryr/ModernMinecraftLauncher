<script setup lang="ts">
// 云同步窗口的内容区：当前服务器 + 当前实例的实例同步、存档镜像与备份。
// 连接参数由设置里的服务器条目提供，这里不再编辑地址与密钥。
import { computed, ref, watch } from "vue";
import {
  commands,
  type CloudBackupDto,
  type CloudConfigDto,
  type CloudConfigFileDto,
  type CloudRemoteInstanceDto,
  type CloudStatusDto,
  type SaveItemDto,
} from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { formatSize, formatTime } from "../../lib/format";
import { stripFormatting } from "../../lib/formatting";
import { showToast } from "../../lib/toast";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import TabRail from "../../components/ui/TabRail.vue";

const props = defineProps<{
  /** 当前实例 UUID */
  uuid: string;
  /** 当前云服务器 id */
  serverId: string;
  /** 当前云服务器类型：mml / openlist；OneDrive 目前不参与实例同步 */
  kind: string;
}>();
const emit = defineEmits<{
  /** 同步期间锁住窗口上的其它操作 */
  (event: "busy", value: boolean): void;
}>();

type PendingKind =
  | "upload"
  | "download"
  | "delete"
  | "instanceUpload"
  | "instanceDownload"
  | "restore"
  | "deleteBackup";

const busy = ref(false);
const error = ref("");
const config = ref<CloudConfigDto | null>(null);
const status = ref<CloudStatusDto | null>(null);
/** 当前实例是否已绑定这台服务器；已绑定的暂停实例才有可恢复的云端实例 */
const bound = ref(false);
const saves = ref<SaveItemDto[]>([]);
const pending = ref<{ kind: PendingKind; name: string; id?: string } | null>(null);
const bindOpen = ref(false);
const bindUuid = ref("");
const bindList = ref<CloudRemoteInstanceDto[]>([]);
const bindLoading = ref(false);
const expanded = ref("");
const backups = ref<CloudBackupDto[]>([]);
const backupNote = ref("");
const configFiles = ref<CloudConfigFileDto[]>([]);
const checkedPaths = ref<string[]>([]);

type CloudTab = "instance" | "config" | "worlds";

/** 左侧标签：实例状态 / 配置文件 / 存档 */
const tab = ref<CloudTab>("instance");
const railItems = computed(() => [
  {
    id: "instance" as const,
    icon: "cloud" as const,
    label: t("cloud.tabInstance"),
    desc: t("cloud.tabInstanceDesc"),
  },
  {
    id: "config" as const,
    icon: "document" as const,
    label: t("cloud.tabConfig"),
    desc: t("cloud.tabConfigDesc"),
  },
  {
    id: "worlds" as const,
    icon: "archive" as const,
    label: t("cloud.tabWorlds"),
    desc: t("cloud.tabWorldsDesc"),
  },
]);

/** 配置文件是否全选 */
const allChecked = computed(
  () => configFiles.value.length > 0 && checkedPaths.value.length === configFiles.value.length,
);

/** 全选 / 取消全选配置文件 */
function toggleAll() {
  checkedPaths.value = allChecked.value ? [] : configFiles.value.map((file) => file.path);
}

const rows = computed(() => {
  const names = new Set([...saves.value.map((save) => save.dir), ...(status.value?.worlds.map((world) => world.name) ?? [])]);
  return [...names].sort((a, b) => a.localeCompare(b)).map((name) => ({
    name,
    local: saves.value.find((save) => save.dir === name),
    remote: status.value?.worlds.find((world) => world.name === name),
  }));
});
/** 已绑定但处于暂停：给「恢复同步」入口，不再当作还没建过云端实例 */
const pausedBound = computed(
  () => props.kind === "mml" && !status.value?.enabled && bound.value,
);
const instanceText = computed(() => {
  const info = status.value?.instance;
  if (!info?.exists) return "";
  // 网盘同步只有整包、没有文件数：files 为 0 表示未知，不显示这一段
  return info.files === 0
    ? t("cloud.instanceInfoSize", {
        time: formatTime(Date.parse(info.time)),
        size: formatSize(info.size),
      })
    : t("cloud.instanceInfo", {
        time: formatTime(Date.parse(info.time)),
        size: formatSize(info.size),
        files: info.files,
      });
});
const confirmText = computed(() => {
  const action = pending.value;
  if (!action) return "";
  return t("cloud.confirm." + action.kind, { name: stripFormatting(action.name) });
});

function snapshot(): CloudConfigDto {
  if (!config.value) throw "err.cloudSettings";
  return { ...config.value };
}

async function run(action: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  emit("busy", true);
  try {
    await action();
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    busy.value = false;
    emit("busy", false);
  }
}

async function reload() {
  if (!props.uuid || !props.serverId) return;
  await run(async () => {
    const snapshotConfig = await commands.resource.cloudGetConfig(props.uuid, props.serverId);
    config.value = snapshotConfig;
    saves.value = await commands.resource.listSaves(props.uuid);
    // 暂停与「还没绑定过」都返回 enabled=false，只能靠本地绑定区分这两种状态
    bound.value = (await commands.resource.cloudBoundServer(props.uuid)) === props.serverId;
    status.value = await commands.resource.cloudStatus(props.uuid, snapshotConfig);
    await syncConfigFiles();
  });
}

async function refresh() {
  await run(async () => {
    saves.value = await commands.resource.listSaves(props.uuid);
    status.value = await commands.resource.cloudStatus(props.uuid, snapshot());
    await syncConfigFiles();
    if (expanded.value) await loadBackups(expanded.value);
  });
}

/** 启用时加载配置文件清单，停用时清空 */
async function syncConfigFiles() {
  if (!status.value?.enabled) {
    configFiles.value = [];
    checkedPaths.value = [];
    return;
  }
  await loadConfigFiles();
}

/** 读取本地参与同步的配置文件，默认全选 */
async function loadConfigFiles() {
  configFiles.value = await commands.resource.cloudConfigFiles(props.uuid);
  checkedPaths.value = configFiles.value.map((file) => file.path);
}

/** 勾选 / 取消一个文件 */
function togglePath(path: string) {
  checkedPaths.value = checkedPaths.value.includes(path)
    ? checkedPaths.value.filter((item) => item !== path)
    : [...checkedPaths.value, path];
}

/** 只上传勾选的配置文件，云端多出来的内容不动 */
async function uploadSelected() {
  if (!checkedPaths.value.length) return;
  await run(async () => {
    const current = snapshot();
    const changed = await commands.resource.cloudUploadConfig(props.uuid, current, [...checkedPaths.value]);
    showToast(t(changed ? "cloud.configUploaded" : "cloud.instanceUnchanged"));
    await loadConfigFiles();
    status.value = await commands.resource.cloudStatus(props.uuid, current);
  });
}

/** 应用云端的整份配置 */
async function downloadConfig() {
  await run(async () => {
    const current = snapshot();
    const changed = await commands.resource.cloudSyncInstance(props.uuid, current, "download");
    showToast(t(changed ? "cloud.configDownloaded" : "cloud.instanceUnchanged"));
    saves.value = await commands.resource.listSaves(props.uuid);
    await loadConfigFiles();
    status.value = await commands.resource.cloudStatus(props.uuid, current);
  });
}

/** 暂停或恢复同步；OpenList 后端不区分开关，界面只给 MML 显示这组按钮 */
async function setEnabled(enabled: boolean) {
  await run(async () => {
    const current = snapshot();
    await commands.resource.cloudSetEnabled(props.uuid, current, enabled);
    status.value = await commands.resource.cloudStatus(props.uuid, current);
    // 恢复后配置页才重新有清单可勾选，暂停时顺带清空
    await syncConfigFiles();
  });
}

/** 创建云端实例：先建实例并绑定，再上传配置与存档。 */
async function createInstance() {
  await run(async () => {
    config.value = await commands.resource.cloudNewInstance(props.uuid, props.serverId);
    status.value = await commands.resource.cloudStatus(props.uuid, snapshot());
    await syncConfigFiles();
    showToast(t("cloud.created"));
  });
}

/** 打开绑定弹窗，读取这台服务器上的云端实例列表 */
async function openBind() {
  bindOpen.value = true;
  bindList.value = [];
  bindUuid.value = "";
  bindLoading.value = true;
  error.value = "";
  try {
    bindList.value = await commands.add.cloudInstances(props.serverId);
    const first = bindList.value.find((item) => !item.downloaded);
    bindUuid.value = first?.uuid ?? "";
  } catch (reason) {
    error.value = tErr(reason);
  } finally {
    bindLoading.value = false;
  }
}

/** 关闭绑定弹窗并清掉列表 */
function closeBind() {
  bindOpen.value = false;
  bindList.value = [];
  bindUuid.value = "";
}

/** 绑定选中的云端实例。 */
async function bindExisting() {
  const remote = bindUuid.value.trim();
  if (!remote) return;
  // 已在本机绑定过的实例不能再绑一次
  if (bindList.value.find((item) => item.uuid === remote)?.downloaded) return;
  await run(async () => {
    config.value = await commands.resource.cloudBindInstance(props.uuid, props.serverId, remote);
    status.value = await commands.resource.cloudStatus(props.uuid, snapshot());
    await syncConfigFiles();
    closeBind();
    showToast(t("cloud.bound"));
  });
}

function requestInstance(direction: "upload" | "download") {
  pending.value = {
    kind: direction === "upload" ? "instanceUpload" : "instanceDownload",
    name: "",
  };
}

function request(name: string, kind: "upload" | "download" | "delete" | "restore" | "deleteBackup", id?: string) {
  pending.value = { kind, name, id };
}

async function loadBackups(name: string) {
  backups.value = await commands.resource.cloudListBackups(props.uuid, snapshot(), name);
}

async function toggleBackups(name: string) {
  if (expanded.value === name) {
    expanded.value = "";
    backups.value = [];
    return;
  }
  expanded.value = name;
  backups.value = [];
  backupNote.value = "";
  await run(async () => { await loadBackups(name); });
}

async function uploadBackup(name: string) {
  await run(async () => {
    const current = snapshot();
    await commands.resource.cloudUploadBackup(props.uuid, current, name, backupNote.value.trim());
    backupNote.value = "";
    showToast(t("cloud.backupUploaded"));
    await loadBackups(name);
    status.value = await commands.resource.cloudStatus(props.uuid, current);
  });
}

async function execute() {
  const action = pending.value;
  if (!action) return;
  await run(async () => {
    const current = snapshot();
    if (action.kind === "instanceUpload" || action.kind === "instanceDownload") {
      const direction = action.kind === "instanceUpload" ? "upload" : "download";
      const changed = await commands.resource.cloudSyncInstance(props.uuid, current, direction);
      pending.value = null;
      showToast(t(changed ? "cloud.instanceDone" : "cloud.instanceUnchanged"));
    } else if (action.kind === "restore") {
      await commands.resource.cloudDownloadBackup(props.uuid, current, action.name, action.id ?? "");
      pending.value = null;
      showToast(t("cloud.backupRestored"));
      if (expanded.value === action.name) await loadBackups(action.name);
    } else if (action.kind === "deleteBackup") {
      await commands.resource.cloudDeleteBackup(props.uuid, current, action.name, action.id ?? "");
      pending.value = null;
      showToast(t("cloud.backupDeleted"));
      if (expanded.value === action.name) await loadBackups(action.name);
    } else {
      // 只有传存档才需要先同步实例配置；delete 后端不接受这个方向，直接删云端
      if (action.kind === "upload" || action.kind === "download") {
        await commands.resource.cloudSyncInstance(props.uuid, current, action.kind);
      }
      const changed = await commands.resource.cloudTransfer(props.uuid, current, action.name, action.kind);
      pending.value = null;
      showToast(t(changed ? "cloud.done" : "cloud.unchanged"));
      if (expanded.value === action.name) await loadBackups(action.name);
    }
    status.value = await commands.resource.cloudStatus(props.uuid, current);
  });
}

async function backupsFolder() {
  await run(async () => { await commands.resource.cloudOpenBackups(props.uuid); });
}

watch(() => [props.uuid, props.serverId], reload, { immediate: true });
</script>

<template>
  <section class="cloud-panel flex min-h-0 flex-1">
    <TabRail v-model="tab" :items="railItems" />
    <div class="cloud-body flex flex-1 min-w-0 flex-col gap-3 overflow-y-auto">
      <template v-if="tab === 'instance'">
        <p v-if="!status" class="empty-tip">{{ t("cloud.connectHint") }}</p>
        <template v-else>
    <div class="cloud-status flex items-center justify-between gap-3 rounded-card bg-accent-soft p-3">
      <div>
        <strong>{{ t(status.enabled ? "cloud.enabled" : "cloud.paused") }}</strong>
        <p class="field-hint">{{ t("cloud.storage", {
          used: formatSize(status.used), quota: formatSize(status.quota)
          }) }}</p>
      </div>
      <BaseButton v-if="status.enabled && kind === 'mml'" size="sm" :disabled="busy" @click="setEnabled(false)">
        {{ t("cloud.pause") }}
      </BaseButton>
      <BaseButton v-else-if="pausedBound" size="sm" :disabled="busy" @click="setEnabled(true)">
        {{ t("cloud.resume") }}
      </BaseButton>
    </div>

    <div v-if="status && status.enabled" class="cloud-instance flex flex-col gap-2 rounded-card border border-border p-3">
      <div class="flex items-baseline justify-between gap-2">
        <strong>{{ t("cloud.instance") }}</strong>
        <span class="field-hint">{{ status.instance.exists ? instanceText : t("cloud.instanceMissing") }}</span>
      </div>
      <p class="field-hint">{{ t("cloud.instanceScope") }}</p>
      <p v-if="config" class="field-hint">{{ t("cloud.boundUuid", { uuid: config.remoteUuid }) }}</p>
      <div class="cloud-actions flex flex-wrap gap-2">
        <BaseButton size="sm" :disabled="busy" @click="requestInstance('upload')">{{ t("cloud.instanceUpload") }}
        </BaseButton>
        <BaseButton size="sm" :disabled="busy" @click="requestInstance('download')">{{ t("cloud.instanceDownload") }}
        </BaseButton>
      </div>
    </div>

          <div v-else-if="!pausedBound" class="cloud-create flex flex-col gap-2 rounded-card border border-border p-3">
            <strong>{{ t("cloud.cloudInstance") }}</strong>
            <p class="field-hint">{{ t("cloud.bindHint") }}</p>
            <div class="cloud-actions flex flex-wrap gap-2">
              <BaseButton size="sm" :disabled="busy" @click="createInstance">{{ t("cloud.createInstance") }}</BaseButton>
              <BaseButton size="sm" :disabled="busy" @click="openBind">{{ t("cloud.bindExisting") }}</BaseButton>
            </div>
          </div>
        </template>
      </template>

      <template v-else-if="tab === 'config'">
        <p v-if="!status" class="empty-tip">{{ t("cloud.connectHint") }}</p>
        <p v-else-if="!status.enabled" class="empty-tip">{{ t("cloud.notEnabled") }}</p>
    <div v-else class="cloud-config flex flex-col gap-2 rounded-card border border-border p-3">
      <div class="flex items-center justify-between gap-2">
        <label class="flex items-center gap-2">
          <input type="checkbox" :checked="allChecked" @change="toggleAll"
            :aria-label="t('cloud.selectAll')" />
          <strong>{{ t("cloud.configFiles") }}</strong>
        </label>
        <div class="flex flex-wrap gap-2">
          <BaseButton size="sm" :disabled="busy || !checkedPaths.length" @click="uploadSelected">
            {{ t("cloud.uploadSelected", { count: checkedPaths.length }) }}
          </BaseButton>
          <BaseButton size="sm" :disabled="busy" @click="downloadConfig">
            {{ t("cloud.downloadConfig") }}
          </BaseButton>
        </div>
      </div>
      <p class="field-hint">{{ t("cloud.configHint") }}</p>
      <p v-if="!configFiles.length" class="empty-tip">{{ t("cloud.configEmpty") }}</p>
      <div v-else class="cloud-config-list">
        <label v-for="file in configFiles" :key="file.path" class="cloud-config-row">
          <input type="checkbox" :checked="checkedPaths.includes(file.path)" @change="togglePath(file.path)" />
          <span class="cloud-config-path" :title="file.path">{{ file.path }}</span>
          <span class="cloud-config-meta">{{ formatSize(file.size) }}</span>
          <span class="cloud-config-meta">{{ file.modified ? formatTime(Date.parse(file.modified)) : "" }}</span>
        </label>
      </div>
    </div>
      </template>

      <template v-else>
    <div class="cloud-toolbar flex items-center justify-between gap-3">
      <h4>{{ t("cloud.worlds") }}</h4>
      <div class="flex flex-wrap items-center gap-2">
        <p v-if="busy" class="field-hint" role="status">{{ t("cloud.working") }}</p>
        <BaseButton size="sm" :disabled="busy || !status?.enabled" @click="backupsFolder">
          {{ t("cloud.backups") }}
        </BaseButton>
        <BaseButton size="sm" :disabled="busy || !status?.enabled" @click="refresh">
          {{ t("cloud.refresh") }}
        </BaseButton>
      </div>
    </div>
    <p v-if="!status" class="empty-tip">{{ t("cloud.connectHint") }}</p>
    <p v-else-if="!status.enabled" class="empty-tip">{{ t("cloud.notEnabled") }}</p>
    <div v-else class="cloud-list flex flex-col gap-2.5">
      <p v-if="!rows.length" class="empty-tip">{{ t("cloud.empty") }}</p>
      <article v-for="row in rows" :key="row.name"
        class="cloud-world flex flex-col gap-2 rounded-card border border-border p-3 [overflow-wrap:anywhere]">
        <div class="flex gap-3">
          <div class="save-icon">
            <img v-if="row.remote?.icon || row.local?.icon" :src="row.remote?.icon || row.local?.icon" alt="" />
          </div>
          <div class="flex min-w-0 flex-1 flex-col gap-1">
            <strong>{{ stripFormatting(row.local?.levelName || row.name) }}</strong>
            <span class="cloud-dir text-meta text-dim">{{ row.name }}</span>
            <p class="field-hint">{{ t(row.local ? "cloud.localPresent" : "cloud.localAbsent") }} ·
              {{ row.remote ? t("cloud.remoteTime", { time: formatTime(Date.parse(row.remote.time)) }) :
                t("cloud.remoteAbsent") }}
            </p>
            <p v-if="row.remote" class="field-hint">
              {{ row.remote.files === 0
                ? t("cloud.remoteSizeOnly", { size: formatSize(row.remote.size) })
                : t("cloud.remoteSize", { size: formatSize(row.remote.size), files: row.remote.files }) }}
            </p>
          </div>
        </div>
        <div class="cloud-actions flex flex-wrap gap-2">
          <BaseButton size="sm" :disabled="busy || !row.local" @click="request(row.name, 'upload')">{{
            t("cloud.upload") }}</BaseButton>
          <BaseButton size="sm" :disabled="busy || !row.remote" @click="request(row.name, 'download')">{{
            t("cloud.download") }}</BaseButton>
          <BaseButton size="sm" variant="danger" :disabled="busy || !row.remote"
            @click="request(row.name, 'delete')">{{ t("cloud.delete") }}</BaseButton>
          <BaseButton v-if="kind === 'mml' && row.remote" size="sm" variant="ghost" :disabled="busy"
            @click="toggleBackups(row.name)">
            {{ t("cloud.showBackups") }} ({{ row.remote.backups }})
          </BaseButton>
        </div>
        <div v-if="expanded === row.name" class="cloud-backups flex flex-col gap-2 rounded-card bg-accent-soft p-3">
          <div class="flex items-baseline justify-between gap-2">
            <strong>{{ t("cloud.backupsTitle") }}</strong>
            <span class="field-hint">{{ t("cloud.backupCount", { backups: row.remote?.backups ?? 0 }) }}</span>
          </div>
          <div class="cloud-backup-upload flex items-end gap-2">
            <label class="flex min-w-0 flex-1 flex-col gap-1" for="cloud-backup-note">
              <span class="field-label">{{ t("cloud.backupNote") }}</span>
              <input id="cloud-backup-note" v-model="backupNote" class="field-input" :disabled="busy" maxlength="80"
                :placeholder="t('cloud.backupNotePlaceholder')" />
            </label>
            <BaseButton size="sm" :disabled="busy || !row.local" @click="uploadBackup(row.name)">
              {{ t("cloud.backupUpload") }}
            </BaseButton>
          </div>
          <p v-if="!backups.length" class="field-hint">{{ t("cloud.backupEmpty") }}</p>
          <article v-for="backup in backups" :key="backup.id"
            class="cloud-backup flex items-center gap-3 rounded-card border border-border p-2">
            <div class="save-icon s-sm">
              <img v-if="backup.icon" :src="backup.icon" alt="" />
            </div>
            <div class="flex min-w-0 flex-1 flex-col gap-0.5">
              <strong class="block truncate">{{ formatTime(Date.parse(backup.time)) }}</strong>
              <span v-if="backup.note" class="block truncate text-meta text-dim">{{ backup.note }}</span>
              <span class="text-meta text-dim">
                {{ formatSize(backup.size) }} · {{ t("cloud.files", { files: backup.files }) }}
              </span>
            </div>
            <BaseButton size="sm" :disabled="busy" @click="request(row.name, 'restore', backup.id)">
              {{ t("cloud.backupRestore") }}
            </BaseButton>
            <BaseButton size="sm" variant="danger" :disabled="busy" @click="request(row.name, 'deleteBackup', backup.id)">
              {{ t("cloud.backupDelete") }}
            </BaseButton>
          </article>
        </div>
      </article>
    </div>

      </template>

      <p v-if="error" class="cloud-error text-ctl text-red" role="alert">{{ error }}</p>
    </div>

    <BaseModal v-if="bindOpen" :title="t('cloud.bindTitle')" :close-disabled="busy" @close="closeBind">
      <p class="modal-text">{{ t("cloud.bindText") }}</p>
      <p v-if="bindLoading" class="field-hint">{{ t("cloud.bindLoading") }}</p>
      <select v-else-if="bindList.length" v-model="bindUuid" class="field-select" :disabled="busy"
        :aria-label="t('cloud.bindTitle')">
        <option v-for="item in bindList" :key="item.uuid" :value="item.uuid" :disabled="item.downloaded">
          {{ item.downloaded
            ? `${item.name} · ${t("cloud.bindDownloaded", { local: item.localName })}`
            : item.name }}
        </option>
      </select>
      <p v-else class="field-hint">{{ t("cloud.bindEmpty") }}</p>
      <div class="modal-actions">
        <BaseButton :disabled="busy" @click="closeBind">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton :disabled="busy || !bindUuid" @click="bindExisting">{{ t("cloud.bindAction") }}</BaseButton>
      </div>
      <p v-if="error" class="cloud-error mt-3 text-ctl text-red" role="alert">{{ error }}</p>
    </BaseModal>

    <BaseModal v-if="pending" :title="t('cloud.confirmTitle')" :close-disabled="busy" @close="pending = null">
      <p>{{ confirmText }}</p>
      <div class="cloud-actions cloud-confirm flex flex-wrap gap-2 mt-5 justify-end">
        <BaseButton :disabled="busy" @click="pending = null">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton :disabled="busy" @click="execute">{{ t(busy ? "cloud.working" : "cloud.continue") }}</BaseButton>
      </div>
      <p v-if="error" class="cloud-error mt-3 text-ctl text-red" role="alert">{{ error }}</p>
    </BaseModal>
  </section>
</template>

<style scoped>
/* 卡片统一给表面底色：背景图模式下只描边会变成一圈几乎看不见的淡框 */
.cloud-create,
.cloud-instance,
.cloud-config,
.cloud-world {
  background: var(--bg-side);
}

.save-icon {
  width: 48px;
  height: 48px;
  flex-shrink: 0;
  display: grid;
  place-items: center;
  overflow: hidden;
  border-radius: 10px;
  background: var(--bg-hover);
}

.save-icon.s-sm {
  width: 36px;
  height: 36px;
  border-radius: 8px;
}

.save-icon img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

/* 配置文件清单：超长自己滚，路径单独省略，大小与时间右对齐 */
.cloud-config-list {
  max-height: 240px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.cloud-config-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 2px 4px;
  border-radius: 6px;
  font-size: 11.5px;
}

.cloud-config-row:hover {
  background: var(--bg-hover);
}

.cloud-config-path {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cloud-config-meta {
  flex-shrink: 0;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

.cloud-body {
  padding: 14px 16px 16px;
}

.cloud-panel h4 {
  margin: 0;
  font-size: 13px;
}
</style>
