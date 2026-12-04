<script setup lang="ts">
// 云同步窗口的内容区：当前服务器 + 当前实例的实例同步、存档镜像与备份。
// 连接参数由设置里的服务器条目提供，这里不再编辑地址与密钥。
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  commands,
  type CloudBackupDto,
  type CloudConfigDto,
  type CloudConfigFileDto,
  type CloudRemoteInstanceDto,
  type CloudStatusDto,
  type CloudWorldDto,
  type SaveItemDto,
} from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { formatSize, formatTime } from "../../lib/format";
import { stripFormatting } from "../../lib/formatting";
import { showToast } from "../../lib/toast";
import { onCloudUploadProgress } from "../../lib/api";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import TabRail from "../../components/ui/TabRail.vue";
import FileTree from "../../components/FileTree.vue";
import { buildTree, collectFileKeys, type FileNode } from "../../lib/fileTree";
import { useFileTree } from "../../composables/useFileTree";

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
  | "restore"
  | "deleteBackup"
  | "deleteInstance";

const busy = ref(false);
/** 正在读云端状态：换服务器时面板会重建，这段时间要给出提示而不是"还没有连接" */
const loading = ref(true);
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

type CloudTab = "instance" | "mods" | "packs" | "worlds";
/** 平铺列表按类过滤的两类文件；树里包含全部可同步文件 */
type FileCategory = "mods" | "packs";

/** 左侧标签：实例（含同步文件树）、模组、资源包、存档 */
const tab = ref<CloudTab>("instance");
const railItems = computed(() => [
  {
    id: "instance" as const,
    icon: "cloud" as const,
    label: t("cloud.tabInstance"),
    desc: t("cloud.tabInstanceDesc"),
  },
  {
    id: "mods" as const,
    icon: "package" as const,
    label: t("cloud.tabMods"),
    desc: t("cloud.tabModsDesc"),
  },
  {
    id: "packs" as const,
    icon: "palette" as const,
    label: t("cloud.tabPacks"),
    desc: t("cloud.tabPacksDesc"),
  },
  {
    id: "worlds" as const,
    icon: "archive" as const,
    label: t("cloud.tabWorlds"),
    desc: t("cloud.tabWorldsDesc"),
  },
]);

/** 文件归类：模组与资源包各占一档，其余都算配置文件 */
function categoryOf(path: string): FileCategory | "config" {
  // 首个目录是游戏目录名（当前是 .minecraft），别写死它
  const parts = path.split("/");
  if (parts[1] === "mods") return "mods";
  if (parts[1] === "resourcepacks") return "packs";
  return "config";
}

/** 页签里的文件：只列有在线信息的模组 / 资源包，本地独有的那些去实例页的树里勾 */
const filesIn = (category: FileCategory) =>
  configFiles.value.filter(
    (file) => !file.dir && categoryOf(file.path) === category && !!file.pid && !!file.fid,
  );

/** 平铺列表里已勾选的项：与实例页的树共用同一份勾选 */
const checkedIn = (category: FileCategory) =>
  filesIn(category).filter((file) => fileChecked.value.has(file.path));

const allCheckedOf = (category: FileCategory) => {
  const files = filesIn(category);
  return files.length > 0 && files.every((file) => fileChecked.value.has(file.path));
};

/** 全选 / 取消全选当前栏，只动这一类的文件 */
function toggleAll(category: FileCategory) {
  const on = !allCheckedOf(category);
  const next = new Set(fileChecked.value);
  for (const file of filesIn(category)) {
    if (on) next.add(file.path);
    else next.delete(file.path);
  }
  fileChecked.value = next;
}

/** 模组 / 资源包栏当前展示的分类与标题 */
const activeCategory = computed<FileCategory>(() => (tab.value === "packs" ? "packs" : "mods"));
const fileTitleKey = computed(() =>
  activeCategory.value === "packs" ? "cloud.packFiles" : "cloud.modFiles",
);
const fileHintKey = computed(() =>
  activeCategory.value === "packs" ? "cloud.packHint" : "cloud.modHint",
);

const {
  tree: fileTree,
  checked: fileChecked,
  expanded: fileExpanded,
  reset: resetFiles,
  toggleFile,
  toggleDir,
  toggleExpand,
} = useFileTree();

/** 路径到本地文件信息的映射，树与平铺列表都从这里取体积与同步状态 */
const fileMap = computed(() => new Map(configFiles.value.map((file) => [file.path, file])));

/** 树里一个文件的体积文字，目录不给 */
const fileMeta = (key: string) => {
  const file = fileMap.value.get(key);
  return file && !file.dir ? formatSize(file.size) : "";
};

/** 树里一个文件的状态标记，已同步的才显示 */
const fileMark = (key: string) => {
  const file = fileMap.value.get(key);
  return file && !file.dir && file.synced ? t("cloud.fileSynced") : "";
};

/** 树里一个文件是否始终同步（身份文件），是的话勾选框置灰 */
const fileLocked = (key: string) => !!fileMap.value.get(key)?.locked;

/** 一个文件能不能勾选：身份文件与没有在线信息的模组 / 资源包都不能 */
const isSelectable = (path: string) => fileMap.value.get(path)?.selectable !== false;

/** 树里不能勾选的文件 */
const fileDisabled = (key: string) => !isSelectable(key);

/** 目录里部分文件已同步时给个标记；全同步不显示，交给文件自己标 */
const dirMark = (node: FileNode) => {
  const files = collectFileKeys(node.children);
  if (!files.length) return "";
  const synced = files.filter((path) => fileMap.value.get(path)?.synced).length;
  return synced > 0 && synced < files.length ? t("cloud.partialSynced") : "";
};

/** 实例身份文件：始终上传，不占勾选 */
const lockedPaths = computed(() =>
  configFiles.value.filter((file) => file.locked).map((file) => file.path),
);

/** 这次会上传的路径：用户勾的 + 身份文件 */
const uploadPaths = computed(() => [...fileChecked.value, ...lockedPaths.value]);

/** 树的叶子文件 */
const treeKeys = computed(() => new Set(collectFileKeys(fileTree.value)));

/** 标题上的已选数量：只算用户勾的文件，身份文件是隐式上传，不计入 */
const selectedTotal = computed(
  () => [...fileChecked.value].filter((path) => treeKeys.value.has(path)).length,
);

/** 是不是模组 / 资源包，它们按在线信息同步 */
const isPackFile = (path: string) => categoryOf(path) !== "config";

/** 有在线信息的模组 / 资源包不进树：它们靠 modfileinfo.json 同步，不传文件 */
const hiddenFromTree = (path: string) => {
  const file = fileMap.value.get(path);
  return isPackFile(path) && !!file?.pid && !!file?.fid;
};

/** 模组 / 资源包那一行的来源与 id */
function onlineLine(file: CloudConfigFileDto) {
  const source = file.source === "modrinth"
    ? "Modrinth"
    : file.source === "curseforge"
      ? "CurseForge"
      : "";
  return [source, `PID ${file.pid}`, `FID ${file.fid}`].filter(Boolean).join(" · ");
}

/** 云端有没有可下载的配置：没有就锁住「下载配置」 */
const hasCloudConfig = computed(
  () => !!status.value?.enabled && status.value.instance.exists,
);

/** 正在上传：弹窗显示阶段与进度 */
const uploading = ref(false);
/** 正在读文件清单：上万文件时要给它一个动画，不能显示成"没有文件" */
const filesLoading = ref(false);
/** 正在取消：按钮置灰，等后端把请求收掉 */
const cancelling = ref(false);
/** 当前阶段：pack / upload / finish，空串表示还没开始 */
const uploadStage = ref("");
const uploadDone = ref(0);
const uploadTotal = ref(0);

/** 阶段文案键 */
const stageLabel: Record<string, string> = {
  pack: "cloud.stagePack",
  upload: "cloud.stageUpload",
  finish: "cloud.stageFinish",
};

/** 已加载的叶子文件总数：显示「已选 n / 总数」并判断空清单 */
const fileTotal = computed(() => collectFileKeys(fileTree.value).length);

/** 一行存档的同步状态：只在本地 / 只在云端 / 本地较新 / 已同步 */
type SaveState = "local" | "remote" | "dirty" | "synced";

/** 状态角标的文案键 */
const stateLabel: Record<SaveState, string> = {
  local: "cloud.stateLocal",
  remote: "cloud.stateRemote",
  dirty: "cloud.stateDirty",
  synced: "cloud.stateSynced",
};

/**
 * 判断一行存档的同步状态
 *
 * - `local`: 本地副本，没有云端副本时为空
 * - `remote`: 云端副本，没有云端副本时为空
 *
 * # 返回值
 *
 * 见 `SaveState`。两边都有时比「最后游玩时间」与云端更新时间：云端那份生成之后本地又玩过，
 * 就是本地有更新。云端在别处变新的情况要等云端版本号落进本地存档身份才分得出来。
 */
function stateOf(local?: SaveItemDto, remote?: CloudWorldDto): SaveState {
  if (local && !remote) return "local";
  if (!local && remote) return "remote";
  if (local && remote) {
    const played = local.lastPlayed;
    const synced = Date.parse(remote.time);
    // 一分钟容差：上传时 level.dat 的写入与云端落库本来就差几秒
    if (played > 0 && synced > 0 && played > synced + 60_000) return "dirty";
  }
  return "synced";
}

const rows = computed(() => {
  const names = new Set([...saves.value.map((save) => save.dir), ...(status.value?.worlds.map((world) => world.name) ?? [])]);
  return [...names].sort((a, b) => a.localeCompare(b)).map((name) => {
    const local = saves.value.find((save) => save.dir === name);
    const remote = status.value?.worlds.find((world) => world.name === name);
    return { name, local, remote, state: stateOf(local, remote) };
  });
});
/** 已绑定但处于暂停：给「恢复同步」入口，不再当作还没建过云端实例 */
const pausedBound = computed(
  () => props.kind === "mml" && !status.value?.enabled && bound.value,
);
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
  loading.value = true;
  try {
    await run(async () => {
      const snapshotConfig = await commands.cloud.getConfig(props.uuid, props.serverId);
      config.value = snapshotConfig;
      saves.value = await commands.resource.listSaves(props.uuid);
      // 暂停与「还没绑定过」都返回 enabled=false，只能靠本地绑定区分这两种状态
      bound.value = (await commands.cloud.boundServer(props.uuid)) === props.serverId;
      status.value = await commands.cloud.status(props.uuid, snapshotConfig);
      await syncConfigFiles();
    });
  } finally {
    loading.value = false;
  }
}

async function refresh() {
  await run(async () => {
    saves.value = await commands.resource.listSaves(props.uuid);
    status.value = await commands.cloud.status(props.uuid, snapshot());
    await syncConfigFiles();
    if (expanded.value) await loadBackups(expanded.value);
  });
}

/** 上次写进实例目录的勾选，用来跳过载入引起的重复写 */
let savedChecked = "";

/** 目录级勾选：级联之后把身份文件剔掉 */
function toggleDirAndPrune(node: FileNode, on: boolean) {
  toggleDir(node, on);
  pruneUnselectable();
}

/** 目录级勾选会把不能勾选的文件一起塞进来，勾完剔掉 */
function pruneUnselectable() {
  const next = new Set([...fileChecked.value].filter((path) => isSelectable(path)));
  if (next.size !== fileChecked.value.size) fileChecked.value = next;
}

/** 全选 / 全不选，覆盖树外的模组与资源包；身份文件不受影响 */
function selectAll(on: boolean) {
  fileChecked.value = on
    ? new Set(configFiles.value.map((file) => file.path).filter((path) => isSelectable(path)))
    : new Set();
}

/** 勾选集合比较用的字符串 */
function checkedKey(paths: Iterable<string>) {
  return [...paths].sort().join("\n");
}

/** 勾选一变就存回实例目录：换窗口、重开启动器都要还在 */
watch(fileChecked, (selected) => {
  if (!status.value?.enabled) return;
  const key = checkedKey(selected);
  if (key === savedChecked) return;
  savedChecked = key;
  void commands.cloud.setChecked(props.uuid, [...selected]).catch(() => {});
});

/** 默认不勾的目录：日志、崩溃报告与实例根的备份包，传上去没什么用 */
const DEFAULT_OFF = ["logs", "backup", "crash-reports"];

/** 这条路径是不是落在默认不勾的目录下 */
function isDefaultOff(path: string) {
  return path.split("/").some((part) => DEFAULT_OFF.includes(part));
}

/** 启用时加载文件清单，停用时清空 */
async function syncConfigFiles() {
  if (!status.value?.enabled) {
    configFiles.value = [];
    resetFiles([], false);
    return;
  }
  await loadConfigFiles();
}

/** 读取本地参与同步的文件，按目录搭成树，勾选沿用实例目录里的清单 */
async function loadConfigFiles() {
  filesLoading.value = true;
  try {
    await readConfigFiles();
  } finally {
    filesLoading.value = false;
  }
}

/** 真正读清单与搭树的那一段 */
async function readConfigFiles() {
  configFiles.value = await commands.cloud.configFiles(props.uuid);
  // 有在线信息的模组 / 资源包不进树：它们记在 modfileinfo.json 里，不传文件
  const tree = buildTree(
    configFiles.value
      .filter((file) => file.dir || !hiddenFromTree(file.path))
      .map((file) => (file.dir ? `${file.path}/` : file.path)),
  );
  resetFiles(tree, false);
  // 第一次用（还没有清单）默认全选，之后按用户存下的勾选还原；
  // 身份文件不参与勾选，日志与备份包默认不勾
  const saved = await commands.cloud.checked(props.uuid);
  const exists = new Set(configFiles.value.filter((file) => !file.dir).map((file) => file.path));
  const selected = saved
    ? saved.filter((path) => exists.has(path) && isSelectable(path))
    : configFiles.value
        .filter((file) => !file.dir && isSelectable(file.path) && !isDefaultOff(file.path))
        .map((file) => file.path);
  fileChecked.value = new Set(selected);
  savedChecked = checkedKey(selected);
  // 只展开根目录一层：实例根下有 .minecraft 与几个顶层文件，再往下由用户点
  fileExpanded.value = new Set(tree.filter((node) => node.isDir).map((node) => node.key));
}

/** 只上传传入的文件，云端多出来的内容不动 */
async function uploadSelected(paths: string[]) {
  if (!paths.length) return;
  uploading.value = true;
  uploadStage.value = "pack";
  uploadDone.value = 0;
  uploadTotal.value = 0;
  try {
    await run(async () => {
      const current = snapshot();
      const changed = await commands.cloud.uploadConfig(props.uuid, current, [...paths]);
      // 先把弹窗关掉：刷新清单要重读目录，上万文件时能拖好几秒
      uploading.value = false;
      showToast(t(changed ? "cloud.configUploaded" : "cloud.instanceUnchanged"));
      await loadConfigFiles();
      status.value = await commands.cloud.status(props.uuid, current);
    });
  } finally {
    uploading.value = false;
    uploadStage.value = "";
  }
}

/** 应用云端的整份配置；云端还没有配置时直接返回 */
async function downloadConfig() {
  if (!hasCloudConfig.value) return;
  await run(async () => {
    const current = snapshot();
    const changed = await commands.cloud.syncInstance(props.uuid, current, "download");
    showToast(t(changed ? "cloud.configDownloaded" : "cloud.instanceUnchanged"));
    saves.value = await commands.resource.listSaves(props.uuid);
    await loadConfigFiles();
    status.value = await commands.cloud.status(props.uuid, current);
  });
}

/** 暂停或恢复同步；OpenList 后端不区分开关，界面只给 MML 显示这组按钮 */
async function setEnabled(enabled: boolean) {
  await run(async () => {
    const current = snapshot();
    await commands.cloud.setEnabled(props.uuid, current, enabled);
    status.value = await commands.cloud.status(props.uuid, current);
    // 恢复后配置页才重新有清单可勾选，暂停时顺带清空
    await syncConfigFiles();
  });
}

/** 创建云端实例：先建实例并绑定，再上传配置与存档。 */
async function createInstance() {
  await run(async () => {
    config.value = await commands.cloud.newInstance(props.uuid, props.serverId);
    status.value = await commands.cloud.status(props.uuid, snapshot());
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
    config.value = await commands.cloud.bindInstance(props.uuid, props.serverId, remote);
    status.value = await commands.cloud.status(props.uuid, snapshot());
    await syncConfigFiles();
    closeBind();
    showToast(t("cloud.bound"));
  });
}

function request(name: string, kind: PendingKind, id?: string) {
  pending.value = { kind, name, id };
}

async function loadBackups(name: string) {
  backups.value = await commands.cloud.listBackups(props.uuid, snapshot(), name);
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
    await commands.cloud.uploadBackup(props.uuid, current, name, backupNote.value.trim());
    backupNote.value = "";
    showToast(t("cloud.backupUploaded"));
    await loadBackups(name);
    status.value = await commands.cloud.status(props.uuid, current);
  });
}

async function execute() {
  const action = pending.value;
  if (!action) return;
  await run(async () => {
    const current = snapshot();
    if (action.kind === "deleteInstance") {
      await commands.cloud.deleteInstance(props.uuid, current);
      pending.value = null;
      showToast(t("cloud.instanceDeleted"));
      // 云端实例没了：重取连接参数与状态，回到「创建 / 绑定」界面
      config.value = await commands.cloud.getConfig(props.uuid, props.serverId);
      bound.value = false;
      status.value = await commands.cloud.status(props.uuid, snapshot());
      saves.value = await commands.resource.listSaves(props.uuid);
      await syncConfigFiles();
    } else if (action.kind === "restore") {
      await commands.cloud.downloadBackup(props.uuid, current, action.name, action.id ?? "");
      pending.value = null;
      showToast(t("cloud.backupRestored"));
      if (expanded.value === action.name) await loadBackups(action.name);
    } else if (action.kind === "deleteBackup") {
      await commands.cloud.deleteBackup(props.uuid, current, action.name, action.id ?? "");
      pending.value = null;
      showToast(t("cloud.backupDeleted"));
      if (expanded.value === action.name) await loadBackups(action.name);
    } else {
      // 只有传存档才需要先同步实例配置；delete 后端不接受这个方向，直接删云端
      if (action.kind === "upload" || action.kind === "download") {
        await commands.cloud.syncInstance(props.uuid, current, action.kind);
      }
      const changed = await commands.cloud.transfer(props.uuid, current, action.name, action.kind);
      pending.value = null;
      showToast(t(changed ? "cloud.done" : "cloud.unchanged"));
      if (expanded.value === action.name) await loadBackups(action.name);
    }
    status.value = await commands.cloud.status(props.uuid, current);
  });
}

async function backupsFolder() {
  await run(async () => { await commands.cloud.openBackups(props.uuid); });
}

/** 取消这次上传：后端把在跑的请求全部取消，界面在 uploadSelected 的 finally 里收尾 */
async function cancelUpload() {
  cancelling.value = true;
  try {
    await commands.cloud.cancel();
  } catch {
    // 取消失败不影响界面收尾
  } finally {
    cancelling.value = false;
  }
}

/** 上传进度的监听，卸载时退订 */
let unlistenProgress: (() => void) | undefined;
onMounted(async () => {
  unlistenProgress = await onCloudUploadProgress((stage, done, total) => {
    if (!uploading.value) return;
    uploadStage.value = stage;
    uploadDone.value = done;
    uploadTotal.value = total;
  });
});
onBeforeUnmount(() => unlistenProgress?.());

watch(() => [props.uuid, props.serverId], reload, { immediate: true });
</script>

<template>
  <section class="cloud-panel flex min-h-0 flex-1">
    <TabRail v-model="tab" :items="railItems" />
    <div class="cloud-body flex flex-1 min-w-0 flex-col gap-3 overflow-y-auto">
      <Transition name="tab-swap" mode="out-in">
        <div v-if="tab === 'instance'" key="instance" class="cloud-pane flex min-h-0 flex-1 flex-col gap-3">
          <p v-if="!status" class="empty-tip cloud-loading">
            <span v-if="loading" class="ui-btn-spinner" aria-hidden="true" />
            {{ t(loading ? "cloud.loadingStatus" : "cloud.connectHint") }}
          </p>
          <template v-else>
            <div v-if="status.enabled || bound" class="cloud-status flex items-center justify-between gap-3 rounded-card bg-accent-soft p-3">
              <div>
                <strong>{{ t(status.enabled ? "cloud.enabled" : "cloud.paused") }}</strong>
                <p class="field-hint">{{ t("cloud.storage", {
                  used: formatSize(status.used), quota: formatSize(status.quota)
                  }) }}</p>
              </div>
              <div class="flex flex-wrap items-center gap-2">
                <BaseButton v-if="status.enabled && kind === 'mml'" size="sm" :disabled="busy" @click="setEnabled(false)">
                  {{ t("cloud.pause") }}
                </BaseButton>
                <BaseButton v-else-if="pausedBound" size="sm" :disabled="busy" @click="setEnabled(true)">
                  {{ t("cloud.resume") }}
                </BaseButton>
                <BaseButton v-if="status.enabled || pausedBound" size="sm" variant="danger" :disabled="busy"
                  @click="request('', 'deleteInstance')">
                  {{ t("cloud.deleteInstance") }}
                </BaseButton>
              </div>
            </div>

            <div v-if="!status.enabled && !pausedBound" class="cloud-create flex flex-col gap-2 rounded-card border border-border p-3">
              <strong>{{ t("cloud.cloudInstance") }}</strong>
              <p class="field-hint">{{ t("cloud.bindHint") }}</p>
              <div class="cloud-actions flex flex-wrap gap-2">
                <BaseButton size="sm" :disabled="busy" @click="createInstance">{{ t("cloud.createInstance") }}</BaseButton>
                <BaseButton size="sm" :disabled="busy" @click="openBind">{{ t("cloud.bindExisting") }}</BaseButton>
              </div>
            </div>

            <div v-if="status.enabled" class="cloud-config flex min-h-0 flex-1 flex-col gap-2 rounded-card border border-border p-3">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex min-w-0 items-center gap-2">
                  <strong>{{ t("cloud.filesTitle") }}</strong>
                  <span class="field-hint">{{ t("cloud.filesSelected", { n: selectedTotal, total: fileTotal }) }}</span>
                </div>
                <div class="flex flex-wrap gap-2">
                  <BaseButton size="sm" variant="ghost" :disabled="busy" @click="refresh">
                    {{ t("cloud.refresh") }}
                  </BaseButton>
                  <BaseButton size="sm" variant="ghost" :disabled="busy" @click="selectAll(true)">
                    {{ t("cloud.selectAll") }}
                  </BaseButton>
                  <BaseButton size="sm" variant="ghost" :disabled="busy" @click="selectAll(false)">
                    {{ t("cloud.selectNone") }}
                  </BaseButton>
                  <BaseButton size="sm" :disabled="busy || !fileChecked.size" @click="uploadSelected(uploadPaths)">
                    {{ t("cloud.uploadSelected", { count: fileChecked.size }) }}
                  </BaseButton>
                  <BaseButton size="sm" :disabled="busy || !hasCloudConfig" :aria-label="t('cloud.downloadConfig')"
                    v-tip="hasCloudConfig ? '' : t('cloud.downloadConfigEmpty')" @click="downloadConfig">
                    {{ t("cloud.downloadConfig") }}
                  </BaseButton>
                </div>
              </div>
              <p class="field-hint">{{ t("cloud.filesHint") }}</p>
              <p class="field-hint">
                {{ status.instance.exists
                  ? t("cloud.cloudConfigInfo", {
                    files: status.instance.files,
                    size: formatSize(status.instance.size),
                    time: formatTime(Date.parse(status.instance.time)),
                  })
                  : t("cloud.cloudConfigEmpty") }}
              </p>
              <p v-if="filesLoading" class="empty-tip cloud-loading">
                <span class="ui-btn-spinner" aria-hidden="true" />
                {{ t("cloud.loadingFiles") }}
              </p>
              <p v-else-if="!fileTotal" class="empty-tip">{{ t("cloud.filesEmpty") }}</p>
              <div v-else class="cloud-tree">
                <FileTree :nodes="fileTree" :checked="fileChecked" :expanded="fileExpanded" :meta="fileMeta"
                  :mark="fileMark" :dir-mark="dirMark" :locked="fileLocked" :disabled="fileDisabled"
                  @toggle-file="toggleFile" @toggle-dir="toggleDirAndPrune" @toggle-expand="toggleExpand" />
              </div>
            </div>
          </template>
        </div>

        <div v-else-if="tab === 'mods' || tab === 'packs'" :key="tab" class="cloud-pane flex min-h-0 flex-1 flex-col gap-3">
          <p v-if="!status" class="empty-tip cloud-loading">
            <span v-if="loading" class="ui-btn-spinner" aria-hidden="true" />
            {{ t(loading ? "cloud.loadingStatus" : "cloud.connectHint") }}
          </p>
          <p v-else-if="!status.enabled" class="empty-tip">{{ t("cloud.notEnabled") }}</p>
          <div v-else class="flex min-h-0 flex-1 flex-col gap-2">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <label class="flex items-center gap-2">
                <input type="checkbox" :checked="allCheckedOf(activeCategory)" @change="toggleAll(activeCategory)"
                  :aria-label="t('cloud.selectAll')" />
                <strong>{{ t(fileTitleKey) }}</strong>
              </label>
              <BaseButton size="sm" :disabled="busy || !checkedIn(activeCategory).length"
                @click="uploadSelected(checkedIn(activeCategory).map((file) => file.path))">
                {{ t("cloud.uploadSelected", { count: checkedIn(activeCategory).length }) }}
              </BaseButton>
            </div>
            <p class="field-hint">{{ t(fileHintKey) }}</p>
            <p v-if="!filesIn(activeCategory).length" class="empty-tip">{{ t("cloud.emptyCategory") }}</p>
            <div v-else class="cloud-config-list">
              <label v-for="file in filesIn(activeCategory)" :key="file.path" class="cloud-config-row">
                <input type="checkbox" :checked="fileChecked.has(file.path)"
                  @change="toggleFile(file.path)" />
                <span class="cloud-config-main">
                  <span class="cloud-config-path" :title="file.path">{{ file.path }}</span>
                  <span class="cloud-config-ids">{{ onlineLine(file) }}</span>
                </span>
                <span v-if="file.synced" class="file-synced">{{ t("cloud.fileUploaded") }}</span>
                <span class="cloud-config-meta">{{ formatSize(file.size) }}</span>
                <span class="cloud-config-meta">{{ file.modified ? formatTime(Date.parse(file.modified)) : "" }}</span>
              </label>
            </div>
          </div>
        </div>

        <div v-else key="worlds" class="cloud-pane flex flex-col gap-3">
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
          <p v-if="!status" class="empty-tip cloud-loading">
              <span v-if="loading" class="ui-btn-spinner" aria-hidden="true" />
              {{ t(loading ? "cloud.loadingStatus" : "cloud.connectHint") }}
            </p>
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
                  <div class="flex min-w-0 items-center gap-2">
                    <strong class="truncate">{{ stripFormatting(row.local?.levelName || row.name) }}</strong>
                    <span class="state-chip" :class="'is-' + row.state">{{ t(stateLabel[row.state]) }}</span>
                  </div>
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
        </div>
      </Transition>

      <p v-if="error" class="cloud-error text-ctl text-red" role="alert">{{ error }}</p>
    </div>

    <BaseModal v-if="uploading" :title="t('cloud.uploading')" :closable="false">
      <p class="upload-stage">{{ t(stageLabel[uploadStage] || "cloud.stagePack") }}</p>
      <div class="upload-track">
        <div class="upload-fill" :class="{ 'is-roll': !uploadTotal }"
          :style="uploadTotal ? { width: Math.round((uploadDone / uploadTotal) * 100) + '%' } : undefined" />
      </div>
      <p v-if="uploadTotal" class="upload-count">{{ uploadDone }} / {{ uploadTotal }}</p>
      <div class="modal-actions">
        <BaseButton :disabled="cancelling" @click="cancelUpload">
          {{ t(cancelling ? "cloud.cancelling" : "actions.cancel") }}
        </BaseButton>
      </div>
    </BaseModal>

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
/* 读取云端时的行内转圈：外观复用控制件的 .ui-btn-spinner，这里只管排版 */
.cloud-loading {
  display: flex;
  align-items: center;
  gap: 8px;
}

/* 卡片统一给表面底色：背景图模式下只描边会变成一圈几乎看不见的淡框 */
.cloud-create,
.cloud-instance,
.cloud-config,
.cloud-world {
  background: var(--bg-side);
}

/* 同步状态角标：四种状态共用一套外观，颜色只取主题里的状态色 */
.state-chip {
  flex-shrink: 0;
  padding: 2px 8px;
  border: 1px solid var(--border);
  border-radius: 999px;
  color: var(--text-dim);
  font-size: 10.5px;
  line-height: 1.4;
}

.state-chip.is-remote {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent);
}

.state-chip.is-dirty {
  border-color: color-mix(in srgb, var(--yellow) 45%, transparent);
  color: var(--yellow);
}

.state-chip.is-synced {
  border-color: color-mix(in srgb, var(--green) 45%, transparent);
  color: var(--green);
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

/* 文件树：占满卡片剩余高度并自己滚；勾选与展开都在组件里，这里只管外框 */
.cloud-tree {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 4px;
  border: 1px solid var(--border);
  border-radius: 10px;
}

/* 模组 / 资源包列表：占满剩余高度并自己滚，滚动条贴窗口右边（内容区右侧留白由内边距让出） */
.cloud-config-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-right: -16px;
  padding-right: 16px;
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

.cloud-config-main {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  gap: 1px;
}

.cloud-config-path {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 工程 id、文件 id 与下载源：比路径低一档，长了省略 */
.cloud-config-ids {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-dim);
  font-size: 10.5px;
}

.cloud-config-meta {
  flex-shrink: 0;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

/* 平铺列表里的「已同步」标记，与树里的那一格同款 */
.file-synced {
  flex-shrink: 0;
  padding: 0 6px;
  border: 1px solid color-mix(in srgb, var(--green) 45%, transparent);
  border-radius: 999px;
  color: var(--green);
  font-size: 10.5px;
}

/* 上传弹窗：阶段、进度、计数三段之间留白，底部按钮与其它弹窗对齐 */
.upload-stage {
  margin-bottom: 10px;
  color: var(--text);
  font-size: 12.5px;
}

.upload-count {
  margin-top: 8px;
  color: var(--text-dim);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
}

/* 上传进度条：总数未知时来回滚，知道总数就按百分比 */
.upload-track {
  height: 8px;
  overflow: hidden;
  border-radius: 999px;
  background: var(--bg-hover);
}

.upload-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
  transition: width 0.15s var(--ease-out);
}

.upload-fill.is-roll {
  width: 40%;
  animation: upload-roll 1.1s var(--ease-in-out) infinite;
}

@keyframes upload-roll {
  from {
    transform: translateX(-100%);
  }

  to {
    transform: translateX(300%);
  }
}

/* 页签切换：切出淡出，切入淡入并轻微上移 */
.tab-swap-enter-active {
  transition: opacity 0.15s var(--ease-out), transform 0.15s var(--ease-out);
}

.tab-swap-leave-active {
  transition: opacity 0.12s var(--ease-out);
}

.tab-swap-enter-from {
  opacity: 0;
  transform: translateY(4px);
}

.tab-swap-leave-to {
  opacity: 0;
}

.cloud-body {
  padding: 14px 16px 16px;
  /* 上一条负外边距会让列表比内容区宽 16px，这里裁掉横向溢出 */
  overflow-x: hidden;
}

.cloud-panel h4 {
  margin: 0;
  font-size: 13px;
}
</style>
