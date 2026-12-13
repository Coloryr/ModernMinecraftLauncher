<script setup lang="ts">
// 添加实例窗口（独立窗口）
// 四种模式：从头新建 / 导入压缩包 / 添加文件夹 / 在线实例
//
// 拆分：数据源与联动在 composables/（版本列表、加载器、文件树），
// 局部 UI 如模式切换、分组框、三个弹窗、浮动进度都在 parts/，四个模式表单在 modes/。
import { computed, nextTick, onActivated, onDeactivated, onMounted, onUnmounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import DropOverlay from "../../components/ui/DropOverlay.vue";
import IconTabs from "../../components/ui/IconTabs.vue";
import GroupCombo from "./parts/GroupCombo.vue";
import NameConflictModal from "./parts/NameConflictModal.vue";
import ContinueModal from "./parts/ContinueModal.vue";
import PackProgressModal from "./parts/PackProgressModal.vue";
import NewMode from "./modes/NewMode.vue";
import ArchiveMode from "./modes/ArchiveMode.vue";
import FolderMode from "./modes/FolderMode.vue";
import OnlineMode from "./modes/OnlineMode.vue";
import CloudMode from "./modes/CloudMode.vue";
import { useAddVersions } from "./composables/useAddVersions";
import { useLoaders, NO_VERSION_LOADERS } from "./composables/useLoaders";
import { useFileTree } from "../../composables/useFileTree";
import { useUnlisteners } from "../../composables/useUnlisteners";
import { useFileDrop } from "../../composables/useFileDrop";
import type { FileDropPayload } from "../../composables/useFileDrop";
import { buildTree, type FileNode } from "../../lib/fileTree";
import { askServerPackMods } from "../../lib/serverPackMods";
import {
  api,
  onCloseBlocked,
  onAddNameConflict,
  onAddPackProgress,
  answerNameConflict,
} from "../../lib/api";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";

import { setTaskbarProgress } from "../../lib/taskbarProgress";
import { progressPercent } from "../../lib/packProgress";
import { KEYS, emitChange, writeRaw } from "../../lib/storage";
import { usePageActive } from "../../lib/pageActive";
import { t, tErr } from "../../lib/i18n";
import { dropFromUrl, isTauri, multiWindow, openWindow, windowParams } from "../windowManager";
import type { WindowDropParam } from "../windowManager";
import { commands } from "../../lib/bindings";
import type { CloudRemoteInstanceDto, CloudServerDto, FolderInstanceDto, GroupDto, PackProgressDto, ServerPackProbeDto } from "../../lib/bindings";
import { ADD_MODES, type AddMode } from "./types";
import { isArchiveUrl, serverPackUrl } from "../../lib/onlineInstance";
import { isArchivePath } from "../../lib/archiveFile";

const emit = defineEmits<{
  /** 请求关闭本窗口 */
  (e: "close"): void;
}>();

// ================= 模式与通用字段 =================

/** 页签 ID：「下载整合包」是入口，不是一种添加模式 */
type AddTabId = AddMode | "modpack";

const cloudServers = ref<CloudServerDto[]>([]);
const cloudServerId = ref("");
const cloudInstances = ref<CloudRemoteInstanceDto[]>([]);
const cloudInstanceId = ref("");
const cloudLoading = ref(false);
const cloudError = ref("");

/**
 * 页签清单：四种模式 + 云同步 + 末尾的整合包下载入口
 *
 * 云同步页签常驻，不按"有没有配服务器"隐藏：没配时页内提示先去设置里添加（见 CloudMode），
 * 隐藏了用户就不知道能直接从云端下载实例。
 */
const ADD_TABS: Array<{ id: AddTabId; labelKey: string; icon: string }> = [
  ...ADD_MODES,
  { id: "cloud", labelKey: "add.modeCloud", icon: "server" },
  // 点它只开「下载整合包」窗口，所以永远不进入选中态
  { id: "modpack", labelKey: "add.downloadModpack", icon: "download" },
];

/** 拉云同步服务器；添加过服务器才露出云实例页签 */
async function loadCloudServers() {
  try {
    cloudServers.value = await commands.settings.cloudServers();
  } catch {
    cloudServers.value = [];
  }
  if (!cloudServerId.value && cloudServers.value.length) {
    cloudServerId.value = cloudServers.value[0].id;
  }
}

/** 拉当前服务器上的云端实例 */
async function loadCloudInstances() {
  if (!cloudServerId.value) {
    cloudInstances.value = [];
    cloudInstanceId.value = "";
    return;
  }
  cloudLoading.value = true;
  cloudError.value = "";
  try {
    cloudInstances.value = await api.addCloudInstances(cloudServerId.value);
    const current = cloudInstances.value.find((item) => item.uuid === cloudInstanceId.value);
    if (!current || current.downloaded) {
      const first = cloudInstances.value.find((item) => !item.downloaded);
      cloudInstanceId.value = first?.uuid ?? "";
      if (first && !nameEdited) newName.value = first.name;
    }
  } catch (e) {
    cloudInstances.value = [];
    cloudInstanceId.value = "";
    cloudError.value = tErr(e);
    showError(cloudError.value);
  } finally {
    cloudLoading.value = false;
  }
}

/** 选中云端实例：名字没手填过就用云端实例名 */
function selectCloudInstance(item: CloudRemoteInstanceDto) {
  if (item.downloaded) return;
  cloudInstanceId.value = item.uuid;
  if (!nameEdited) newName.value = item.name;
}

/**
 * 切换页签
 *
 * - `id`: 目标页签；`modpack` 不是模式，只跳窗口，不写回 `addMode`
 */
function onTabChange(id: AddTabId) {
  if (id === "modpack") {
    openWindow("add_modpack");
    return;
  }
  addMode.value = id;
  if (id === "cloud") {
    void loadCloudServers().then(loadCloudInstances);
  }
}

watch(cloudServerId, () => {
  if (addMode.value === "cloud") void loadCloudInstances();
});

const addMode = ref<AddMode>("new");
const newName = ref("");
const newVersion = ref("");
const addGroup = ref("");
const loaderPath = ref("");
const creating = ref(false);
const addError = ref("");

/** 校验失败的字段：底部提示 + 该字段红边、自动聚焦 */
type ErrorField = "" | "name" | "version" | "archive" | "folder" | "url";
const addErrorField = ref<ErrorField>("");

/** 关窗中：在途请求的结果一律丢弃（同时用于停止版本轮询） */
let leaving = false;
const isLeaving = () => leaving;

/** 创建按钮文案随模式变化 */
const BUTTON_KEYS: Record<AddMode, string> = {
  new: "add.btnNew",
  archive: "add.btnArchive",
  folder: "add.btnFolder",
  online: "add.btnOnline",
  cloud: "add.btnCloud",
};
const createLabel = computed(() => {
  if (creating.value) return t("add.creating");
  return t(BUTTON_KEYS[addMode.value]);
});

// ================= 数据源 =================

const {
  versions,
  versionTypes,
  packTypes,
  verTypes,
  verLoading,
  filteredVersions,
  fetchOptionLists,
  loadVersions,
  startPolling,
  refreshVersions,
} = useAddVersions(isLeaving);

const {
  loaders,
  loader,
  loaderVersion,
  loaderVersions,
  loaderLoading,
  loaderVerLoading,
  queryStep,
  queryTotal,
  refreshSupportLoaders,
  refreshLoaderVersions,
  dropPending,
  syncCloseGuard,
} = useLoaders(newVersion, isLeaving);

// ================= 分组 =================

const groups = ref<GroupDto[]>([]);
const groupOpen = ref(false);

// ================= 实例名（自动填写） =================

/** 用户手动改过名字后不再自动填写 */
let nameEdited = false;

/** 用户在名字输入框手动输入：非空则停止自动填写，清空则恢复 */
function onNameInput(e: Event) {
  const value = (e.target as HTMLInputElement).value;
  nameEdited = value.trim().length > 0;
  newName.value = value;
}

/**
 * 自动实例名：`游戏版本-加载器-加载器版本`，如 26.2-Fabric-0.19.3；
 * 原版只有游戏版本，自定义 / 未拉到加载器版本时省略对应段
 */
function autoName() {
  if (addMode.value !== "new" || nameEdited) return;
  const parts = [newVersion.value];
  if (newVersion.value && loader.value !== "normal") {
    parts.push(t(`add.loader.${loader.value}`));
    if (loaderVersion.value) parts.push(loaderVersion.value);
  }
  newName.value = parts.filter(Boolean).join("-");
}

// 版本 / 加载器 / 加载器版本变化时刷新自动名；切换加载器时会先无版本号，列表到达后补全
watch([newVersion, loader, loaderVersion], autoName);

// ================= 模式二：导入压缩包（路径框 + 内容树） =================

const addPackType = ref("curseforge");
const addArchivePath = ref("");
const archiveInput = ref<HTMLInputElement | null>(null);

const {
  tree: archiveTree,
  checked: archiveChecked,
  expanded: archiveExpanded,
  reset: resetArchive,
  setAll: setAllArchive,
  toggleFile: onArchiveToggleFile,
  toggleDir: onArchiveToggleDir,
  toggleExpand: onArchiveToggleExpand,
  unselectedKeys: archiveUnselected,
} = useFileTree();

/** 浏览器回退：选本地文件后按占位路径生成 mock 内容树 */
function onArchivePick(e: Event) {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  applyArchivePath(`${MOCK_PATH}\\Downloads\\${file.name}`);
}

/** 应用压缩包路径并生成内容树（默认全部选中、不展开目录） */
async function applyArchivePath(path: string) {
  addArchivePath.value = path;
  // 浏览器回退（无后端）：mock 内容树 + 按文件名识别
  if (!isTauri()) {
    resetArchive(buildTree(MOCK_ARCHIVE_FILES), true);
    detectMockPack(path);
    return;
  }
  // 读条目 + 识别类型都是磁盘活，期间给个滚动进度条并挡住模式切换
  archivePhase.value = "list";
  try {
    // 一次打开压缩包：条目、类型、名字、是不是服务器包都由后端一并给出，
    // 分成三次命令就要把 1GB 的包反复解析三遍
    let probe: Awaited<ReturnType<typeof commands.add.listArchive>>;
    try {
      probe = await commands.add.listArchive(path);
    } catch {
      if (isLeaving()) return;
      resetArchive();
      // 归到压缩包这一格：红框与红字都要贴在路径框上
      failField("archive", t("add.archiveReadFail"));
      return;
    }
    if (isLeaving()) return;
    if (probe.serverPack) {
      // 服务器包：交给服务器包导入，别当实例装
      showToast(t("serverPack.importing"));
      try {
        await commands.export.importServerPack(path);
      } catch (e) {
        showError(tErr(e));
      }
      return;
    }
    resetArchive(buildTree(probe.entries), true);
    // 类型与实例名由后端识别结果填，用户改过名字则不动
    addPackType.value = probe.packType;
    if (!nameEdited && probe.name) {
      newName.value = probe.name;
    }
  } finally {
    archivePhase.value = "idle";
  }
}

/** 浏览器回退的压缩包识别：mock 树里有 manifest.json 视为 CurseForge，名字取文件名 */
function detectMockPack(path: string) {
  if (!MOCK_ARCHIVE_FILES.includes("manifest.json")) return;
  addPackType.value = "curseforge";
  const stem = path.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, "") ?? "";
  if (!nameEdited && stem) {
    newName.value = stem;
  }
}

/** 选择压缩包：Tauri 用系统文件对话框，浏览器回退到文件输入 */
async function pickArchive() {
  if (isTauri()) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("add.archive"),
      multiple: false,
      filters: [{ name: "Modpack", extensions: ["zip", "mrpack"] }],
    });
    if (typeof picked === "string") applyArchivePath(picked);
    return;
  }
  archiveInput.value?.click();
}

/**
 * 压缩包扫描阶段：idle 空闲 / list 读条目 / detect 识别类型
 *
 * 两个阶段分开报：整合包条目多，读列表可能几秒；识别 manifest 又是另一件事
 */
const archivePhase = ref<"idle" | "list">("idle");
/** 扫描中：期间挡住模式切换与底部按钮 */
const archiveScanning = computed(() => archivePhase.value !== "idle");

// ================= 模式三：添加文件夹，路径框 + 实例列表 / 内容树，懒加载 =================

const addFolderPath = ref("");
const folderInput = ref<HTMLInputElement | null>(null);

/** 扫描出的可导入实例；空表示目录本身就是实例目录，走内容树那条路 */
const folderFound = ref<FolderInstanceDto[]>([]);
/** 已勾选要导入的实例路径 */
const folderPicked = ref<Set<string>>(new Set());
const folderScanning = ref(false);
/** 目录扫描代次：两次扫描重叠时只让最后一次收尾 */
let folderScanSeq = 0;
/** 扫描失败的原因：扫描命令报错时显示出来，别静默当成"没扫到" */
const folderScanError = ref("");
/** 待确认"是否允许读取"的目录（非空 = 确认框打开着） */
const scanAsk = ref("");
/** 导入前询问：源目录里有 assets / libraries，是否合并到启动器自己的目录 */
const folderDataAsk = ref<{ root: string; assets: boolean; libraries: boolean } | null>(null);
/** 用户对"复制资源与运行库"的选择；null = 还没问过 */
const copyFolderData = ref<boolean | null>(null);
/** 选中的源数据根；null = 这次没有需要处理的 assets / libraries */
const folderDataRoot = ref<string | null>(null);

/** 询问文案：按实际有的文件夹切换 */
const folderDataText = computed(() => {
  const ask = folderDataAsk.value;
  if (!ask) return "";
  if (ask.assets && ask.libraries) return t("add.folderDataBoth");
  return ask.assets ? t("add.folderDataAssets") : t("add.folderDataLibraries");
});

const {
  tree: folderTree,
  checked: folderChecked,
  expanded: folderExpanded,
  loading: folderLoading,
  reset: resetFolder,
  setAll: setAllFolder,
  toggleFile: onFolderToggleFile,
  toggleDir: onFolderToggleDir,
  toggleExpand: onFolderToggleExpand,
  setLoading: setFolderLoading,
} = useFileTree();

/** 浏览器回退：借 webkitRelativePath 拼出占位目录，内容树交给路径 watch 生成 */
function onFolderPick(e: Event) {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  const folder = file.webkitRelativePath.split("/")[0];
  addFolderPath.value = `${MOCK_PATH}\\.minecraft\\versions\\${folder}`;
}

/**
 * 选择文件夹：Tauri 用系统目录对话框
 *
 * 选完先弹确认框问"是否允许读取这个目录"，允许了才扫（见 confirmScan）。
 * 手动输入 / 粘贴路径不走这里，用路径框右边的「扫描目录」按钮自己触发。
 */
async function pickFolder() {
  if (isTauri()) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("add.folder"),
      directory: true,
      multiple: false,
    });
    if (typeof picked === "string") {
      addFolderPath.value = picked;
      scanAsk.value = picked;
    }
    return;
  }
  folderInput.value?.click();
}

/** 确认框里点了"允许"：真去扫 */
function confirmScan() {
  const path = scanAsk.value;
  scanAsk.value = "";
  if (path) void scanFolder();
}

/**
 * 扫描选中的目录，找出其中可导入的实例（默认全选）
 *
 * 没扫到实例说明这个目录**本身就是实例目录**，退回"整目录当一个实例"的内容树。
 */
async function scanFolder() {
  const path = addFolderPath.value.trim();
  if (!path) return;
  const seq = ++folderScanSeq;
  folderScanning.value = true;
  folderScanError.value = "";
  try {
    const found = await api.addScanFolder(path);
    // 扫描期间路径又被改了、或已有更新的一次扫描：这次结果作废
    if (seq !== folderScanSeq || addFolderPath.value.trim() !== path) return;
    folderFound.value = found;
    folderPicked.value = new Set(found.map((item) => item.path));
    if (!found.length) await loadFolderTree(path);
  } catch (e) {
    if (seq !== folderScanSeq || addFolderPath.value.trim() !== path) return;
    folderFound.value = [];
    folderPicked.value = new Set();
    // 扫描失败要说出来，别静默当成"没扫到"
    folderScanError.value = tErr(e);
  } finally {
    // 旧的一次扫描不能把新一次扫描的"扫描中"提前清掉
    if (seq === folderScanSeq) folderScanning.value = false;
  }
}

/**
 * 取上一级目录，兼容 Windows 与 POSIX 分隔符
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 上一级路径；已经是根时为空串
 */
function parentDir(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, "");
  const index = Math.max(trimmed.lastIndexOf("\\"), trimmed.lastIndexOf("/"));
  return index > 0 ? trimmed.slice(0, index) : "";
}

/**
 * 找出源目录里 assets / libraries 所在的根
 *
 * 选中的可能是整目录（.minecraft），也可能是 versions/<版本>；后者往上找两级。
 *
 * - `paths`: 本次要导入的实例目录
 *
 * # 返回值
 *
 * 找到时给出根目录与存在情况；都没有返回 null
 */
async function findFolderData(
  paths: string[],
): Promise<{ root: string; assets: boolean; libraries: boolean } | null> {
  const roots = new Set<string>();
  for (const path of paths) {
    let current = path;
    for (let depth = 0; depth < 3 && current; depth += 1) {
      roots.add(current);
      current = parentDir(current);
    }
  }
  for (const root of roots) {
    const entries = await commands.add.listDir(root).catch(() => []);
    const assets = entries.some((entry) => entry.isDir && entry.name === "assets");
    const libraries = entries.some((entry) => entry.isDir && entry.name === "libraries");
    if (assets || libraries) return { root, assets, libraries };
  }
  return null;
}

/**
 * 回答"是否复制资源与运行库"并继续导入
 *
 * - `copy`: true = 合并进启动器自己的 assets / libraries
 */
function resolveFolderData(copy: boolean) {
  const ask = folderDataAsk.value;
  if (!ask) return;
  folderDataRoot.value = ask.root;
  copyFolderData.value = copy;
  folderDataAsk.value = null;
  void create();
}

/** 勾选 / 取消某个扫到的实例 */
function toggleFoundInstance(path: string, on: boolean) {
  const next = new Set(folderPicked.value);
  if (on) next.add(path);
  else next.delete(path);
  folderPicked.value = next;
}

/** 全选 / 全不选扫到的实例 */
function setAllFoundInstances(on: boolean) {
  folderPicked.value = on ? new Set(folderFound.value.map((item) => item.path)) : new Set();
}

// ================= 拖拽导入：主窗口拖入的文件 / 文件夹转到这里 =================

/** 拖入的路径是否已经应用过：多窗口模式下 URL 上的参数会一直留着，只能消费一次 */
let dropApplied = false;

/** 按拖入路径进对应模式：压缩包交给 applyArchivePath，目录走文件夹模式并填好地址 */
async function applyDrop(drop: WindowDropParam) {
  if (drop.kind === "folder") {
    addMode.value = "folder";
    addFolderPath.value = drop.path;
    // 与 pickFolder 一致：先问"是否允许读取这个目录"，允许了才扫
    scanAsk.value = drop.path;
    return;
  }
  addMode.value = "archive";
  await applyArchivePath(drop.path);
}

/**
 * 消费"主窗口拖入的路径"，参数从哪读见 windowManager 的 targetDrop
 *
 * - 多窗口：参数挂在 URL 上，会一直留着，靠 `dropApplied` 只认一次；
 *   再拖一次会走 window_reopen_window 重载页面，组件重建、标志自然复位
 * - 单窗口：参数在 `windowParams` 里，读完立刻清掉，所以"再拖一次"能重新触发。
 */
async function consumeDrop() {
  if (!multiWindow.value) {
    const drop = windowParams.value.drop;
    if (!drop) return;
    windowParams.value = { ...windowParams.value, drop: null };
    await applyDrop(drop);
    return;
  }
  if (dropApplied) return;
  const drop = dropFromUrl();
  if (!drop) return;
  dropApplied = true;
  await applyDrop(drop);
}

// 单窗口模式下已经停在本页时不会再触发 onActivated，靠参数变化接住
watch(
  () => windowParams.value.drop,
  () => void consumeDrop(),
);

/**
 * 本窗口自己也接拖入：拖进来的整合包 / 文件夹直接进对应模式
 *
 * 与主窗口那条路共用 [`applyDrop`] —— 那边是"带着路径把本窗口开起来"，
 * 这边是"窗口已经开着，直接拖进来"，最后落到同一个模式切换上。
 */
async function onFilesDropped(payload: FileDropPayload) {
  // 正在创建 / 扫描 / 读压缩包：模式切换本身就禁用着（busy），
  // 这里也不能把在跑的流程丢在半路，archiveScanning 这类状态是共用的
  if (busy.value) {
    showError(t("add.dropBusy"));
    return;
  }
  // 本窗口只认文件（整合包 / 文件夹）：网页卡片那种文本是账户窗口的事
  const first = payload.paths[0];
  if (!first) return;
  if (payload.paths.length > 1) showToast(t("drop.onlyFirst"));
  // 压缩包按后缀直接进"导入压缩包"：探测要开一次包，1GB 的包要等好几秒，
  // 服务器包判断改由读条目那一步顺手做掉，见 applyArchivePath
  if (isArchivePath(first)) {
    await applyDrop({ path: first, kind: "archive" });
    return;
  }
  let probe: { kind: string; url: string };
  try {
    probe = await commands.windows.probeDrop(first);
  } catch (e) {
    showError(tErr(e));
    return;
  }
  if (probe.kind === "serverPack") {
    showToast(t("serverPack.importing"));
    try { await commands.export.importServerPack(first); } catch (e) { showError(tErr(e)); }
    return;
  }
  if (probe.kind !== "folder" && probe.kind !== "archive") {
    showError(t("drop.notModpack"));
    return;
  }
  await applyDrop({ path: first, kind: probe.kind });
}

const { fileDragOver } = useFileDrop(onFilesDropped, {
  // 只接文件拖入：拖文本进来不该亮遮罩，悬停阶段也只有类型清单可看
  accept: (payload) => payload.types.includes("Files"),
});

/** 文件夹模式扫到了实例：此时实例名由各自的目录名决定，「实例名称」那个输入框无意义 */
const folderScanned = computed(() => addMode.value === "folder" && folderFound.value.length > 0);

/**
 * 有在途的耗时操作：创建中 / 扫描目录中 / 读压缩包中
 *
 * 期间禁用模式切换与创建按钮：切换会把正在跑的流程丢在半路，
 * 创建则还没拿到扫描结果（比如剩下的实例），都不该点得动。
 */
const busy = computed(() => creating.value || folderScanning.value || archiveScanning.value);

/** 列出目录直接内容为树节点；目录标记 lazy，展开时再加载 */
async function listDirNodes(dirPath: string, rel: string): Promise<FileNode[]> {
  const entries = await commands.add.listDir(dirPath);
  return entries.map((en) => {
    const key = rel ? `${rel}/${en.name}` : en.name;
    const node: FileNode = { key, name: en.name, isDir: en.isDir, children: [] };
    if (en.isDir) node.lazy = true;
    return node;
  });
}

/** 加载文件夹根目录内容树（默认不展开、不勾选） */
async function loadFolderTree(rootPath: string) {
  try {
    const nodes = await listDirNodes(rootPath, "");
    if (isLeaving()) return;
    resetFolder(nodes);
  } catch {
    if (isLeaving()) return;
    resetFolder();
    // 同压缩包：读目录失败归到文件夹这一格
    failField("folder", t("add.folderReadFail"));
  }
}

/** 懒加载：展开目录时读取其子节点 */
async function onFolderLazyLoad(node: FileNode) {
  node.lazy = false;
  setFolderLoading(node.key, true);
  const dirPath = folderPathOf(node.key);
  try {
    node.children = await listDirNodes(dirPath, node.key);
  } catch {
    node.children = [];
    // 读失败恢复 lazy：下次展开再试一次，否则这个目录会一直是空的
    node.lazy = true;
  } finally {
    setFolderLoading(node.key, false);
  }
}

/** 相对 key → 完整路径 */
function folderPathOf(rel: string): string {
  const root = addFolderPath.value.replace(/[\\/]+$/, "");
  return `${root}\\${rel.replace(/\//g, "\\")}`;
}

// ================= 模式四：在线实例 =================

const addUrl = ref("");

/** 地址探测结果：填完地址自动读一次 server.json，把名字 / 版本 / 加载器显示出来 */
const onlineProbe = ref<ServerPackProbeDto | null>(null);
/** 正在读清单 */
const onlineProbing = ref(false);
/** 读清单失败的原因 */
const onlineProbeError = ref("");
/** 摘要对应的地址：创建前核对，免得拿上一次的清单去问可选模组 */
const onlineProbeUrl = ref("");
/** 防抖计时器：边打字边发请求既慢又吵 */
let onlineProbeTimer: ReturnType<typeof setTimeout> | undefined;
/** 探测代次：地址改过之后，旧请求的结果丢掉 */
let onlineProbeSeq = 0;

/** 作废当前摘要（换模式 / 清空地址 / 换成压缩包地址） */
function clearOnlineProbe() {
  onlineProbeSeq += 1;
  onlineProbing.value = false;
  onlineProbe.value = null;
  onlineProbeUrl.value = "";
  onlineProbeError.value = "";
}

/** 访问一次清单；空地址与压缩包地址不发请求 */
async function probeOnline() {
  const url = addUrl.value.trim();
  if (addMode.value !== "online" || !url || isArchiveUrl(url)) {
    clearOnlineProbe();
    return;
  }
  const seq = ++onlineProbeSeq;
  onlineProbing.value = true;
  onlineProbe.value = null;
  onlineProbeError.value = "";
  try {
    const info = await api.addProbeServerPack(url);
    if (seq !== onlineProbeSeq) return;
    onlineProbe.value = info;
    onlineProbeUrl.value = url;
    // 实例名没手填过就用清单里的名字，与压缩包识别同一套自动填写口径
    if (!nameEdited && info.name) newName.value = info.name;
  } catch (e) {
    if (seq !== onlineProbeSeq) return;
    onlineProbeError.value = tErr(e);
  } finally {
    if (seq === onlineProbeSeq) onlineProbing.value = false;
  }
}

/**
 * 首次导入前挑可选模组
 *
 * 探清单还没回来、或探的是旧地址时先补一次，保证对标的是当前地址。
 *
 * - `url`: 用户填的地址
 *
 * # 返回值
 *
 * 这次不下载的路径；用户取消返回 null
 */
async function pickOnlineOptionalMods(url: string): Promise<string[] | null> {
  if (!onlineProbe.value || onlineProbeUrl.value !== url) {
    onlineProbe.value = await api.addProbeServerPack(url);
    onlineProbeUrl.value = url;
  }
  const mods = onlineProbe.value.mods ?? [];
  return mods.length ? askServerPackMods(mods, true) : [];
}

// 停手 0.6 秒再发：否则每敲一个字母就是一次网络请求
watch(addUrl, () => {
  clearTimeout(onlineProbeTimer);
  onlineProbeTimer = setTimeout(() => void probeOnline(), 600);
});

// 切到在线实例就探一次；切走就作废，别把摘要留在别的模式里
watch(addMode, (mode) => {
  clearTimeout(onlineProbeTimer);
  if (mode !== "online") {
    clearOnlineProbe();
    return;
  }
  void probeOnline();
});

onUnmounted(() => clearTimeout(onlineProbeTimer));

// ================= mock 文件列表（仅浏览器预览用） =================

// 浏览器预览下没有真实路径，用占位前缀拼一个像 Windows 的路径给视图渲染
const MOCK_PATH = "C:\\Users\\User";

const MOCK_ARCHIVE_FILES = [
  "manifest.json",
  "modlist.html",
  "minecraft/",
  "minecraft/mods/",
  "minecraft/mods/jei-1.20.1-15.2.0.27.jar",
  "minecraft/mods/sodium-fabric-0.5.8.jar",
  "minecraft/config/",
  "minecraft/config/jei.toml",
  "overrides/",
];
// 预览用的示例路径：让人看出"结构长什么样"即可，是数据不是界面文案
const MOCK_FOLDER_FILES = [
  "options.txt",
  "servers.dat",
  "config/",
  "config/mouse-tweaks.json",
  "mods/",
  "mods/example-mod-1.0.0.jar",
  "resourcepacks/",
  "saves/",
  "saves/新存档/level.dat",
  "logs/",
];

// ================= 字段校验 =================

const nameInput = ref<HTMLInputElement | null>(null);

/** 记一条字段级错误：底部提示 + 该字段高亮（名称还会自动聚焦） */
function failField(field: Exclude<ErrorField, "">, msg: string) {
  addErrorField.value = field;
  addError.value = msg;
}

/** 字段内容变了就把它的错误清掉 */
function clearFieldError(field: Exclude<ErrorField, "">) {
  if (addErrorField.value !== field) return;
  addErrorField.value = "";
  addError.value = "";
}

watch(newName, () => clearFieldError("name"));
watch(newVersion, () => clearFieldError("version"));
watch(addArchivePath, () => clearFieldError("archive"));
/**
 * 路径一变就清掉上一次的扫描结果与内容树
 *
 * **不自动扫描**：选目录走"确认框 → 允许了再扫"，即 pickFolder → scanAsk → confirmScan；
 * 手输 / 粘贴路径用路径框右边的「扫描目录」按钮触发。扫描要读磁盘，不该在用户
 * 还在敲路径的时候就自己跑起来。
 */
watch(addFolderPath, (path) => {
  clearFieldError("folder");
  // 新路径还没扫：旧路径的内容树与实例列表都不能留着
  resetFolder();
  if (!isTauri() && path) resetFolder(buildTree(MOCK_FOLDER_FILES));
  folderFound.value = [];
  folderPicked.value = new Set();
  folderScanError.value = "";
  folderDataAsk.value = null;
  copyFolderData.value = null;
  folderDataRoot.value = null;
});
watch(addUrl, () => clearFieldError("url"));

// 名称错误：聚焦输入框；版本 / 路径的聚焦交给各模式组件自己处理
watch(addErrorField, async (field) => {
  if (field !== "name") return;
  await nextTick();
  nameInput.value?.focus();
});

// ================= 创建 =================

/**
 * 本页面是否在前台
 *
 * 单窗口模式下 App.vue 把窗口组件 KeepAlive 缓存，切走只是藏起来 —— 安装却在后台继续跑，
 * 异步回来时（装完 / 后端要重名答复）必须先问一句"这个上下文还在不在"：
 * 弹窗由 BaseModal 自己收起来，见 lib/pageActive.ts，而**关窗动作**得在这里挡住
 * —— 页面已切走时 `emit('close')` 会被 App.vue 当成"关掉当前窗口"，当前页是主页面，
 * 那就是退出启动器。
 */
const pageActive = usePageActive();

async function create() {
  // 防重复提交：按钮 disabled 之外，Enter / 连续点击也在这里挡住
  if (creating.value || nameConflict.value || askContinue.value || packProgress.value) return;

  // 文件夹模式扫到了实例时：每个实例用自己目录的名字，不用用户填实例名
  const scanned = folderScanned.value;
  const name = newName.value.trim();
  if (!scanned && !name) return failField("name", t("add.nameEmpty"));
  if (addMode.value === "new" && !newVersion.value) {
    return failField("version", t("add.versionEmpty"));
  }
  if (addMode.value === "archive" && !addArchivePath.value.trim()) {
    return failField("archive", t("add.archiveEmpty"));
  }
  if (addMode.value === "folder" && !addFolderPath.value.trim()) {
    return failField("folder", t("add.folderEmpty"));
  }
  if (scanned && !folderPicked.value.size) {
    return failField("folder", t("add.folderPickNone"));
  }
  if (addMode.value === "online" && !addUrl.value.trim()) {
    return failField("url", t("add.urlEmpty"));
  }
  // 在线实例只收服务器包清单；压缩包地址去「导入压缩包」里填
  if (addMode.value === "online" && isArchiveUrl(addUrl.value)) {
    return failField("url", t("add.urlArchiveNotAllowed"));
  }
  if (addMode.value === "cloud" && (!cloudServerId.value || !cloudInstanceId.value)) {
    showError(t("add.cloudPick"));
    return;
  }

  // 文件夹里带 assets / libraries：导入前问一次，是否合并到启动器自己的目录
  if (addMode.value === "folder" && copyFolderData.value === null) {
    const targets = scanned
      ? folderFound.value.filter((item) => folderPicked.value.has(item.path))
      : [{ path: addFolderPath.value.trim() }];
    const data = await findFolderData(targets.map((item) => item.path));
    if (data) {
      folderDataAsk.value = data;
      return;
    }
    copyFolderData.value = false;
  }

  // 在线实例：先让玩家挑这次要下载的可选模组，取消就什么都不建
  let onlineSkip: string[] = [];
  if (addMode.value === "online") {
    try {
      const skip = await pickOnlineOptionalMods(addUrl.value.trim());
      if (skip === null) return;
      onlineSkip = skip;
    } catch (e) {
      // 补探测失败（地址不通 / 清单坏了）归到地址这一格，与在线模式其它错误一致
      return failField("url", tErr(e));
    }
  }

  const group = addGroup.value;
  addError.value = "";
  addErrorField.value = "";
  // 先复位：上一条在线实例失败后留下的「下载」标题不能带到压缩包安装里
  packTitleKey.value = "add.installing";
  creating.value = true;
  try {
    let uuid: string;
    // 分组按 uuid 传给后端：手输的组名可能已有、也可能要现建一个
    const groupId = await api.resolveGroupId(group);
    // 询问"是否继续添加"时显示的名字：单个导入用实例名，批量用数量
    let doneName = name;
    if (addMode.value === "new") {
      uuid = await api.addCreateNew(
        name,
        newVersion.value,
        loader.value,
        loader.value === "custom" ? loaderPath.value || null : loaderVersion.value || null,
        groupId,
      );
    } else if (addMode.value === "archive") {
      // 这一档是把压缩包整包导进来，标题别说成"安装整合包"
      packTitleKey.value = "add.importingArchive";
      // 文件树未勾选的文件按压缩包内条目名排除（全选时传 null）
      const unselected = archiveUnselected();
      uuid = await api.addImportArchive(
        addArchivePath.value.trim(),
        addPackType.value,
        name,
        groupId,
        unselected.length ? unselected : null,
      );
    } else if (addMode.value === "folder") {
      const dataRoot = folderDataRoot.value;
      const copyData = copyFolderData.value === true;
      if (scanned) {
        // 逐个导入：每个扫到的实例各建一个，名字取它自己的目录名；
        // 共用数据只在第一个实例上合并一次，后面几个不再重复拷
        const targets = folderFound.value.filter((item) => folderPicked.value.has(item.path));
        uuid = "";
        for (let i = 0; i < targets.length; i += 1) {
          const item = targets[i];
          uuid = await api.addImportFolder(item.path, item.name, groupId, dataRoot, copyData && i === 0);
        }
        doneName = t("add.folderImported", { n: targets.length });
      } else {
        uuid = await api.addImportFolder(
          addFolderPath.value.trim(),
          name,
          groupId,
          dataRoot,
          copyData,
        );
      }
    } else if (addMode.value === "cloud") {
      packTitleKey.value = "add.downloadingCloud";
      uuid = await api.addCloudInstance(cloudServerId.value, cloudInstanceId.value, name, groupId);
    } else {
      // 在线实例：按服务器包清单（server.json）登记，压缩包地址已在上面拦掉
      const target = addUrl.value.trim();
      packTitleKey.value = "add.downloadingOnline";
      uuid = await api.addImportServerPack(serverPackUrl(target), name, groupId, onlineSkip);
    }
    if (isLeaving()) return;
    // 通知主窗口选中新实例，后端已发 instance-change 刷新列表，然后询问是否继续添加
    writeRaw(KEYS.addedInstance, uuid);
    emitChange(KEYS.addedInstance, uuid);
    addedName.value = doneName;
    askContinue.value = true;
  } catch (e) {
    packProgress.value = null;
    showError(t("add.createFail", { msg: tErr(e) }));
  } finally {
    creating.value = false;
  }
}

// ================= 整合包安装进度 =================

/** 安装进度，由 add-pack-progress 事件驱动；null 表示未在安装 */
const packProgress = ref<PackProgressDto | null>(null);

// 任务栏图标跟着同一条进度走：装完 packProgress 置空，进度条随之收掉。
// 百分比按「阶段 + 阶段内细项」算，只按阶段数会在整段解压里钉住不动
watch(
  packProgress,
  (p) => setTaskbarProgress(p ? (progressPercent(p) ?? "indeterminate") : null),
  { immediate: true },
);

/** 进度弹窗的标题键：导入在线实例是「下载在线实例」，其余是「安装整合包」 */
const packTitleKey = ref<"add.installing" | "add.importingArchive" | "add.downloadingOnline" | "add.downloadingCloud">(
  "add.installing",
);

// ================= 创建成功后的继续添加询问 =================

/** 刚创建成功的实例名（弹窗显示用） */
const addedName = ref("");
/** 创建成功后弹出「是否继续添加」询问 */
const askContinue = ref(false);

/** 继续添加：清空一次性表单，保留模式 / 版本列表等数据源，回到干净表单 */
function continueAdding() {
  askContinue.value = false;
  addError.value = "";
  addErrorField.value = "";
  newName.value = "";
  nameEdited = false;
  loaderPath.value = "";
  loaderVersion.value = "";
  addArchivePath.value = "";
  resetArchive();
  addFolderPath.value = "";
  resetFolder();
  folderFound.value = [];
  folderPicked.value = new Set();
  addUrl.value = "";
  cloudInstanceId.value = "";
}

/** 不继续：丢掉本窗口的查询状态，即加载器支持列表与加载器版本，并直接关窗 */
async function finishAdding() {
  askContinue.value = false;
  // 页面已经切走：没有"本窗口"可关，见 pageActive 的说明，本次添加到此为止即可
  if (!pageActive.value) return;
  leaving = true;
  // 查询在途时后端有关闭保护，CloseRequested 会被拒，先解除再关，否则窗关不掉
  dropPending();
  await api.setCloseGuard(false).catch(() => { });
  emit("close");
}

// ================= 实例重名确认 =================

/** 当前弹出的重名确认；kind = overwrite 覆盖 / rename 自动改名，null 表示没有 */
const nameConflict = ref<{ id: number; kind: string; name: string } | null>(null);

/** 答复后端创建流程；关闭弹窗视为拒绝，避免创建流程挂起 */
async function answerConflict(answer: boolean) {
  const cur = nameConflict.value;
  nameConflict.value = null;
  if (cur) {
    await answerNameConflict(cur.id, answer).catch(() => { });
  }
}

// ================= Esc：先收浮层，再关窗 =================

function onKeyDown(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  // 1) 分组下拉开着：先收下拉
  if (groupOpen.value) {
    groupOpen.value = false;
    return;
  }
  // 2) 有未决弹窗 / 正在创建：不关窗，否则会丢掉后端等着的答复或半个创建流程
  if (nameConflict.value || askContinue.value || packProgress.value || creating.value) return;
  // 3) 其余情况等同点标题栏的关闭按钮（查询在途时后端会拦下并提示）
  emit("close");
}

// ================= 初始化 =================

const { track } = useUnlisteners();

/** 挂上 Esc 监听；KeepAlive 缓存下切走不触发 onUnmounted，必须随启用 / 停用装卸 */
function bindKeys() {
  document.addEventListener("keydown", onKeyDown);
}

function unbindKeys() {
  document.removeEventListener("keydown", onKeyDown);
}

// 单窗口模式：切走卸掉键盘监听，切回再装上；onActivated 首次挂载也会跑，重复 add 同一函数无副作用。
//
// 这里刻意**不**动 `leaving`：切走只是"藏起来"，在途的重名确认 / 进度事件还得让用户能答上
// （回到本窗口时弹窗还在），置 leaving 会把它们吞掉、把安装流程卡住。
//
// 但**关闭保护必须松手**：那两个查询在后台继续跑，而守卫是按窗口 uuid 挂在后端上的。
// 用户在别的页面（比如下载整合包）关窗口时，不该因为这里还有个查询在跑就被拦下、
// 弹一句"正在获取数据"。回到本页时下面的 watch 会按当时状态重新判定。
//
// 模型也跟着页面的启停走，包括取消令牌 / 关闭保护 / 重名应答通道：
// 挂载时建、切走时释放，别让它常驻占内存，见 api.ensureWindowModel / dropWindowModel。
// **创建任务在途时不释放** —— 取消令牌就在模型里，丢了就没法取消，回到本页也会拿到一份空模型。
onActivated(() => {
  bindKeys();
  // 切回来时把模型补回来（切走时释放掉了），再按当时状态恢复守卫
  void api.ensureWindowModel("add").catch(() => { });
  syncCloseGuard();
  // 单窗口模式下"带着拖入路径跳回本页"走这里
  void consumeDrop();
});
onDeactivated(() => {
  unbindKeys();
  void api.setCloseGuard(false).catch(() => { });
  if (creating.value || packProgress.value) return;
  void api.dropWindowModel("add").catch(() => { });
});

onMounted(async () => {
  bindKeys();
  // 云同步服务器决定是否露出云实例页签；失败不影响其它模式
  await loadCloudServers();
  // 先把本页的模型准备好：创建 / 取消 / 关闭保护 / 重名确认都依赖它。
  // 多窗口模式下真实窗口由后端建窗时已经建好，这里是幂等的
  await api.ensureWindowModel("add").catch(() => { });
  // 关闭被拒绝（查询数据期间后端拒关）：弹提示说明原因
  track(onCloseBlocked(() => showError(t("add.closeBlocked"))));
  // 实例重名确认（后端创建流程暂停等待答复）
  track(
    onAddNameConflict((e) => {
      // 单窗口模式下两个页面都能收到这条事件：只处理本页发起的那一条
      if (e.owner !== "add") return;
      nameConflict.value = e;
      // 页面被切走时弹窗要等用户回来才看得见，而后端正停在这一步等答复
      // （安装看着像卡住了）—— 先在当前页面上提示一句，让人知道要回去确认
      if (!pageActive.value) showError(t("add.conflictAway"));
    }),
  );
  // 整合包安装进度，压缩包 / 网址 / 在线整合包安装共用
  track(
    onAddPackProgress((e) => {
      packProgress.value = e;
      if (e.state === "done") {
        setTimeout(() => {
          packProgress.value = null;
        }, 600);
      }
    }),
  );

  try {
    // 默认分组（空白名字）不进下拉：输入框留空即默认分组
    groups.value = (await api.getGroups()).filter((g) => g.name.trim());
  } catch {
    groups.value = [];
  }
  // 版本列表与下拉数据源各拉一次；核心尚未就绪时轮询等待（关窗即停）
  await Promise.all([loadVersions(), fetchOptionLists()]);
  if (!versions.value.length) startPolling();
  // 主窗口拖入的路径：多窗口模式下这次挂载就是为它来的（参数挂在 URL 上）
  await consumeDrop();
});

onUnmounted(() => {
  unbindKeys();
  // 直接点标题栏关窗、不走 finishAdding 时也要停止轮询、丢弃在途结果
  leaving = true;
  // 单窗口模式下这页只是被切走，任务栏图标还在，进度条不能跟着留下去
  setTaskbarProgress(null);
});
</script>

<template>
  <WindowFrame enter=":scope > *" :title="t('add.title')"
    :body-fill="addMode === 'archive' || addMode === 'folder' || addMode === 'cloud'" body-gutter
    @close="$emit('close')">
    <!-- 内容区：撑满窗口，底部按钮靠 margin-top:auto 钉在右下角 -->
    <div class="add-body flex min-h-full flex-1 flex-col">
      <IconTabs :model-value="addMode" :tabs="ADD_TABS" :disabled="busy" @update:model-value="onTabChange" />

      <!-- 实例名称 + 分组 -->
      <div class="add-card mb-3.5 rounded-panel border border-border bg-card px-[18px] py-4"
        :class="{ 'is-drop-open': groupOpen }">
        <div class="field-row-2">
          <div class="add-field">
            <label class="field-label" for="add-name">
              {{ t("add.name") }} <span v-if="!folderScanned" class="req">*</span>
            </label>
            <input id="add-name" ref="nameInput" :value="newName" class="field-input"
              :class="{ 'is-invalid': addErrorField === 'name' }"
              :placeholder="folderScanned ? t('add.folderNameHint') : t('add.namePlaceholder')"
              :disabled="folderScanned" spellcheck="false" autocomplete="off" @input="onNameInput"
              @keydown.enter="create" />
            <p v-if="addErrorField === 'name'" class="error-text" role="alert">{{ addError }}</p>
            <!-- 扫到实例时逐个导入，名字各自取目录名，这里填了也没用 -->
            <p v-if="folderScanned" class="field-hint">{{ t("add.folderNameHint") }}</p>
          </div>
          <div class="add-field">
            <label class="field-label" for="add-group">{{ t("add.group") }}</label>
            <GroupCombo v-model="addGroup" v-model:open="groupOpen" :groups="groups" />
          </div>
        </div>
      </div>

      <!-- 模式内容（各模式组件见 modes/ 目录）：卡片撑满窗口剩下的高度，创建按钮贴在卡片底部。
           中间这层负责吃掉剩余高度，文件树（压缩包 / 文件夹模式）才会跟着长到按钮边上 -->
      <div class="add-card add-card-content flex min-h-0 flex-1 flex-col rounded-panel border border-border bg-card px-[18px] py-4">
        <div class="add-mode-body flex min-h-0 flex-1 flex-col">
          <NewMode v-if="addMode === 'new'" :versions="filteredVersions" :versions-loaded="versions.length > 0"
            :ver-loading="verLoading" :ver-types="verTypes" :version-types="versionTypes" :new-version="newVersion"
            :loader="loader" :loaders="loaders" :loader-loading="loaderLoading" :query-step="queryStep"
            :query-total="queryTotal" :loader-version="loaderVersion" :loader-versions="loaderVersions"
            :loader-ver-loading="loaderVerLoading" :no-loader-version="NO_VERSION_LOADERS.includes(loader)"
            :loader-path="loaderPath" :invalid-version="addErrorField === 'version'"
            :error="addErrorField === 'version' ? addError : ''" @refresh-versions="refreshVersions"
            @refresh-loaders="refreshSupportLoaders" @refresh-loader-versions="refreshLoaderVersions"
            @update:ver-types="verTypes = $event" @update:new-version="newVersion = $event"
            @update:loader="loader = $event" @update:loader-version="loaderVersion = $event"
            @update:loader-path="loaderPath = $event" />
          <ArchiveMode v-else-if="addMode === 'archive'" :path="addArchivePath" :tree="archiveTree"
            :checked="archiveChecked" :expanded="archiveExpanded" :pack-types="packTypes" :pack-type="addPackType"
            :phase="archivePhase" :invalid="addErrorField === 'archive'"
            :error="addErrorField === 'archive' ? addError : ''" @update:path="addArchivePath = $event"
            @pick="pickArchive" @toggle-file="onArchiveToggleFile" @toggle-dir="onArchiveToggleDir"
            @toggle-expand="onArchiveToggleExpand" @set-all="setAllArchive" @update:pack-type="addPackType = $event" />
          <FolderMode v-else-if="addMode === 'folder'" :path="addFolderPath" :tree="folderTree" :checked="folderChecked"
            :expanded="folderExpanded" :loading="folderLoading" :found="folderFound" :picked="folderPicked"
            :scanning="folderScanning"
            :scan-error="folderScanError" :invalid="addErrorField === 'folder'"
            :error="addErrorField === 'folder' ? addError : ''" @update:path="addFolderPath = $event" @pick="pickFolder"
            @rescan="scanFolder" @toggle-instance="toggleFoundInstance" @set-all-instances="setAllFoundInstances"
            @toggle-file="onFolderToggleFile" @toggle-dir="onFolderToggleDir" @toggle-expand="onFolderToggleExpand"
            @lazy-load="onFolderLazyLoad" @set-all="setAllFolder" />
          <OnlineMode v-else-if="addMode === 'online'" :url="addUrl" :invalid="addErrorField === 'url'"
            :error="addErrorField === 'url' ? addError : ''" :probe="onlineProbe" :probing="onlineProbing"
            :probe-error="onlineProbeError" @update:url="addUrl = $event" />
          <CloudMode v-else :servers="cloudServers" :server-id="cloudServerId"
            :instances="cloudInstances" :instance-id="cloudInstanceId" :loading="cloudLoading"
            :error="cloudError" @update:server-id="cloudServerId = $event"
            @select="selectCloudInstance" />
        </div>
        <!-- 创建 / 下载：贴卡片底部。mt-auto 推开上面的内容，内容再长也不挤按钮 -->
        <div class="add-actions mt-auto flex shrink-0 items-center justify-end pt-4">
          <BaseButton variant="primary" :disabled="busy" @click="create">
            {{ createLabel }}
          </BaseButton>
        </div>
      </div>
    </div>

    <!-- 浏览器回退的文件 / 文件夹选择器（Tauri 下走系统对话框，不使用） -->
    <input ref="archiveInput" type="file" accept=".zip,.mrpack" class="hidden-input" @change="onArchivePick" />
    <input ref="folderInput" type="file" webkitdirectory class="hidden-input" @change="onFolderPick" />

    <!-- 实例重名确认：后端创建流程暂停等待答复，关闭视为拒绝 -->
    <NameConflictModal v-if="nameConflict" :kind="nameConflict.kind" :name="nameConflict.name"
      @answer="answerConflict" />

    <!-- 选完目录的二次确认：读目录 = 读磁盘，先问一句再扫 -->
    <BaseModal v-if="scanAsk" :title="t('add.folderAskTitle')" :closable="false" @close="scanAsk = ''">
      <p class="modal-text">{{ t("add.folderAskText") }}</p>
      <p class="modal-detail">{{ scanAsk }}</p>
      <div class="modal-actions">
        <BaseButton @click="scanAsk = ''">{{ t("actions.cancel") }}</BaseButton>
        <BaseButton variant="primary" @click="confirmScan">{{ t("add.folderAllow") }}</BaseButton>
      </div>
    </BaseModal>

    <!-- 导入文件夹前：源目录带 assets / libraries，问是否合并进启动器自己的目录 -->
    <BaseModal v-if="folderDataAsk" :title="t('add.folderDataTitle')" :closable="false"
      @close="folderDataAsk = null">
      <p class="modal-text break-all">{{ folderDataText }}</p>
      <div class="modal-actions">
        <BaseButton @click="resolveFolderData(false)">{{ t("add.folderDataSkip") }}</BaseButton>
        <BaseButton variant="primary" @click="resolveFolderData(true)">{{ t("add.folderDataCopy") }}</BaseButton>
      </div>
    </BaseModal>

    <!-- 创建成功：询问是否继续添加 -->
    <ContinueModal v-if="askContinue" :name="addedName" @continue="continueAdding" @finish="finishAdding" />

    <!-- 整合包安装进度 -->
    <PackProgressModal v-if="packProgress" :progress="packProgress" :title="t(packTitleKey)" />

    <!-- 加载器查询进度就地显示在各自字段下方，见 NewMode 里的 LoaderQueryProgress -->

    <!-- 拖入整合包 / 文件夹时的遮罩（本窗口只接文件，见 accept） -->
    <DropOverlay v-if="fileDragOver" :title="t('add.dropTitle')" />
  </WindowFrame>
</template>

<style scoped>
/* 分组下拉打开时把整张卡抬到下一张卡之上：毛玻璃模式下卡片带 backdrop-filter，
   自己就是一个层叠上下文，里面的下拉跳不出这张卡，会被后面的卡片盖住 */
.add-card.is-drop-open {
  position: relative;
  z-index: 2;
}

/* 卡片第一行的标签不吃上边距：卡片顶部留白要跟底部一样是 16px，
   否则「实例名称」看着比输入框离卡片下沿更远。
   模式组件是多根节点（fragment），拿不到本组件的 scope 属性，穿不进去，
   它们各自的第一行在各自组件里处理 */
.add-card > .field-row-2:first-child .field-label {
  margin-top: 0;
}
</style>





