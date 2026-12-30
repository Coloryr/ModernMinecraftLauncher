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
import { showError } from "../../lib/errorDialog";
import { onCloudUploadProgress } from "../../lib/api";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import SegmentedTabs from "../../components/ui/SegmentedTabs.vue";
import TabRail from "../../components/ui/TabRail.vue";
import VirtualList from "../../components/ui/VirtualList.vue";
import CloudTree from "./parts/CloudTree.vue";
import { buildTree, collectFileKeys, type FileNode } from "../../lib/fileTree";
import { useFileTree } from "../../composables/useFileTree";
import { useModalKeys } from "../../composables/useModalKeys";
import { usePageActive } from "../../lib/pageActive";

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
const config = ref<CloudConfigDto | null>(null);
const status = ref<CloudStatusDto | null>(null);
/** 当前实例是否已绑定这台服务器；已绑定的暂停实例才有可恢复的云端实例 */
const bound = ref(false);
const saves = ref<SaveItemDto[]>([]);
const pending = ref<{ kind: PendingKind; name: string; id?: string; remote?: string } | null>(null);
const bindOpen = ref(false);
const bindUuid = ref("");
const bindList = ref<CloudRemoteInstanceDto[]>([]);
const bindLoading = ref(false);
const expanded = ref("");
const backups = ref<CloudBackupDto[]>([]);
/** 备份备注：可选，填了就带着上传 */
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

/** 当前标签的标题与说明：与设置窗口的页头同一口径，取自左侧标签的文案 */
const pageHead = computed(() => railItems.value.find((item) => item.id === tab.value) ?? railItems.value[0]);

/** 是不是模组 / 资源包栏：这两栏的「上传选中」放在页头右上角 */
const isPackTab = computed(() => tab.value === "mods" || tab.value === "packs");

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

/** 全选 / 全不选当前栏，只动这一类的文件 */
function selectCategory(category: FileCategory, on: boolean) {
  const next = new Set(fileChecked.value);
  for (const file of filesIn(category)) {
    if (on) next.add(file.path);
    else next.delete(file.path);
  }
  fileChecked.value = next;
}

/** 模组 / 资源包栏当前展示的分类与说明 */
const activeCategory = computed<FileCategory>(() => (tab.value === "packs" ? "packs" : "mods"));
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

/** 一个文件是否算已同步：云端得先有配置，再看本地记录 */
const fileSynced = (path: string) =>
  !!hasCloudConfig.value && !!fileMap.value.get(path)?.synced;

/** 树里一个文件的体积文字，目录不给 */
const fileMeta = (key: string) => {
  const file = fileMap.value.get(key);
  return file && !file.dir ? formatSize(file.size) : "";
};

/** 树里一个文件的状态标记，已同步的才显示 */
const fileMark = (key: string) => {
  const file = fileMap.value.get(key);
  return file && !file.dir && fileSynced(key) ? t("cloud.fileSynced") : "";
};

/** 树里一个文件是否始终同步（身份文件），是的话勾选框置灰 */
const fileLocked = (key: string) => !!fileMap.value.get(key)?.locked;

/** 一个文件能不能勾选：身份文件与没有在线信息的模组 / 资源包都不能 */
const isSelectable = (path: string) => fileMap.value.get(path)?.selectable !== false;

/** 树里不能勾选的文件 */
const fileDisabled = (key: string) => !isSelectable(key);

/** 目录的状态标记：全同步「已同步」、部分同步「部分同步」，一个都没同步就不显示 */
const dirMark = (node: FileNode) => {
  const files = collectFileKeys(node.children);
  if (!files.length) return "";
  const synced = files.filter((path) => fileSynced(path)).length;
  if (synced === 0) return "";
  return synced === files.length ? t("cloud.fileSynced") : t("cloud.partialSynced");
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

/** 模组 / 资源包列表只显示文件名，不显示整条路径 */
function fileName(path: string) {
  return path.split("/").pop() || path;
}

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
/** 当前正在传的文件，网盘逐文件上传时用来看进度 */
const uploadName = ref("");

/** 阶段文案键 */
const stageLabel: Record<string, string> = {
  pack: "cloud.stagePack",
  upload: "cloud.stageUpload",
  finish: "cloud.stageFinish",
};

/** 已加载的叶子文件总数：显示「已选 n / 总数」并判断空清单 */
// 只算能勾选的文件：树里还挂着同步范围外的条目（只展示不给勾），不能算进总数
const fileTotal = computed(
  () => collectFileKeys(fileTree.value).filter((path) => isSelectable(path)).length,
);

/** 一行存档的同步状态：只在本地 / 只在云端 / 本地较新 / 已同步 */
type SaveState = "local" | "remote" | "dirty" | "synced";

/** 状态角标的文案键 */
const stateLabel: Record<SaveState, string> = {
  local: "cloud.stateLocal",
  remote: "cloud.stateRemote",
  dirty: "cloud.stateDirty",
  synced: "cloud.stateSynced",
};

/** 判断一行存档的同步状态
 *
 * - `local`: 本地副本，没有云端副本时为空
 * - `remote`: 云端副本，没有云端副本时为空
 *
 * # 返回值 见 `SaveState`。两边都有时比「最后游玩时间」与云端更新时间：云端那份生成之后本地又玩过，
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
    // 云端只有历史备份时存档内容是空的：这种记录不算云端有这份存档
    const content = remote && (remote.files > 0 || remote.size > 0) ? remote : undefined;
    // 有云端内容就以云端更新时间为准；只有备份或只有本地时退到上次游玩时间
    const updatedAt = content ? Date.parse(content.time) : (local?.lastPlayed ?? 0);
    const title = stripFormatting(local?.levelName || name);
    return {
      name,
      local,
      remote,
      content: !!content,
      state: stateOf(local, content),
      icon: remote?.icon || local?.icon || "",
      // 云端没有显示名时用目录名，目录名就是存档名
      title,
      // 目录名与显示名一致时不再重复显示
      dirOnly: title !== name,
      updated: updatedAt > 0 ? formatTime(updatedAt) : "",
    };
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
  emit("busy", true);
  try {
    await action();
  } catch (reason) {
    showError(tErr(reason));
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
      // 只有网盘有这个问题：MML 服务端本来就是一个压缩包，没有选项
      packed.value =
        props.kind === "mml" ? false : await commands.cloud.syncMode(props.uuid);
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
  // 读清单的过程会先把勾选清空再填回来，这两步之间不能落盘，
  // 否则空集合会跟真正的选择抢着写，落盘的可能是"一个都没勾"
  if (filesLoading.value) return;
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
  // 云端已经有、跟本地一样的文件直接算勾选：勾选状态与「已同步」保持一致，
  // 否则会看到一屏绿标却全是空勾选框
  const synced = configFiles.value
    .filter((file) => !file.dir && fileSynced(file.path) && exists.has(file.path) && isSelectable(file.path))
    .map((file) => file.path);
  const selected = new Set(
    saved
      ? saved.filter((path) => exists.has(path) && isSelectable(path))
      : configFiles.value
          .filter((file) => !file.dir && isSelectable(file.path) && !isDefaultOff(file.path))
          .map((file) => file.path),
  );
  for (const path of synced) selected.add(path);
  fileChecked.value = selected;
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
      // 先把这次的选择落盘：自动同步只认这份清单，没写过就什么都不推
      await commands.cloud.setChecked(props.uuid, [...fileChecked.value]);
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

/** 创建云端实例：只建实例并绑定，配置与存档各走各的按钮 */
/** 实例运行中不能做读写本机的云同步动作，按钮统一禁用并给同一条提示 */
const running = computed(() => status.value?.running ?? false);
const lockReason = computed(() => (running.value ? t("cloud.instanceRunningHint") : ""));

/** 新建云端实例：直接建，创建中的提示挂在按钮旁边，失败走错误弹窗 */
const creating = ref(false);

/** 网盘的上传方式：true 表示整份打成压缩包上传，false 表示逐文件 */
const packed = ref(false);
/** 分段控件的选中值，切换就写回实例清单，后端上传时按它选方式 */
const syncMode = computed({
  get: () => (packed.value ? "bundle" : "file"),
  set: (value: string) => {
    void applySyncMode(value === "bundle");
  },
});
const syncModeOptions = computed(() => [
  { value: "file", label: t("cloud.syncModeFile") },
  { value: "bundle", label: t("cloud.syncModeBundle") },
]);

/** 写回上传方式
 *
 * - `next`: true 整包上传，false 逐文件
 */
async function applySyncMode(next: boolean) {
  await run(async () => {
    await commands.cloud.setSyncMode(props.uuid, next);
    packed.value = next;
  });
}

async function createInstance() {
  if (creating.value) return;
  creating.value = true;
  try {
    await run(async () => {
      config.value = await commands.cloud.newInstance(props.uuid, props.serverId);
      status.value = await commands.cloud.status(props.uuid, snapshot());
      await syncConfigFiles();
      showToast(t("cloud.created"));
    });
  } finally {
    creating.value = false;
  }
}

/** 打开绑定弹窗，读取这台服务器上的云端实例列表 */
async function openBind() {
  bindOpen.value = true;
  bindList.value = [];
  bindUuid.value = "";
  bindLoading.value = true;
  try {
    bindList.value = await commands.add.cloudInstances(props.serverId);
    const first = bindList.value.find((item) => !item.downloaded);
    bindUuid.value = first?.uuid ?? "";
  } catch (reason) {
    showError(tErr(reason));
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

// BaseModal 不处理键盘：确认 / 绑定弹窗开着时 Esc 取消（正在跑任务时不动）。
// 页面被 KeepAlive 缓存时弹窗已被隐藏，不能再抢别的页面的 Esc
const pageActive = usePageActive();
useModalKeys((e) => {
  if (!pageActive.value) return;
  if (e.key !== "Escape" || busy.value) return;
  if (pending.value) {
    pending.value = null;
  } else if (bindOpen.value) {
    closeBind();
  }
});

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

/** 记住待确认的操作
 *
 * - `name`: 本地存档目录名
 * - `kind`: 操作类型
 * - `id`: 备份 id，只有备份相关操作用
 * - `remote`: 云端存档 uuid，本机没绑定过这份存档时要靠它定位
 */
function request(name: string, kind: PendingKind, id?: string, remote?: string) {
  pending.value = { kind, name, id, remote };
}

async function loadBackups(name: string, remote = "") {
  backups.value = await commands.cloud.listBackups(props.uuid, snapshot(), name, remote);
}

/** 下载与还原都会往本地存档目录写文件，列表的本地侧要重取，否则这一行还停在「仅云端」 */
async function reloadSaves() {
  saves.value = await commands.resource.listSaves(props.uuid);
}

async function toggleBackups(name: string, remote = "") {
  if (expanded.value === name) {
    expanded.value = "";
    backups.value = [];
    return;
  }
  expanded.value = name;
  backups.value = [];
  backupNote.value = "";
  // 云端还没有这份存档就没有备份可列，省掉一次必然失败的请求
  if (!remote) return;
  await run(async () => { await loadBackups(name, remote); });
}

async function uploadBackup(name: string, local: boolean, remote = "") {
  await run(async () => {
    const current = snapshot();
    // 备注可选：填了带着上传，空着就直接传
    const note = backupNote.value.trim();
    // 网盘没有服务端另存：本地有存档就打本地这份（一次上行），只存在云端时才复制云端那份。
    // MML 服务端另存是本地拷贝，更快，所以那边一律走服务端
    const packLocal = !remote || (local && props.kind !== "mml");
    if (packLocal) await commands.cloud.uploadLocalBackup(props.uuid, current, name, note);
    else await commands.cloud.uploadBackup(props.uuid, current, name, note);
    backupNote.value = "";
    showToast(t("cloud.backupUploaded"));
    status.value = await commands.cloud.status(props.uuid, current);
    await loadBackups(name, remote);
  });
}

/** 没有可覆盖的一侧时直接传，不弹确认框
 *
 * 本地没有这份存档就没东西会被删，云端没有就更谈不上覆盖云端。
 *
 * - `name`: 存档目录名
 * - `kind`: upload / download
 * - `remote`: 云端存档 uuid，本机没绑定过时靠它定位
 */
async function transferNow(name: string, kind: "upload" | "download", remote: string) {
  await run(async () => {
    const current = snapshot();
    const changed = await commands.cloud.transfer(props.uuid, current, name, kind, remote);
    showToast(t(changed ? "cloud.done" : "cloud.unchanged"));
    if (kind === "download") await reloadSaves();
    if (expanded.value === name) await loadBackups(name, remote);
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
      await refreshAfterDelete();
      // 云端实例已经没了，后面的状态刷新按旧连接再查一次毫无意义
      return;
    }
    const remote = action.remote ?? "";
    if (action.kind === "restore") {
      await commands.cloud.downloadBackup(props.uuid, current, action.name, action.id ?? "", remote);
      pending.value = null;
      showToast(t("cloud.backupRestored"));
      // 还原是往本地存档目录覆盖写，本地侧的时间与体积都要重取
      await reloadSaves();
      if (expanded.value === action.name) await loadBackups(action.name, remote);
    } else if (action.kind === "deleteBackup") {
      await commands.cloud.deleteBackup(props.uuid, current, action.name, action.id ?? "", remote);
      pending.value = null;
      showToast(t("cloud.backupDeleted"));
      if (expanded.value === action.name) await loadBackups(action.name, remote);
    } else {
      // 存档只走存档：实例配置有单独的按钮，不在这里顺带整包上传
      const changed = await commands.cloud.transfer(props.uuid, current, action.name, action.kind, remote);
      pending.value = null;
      showToast(t(changed ? "cloud.done" : "cloud.unchanged"));
      if (action.kind === "download") await reloadSaves();
      if (expanded.value === action.name) await loadBackups(action.name, remote);
    }
    status.value = await commands.cloud.status(props.uuid, current);
  });
}

/** 删掉云端实例后把界面拉回「创建 / 绑定」：连接参数、状态、存档与文件清单全部重取 */
async function refreshAfterDelete() {
  expanded.value = "";
  backups.value = [];
  fileChecked.value = new Set();
  configFiles.value = [];
  resetFiles([], false);
  bound.value = false;
  // 先清空状态，让界面立刻回到未连接的样子，再填新数据
  status.value = null;
  config.value = await commands.cloud.getConfig(props.uuid, props.serverId);
  status.value = await commands.cloud.status(props.uuid, snapshot());
  saves.value = await commands.resource.listSaves(props.uuid);
  await syncConfigFiles();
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
  unlistenProgress = await onCloudUploadProgress((stage, done, total, name) => {
    if (!uploading.value) return;
    uploadStage.value = stage;
    uploadDone.value = done;
    uploadTotal.value = total;
    uploadName.value = name;
  });
});
onBeforeUnmount(() => unlistenProgress?.());

watch(() => [props.uuid, props.serverId], reload, { immediate: true });
</script>

<template>
  <section class="cloud-panel flex min-h-0 flex-1">
    <TabRail v-model="tab" :items="railItems" />
    <div class="cloud-body flex flex-1 min-w-0 flex-col gap-3 overflow-y-auto">
      <header class="cloud-page-head">
        <div class="cloud-page-text">
          <h2 class="cloud-page-title">{{ pageHead.label }}</h2>
          <p class="cloud-page-sub">{{ pageHead.desc }}</p>
        </div>
        <!-- 模组 / 资源包页签也要有下载入口：以前只有「上传选中」，下载藏在实例页的文件树里 -->
        <div v-if="isPackTab && status?.enabled" class="flex shrink-0 items-center gap-2">
          <BaseButton size="sm" :disabled="busy || running || !hasCloudConfig"
            :aria-label="t('cloud.downloadConfig')"
            v-tip="running ? lockReason : hasCloudConfig ? '' : t('cloud.downloadConfigEmpty')"
            @click="downloadConfig">
            {{ t("cloud.downloadConfig") }}
          </BaseButton>
          <BaseButton size="sm" :disabled="busy || running || !checkedIn(activeCategory).length" v-tip="lockReason"
            @click="uploadSelected(checkedIn(activeCategory).map((file) => file.path))">
            {{ t("cloud.uploadSelected") }}
          </BaseButton>
        </div>
      </header>
      <Transition name="tab-swap" mode="out-in">
        <div v-if="tab === 'instance'" key="instance" class="cloud-pane flex min-h-0 flex-1 flex-col gap-4">
          <p v-if="!status" class="empty-tip cloud-loading">
            {{ t(loading ? "cloud.loadingStatus" : "cloud.connectHint") }}
            <span v-if="loading" class="cloud-loading-bar" aria-hidden="true" />
          </p>
          <template v-else>
            <div v-if="status.enabled || bound" class="cloud-status flex items-center justify-between gap-3">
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

            <div v-if="!status.enabled && !pausedBound" class="cloud-create cloud-card flex flex-col gap-2">
              <strong>{{ t("cloud.cloudInstance") }}</strong>
              <p class="field-hint">{{ t("cloud.bindHint") }}</p>
              <div class="cloud-actions flex flex-wrap gap-2">
                <BaseButton size="sm" :disabled="busy || running" :aria-label="t('cloud.createInstance')"
                  v-tip="lockReason" @click="createInstance">{{ t("cloud.createInstance") }}</BaseButton>
                <BaseButton size="sm" :disabled="busy || running" :aria-label="t('cloud.bindExisting')"
                  v-tip="lockReason" @click="openBind">{{ t("cloud.bindExisting") }}</BaseButton>
                <div v-if="creating" class="cloud-busy" role="status">
                  <p class="field-hint">{{ t("cloud.creating") }}</p>
                  <span class="cloud-loading-bar" aria-hidden="true" />
                </div>
              </div>
            </div>

            <div v-if="status.enabled" class="cloud-config flex min-h-0 flex-1 flex-col gap-2">
              <div class="cloud-group-head">
                <div class="flex min-w-0 shrink-0 items-center gap-2">
                  <h3 class="cloud-group-title whitespace-nowrap">{{ t("cloud.filesTitle") }}</h3>
                  <span class="cloud-group-count whitespace-nowrap">{{ t("cloud.filesSelected", { n: selectedTotal, total: fileTotal }) }}</span>
                </div>
                <div class="flex flex-wrap items-center justify-end gap-2">
                  <!-- 网盘逐文件上传一个文件一次请求，几千个文件要跑十几分钟：打包只传一次 -->
                  <SegmentedTabs v-if="kind !== 'mml'" v-model="syncMode" :options="syncModeOptions"
                    :disabled="busy || running" v-tip="t('cloud.syncModeHint')" />
                  <BaseButton size="sm" :disabled="busy" @click="selectAll(true)">
                    {{ t("cloud.selectAll") }}
                  </BaseButton>
                  <BaseButton size="sm" :disabled="busy" @click="selectAll(false)">
                    {{ t("cloud.selectNone") }}
                  </BaseButton>
                  <BaseButton size="sm" :disabled="busy || running || !fileChecked.size" v-tip="lockReason"
                    @click="uploadSelected(uploadPaths)">
                    {{ t("cloud.uploadSelected") }}
                  </BaseButton>
                  <BaseButton size="sm" :disabled="busy || running || !hasCloudConfig"
                    :aria-label="t('cloud.downloadConfig')"
                    v-tip="running ? lockReason : hasCloudConfig ? '' : t('cloud.downloadConfigEmpty')"
                    @click="downloadConfig">
                    {{ t("cloud.downloadConfig") }}
                  </BaseButton>
                  <!-- 刷新是纯图标，放最右边，跟标题栏的图标键同一套外观 -->
                  <BaseButton size="sm" variant="ghost" class="icon-btn-head" :disabled="busy"
                    v-tip="t('cloud.refresh')" :aria-label="t('cloud.refresh')" @click="refresh">
                    <GlyphIcon name="refresh" :size="15" />
                  </BaseButton>
                </div>
              </div>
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
                {{ t("cloud.loadingFiles") }}
                <span class="cloud-loading-bar" aria-hidden="true" />
              </p>
              <p v-else-if="!fileTotal" class="empty-tip">{{ t("cloud.filesEmpty") }}</p>
              <div v-else class="cloud-tree file-tree-box">
                <CloudTree :nodes="fileTree" :checked="fileChecked" :expanded="fileExpanded" :meta="fileMeta"
                  :mark="fileMark" :dir-mark="dirMark" :locked="fileLocked" :disabled="fileDisabled"
                  @toggle-file="toggleFile" @toggle-dir="toggleDirAndPrune" @toggle-expand="toggleExpand" />
              </div>
            </div>
          </template>
        </div>

        <div v-else-if="tab === 'mods' || tab === 'packs'" :key="tab" class="cloud-pane flex min-h-0 flex-1 flex-col gap-4">
          <p v-if="!status" class="empty-tip cloud-loading">
            {{ t(loading ? "cloud.loadingStatus" : "cloud.connectHint") }}
            <span v-if="loading" class="cloud-loading-bar" aria-hidden="true" />
          </p>
          <p v-else-if="!status.enabled" class="empty-tip">{{ t("cloud.notEnabled") }}</p>
          <div v-else class="flex min-h-0 flex-1 flex-col gap-2">
            <div class="cloud-group-head">
              <div class="flex min-w-0 flex-wrap items-center gap-2">
                <span class="cloud-group-count">
                  {{ t("cloud.filesSelected", { n: checkedIn(activeCategory).length, total: filesIn(activeCategory).length }) }}
                </span>
                <BaseButton size="sm" :disabled="busy" @click="selectCategory(activeCategory, true)">
                  {{ t("cloud.selectAll") }}
                </BaseButton>
                <BaseButton size="sm" :disabled="busy" @click="selectCategory(activeCategory, false)">
                  {{ t("cloud.selectNone") }}
                </BaseButton>
              </div>
            </div>
            <p class="field-hint">{{ t(fileHintKey) }}</p>
            <p v-if="!filesIn(activeCategory).length" class="empty-tip">{{ t("cloud.emptyCategory") }}</p>
            <VirtualList v-else :count="filesIn(activeCategory).length" :row-h="44" :row-gap="0"
              class="cloud-config-list">
              <template #default="{ start, end }">
                <label v-for="file in filesIn(activeCategory).slice(start, end)" :key="file.path"
                  class="cloud-config-row">
                <input type="checkbox" :checked="fileChecked.has(file.path)"
                  @change="toggleFile(file.path)" />
                <span class="cloud-config-main">
                  <span class="cloud-config-path" :title="file.path">{{ fileName(file.path) }}</span>
                  <span class="cloud-config-ids">{{ onlineLine(file) }}</span>
                </span>
                <span v-if="file.synced" class="file-synced">{{ t("cloud.fileUploaded") }}</span>
                <span class="cloud-config-size cloud-config-meta">{{ formatSize(file.size) }}</span>
                <span class="cloud-config-time cloud-config-meta">
                  {{ file.modified ? formatTime(Date.parse(file.modified)) : "" }}
                </span>
                </label>
              </template>
            </VirtualList>
          </div>
        </div>

        <div v-else key="worlds" class="cloud-pane flex flex-col gap-4">
          <div class="cloud-group-head">
            <h3 class="cloud-group-title">{{ t("cloud.worlds") }}</h3>
            <div class="flex flex-wrap items-center justify-end gap-2">
              <div v-if="busy" class="cloud-busy" role="status">
                <p class="field-hint">{{ t("cloud.working") }}</p>
                <span class="cloud-loading-bar" aria-hidden="true" />
              </div>
              <!-- 与「同步文件」那一行一致：刷新是右端的图标键 -->
              <BaseButton size="sm" variant="ghost" class="icon-btn-head" :disabled="busy || !status?.enabled"
                v-tip="t('cloud.refresh')" :aria-label="t('cloud.refresh')" @click="refresh">
                <GlyphIcon name="refresh" :size="15" />
              </BaseButton>
            </div>
          </div>
          <p v-if="!status" class="empty-tip cloud-loading">
              {{ t(loading ? "cloud.loadingStatus" : "cloud.connectHint") }}
              <span v-if="loading" class="cloud-loading-bar" aria-hidden="true" />
            </p>
          <p v-else-if="!status.enabled" class="empty-tip">{{ t("cloud.notEnabled") }}</p>
          <div v-else class="cloud-list flex flex-col gap-2.5">
            <p v-if="!rows.length" class="empty-tip">{{ t("cloud.empty") }}</p>
            <article v-for="row in rows" :key="row.name" class="cloud-world cloud-card [overflow-wrap:anywhere]">
              <div class="cloud-world-head">
                <div class="save-icon">
                  <img v-if="row.icon" :src="row.icon" alt="" />
                </div>
                <div class="cloud-world-main">
                  <div class="cloud-world-title">
                    <strong class="min-w-0 truncate">{{ row.title }}</strong>
                    <span class="state-chip" :class="'is-' + row.state">{{ t(stateLabel[row.state]) }}</span>
                    <!-- 目录名与显示名不同时才单独给，否则同一行写两遍 -->
                    <span v-if="row.dirOnly" class="cloud-dir truncate" :title="row.name">{{ row.name }}</span>
                    <span class="cloud-world-time">{{ t("cloud.lastUpdate") }} {{ row.updated || "—" }}</span>
                  </div>
                  <div class="cloud-world-foot">
                    <p class="cloud-world-sum">
                      <template v-if="row.content">
                        {{ row.remote?.files === 0
                          ? t("cloud.remoteSizeOnly", { size: formatSize(row.remote?.size ?? 0) })
                          : t("cloud.remoteSize", { size: formatSize(row.remote?.size ?? 0), files: row.remote?.files ?? 0 }) }}
                      </template>
                      <template v-else>{{ t("cloud.notUploaded") }}</template>
                      <!-- 备份数与存档内容分开算：只传过备份时也要显示 -->
                      <template v-if="row.remote?.backups">
                        · {{ t("cloud.backupCount", { backups: row.remote.backups }) }}
                      </template>
                    </p>
                    <!-- 只留这份存档当前能做的操作：只在本地就没有下载与删除云端 -->
                    <div class="cloud-actions">
                      <BaseButton v-if="row.local" size="sm" :disabled="busy || running" v-tip="lockReason"
                        @click="row.content
                          ? request(row.name, 'upload', undefined, row.remote?.uuid ?? '')
                          : transferNow(row.name, 'upload', '')">{{
                          t("cloud.upload") }}</BaseButton>
                      <BaseButton size="sm"
                        :class="{ 'is-open': expanded === row.name }" :disabled="busy" @click="toggleBackups(row.name, row.remote?.uuid ?? '')">
                        {{ t("cloud.showBackups") }}<template v-if="row.remote"> ({{ row.remote.backups }})</template>
                      </BaseButton>
                      <BaseButton v-if="row.content" size="sm" :disabled="busy || running" v-tip="lockReason"
                        @click="row.local
                          ? request(row.name, 'download', undefined, row.remote?.uuid ?? '')
                          : transferNow(row.name, 'download', row.remote?.uuid ?? '')">{{
                          t("cloud.download") }}</BaseButton>
                      <BaseButton v-if="row.remote" size="sm" variant="danger" :disabled="busy"
                        @click="request(row.name, 'delete', undefined, row.remote?.uuid ?? '')">{{ t("cloud.delete") }}</BaseButton>
                    </div>
                  </div>
                </div>
              </div>
              <!-- 备份列表：与上面两行同一条竖线，不再套第二层卡片 -->
              <div v-if="expanded === row.name" class="cloud-backups">
                <div class="cloud-backups-head">
                  <strong>{{ t("cloud.backupsTitle") }}</strong>
                  <span class="cloud-group-count">{{ t("cloud.backupCount", { backups: row.remote?.backups ?? 0 }) }}</span>
                  <!-- 备注可选：填了就带着上传，不填直接传，列表里只显示时间与体积 -->
                  <input v-model="backupNote" class="field-input cloud-backup-note" :disabled="busy" maxlength="80"
                    :aria-label="t('cloud.backupNote')" :placeholder="t('cloud.backupNotePlaceholder')" />
                  <!-- 云端没有内容时这份备份要从本地目录打包，游戏跑着就不让点 -->
                  <BaseButton size="sm" :disabled="busy || (running && !row.content)" v-tip="lockReason"
                    @click="uploadBackup(row.name, !!row.local, row.content ? row.remote?.uuid ?? '' : '')">
                    {{ t("cloud.backupUpload") }}
                  </BaseButton>
                </div>
                <p v-if="!backups.length" class="field-hint">{{ t("cloud.backupEmpty") }}</p>
                <div v-for="backup in backups" :key="backup.id" class="cloud-backup">
                  <div class="cloud-backup-info">
                    <strong>{{ formatTime(Date.parse(backup.time)) }}</strong>
                    <span class="text-meta text-dim">
                      {{ formatSize(backup.size) }}<template v-if="backup.note"> · {{ backup.note }}</template>
                    </span>
                  </div>
                  <BaseButton size="sm" :disabled="busy || running" v-tip="lockReason"
                    @click="request(row.name, 'restore', backup.id, row.remote?.uuid ?? '')">
                    {{ t("cloud.backupRestore") }}
                  </BaseButton>
                  <BaseButton size="sm" variant="danger" :disabled="busy"
                    @click="request(row.name, 'deleteBackup', backup.id, row.remote?.uuid ?? '')">
                    {{ t("cloud.backupDelete") }}
                  </BaseButton>
                </div>
              </div>
            </article>
          </div>
        </div>
      </Transition>

    </div>

    <BaseModal v-if="uploading" :title="t('cloud.uploading')" :closable="false">
      <p class="upload-stage">{{ t(stageLabel[uploadStage] || "cloud.stagePack") }}</p>
      <div class="upload-track">
        <div class="upload-fill" :class="{ 'is-roll': !uploadTotal }"
          :style="uploadTotal ? { width: Math.round((uploadDone / uploadTotal) * 100) + '%' } : undefined" />
      </div>
      <p v-if="uploadTotal" class="upload-count">{{ uploadDone }} / {{ uploadTotal }}</p>
      <!-- 网盘是逐文件上传，把当前文件写出来，不然几千个文件只看得到一条进度条 -->
      <p v-if="uploadName" class="upload-name" :title="uploadName">{{ uploadName }}</p>
      <div class="modal-actions">
        <div class="cloud-busy is-center">
          <BaseButton :disabled="cancelling" @click="cancelUpload">
            {{ t(cancelling ? "cloud.cancelling" : "actions.cancel") }}
          </BaseButton>
          <span v-if="cancelling" class="cloud-loading-bar" aria-hidden="true" />
        </div>
      </div>
    </BaseModal>

    <BaseModal v-if="bindOpen" :title="t('cloud.bindTitle')" :close-disabled="busy" @close="closeBind">
      <p class="modal-text">{{ t("cloud.bindText") }}</p>
      <div v-if="bindLoading" class="cloud-busy">
        <p class="field-hint">{{ t("cloud.bindLoading") }}</p>
        <span class="cloud-loading-bar" aria-hidden="true" />
      </div>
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
        <BaseButton variant="primary" :disabled="busy || !bindUuid" @click="bindExisting">{{ t("cloud.bindAction") }}</BaseButton>
      </div>
    </BaseModal>

    <BaseModal v-if="pending" :title="t('cloud.confirmTitle')" :close-disabled="busy" @close="pending = null">
      <p class="modal-text">{{ confirmText }}</p>
    <p v-if="pending?.name" class="modal-detail">{{ stripFormatting(pending.name) }}</p>
      <div class="modal-actions">
        <BaseButton :disabled="busy" @click="pending = null">{{ t("actions.cancel") }}</BaseButton>
        <div class="cloud-busy is-center">
          <BaseButton variant="primary" :disabled="busy" @click="execute">{{ t(busy ? "cloud.working" : "cloud.continue") }}</BaseButton>
          <span v-if="busy" class="cloud-loading-bar" aria-hidden="true" />
        </div>
      </div>
    </BaseModal>
  </section>
</template>

<style scoped>
/* 读取中的占位：整块居中，动画是一条来回滚动的进度条，不是转圈 */
.cloud-loading {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--text);
  font-size: 13px;
  text-align: center;
}

/* 行内忙碌提示：文案在上、滚动进度条在下；按钮与弹窗共用这一份 */
.cloud-busy {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
  min-width: 0;
}

.cloud-busy.is-center {
  align-items: center;
}

.cloud-busy > .field-hint {
  margin-top: 0;
}

/* 不定进度：一条色块来回滑动，表示"在跑，还算不出百分比" */
.cloud-loading-bar {
  width: 120px;
  height: 4px;
  overflow: hidden;
  border-radius: 999px;
  background: var(--bg-hover);
}

.cloud-loading-bar::after {
  content: "";
  display: block;
  width: 40%;
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
  animation: cloud-loading-roll 1.1s var(--ease-in-out) infinite;
}

@keyframes cloud-loading-roll {
  from {
    transform: translateX(-100%);
  }

  to {
    transform: translateX(300%);
  }
}

/* 卡片与已启用状态横幅共用同一档圆角与内边距，区别只在描边与底色 */
.cloud-card,
.cloud-status {
  /* 与设置窗口的 .row-card / styles/parts/page.css 的 .page-row 同一口径 */
  padding: 13px 16px;
  border-radius: 11px;
}

/* 卡片：与设置窗口的行卡片同一口径，背景图模式下只描边会变成一圈几乎看不见的淡框 */
.cloud-card {
  border: 1px solid var(--border);
  background: var(--bg-side);
}

/* 已启用状态横幅：底色换成强调浅底 */
.cloud-status {
  background: var(--accent-soft);
}

/* 背景图模式下不靠高斯模糊（面板在 tab-swap 过渡里，过渡期间模糊会失效），
   强调底掺一层实底，文字照样压得住背景图 */
html.has-bg .cloud-status {
  background: color-mix(in srgb, var(--accent-soft) 55%, var(--bg-side));
}

/* 页头：大标题与一行说明，口径同设置窗口的 .set-content-head */
.cloud-page-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  min-width: 0;
  padding-top: 22px;
  padding-bottom: 10px;
}

.cloud-page-text {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.cloud-page-title {
  margin: 0;
  font-size: 19px;
  font-weight: 800;
  line-height: 1.3;
}

.cloud-page-sub {
  margin: 0;
  color: var(--text-dim);
  font-size: 12px;
  line-height: 1.5;
}

/* 分组标题行：左侧强调色竖条 + 底部分隔线，右侧放这一组的操作 */
.cloud-group-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding-bottom: 9px;
  border-bottom: 1px solid var(--border);
}

.cloud-group-title {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0;
  font-size: 13.5px;
  font-weight: 700;
}

.cloud-group-title::before {
  content: "";
  width: 3px;
  height: 13px;
  flex-shrink: 0;
  border-radius: 2px;
  background: var(--accent);
}

.cloud-group-count {
  color: var(--text-dim);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
}

/* 存档行：左边图标，右边两行——标题与状态一行、概况与操作一行 */
.cloud-world {
  padding: 10px 12px;
}

.cloud-world-head {
  display: flex;
  /* 图标按整块内容居中：两行文字比 48px 图标矮时不会顶在上沿 */
  align-items: center;
  gap: 12px;
}

.cloud-world-main {
  display: flex;
  flex-direction: column;
  gap: 6px;
  flex: 1;
  min-width: 0;
}

.cloud-world-title {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

/* 更新时间贴右：与标题同一基线，不单独占一列 */
.cloud-world-time {
  margin-left: auto;
  flex-shrink: 0;
  color: var(--text-dim);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

/* 目录名只在和显示名不一样时出现，跟在状态角标后面 */
.cloud-dir {
  min-width: 0;
  color: var(--text-dim);
  font-size: 11.5px;
}

.cloud-world-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
}

/* 一行概况：云端体积、文件数、备份份数；没有云端副本时说明还没上传 */
.cloud-world-sum {
  margin: 0;
  min-width: 0;
  color: var(--text-dim);
  font-size: 11.5px;
  line-height: 1.5;
  font-variant-numeric: tabular-nums;
}

.cloud-world-foot .cloud-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
  /* 换行后也贴右缘，不跟着整行左对齐 */
  margin-left: auto;
}

/* 备份列表：与上面两行同一条竖线，只用分隔线分条，不再套第二层卡片 */
.cloud-backups {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-top: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--border);
}

.cloud-backups-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-bottom: 2px;
}

/* 备份备注输入框：可选，宽度收窄，左侧自动顶开 */
.cloud-backup-note {
  flex: 0 1 190px;
  min-width: 96px;
  margin-left: auto;
  height: var(--ctl-h);
}

.cloud-backups-head .ui-btn {
  flex-shrink: 0;
}

.cloud-backup {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 0;
}

.cloud-backup + .cloud-backup {
  border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
}

.cloud-backup-info {
  display: flex;
  align-items: baseline;
  gap: 8px;
  flex: 1;
  min-width: 0;
}

.cloud-backup-info strong {
  font-size: 12.5px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

/* 备份面板展开时按钮保持选中态 */
.cloud-world-foot .cloud-actions .ui-btn.is-open {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent);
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

/* 文件树：外框（描边 / 圆角 / 底色）走 .file-tree-box，滚动交给里面的虚拟列表 */
.cloud-tree {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  /* 行悬停底色与滚动内容不能越过圆角 */
  overflow: hidden;
}

/* 模组 / 资源包列表：占满剩余高度并自己滚，不铺底色、不画外框——
   行内容直接落在内容区的底色上；右内边距 17px 抵掉内容区留白，滚动条因此贴到窗口最右边 */
.cloud-config-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  margin-right: -17px;
  padding-right: 17px;
}

.cloud-config-row {
  display: flex;
  align-items: center;
  gap: 10px;
  height: 44px;
  padding: 0 8px;
  /* 整行是 label，点文字也会切换勾选 */
  cursor: pointer;
  /* 列表项走正文档（12.5），大小 / 时间两列再降回次要档 */
  font-size: 12.5px;
}

/* 行分隔线：行短，靠线而不是靠底色分层 */
.cloud-config-row + .cloud-config-row {
  border-top: 1px solid color-mix(in srgb, var(--border) 55%, transparent);
}

.cloud-config-row:hover {
  background: var(--bg-hover);
}

/* 右侧两列：定宽右对齐，数值按等宽对齐 */
.cloud-config-size,
.cloud-config-time {
  flex-shrink: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-align: right;
  font-size: 11.5px;
}

.cloud-config-size {
  width: 72px;
}

.cloud-config-time {
  width: 118px;
}

.cloud-config-main {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  gap: 2px;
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

/* 当前文件名：一行，超长省略，悬停看全路径 */
.upload-name {
  margin-top: 4px;
  overflow: hidden;
  color: var(--text-dim);
  font-size: 11.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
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
  /* 与设置窗口内容区同一档留白：左 26 / 右 17（给滚动条让位）/ 上 22 / 下 22。
     这里不能开 scrollbar-gutter：它会再压 9px，列表的滚动条就贴不到窗口右边 */
  padding: 0 17px 22px 26px;
  /* 贴右边的列表用负外边距撑到内容区边缘，这里裁掉横向溢出 */
  overflow-x: hidden;
}

</style>