
// 服务器实例生成窗口：左侧分页 + 右侧内容
//
// 分页：总体设定 / 模组 / 资源包 / 配置文件 / 开始生成。
// 配置文件不是文件树，而是"添加要同步的目录"，每个目录各自选同步方式：
// 压缩包同步是整目录打一个 zip，逐文件下载是目录里的文件一条一条列进清单。
//
// 目标实例按优先级取：openWindow 带入的参数 → server-instance-focus 事件 → 标题栏下拉。
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, onServerInstanceFocus, onServerInstanceProgress } from "../../lib/api";
import { t, tErr } from "../../lib/i18n";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";
import { useWindowRefresh } from "../../composables/useWindowRefresh";
import { useInstanceChange } from "../../composables/useInstanceChange";
import { targetUuid, windowParams } from "../windowManager";
import type {
  ExportEntryDto,
  InstanceInfoDto,
  ServerInstanceConfigDiffDto,
  ServerInstanceIdDto,
  ServerInstanceMetaDto,
  ServerInstanceOptionsDto,
  ServerInstanceProgressDto,
  ServerInstanceResultDto,
  ServerInstanceSnapshotDto,
} from "../../lib/bindings";

/** 同步方式下拉里"跟着上级走"的占位值：选中它就删掉自己的条目 */
export const CONFIG_MODE_INHERIT = "inherit";

/** 单个文件的处理方式：跟随目录同步 / 不进包 / 下次同步删掉 */
export type ConfigFileAction = "sync" | "skip" | "delete";

/** 一条一次更新：添加或删除客户端上的文件 */
export interface OnceEntry {
  /** 相对游戏目录的路径；删除时是客户端上的目标位置 */
  path: string;
  /** 动作：下发文件 / 删除客户端文件 */
  action: "add" | "delete";
  /** 添加时的内容来源：取实例里的文件、本机文件，或直接写文字 */
  mode: "file" | "local" | "content";
  /** 本机文件绝对路径；只在本机文件模式使用 */
  local: string;
  /** 直接写文字时的内容 */
  text: string;
  /** 轮次，从 1 开始；同路径再下发一次要把轮次提高 */
  generation: number;
  /** 是否启用 */
  enabled: boolean;
  /** 添加的条目是否可选：客户端首次下发时装成禁用 */
  optional: boolean;
  /** 说明，玩家选择可选条目时展示；没勾可选时只读但保留 */
  desc: string;
  /** 条目是压缩包：下发后由客户端解压到 unpack */
  archive: boolean;
  /** 压缩包的解压目标目录，相对游戏目录 */
  unpack: string;
  /** 解压前先删掉目标目录 */
  over: boolean;
  /** 删除时的校验 SHA1；与客户端文件不一致时不删 */
  sha1: string;
  /** 删除时的校验 SHA256；与客户端文件不一致时不删 */
  sha256: string;
}

/** 文件夹的同步方式 */
export type ConfigMode =
  | "none"
  | "archiveAll"
  | "archiveSelf"
  | "filesAll"
  | "filesSelf"
  | "delete";
/** 左侧分页 */
export type Section = "general" | "base" | "mods" | "packs" | "configs" | "once" | "start";
/** 编号类型 */
export type IdType = "online" | "custom";

/** 配置树展开后的一行 */
export interface ConfigRow {
  /** 相对游戏目录的路径 */
  path: string;
  /** 显示名，路径最后一段 */
  name: string;
  /** 是否目录 */
  dir: boolean;
  /** 缩进层级，顶层为 0 */
  depth: number;
  /** 文件或整个目录的大小，单位字节 */
  size: number;
  /** 所属顶层目录，用于取同步方式与高亮变化 */
  root: string;
}

/** 模组 / 资源包表格的行高，单位 px；必须与样式里的 .si-mod-row 一致 */
export const MOD_ROW_H = 36;


/** 列表里不当作"配置文件目录"的顶层目录：模组与资源包各有自己的页，其余是运行期产物 */
const SKIP_DIRS = [
  "mods", "resourcepacks", "saves", "logs", "crash-reports", "backups", "backup", "cache",
  ".cache", "temp", "versions", "libraries", "assets", "resources", "natives", "downloads",
];

/** 默认逐文件下发的目录：kubejs 是几千个小脚本，服主要逐个比对，打成压缩包反而没法看 */
const FILES_DIRS = ["kubejs"];

/** 实例根目录里不能当基础文件同步的启动器文件 */
const BASE_SKIP = [
  "game.json",
  "icon.png",
  "modfileinfo.json",
  "server.json",
  "server.json.sha1",
  "server.json.old",
  "server_instance_ids.json",
];
/** 实例根目录里不列出的运行期目录 */
const BASE_DIR_SKIP = ["cache", "temp", "backup"];

/** 实例根目录的这一条要不要列进基础文件：运行期目录与启动器元数据不列 */
function baseEntryKept(entry: ExportEntryDto): boolean {
  if (entry.dir) return !BASE_DIR_SKIP.includes(entry.path);
  return !entry.path.includes("/") && !BASE_SKIP.includes(entry.path);
}

/** 服务器实例操作指导 */
const GUIDE_URL =
  "https://github.com/Coloryr/ModernMinecraftLauncher/blob/master/docs/server-instance.md";


/**
 * 服务器实例生成窗口的数据与状态
 *
 * 管理总体设定、基础文件、模组 / 资源包勾选、同步配置树、一次更新与生成进度；
 * 目标实例按窗口参数 → server-instance-focus 事件 → 标题栏下拉的优先级确定。
 *
 * # 返回值
 *
 * - `instances` / `currentUuid` / `current` / `section` / `sections` / `busy` / `loading` / `ready`: 实例列表、当前目标、左侧分页、忙态 / 加载态与必填项是否齐全
 * - `name` / `version` / `text` / `url` / `folder` / `pickFolder`: 总体设定字段与目录选择
 * - `sources` / `mirrors` / `chunkOn` / `chunkThreshold` / `chunkSize` / `updateOnce`: 发布与同步字段、一次更新条目
 * - `pickOnceFile` / `pickOnceLocalFile` / `addOnceEntry` / `removeOnceEntry`: 从实例游戏目录或本机选一次更新文件、增删条目
 * - `baseEntries` / `pickedBase` / `baseArchive` / `baseArchiveType` / `baseMode` / `pickAllBase` / `toggleBase` / `refreshBase`: 基础文件列表、勾选与网络压缩包方式
 * - `mods` / `modsShown` / `modQuery` / `modView` / `modGroups` / `pickedMods` / `pickAllMods` / `toggled` / `refreshMods`: 模组列表、搜索 / 分组视图、勾选切换与重拉；`baseName` 取路径里的文件名
 * - `modPidOf` / `modFidOf` / `setModId` / `modIdTypeOf` / `isCustomType` / `setModIdType` / `urlOf` / `setModUrl` / `modTextOf` / `setModText`: 模组编号、类型、下载地址与说明
 * - `optionalMods` / `optionalOf` / `toggleModOptional`: 模组的可选标记
 * - `optionalPacks` / `optionalPackOf` / `togglePackOptional`: 资源包的可选标记
 * - `lockedProjectIds` / `changedPaths`: 生成后锁定的项目编号路径、相对上次生成有变化的路径
 * - `packs` / `packsShown` / `packQuery` / `packView` / `packGroups` / `pickedPacks` / `pickAllPacks` / `refreshPacks`: 资源包列表、搜索 / 分组视图、勾选与重拉
 * - `packPidOf` / `packFidOf` / `packUrlOf` / `setPackId` / `setPackUrl` / `packIdTypeOf` / `isPackCustomType` / `setPackIdType`: 资源包编号、类型与下载地址
 * - `configDirs` / `configModes` / `configRows` / `configCount` / `configModeOf` / `configAncestorLock`: 可同步目录、同步方式与配置树可见行
 * - `configDiff` / `configView` / `configQuery` / `configRowChange` / `configSearchRows` / `configGroups`: 配置变化、搜索与分组视图
 * - `configDeleteLocked` / `configFileState` / `setConfigFile` / `setConfigFileAction` / `toggleConfigFile`: 文件处理方式与锁定
 * - `configDirOn` / `configDirEditable` / `setConfigDir` / `configDeleteOldOf` / `setConfigDeleteOld` / `configArchiveOwner` / `configRowDeleteOld` / `configUnderRecursive` / `configModeSelect` / `setAllConfigs` / `setConfigMode`: 目录勾选、删旧口径与同步方式选择
 * - `toggleConfigExpand` / `isConfigOpen` / `isConfigLoading` / `refreshConfigs`: 配置目录展开、加载态与重拉
 * - `pickInstance` / `openGuide`: 切换目标实例与打开操作指导
 * - `pickedCount` / `generate` / `exportPack` / `packing` / `percent` / `progress` / `result`: 已选条目数、生成 / 导出操作与打包 / 进度 / 结果
 * - `modChanges` / `addedMods` / `removedMods` / `modifiedMods`: 模组相对上次生成的新增 / 删除 / 修改
 * - `packChanges` / `addedPacks` / `removedPacks` / `modifiedPacks`: 资源包相对上次生成的新增 / 删除 / 修改
 */
export function useServerInstance() {
const instances = ref<InstanceInfoDto[]>([]);
const currentUuid = ref("");
const section = ref<Section>("general");

// ---------------- 总体设定 ----------------

const name = ref("");
const version = ref("1.0.0");
const text = ref("");
const url = ref("");
const folder = ref("");

// ---------------- 发布与同步字段 ----------------

/** 候选清单源，一行一个地址；空表示只写发布地址自动推出来的一条 */
const sources = ref<string[]>([]);
/** 下载镜像 */
const mirrors = ref<Array<{ from: string; to: string }>>([]);
/** 分片门限，单位 MiB；0 表示不分片 */
const chunkThreshold = ref(0);
/** 分片大小，单位 MiB；协议上限 8 */
const chunkSize = ref(8);
/** 关掉切片时记住上次门限，重新打开能接着用 */
const lastChunkThreshold = ref(8);
/** 大文件切片开关：门限为 0 即关闭 */
const chunkOn = computed({
  get: () => chunkThreshold.value > 0,
  set: (on: boolean) => {
    if (on) {
      chunkThreshold.value = lastChunkThreshold.value > 0 ? lastChunkThreshold.value : 8;
    } else {
      lastChunkThreshold.value = chunkThreshold.value;
      chunkThreshold.value = 0;
    }
  },
});
/** 一次更新条目 */
const updateOnce = ref<OnceEntry[]>([]);

// ---------------- 勾选 ----------------

/** 实例根目录下、与 .minecraft 同级的文件 */
const baseEntries = ref<ExportEntryDto[]>([]);
/** 勾选的基础文件路径 */
const pickedBase = ref(new Set<string>());
/** 外链基础压缩包地址；仅「网络压缩包」方式使用 */
const baseArchive = ref("");
/** 外链基础压缩包的包类型 ID，与添加实例的压缩包类型同一套取值 */
const baseArchiveType = ref("archive");
/** 基础文件来源：自行打包 base.zip，或下载网络压缩包建实例 */
const baseMode = ref<"package" | "archive">("package");
/** 模组目录里的文件 */
const mods = ref<ExportEntryDto[]>([]);
/** 勾选的模组路径 */
const pickedMods = ref(new Set<string>());
/** 标成可选的模组路径：客户端首次同步时装成禁用，玩家可自行启用 */
const optionalMods = ref(new Set<string>());
/** 标成可选的资源包路径：口径与模组相同 */
const optionalPacks = ref(new Set<string>());
/** 每个模组的下载地址，路径 → 地址；载入时用实例记录的那份铺底 */
const modUrls = ref(new Map<string, string>());
/** 每个模组的说明，路径 → 文字；生成时写进清单的 Text */
const modTexts = ref(new Map<string, string>());
/** 每个模组手填的项目编号 / 文件编号，路径 → 编号 */
const modPids = ref(new Map<string, string>());
const modFids = ref(new Map<string, string>());
/** 编号被用户改过的模组路径 */
const modIdEdits = ref(new Set<string>());
/** 项目编号被用户改过的模组路径 */
const modPidEdits = ref(new Set<string>());
/** 模组编号类型 */
const modIdTypes = ref(new Map<string, IdType>());
/** 编号类型被用户改过的模组路径 */
const modIdTypeEdits = ref(new Set<string>());
/** 已经生成过、项目编号锁定的路径 */
const lockedProjectIds = ref(new Set<string>());
/** 资源包目录里的文件 */
const packs = ref<ExportEntryDto[]>([]);
/** 勾选的资源包路径 */
const pickedPacks = ref(new Set<string>());
/** 每个资源包手填的下载地址与编号 */
const packUrls = ref(new Map<string, string>());
const packPids = ref(new Map<string, string>());
const packFids = ref(new Map<string, string>());
/** 编号被用户改过的资源包路径 */
const packIdEdits = ref(new Set<string>());
/** 项目编号被用户改过的资源包路径 */
const packPidEdits = ref(new Set<string>());
/** 资源包编号类型 */
const packIdTypes = ref(new Map<string, IdType>());
/** 编号类型被用户改过的资源包路径 */
const packIdTypeEdits = ref(new Set<string>());
/** 可同步的顶层目录，配置树的根 */
const configDirs = ref<ExportEntryDto[]>([]);
/** 目录路径 → 同步方式；没配过的子目录按不同步处理 */
const configModes = ref(new Map<string, ConfigMode>());
/** 目录 → 压缩包解压前是否先删旧目录；没记过按同步方式的默认值 */
const configDeleteOld = ref(new Map<string, boolean>());
/** 取消勾选的文件，相对游戏目录 */
const configExcluded = ref(new Set<string>());
/** 标记删除的文件，相对游戏目录；下次同步客户端会删掉 */
const configDeleted = ref(new Set<string>());
/** 展开后加载到的子项，目录路径 → 直接子项 */
const configChildren = ref(new Map<string, ExportEntryDto[]>());
/** 展开着的目录 */
const configOpened = ref(new Set<string>());
/** 正在读取的目录，防重复请求 */
const configLoading = ref(new Set<string>());
/** 配置文件相对上次生成的变化；未生成或还没读到时为 null */
const configDiff = ref<ServerInstanceConfigDiffDto | null>(null);
/** 这轮配置是否来自上次生成的记录；刷新时新出现的顶层目录按这个口径给默认值 */
const configsRestored = ref(false);
/** 配置页视图：normal 按目录树，group 按变化分三组 */
const configView = ref<"normal" | "group">("normal");
/** 配置文件搜索词；非空时显示跨目录的扁平结果 */
const configQuery = ref("");

// ---------------- 运行状态 ----------------

const busy = ref(false);
/** 切换实例 / 重扫目录中：内容区盖加载并禁用交互 */
const loading = ref(false);
/** 导出服务器包中；与生成分开，导出时结果区要留着 */
const packing = ref(false);
const progress = ref<ServerInstanceProgressDto | null>(null);
const result = ref<ServerInstanceResultDto | null>(null);
/** 上次生成保存的快照，用来在生成前预览变化 */
const lastSnapshot = ref<ServerInstanceSnapshotDto | null>(null);

/** 按当前勾选与上次快照比较，生成前就能看到模组变化 */
const previewModChanges = computed(() => {
  const snapshot = lastSnapshot.value;
  if (!snapshot?.generated) return null;
  const old = new Map(snapshot.mods.map((item) => [item.path, item.sha1]));
  const current = mods.value.filter((item) => pickedMods.value.has(item.path));
  const added: string[] = [];
  const modified: string[] = [];
  for (const item of current) {
    if (!old.has(item.path)) added.push(item.path);
    else if (old.get(item.path) !== item.sha1) modified.push(item.path);
  }
  const currentPaths = new Set(current.map((item) => item.path));
  const removed = [...old.keys()].filter((path) => !currentPaths.has(path));
  return { added, removed, modified };
});

const previewPackChanges = computed(() => {
  const snapshot = lastSnapshot.value;
  if (!snapshot?.generated) return null;
  const old = new Map(snapshot.packs.map((item) => [item.path, item.sha1]));
  const current = packs.value.filter((item) => pickedPacks.value.has(item.path));
  const added: string[] = [];
  const modified: string[] = [];
  for (const item of current) {
    if (!old.has(item.path)) added.push(item.path);
    else if (old.get(item.path) !== item.sha1) modified.push(item.path);
  }
  const currentPaths = new Set(current.map((item) => item.path));
  const removed = [...old.keys()].filter((path) => !currentPaths.has(path));
  return { added, removed, modified };
});

/** 生成后用后端结果；生成前用快照预览 */
const modChanges = computed(() => result.value?.modChanges ?? previewModChanges.value);
const addedMods = computed(() => new Set(modChanges.value?.added ?? []));
const removedMods = computed(() => new Set(modChanges.value?.removed ?? []));
const modifiedMods = computed(() => new Set(modChanges.value?.modified ?? []));
/** 生成后用后端结果；生成前用快照预览 */
const packChanges = computed(() => result.value?.packChanges ?? previewPackChanges.value);
const addedPacks = computed(() => new Set(packChanges.value?.added ?? []));
const removedPacks = computed(() => new Set(packChanges.value?.removed ?? []));
const modifiedPacks = computed(() => new Set(packChanges.value?.modified ?? []));
/** 与上次生成相比有变化的路径 / 配置目录，用于行高亮 */
const changedPaths = ref(new Set<string>());

/** 进度事件取消订阅 */
let unlistenProgress: UnlistenFn | null = null;
/** 切换目标实例事件取消订阅 */
let unlistenFocus: UnlistenFn | null = null;

/** 当前选中的实例 */
const current = computed(() => instances.value.find((i) => i.uuid === currentUuid.value));

/** 左侧分页 */
const sections = computed<Array<{ id: Section; labelKey: string; icon: "gear" | "folder" | "cube" | "package" | "sliders" | "update" | "play" }>>(() => [
  { id: "general", labelKey: "serverInstance.tab.general", icon: "gear" },
  { id: "base", labelKey: "serverInstance.tab.base", icon: "folder" },
  { id: "mods", labelKey: "serverInstance.tab.mods", icon: "cube" },
  { id: "packs", labelKey: "serverInstance.tab.packs", icon: "package" },
  { id: "configs", labelKey: "serverInstance.tab.configs", icon: "sliders" },
  { id: "once", labelKey: "serverInstance.tab.once", icon: "update" },
  { id: "start", labelKey: "serverInstance.tab.start", icon: "play" },
]);

/** 配置树展开后的可见行：目录按需展开，子项由 listExportDir 补上 */
const configRows = computed<ConfigRow[]>(() => {
  const rows: ConfigRow[] = [];
  const walk = (entries: ExportEntryDto[], depth: number, root: string) => {
    for (const entry of entries) {
      rows.push({
        path: entry.path,
        name: entry.path.split("/").pop() ?? entry.path,
        dir: entry.dir,
        depth,
        size: entry.size,
        root: depth === 0 ? entry.path : root,
      });
      if (!entry.dir || !configOpened.value.has(entry.path)) continue;
      // 删除目录的子树不展开：里面既不能选方式，也不能勾文件
      if (configModeOf(entry.path) === "delete") continue;
      walk(configChildren.value.get(entry.path) ?? [], depth + 1, root);
    }
  };
  walk(configDirs.value, 0, "");
  return rows;
});

/** 路径 → 变化状态：add / mod / del */
const configChanges = computed(() => {
  const map = new Map<string, "add" | "mod" | "del">();
  const diff = configDiff.value;
  if (!diff?.generated) return map;
  for (const path of diff.added) map.set(path, "add");
  for (const path of diff.modified) map.set(path, "mod");
  for (const path of diff.deleted) map.set(path, "del");
  return map;
});

/** 目录 → 子树里最重的变化状态；删除压过修改、修改压过新增 */
const configDirChanges = computed(() => {
  const rank = { add: 0, mod: 1, del: 2 } as const;
  const map = new Map<string, "add" | "mod" | "del">();
  for (const [path, status] of configChanges.value) {
    const parts = path.split("/");
    for (let index = 1; index < parts.length; index += 1) {
      const dir = parts.slice(0, index).join("/");
      const old = map.get(dir);
      if (!old || rank[status] > rank[old]) map.set(dir, status);
    }
  }
  return map;
});

/**
 * 一个树行的变化状态
 *
 * - `path`: 相对游戏目录的路径
 * - `dir`: 这一行是不是目录
 *
 * # 返回值
 *
 * `add` / `mod` / `del`；没有变化时是空串，目录取子树汇总
 */
function configRowChange(path: string, dir: boolean): "add" | "mod" | "del" | "" {
  return configChanges.value.get(path) ?? (dir ? (configDirChanges.value.get(path) ?? "") : "");
}

/** 搜索命中的文件：跨目录扁平列出，已删除的也算 */
const configSearchRows = computed(() => {
  const query = configQuery.value.trim().toLowerCase();
  const diff = configDiff.value;
  if (!query || !diff) return [];
  const all = new Set<string>([...diff.files, ...diff.deleted]);
  return [...all]
    .filter((path) => path.toLowerCase().includes(query))
    .sort()
    .map((path) => ({
      path,
      name: path.split("/").pop() ?? path,
      change: configChanges.value.get(path) ?? "",
      deleted: diff.deleted.includes(path),
    }));
});

/** 分组视图：新增 / 修改 / 删除，每组是一棵按目录层级铺开的树 */
const configGroups = computed(() => {
  const diff = configDiff.value;
  if (!diff?.generated) return [];
  return [
    { key: "add" as const, paths: diff.added },
    { key: "mod" as const, paths: diff.modified },
    { key: "del" as const, paths: diff.deleted },
  ].map((group) => ({ ...group, rows: buildPathRows(group.paths) }));
});

/** 把一组文件路径按目录层级铺成树行，分组视图用 */
function buildPathRows(paths: string[]): ConfigRow[] {
  interface Node {
    name: string;
    path: string;
    dir: boolean;
    children: Map<string, Node>;
  }
  const root = new Map<string, Node>();
  for (const full of paths) {
    const parts = full.split("/");
    let level = root;
    let prefix = "";
    parts.forEach((part, index) => {
      prefix = prefix ? `${prefix}/${part}` : part;
      let node = level.get(part);
      if (!node) {
        node = { name: part, path: prefix, dir: index < parts.length - 1, children: new Map() };
        level.set(part, node);
      }
      level = node.children;
    });
  }
  const rows: ConfigRow[] = [];
  const walk = (nodes: Map<string, Node>, depth: number) => {
    const sorted = [...nodes.values()].sort((a, b) =>
      a.dir === b.dir ? a.name.localeCompare(b.name) : a.dir ? -1 : 1,
    );
    for (const node of sorted) {
      rows.push({ path: node.path, name: node.name, dir: node.dir, depth, size: 0, root: "" });
      walk(node.children, depth + 1);
    }
  };
  walk(root, 0);
  return rows;
}

/** 模组搜索词 */
const modQuery = ref("");
/** 模组页视图：normal 表格 / group 按变化分三组 */
const modView = ref<"normal" | "group">("normal");
/** 搜索过滤后的模组列表，表格显示用 */
const modsShown = computed(() => {
  const query = modQuery.value.trim().toLowerCase();
  if (!query) return mods.value;
  return mods.value.filter((item) => item.path.toLowerCase().includes(query));
});

/** 资源包搜索词 */
const packQuery = ref("");
/** 搜索过滤后的资源包列表，表格显示用 */
const packsShown = computed(() => {
  const query = packQuery.value.trim().toLowerCase();
  if (!query) return packs.value;
  return packs.value.filter((item) => item.path.toLowerCase().includes(query));
});
/** 资源包页视图：normal 表格 / group 按变化分三组 */
const packView = ref<"normal" | "group">("normal");

/** 分组视图：新增 / 修改 / 删除；删除的资源包已经不在当前列表里 */
const packGroups = computed(() => {
  const rows = (paths: string[]) => paths.map((path) => ({ path, name: baseName(path) }));
  return [
    { key: "add" as const, rows: rows([...addedPacks.value]) },
    { key: "mod" as const, rows: rows([...modifiedPacks.value]) },
    { key: "del" as const, rows: rows([...removedPacks.value]) },
  ];
});

/** 分组视图：新增 / 修改 / 删除；删除的模组已经不在当前列表里 */
const modGroups = computed(() => {
  const rows = (paths: string[]) => paths.map((path) => ({ path, name: baseName(path) }));
  return [
    { key: "add" as const, rows: rows([...addedMods.value]) },
    { key: "mod" as const, rows: rows([...modifiedMods.value]) },
    { key: "del" as const, rows: rows([...removedMods.value]) },
  ];
});

/** 实际会生成条目的目录数：被上级覆盖的子目录不重复计 */
const configCount = computed(
  () =>
    [...configModes.value].filter(([path, mode]) => mode !== "none" && configEmits(path, mode))
      .length,
);

/** 进度百分比；总数未知时返回 -1 */
const percent = computed(() => {
  const p = progress.value;
  if (!p || p.total <= 0) return -1;
  return Math.min(100, Math.max(0, Math.round((p.now / p.total) * 100)));
});

/** 必填项齐不齐 */
const ready = computed(
  () =>
    !!currentUuid.value &&
    !!name.value.trim() &&
    !!url.value.trim() &&
    !!folder.value.trim() &&
    (baseMode.value !== "archive"
      || (!!baseArchive.value.trim() && !!baseArchiveType.value)),
);

/** 是否已经选了要打包的东西 */
const pickedCount = computed(
  () =>
    pickedMods.value.size +
    pickedPacks.value.size +
    configCount.value +
    pickedBase.value.size +
    (baseMode.value === "archive" && baseArchive.value.trim() ? 1 : 0),
);

/** 这个模组当前填的下载地址 */
function urlOf(path: string): string {
  return modUrls.value.get(path) ?? "";
}

/** 模组说明的当前值 */
function modTextOf(path: string): string {
  return modTexts.value.get(path) ?? "";
}

/** 编号显示时去掉 custom- 前缀；Custom 标记单独表示类型 */
function displayId(value: string): string {
  return value.replace(/^custom-/, "");
}

/** 这个模组当前的项目编号 / 文件编号 */
function modPidOf(path: string): string {
  return displayId(modPids.value.get(path) ?? "");
}

function modFidOf(path: string): string {
  return displayId(modFids.value.get(path) ?? "");
}

/** 模组当前的编号类型 */
function modIdTypeOf(path: string, fallbackCustom: boolean): IdType {
  return modIdTypes.value.get(path) ?? (fallbackCustom ? "custom" : "online");
}

/** 模组是否按自定义编号处理 */
function isCustomType(path: string, fallbackCustom: boolean): boolean {
  return modIdTypeOf(path, fallbackCustom) === "custom";
}

/**
 * 改模组的编号类型
 *
 * - `path`: 模组路径
 * - `input`: 表格下拉的 change 事件，或弹窗直接给的新值
 */
function setModIdType(path: string, input: Event | IdType) {
  const value = typeof input === "string" ? input : ((input.target as HTMLSelectElement).value as IdType);
  const next = new Map(modIdTypes.value);
  next.set(path, value);
  modIdTypes.value = next;
  modIdTypeEdits.value = new Set([...modIdTypeEdits.value, path]);
}

/**
 * 改某一行的下载地址
 *
 * - `path`: 模组路径
 * - `input`: 输入框事件，或弹窗直接给的新值
 */
function setModUrl(path: string, input: Event | string) {
  const value = typeof input === "string" ? input : (input.target as HTMLInputElement).value;
  const next = new Map(modUrls.value);
  next.set(path, value);
  modUrls.value = next;
}

/** 追加一条一次更新，默认添加实例里的文件 */
function addOnceEntry() {
  updateOnce.value = [
    ...updateOnce.value,
    {
      path: "",
      action: "add",
      mode: "file",
      local: "",
      text: "",
      generation: 1,
      enabled: true,
      optional: false,
      desc: "",
      archive: false,
      unpack: "",
      over: false,
      sha1: "",
      sha256: "",
    },
  ];
}

/** 删掉第几条一次更新 */
function removeOnceEntry(index: number) {
  updateOnce.value = updateOnce.value.filter((_, item) => item !== index);
}

/** 改模组说明；生成时写进清单的 Text */
function setModText(path: string, event: Event) {
  const value = (event.target as HTMLInputElement).value;
  const next = new Map(modTexts.value);
  next.set(path, value);
  modTexts.value = next;
}

/**
 * 改模组的项目编号 / 文件编号；记下改过，生成时优先用这份值
 *
 * - `path`: 模组路径
 * - `field`: pid 项目编号或 fid 文件编号
 * - `input`: 输入框事件，或弹窗直接给的新值
 */
function setModId(path: string, field: "pid" | "fid", input: Event | string) {
  const value = typeof input === "string" ? input : (input.target as HTMLInputElement).value;
  const target = field === "pid" ? modPids : modFids;
  const next = new Map(target.value);
  next.set(path, value);
  target.value = next;
  modIdEdits.value = new Set([...modIdEdits.value, path]);
  if (field === "pid") {
    modPidEdits.value = new Set([...modPidEdits.value, path]);
  }
}

/** 资源包当前填的地址与编号 */
function packUrlOf(path: string): string {
  return packUrls.value.get(path) ?? "";
}

function packPidOf(path: string): string {
  return displayId(packPids.value.get(path) ?? "");
}

function packFidOf(path: string): string {
  return displayId(packFids.value.get(path) ?? "");
}

/** 资源包当前的编号类型 */
function packIdTypeOf(path: string, fallbackCustom: boolean): IdType {
  return packIdTypes.value.get(path) ?? (fallbackCustom ? "custom" : "online");
}

/** 资源包是否按自定义编号处理 */
function isPackCustomType(path: string, fallbackCustom: boolean): boolean {
  return packIdTypeOf(path, fallbackCustom) === "custom";
}

/**
 * 改资源包的编号类型
 *
 * - `path`: 资源包路径
 * - `input`: 表格下拉的 change 事件，或弹窗直接给的新值
 */
function setPackIdType(path: string, input: Event | IdType) {
  const value = typeof input === "string" ? input : ((input.target as HTMLSelectElement).value as IdType);
  const next = new Map(packIdTypes.value);
  next.set(path, value);
  packIdTypes.value = next;
  packIdTypeEdits.value = new Set([...packIdTypeEdits.value, path]);
}

/**
 * 改资源包的下载地址
 *
 * - `path`: 资源包路径
 * - `input`: 输入框事件，或弹窗直接给的新值
 */
function setPackUrl(path: string, input: Event | string) {
  const value = typeof input === "string" ? input : (input.target as HTMLInputElement).value;
  const next = new Map(packUrls.value);
  next.set(path, value);
  packUrls.value = next;
}

/**
 * 改资源包的编号；生成时优先用这份值
 *
 * - `path`: 资源包路径
 * - `field`: pid 项目编号或 fid 文件编号
 * - `input`: 输入框事件，或弹窗直接给的新值
 */
function setPackId(path: string, field: "pid" | "fid", input: Event | string) {
  const value = typeof input === "string" ? input : (input.target as HTMLInputElement).value;
  const target = field === "pid" ? packPids : packFids;
  const next = new Map(target.value);
  next.set(path, value);
  target.value = next;
  packIdEdits.value = new Set([...packIdEdits.value, path]);
  if (field === "pid") {
    packPidEdits.value = new Set([...packPidEdits.value, path]);
  }
}

/** 文件名 */
function baseName(path: string): string {
  return path.split("/").pop() ?? path;
}

/** 勾选 / 取消一个路径，返回新集合以触发响应式 */
function toggled(set: Set<string>, path: string): Set<string> {
  const next = new Set(set);
  if (next.has(path)) next.delete(path);
  else next.add(path);
  return next;
}

/** 打开服务器实例操作指导 */
function openGuide() {
  void api.openUrl(GUIDE_URL);
}

/** 全选 / 全不选基础文件 */
function pickAllBase(all: boolean) {
  pickedBase.value = all ? new Set(baseEntries.value.map((item) => item.path)) : new Set();
}

/** 勾选 / 取消一个基础文件 */
function toggleBase(path: string) {
  pickedBase.value = toggled(pickedBase.value, path);
}

/** 这个模组有没有标成可选 */
function optionalOf(path: string): boolean {
  return optionalMods.value.has(path);
}

/** 勾选 / 取消可选标记 */
function toggleModOptional(path: string) {
  optionalMods.value = toggled(optionalMods.value, path);
}

/** 这个资源包有没有标成可选 */
function optionalPackOf(path: string): boolean {
  return optionalPacks.value.has(path);
}

/** 勾选 / 取消资源包的可选标记 */
function togglePackOptional(path: string) {
  optionalPacks.value = toggled(optionalPacks.value, path);
}

/** 全选 / 全不选模组 */
function pickAllMods(all: boolean) {
  pickedMods.value = all ? new Set(mods.value.map((item) => item.path)) : new Set();
}

/** 全选 / 全不选资源包 */
function pickAllPacks(all: boolean) {
  pickedPacks.value = all ? new Set(packs.value.map((item) => item.path)) : new Set();
}

/** 新目录默认的同步方式：kubejs 这类小脚本目录逐文件更合适 */
function defaultConfigMode(dir: string): ConfigMode {
  return FILES_DIRS.includes(dir) ? "filesAll" : "archiveAll";
}

/** 目录的同步方式；没配过的顶层按默认值，子目录按不同步 */
function configModeOf(path: string): ConfigMode {
  return configModes.value.get(path) ?? (path.includes("/") ? "none" : defaultConfigMode(path));
}

/**
 * 一个目录实际生效的同步方式
 *
 * 自己没配、上级又是整包 / 整目录时，它跟着上级走；上级不覆盖时才按"子目录默认不同步"。
 * 少了这一步，第二层往后没单独配过的目录会被当成"不同步"，界面上就显示成不同步而不是跟随上级。
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 实际生效的方式
 */
function configEffectiveMode(path: string): ConfigMode {
  const own = configModes.value.get(path);
  if (own) return own;
  const cut = path.lastIndexOf("/");
  if (cut < 0) return defaultConfigMode(path);
  const parent = configEffectiveMode(path.slice(0, cut));
  return parent === "archiveAll" || parent === "filesAll" ? parent : "none";
}

/**
 * 上级目录对当前行的锁定类型
 *
 * - `none`：上级选了不同步，内容不再跟着同步，只允许把这一层改成「删除目录」；
 * - `recursive`：上级选了整目录逐文件，方式跟着上级走；
 * - `delete`：上级要删目录，子树不能展开也不能选；
 * - `null`：没有上级锁定，按自己的方式同步。
 *
 * 整包同步不锁子目录：子目录可以取消勾选，从父包的压缩包里排出去。
 * 从最近的上级往上找，整包 / 本目录这类不锁的方式继续往上，别让近处的整包
 * 盖掉更外层的「不同步」。
 */
function configAncestorLock(path: string): "none" | "recursive" | "delete" | null {
  const parts = path.split("/");
  for (let index = parts.length - 1; index >= 1; index -= 1) {
    const mode = configEffectiveMode(parts.slice(0, index).join("/"));
    if (mode === "delete") return "delete";
    if (mode === "filesAll") return "recursive";
    if (mode === "none") return "none";
  }
  return null;
}

/**
 * 上级里有没有整包 / 整目录的目录
 *
 * 有的话"跟随上级"是一个可选项：不给自己配方式，就跟着上级的包一起下发。
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 有整包 / 整目录的上级时为 true
 */
function configUnderRecursive(path: string): boolean {
  const parts = path.split("/");
  for (let index = 1; index < parts.length; index += 1) {
    const mode = configEffectiveMode(parts.slice(0, index).join("/"));
    if (mode === "archiveAll" || mode === "filesAll") return true;
  }
  return false;
}

/** 是否被上级目录锁定，自己设置的方式不生效 */
function configCovered(path: string): boolean {
  return configAncestorLock(path) !== null;
}

/**
 * 这个目录自己的设置会不会跟着选项下发
 *
 * 被上级覆盖的子目录不单独下发，交给上级那一条；只有「上级不同步、自己删目录」是例外，
 * 那正是不同步之后还要清掉客户端旧内容的情况。
 *
 * - `path`: 目录路径
 * - `mode`: 这个目录自己配的同步方式
 *
 * # 返回值
 *
 * 要写进生成选项时为 true
 */
function configEmits(path: string, mode: ConfigMode): boolean {
  if (!configCovered(path)) return true;
  return mode === "delete" && configAncestorLock(path) === "none";
}

/** 这个目录是否在删除目录的覆盖范围内；在的话不能展开也不能勾文件 */
function configDeleteLocked(path: string): boolean {
  const parts = path.split("/");
  for (let index = 1; index <= parts.length; index += 1) {
    const dir = parts.slice(0, index).join("/");
    if (configModeOf(dir) === "delete") return true;
  }
  return false;
}

/**
 * 文件归属的同步条目；没有任何目录覆盖时返回 null
 *
 * 从最近的上级往上找第一个定过方式的目录：近的说了算，否则外层整包会把里层的
 * 「不同步」盖掉，表现为子目录已经灰了、里面的文件却还能勾。
 */
function configFileOwner(path: string): { dir: string; mode: ConfigMode } | null {
  const parts = path.split("/");
  const parent = parts.slice(0, -1).join("/");
  for (let index = parts.length - 1; index >= 1; index -= 1) {
    const dir = parts.slice(0, index).join("/");
    // 没单独配过的中间目录跳过，继续往上；顶层没配过时按默认方式
    const mode = configModes.value.get(dir) ?? (dir.includes("/") ? null : defaultConfigMode(dir));
    if (!mode) continue;
    if (mode === "none") return null;
    if (mode === "delete") return { dir, mode };
    if (mode === "archiveAll" || mode === "filesAll") return { dir, mode };
    // 「本目录」只管直接文件：更深层的文件不属于这个条目
    return dir === parent ? { dir, mode } : null;
  }
  return null;
}

/** 同步方式自带的"解压前删旧目录"默认值 */
function modeDeletesOld(mode: ConfigMode): boolean {
  return mode === "archiveAll" || mode === "delete";
}

/**
 * 这个目录的压缩包解压前删不删旧目录
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 单独改过就用改过的值，否则按当前同步方式的默认值
 */
function configDeleteOldOf(path: string): boolean {
  const own = configDeleteOld.value.get(path);
  if (own !== undefined) return own;
  return modeDeletesOld(configModeOf(path));
}

/**
 * 这一行由哪个压缩包带走
 *
 * 自己有压缩包方式就是它自己；否则看最近一层有配置的上级——整包会把它一起带走，
 * 逐文件 / 本目录 / 不同步都不算。都没配过时按顶层默认方式算。
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 负责它的目录路径；不在任何压缩包里时为 null
 */
function configArchiveOwner(path: string): string | null {
  const own = configModes.value.get(path);
  if (own === "archiveAll" || own === "archiveSelf" || own === "delete") return path;
  // 自己选了逐文件 / 不同步：不再是压缩包，也不跟着上级
  if (own) return null;
  const parts = path.split("/");
  for (let index = parts.length - 1; index >= 1; index -= 1) {
    const dir = parts.slice(0, index).join("/");
    const mode = configModes.value.get(dir);
    if (!mode) continue;
    return mode === "archiveAll" || mode === "delete" ? dir : null;
  }
  const top = parts[0];
  return defaultConfigMode(top) === "archiveAll" ? top : null;
}

/**
 * 这一行实际生效的"解压前删旧目录"
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 跟着带它的那个压缩包走；不在压缩包里时为 false
 */
function configRowDeleteOld(path: string): boolean {
  const owner = configArchiveOwner(path);
  return owner ? configDeleteOldOf(owner) : false;
}

/**
 * 改一个目录的"解压前删旧目录"
 *
 * 删除目录恒为真（delete 条目就是用来删目录的），这里直接挡掉。
 *
 * - `path`: 目录路径
 * - `on`: 是否先删旧目录
 */
function setConfigDeleteOld(path: string, on: boolean) {
  if (configModeOf(path) === "delete") return;
  const next = new Map(configDeleteOld.value);
  next.set(path, on);
  configDeleteOld.value = next;
}

/**
 * 目录的勾选状态：这个目录参不参与同步
 *
 * 与右侧「同步方式」是同一个开关的两种说法：勾上按默认方式同步，取消就是不同步。
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 参与同步时为 true
 */
function configDirOn(path: string): boolean {
  const own = configModes.value.get(path);
  if (own) return own !== "none" && own !== "delete";
  const mode = configModeOf(path);
  if (mode !== "none" && mode !== "delete") return true;
  // 自己没配过的子目录：上级整包 / 整目录时是跟着一起进包的
  return configUnderRecursive(path);
}

/**
 * 目录的勾选框能不能点
 *
 * 上级已经决定（整棵子树不同步、整目录逐文件）或目录要删除时，自己的设置不生效。
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 可以自由切换时为 true
 */
function configDirEditable(path: string): boolean {
  return configAncestorLock(path) === null && !configDeleteLocked(path);
}

/**
 * 勾选 / 取消一个目录
 *
 * - 取消：显式记成不同步，父目录整包时会把这块排出去；
 * - 勾上：已经有自己的方式就保持，否则在整包 / 整目录的上级底下收回条目，回到"跟着上级"。
 */
function setConfigDir(path: string, on: boolean) {
  if (!configDirEditable(path)) return;
  if (!on) {
    applyConfigMode(path, "none");
    return;
  }
  const own = configModes.value.get(path);
  if (own && own !== "none" && own !== "delete") return;
  if (configUnderRecursive(path)) {
    if (own) dropConfigMode(path);
    return;
  }
  applyConfigMode(path, defaultConfigMode(path));
}

/** 文件在配置树里的处理方式：同步、不进包、删除，或被上级锁定 / 没有归属 */
function configFileState(
  path: string,
): "sync" | "skip" | "delete" | "locked" | "none" {
  const owner = configFileOwner(path);
  if (!owner) return "none";
  if (owner.mode === "delete") return "locked";
  if (configDeleted.value.has(path)) return "delete";
  return configExcluded.value.has(path) ? "skip" : "sync";
}

/** 改一个文件的处理方式；被上级锁定时不生效 */
function setConfigFileAction(path: string, action: ConfigFileAction) {
  const state = configFileState(path);
  if (state === "locked" || state === "none") return;
  const excluded = new Set(configExcluded.value);
  const deleted = new Set(configDeleted.value);
  if (action === "skip") excluded.add(path);
  else excluded.delete(path);
  if (action === "delete") deleted.add(path);
  else deleted.delete(path);
  configExcluded.value = excluded;
  configDeleted.value = deleted;
}

/** 勾选 / 取消一个文件；勾回来会一并取消删除标记 */
function setConfigFile(path: string, on: boolean) {
  setConfigFileAction(path, on ? "sync" : "skip");
}

/** 点文件名时切换勾选：删除也算勾着，点一下变成不同步；目录名由调用方负责展开 */
function toggleConfigFile(path: string) {
  const state = configFileState(path);
  if (state === "sync" || state === "delete") setConfigFileAction(path, "skip");
  else if (state === "skip") setConfigFileAction(path, "sync");
}

/** 改一个目录的同步方式；选"跟随上级"就收回自己的条目 */
function setConfigMode(dir: string, event: Event) {
  const value = (event.target as HTMLSelectElement).value;
  // 被上级锁定的行是禁用状态，这里再挡一次；上级不同步时只放开「删除目录」
  const lock = configAncestorLock(dir);
  const allowed =
    lock === null || (lock === "none" && (value === "none" || value === "delete"));
  if (!allowed) return;
  if (value === CONFIG_MODE_INHERIT) {
    dropConfigMode(dir);
    return;
  }
  applyConfigMode(dir, value as ConfigMode);
}

/** 写一个目录的同步方式 */
function applyConfigMode(dir: string, mode: ConfigMode) {
  const next = new Map(configModes.value);
  next.set(dir, mode);
  configModes.value = next;
}

/** 删掉一个目录自己的同步方式，回到跟随上级 */
function dropConfigMode(dir: string) {
  const next = new Map(configModes.value);
  next.delete(dir);
  configModes.value = next;
}

/**
 * 同步方式下拉当前该显示什么
 *
 * - `path`: 目录路径
 *
 * # 返回值
 *
 * 自己配过就用自己的方式；否则在整包 / 整目录底下显示"跟随上级"的占位值
 */
function configModeSelect(path: string): string {
  const own = configModes.value.get(path);
  if (own) return own;
  return configUnderRecursive(path) ? CONFIG_MODE_INHERIT : configModeOf(path);
}

/** 全部整包同步 / 全部不同步；清掉子目录各自的设置 */
function setAllConfigs(on: boolean) {
  const next = new Map<string, ConfigMode>();
  for (const entry of configDirs.value) {
    next.set(entry.path, on ? defaultConfigMode(entry.path) : "none");
  }
  configModes.value = next;
}

/** 旧数据里的同步方式转成新值 */
function normalizeConfigMode(value: string): ConfigMode {
  switch (value.trim()) {
    case "archive":
    case "archiveAll":
      return "archiveAll";
    case "archiveSelf":
      return "archiveSelf";
    case "files":
    case "filesAll":
      return "filesAll";
    case "filesSelf":
      return "filesSelf";
    case "delete":
      return "delete";
    default:
      return "none";
  }
}

/** 某个配置目录是否展开着 */
function isConfigOpen(path: string): boolean {
  return configOpened.value.has(path);
}

/** 某个目录是否正在读子项 */
function isConfigLoading(path: string): boolean {
  return configLoading.value.has(path);
}

/** 读一个目录的直接子项，读过的缓存起来 */
async function loadConfigChildren(path: string) {
  if (configChildren.value.has(path) || configLoading.value.has(path)) return;
  const uuid = currentUuid.value;
  if (!uuid) return;
  const pending = new Set(configLoading.value);
  pending.add(path);
  configLoading.value = pending;
  try {
    const list = await api.listExportDir(uuid, path);
    if (uuid !== currentUuid.value) return;
    const next = new Map(configChildren.value);
    next.set(path, list);
    configChildren.value = next;
  } catch (e) {
    showError(tErr(e));
  } finally {
    const done = new Set(configLoading.value);
    done.delete(path);
    configLoading.value = done;
  }
}

/** 展开 / 收起一个目录，首次展开时读子项 */
async function toggleConfigExpand(path: string) {
  // 删除目录的子树不展开，避免对着马上要被删的内容勾选
  if (configDeleteLocked(path)) return;
  const next = new Set(configOpened.value);
  if (next.has(path)) {
    next.delete(path);
    configOpened.value = next;
    return;
  }
  next.add(path);
  configOpened.value = next;
  await loadConfigChildren(path);
}

/** 加载序号：快速切实例时只认最后一次请求的结果 */
let loadSeq = 0;

/** 重新读一个实例的模组、资源包与顶层目录，勾选与配置列表重置成默认值 */
async function loadInstance(uuid: string) {
  const seq = ++loadSeq;
  loading.value = true;
  try {
  lastSnapshot.value = null;
  result.value = null;
  progress.value = null;
  changedPaths.value = new Set();
  const fallbackName = current.value?.name ?? "";
  // 名字先用实例列表里的值铺上，不等慢的目录扫描
  name.value = fallbackName;

  // 上次生成保存的名字 / 版本 / 说明 / 网址等，跟编号映射在同一份文件里
  const meta: ServerInstanceMetaDto | null = await api
    .getServerInstanceMeta(uuid)
    .catch(() => null);
  if (seq !== loadSeq) return;

  if (meta) {
    name.value = meta.name || fallbackName;
    version.value = meta.version || "1.0.0";
    text.value = meta.text;
    url.value = meta.url;
    folder.value = meta.folder;
    sources.value = [...(meta.sources ?? [])];
    mirrors.value = (meta.mirrors ?? []).map((item) => ({ from: item.from, to: item.to }));
    chunkThreshold.value = meta.chunkThreshold ?? 0;
    lastChunkThreshold.value = chunkThreshold.value > 0 ? chunkThreshold.value : 8;
    chunkSize.value = meta.chunkSize || 8;
    updateOnce.value = (meta.updateOnce ?? []).map((item) => ({
      path: item.file,
      action: item.action === "delete" ? "delete" : "add",
      // 老数据没有 content 字段：当作从实例里取文件
      mode: item.content !== null ? "content" : item.local ? "local" : "file",
      local: item.local ?? "",
      text: item.content ?? "",
      generation: item.generation > 0 ? item.generation : 1,
      enabled: item.enabled,
      optional: !!item.optional,
      desc: item.text ?? "",
      archive: !!item.archive,
      unpack: item.unpack ?? "",
      over: !!item.over,
      sha1: item.sha1 ?? "",
      sha256: item.sha256 ?? "",
    }));
  } else {
    version.value = "1.0.0";
    text.value = "";
    url.value = "";
    folder.value = "";
    sources.value = [];
    mirrors.value = [];
    chunkThreshold.value = 0;
    chunkSize.value = 8;
    lastChunkThreshold.value = 8;
    updateOnce.value = [];
  }

  // 编号与快照都只读同一份小文件，先取完再开始慢的目录扫描
  const savedIds: ServerInstanceIdDto[] = await api
    .getServerInstanceIds(uuid)
    .catch(() => []);
  if (seq !== loadSeq) return;
  const snapshot = await api.getServerInstanceSnapshot(uuid).catch(() => null);
  if (seq !== loadSeq) return;

  let instanceName = "";
  try {
    const info = await api.getExportInfo(uuid);
    if (seq !== loadSeq) return;
    instanceName = info.name;
    mods.value = info.mods.filter((item) => !item.dir);
    pickedMods.value = new Set(mods.value.map((item) => item.path));
    modUrls.value = new Map(mods.value.map((item) => [item.path, item.url ?? ""]));
    // 说明跟着上次生成走，按路径回填；没有的不占位
    modTexts.value = new Map(
      mods.value
        .map((item) => [item.path, meta?.modTexts?.[item.path] ?? ""] as const)
        .filter(([, value]) => value !== ""),
    );
  } catch (e) {
    if (seq !== loadSeq) return;
    mods.value = [];
    pickedMods.value = new Set();
    modUrls.value = new Map();
    modTexts.value = new Map();
    showError(tErr(e));
  }
  // 没有保存过名字时，用刚读到的实例名补上
  if (!meta?.name) {
    name.value = instanceName || fallbackName;
  }

  const savedById = new Map(savedIds.map((item) => [item.path, item]));
  lockedProjectIds.value = new Set(savedById.keys());
  modPids.value = new Map(
    mods.value.map((item) => [
      item.path,
      item.customId
        ? (savedById.get(item.path)?.projectId ?? item.customProjectId ?? "")
        : (item.modId ?? ""),
    ]),
  );
  modFids.value = new Map(
    mods.value.map((item) => [
      item.path,
      item.customId
        ? (savedById.get(item.path)?.fileId ?? item.customFileId ?? "")
        : (item.fileId ?? ""),
    ]),
  );
  modIdEdits.value = new Set();
  modPidEdits.value = new Set();
  modIdTypes.value = new Map(
    mods.value.map((item) => [item.path, item.customId ? "custom" : "online"]),
  );
  modIdTypeEdits.value = new Set();

  let packsNext: ExportEntryDto[] = [];
  try {
    packsNext = (await api.listExportDir(uuid, "resourcepacks")).filter((item) => !item.dir);
  } catch {
    // 没有 resourcepacks 目录就是空表
  }
  if (seq !== loadSeq) return;
  packs.value = packsNext;
  pickedPacks.value = new Set(packs.value.map((item) => item.path));
  packUrls.value = new Map(packs.value.map((item) => [item.path, item.url ?? ""]));
  packPids.value = new Map(
    packs.value.map((item) => [
      item.path,
      item.customId
        ? (savedById.get(item.path)?.projectId ?? item.customProjectId ?? "")
        : (item.modId ?? ""),
    ]),
  );
  packFids.value = new Map(
    packs.value.map((item) => [
      item.path,
      item.customId
        ? (savedById.get(item.path)?.fileId ?? item.customFileId ?? "")
        : (item.fileId ?? ""),
    ]),
  );
  // 资源包与模组共用一张说明表，路径互不重复
  const texts = new Map(modTexts.value);
  for (const item of packs.value) {
    const saved = meta?.modTexts?.[item.path];
    if (saved) texts.set(item.path, saved);
  }
  modTexts.value = texts;
  packIdEdits.value = new Set();
  packPidEdits.value = new Set();
  packIdTypes.value = new Map(
    packs.value.map((item) => [item.path, item.customId ? "custom" : "online"]),
  );
  packIdTypeEdits.value = new Set();
  // 等两张表都填好再启用快照预览，避免资源包加载前闪一下全部删除
  lastSnapshot.value = snapshot;
  // 可选标记跟着上次生成走：生成窗口关掉再开，服务端发布者的选择要还在
  optionalMods.value = new Set(
    (snapshot?.mods ?? []).filter((item) => item.optional).map((item) => item.path),
  );
  optionalPacks.value = new Set(
    (snapshot?.packs ?? []).filter((item) => item.optional).map((item) => item.path),
  );

  let dirsNext: ExportEntryDto[] = [];
  try {
    // 顶层目录也要递归统计大小，树里才有文件夹体积
    dirsNext = await api.listExportDirSized(uuid, "");
  } catch {
    // 读不到就当没有可同步的目录
  }
  if (seq !== loadSeq) return;
  let baseNext: ExportEntryDto[] = [];
  try {
    baseNext = await api.listExportInstanceDir(uuid, "");
  } catch {
    // 实例根目录读不到就当没有基础文件
  }
  if (seq !== loadSeq) return;
  baseEntries.value = baseNext.filter(baseEntryKept);
  // 保存的是勾选时的相对路径，可能展开到了 .minecraft 里面，不能按根条目过滤；
  // 隐藏的启动器元数据同时从勾选里去掉，免得看不见却仍被打进包
  pickedBase.value = new Set((meta?.baseFiles ?? []).filter((path) => !BASE_SKIP.includes(path)));
  baseArchive.value = meta?.baseArchive ?? "";
  baseArchiveType.value = meta?.baseArchiveType || "archive";
  baseMode.value = baseArchive.value.trim() ? "archive" : "package";

  configDirs.value = dirsNext.filter((entry) => entry.dir && !SKIP_DIRS.includes(entry.path));
  configChildren.value = new Map();
  configOpened.value = new Set();
  configLoading.value = new Set();

  const modes = new Map<string, ConfigMode>();
  configsRestored.value = Array.isArray(meta?.configs);
  if (Array.isArray(meta?.configs)) {
    // 生成过的实例按保存的方式恢复；没保存过的顶层目录保持不同步
    for (const entry of configDirs.value) modes.set(entry.path, "none");
    const roots = new Set(configDirs.value.map((entry) => entry.path));
    const restored = await Promise.all(
      meta.configs.map(async (item) => {
        const dir = item.dir.trim().replace(/\\/g, "/");
        if (!dir) return null;
        // 只恢复配置树里列得出来的目录：模组 / 日志这类运行目录不参与同步
        if (![...roots].some((root) => dir === root || dir.startsWith(`${root}/`))) return null;
        // 子目录可能已经被删掉：读不到就不恢复，免得生成时指着一个不存在的目录
        if (!roots.has(dir)) {
          try {
            await api.listExportDir(uuid, dir);
          } catch {
            return null;
          }
        }
        return [dir, normalizeConfigMode(item.mode)] as const;
      }),
    );
    if (seq !== loadSeq) return;
    for (const entry of restored) {
      if (entry) modes.set(entry[0], entry[1]);
    }
  } else {
    // 首次打开沿用老口径：顶层目录默认整包同步，kubejs 这类走逐文件
    for (const entry of configDirs.value) modes.set(entry.path, defaultConfigMode(entry.path));
  }
  configModes.value = modes;
  // 解压前删旧目录跟着上次生成走；没记过的按同步方式的默认值
  configDeleteOld.value = new Map(
    (meta?.configs ?? [])
      .filter((item) => item.deleteOld !== null)
      .map((item) => [item.dir, item.deleteOld as boolean]),
  );
  // 勾选与删除标记跟着上次生成走：发布者只排掉 / 删掉个别文件的设置要还在
  const excluded = new Set<string>();
  const deleted = new Set<string>();
  if (Array.isArray(meta?.configs)) {
    for (const item of meta.configs) {
      for (const path of item.exclude) excluded.add(path);
      for (const path of item.delete) deleted.add(path);
    }
  }
  configExcluded.value = excluded;
  configDeleted.value = deleted;
  // 上次生成后的文件对比：跨目录扫描，慢一点；失败就当没有对比
  configDiff.value = await api.getServerInstanceConfigDiff(uuid).catch(() => null);
  if (seq !== loadSeq) return;
  configQuery.value = "";
  configView.value = "normal";
  // 老版本把自定义文件单独存了一份：读的时候并进同一条一次更新列表
  const legacyCustom = (meta?.custom ?? [])
    .filter((item) => item.path.trim() && (item.action === "add" || item.action === "delete"))
    .map((item) => ({
      path: item.path.trim(),
      action: item.action as "add" | "delete",
      mode: item.content === null ? ("file" as const) : ("content" as const),
      local: "",
      text: item.content ?? "",
      generation: item.generation && item.generation > 0 ? item.generation : 1,
      enabled: true,
      optional: false,
      desc: "",
      archive: false,
      unpack: "",
      over: false,
      sha1: "",
      sha256: "",
    }));
  const known = new Set(updateOnce.value.map((item) => item.path));
  updateOnce.value = [
    ...updateOnce.value,
    ...legacyCustom.filter((item) => !known.has(item.path)),
  ];
  result.value = null;
  progress.value = null;
  changedPaths.value = new Set();
  } finally {
    if (seq === loadSeq) loading.value = false;
  }
}

/** 重新扫描实例根目录的基础文件；勾选保留，列表随根目录换一份 */
async function refreshBase() {
  const uuid = currentUuid.value;
  if (!uuid || busy.value || loading.value) return;
  loading.value = true;
  try {
    const next = await api.listExportInstanceDir(uuid, "");
    if (uuid !== currentUuid.value) return;
    baseEntries.value = next.filter(baseEntryKept);
    result.value = null;
    changedPaths.value = new Set();
  } catch (e) {
    showError(tErr(e));
  } finally {
    loading.value = false;
  }
}

/** 重新扫描模组：保留已有勾选与手填内容，新出现的文件默认勾上 */
async function refreshMods() {
  const uuid = currentUuid.value;
  if (!uuid || busy.value || loading.value) return;
  loading.value = true;
  try {
    const info = await api.getExportInfo(uuid);
    if (uuid !== currentUuid.value) return;
    const next = info.mods.filter((item) => !item.dir);
    const oldPaths = new Set(mods.value.map((item) => item.path));
    const nextPaths = new Set(next.map((item) => item.path));
    pickedMods.value = new Set(
      next
        .filter((item) => !oldPaths.has(item.path) || pickedMods.value.has(item.path))
        .map((item) => item.path),
    );
    for (const item of next) {
      if (oldPaths.has(item.path)) continue;
      modUrls.value.set(item.path, item.url ?? "");
      modPids.value.set(
        item.path,
        item.customId ? (item.customProjectId ?? "") : (item.modId ?? ""),
      );
      modFids.value.set(
        item.path,
        item.customId ? (item.customFileId ?? "") : (item.fileId ?? ""),
      );
      modIdTypes.value.set(item.path, item.customId ? "custom" : "online");
    }
    for (const path of [...modUrls.value.keys()]) {
      if (!nextPaths.has(path)) modUrls.value.delete(path);
    }
    for (const path of [...modPids.value.keys()]) {
      if (!nextPaths.has(path)) modPids.value.delete(path);
    }
    for (const path of [...modFids.value.keys()]) {
      if (!nextPaths.has(path)) modFids.value.delete(path);
    }
    for (const path of [...modIdTypes.value.keys()]) {
      if (!nextPaths.has(path)) modIdTypes.value.delete(path);
    }
    mods.value = next;
    result.value = null;
    changedPaths.value = new Set();
  } catch (e) {
    showError(tErr(e));
  } finally {
    loading.value = false;
  }
}

/** 重新扫描资源包：口径与模组相同 */
async function refreshPacks() {
  const uuid = currentUuid.value;
  if (!uuid || busy.value || loading.value) return;
  loading.value = true;
  try {
    const next = (await api.listExportDir(uuid, "resourcepacks")).filter((item) => !item.dir);
    if (uuid !== currentUuid.value) return;
    const oldPaths = new Set(packs.value.map((item) => item.path));
    const nextPaths = new Set(next.map((item) => item.path));
    pickedPacks.value = new Set(
      next
        .filter((item) => !oldPaths.has(item.path) || pickedPacks.value.has(item.path))
        .map((item) => item.path),
    );
    for (const item of next) {
      if (oldPaths.has(item.path)) continue;
      packUrls.value.set(item.path, item.url ?? "");
      packPids.value.set(
        item.path,
        item.customId ? (item.customProjectId ?? "") : (item.modId ?? ""),
      );
      packFids.value.set(
        item.path,
        item.customId ? (item.customFileId ?? "") : (item.fileId ?? ""),
      );
      packIdTypes.value.set(item.path, item.customId ? "custom" : "online");
    }
    for (const path of [...packUrls.value.keys()]) {
      if (!nextPaths.has(path)) packUrls.value.delete(path);
    }
    for (const path of [...packPids.value.keys()]) {
      if (!nextPaths.has(path)) packPids.value.delete(path);
    }
    for (const path of [...packFids.value.keys()]) {
      if (!nextPaths.has(path)) packFids.value.delete(path);
    }
    for (const path of [...packIdTypes.value.keys()]) {
      if (!nextPaths.has(path)) packIdTypes.value.delete(path);
    }
    packs.value = next;
    result.value = null;
    changedPaths.value = new Set();
  } catch (e) {
    showError(tErr(e));
  } finally {
    loading.value = false;
  }
}

/**
 * 重新扫描配置目录与改动对比
 *
 * 目录被删掉时连它的同步方式一起清掉，免得生成时指向不存在的路径；文件改动对比也重新算一遍。
 * 生成过的实例里，新出现的顶层目录按不同步处理，与第一次打开时的口径一致。
 */
async function refreshConfigs() {
  const uuid = currentUuid.value;
  if (!uuid || busy.value || loading.value) return;
  loading.value = true;
  try {
    let next: ExportEntryDto[] = [];
    try {
      next = (await api.listExportDirSized(uuid, "")).filter(
        (entry) => entry.dir && !SKIP_DIRS.includes(entry.path),
      );
    } catch {
      // 读不到就当没有可同步的目录
    }
    if (uuid !== currentUuid.value) return;
    configDirs.value = next;

    const roots = next.map((entry) => entry.path);
    const kept = (dir: string) => roots.some((root) => dir === root || dir.startsWith(`${root}/`));
    const modes = new Map<string, ConfigMode>();
    for (const [dir, mode] of configModes.value) {
      if (!kept(dir)) continue;
      // 子目录可能已经被删掉：读不到就不保留，免得生成时指着一个不存在的目录
      if (!roots.includes(dir)) {
        try {
          await api.listExportDir(uuid, dir);
        } catch {
          continue;
        }
      }
      modes.set(dir, mode);
    }
    if (uuid !== currentUuid.value) return;
    if (configsRestored.value) {
      for (const entry of next) {
        if (!modes.has(entry.path)) modes.set(entry.path, "none");
      }
    }
    configModes.value = modes;
    configDeleteOld.value = new Map([...configDeleteOld.value].filter(([dir]) => kept(dir)));
    configChildren.value = new Map();
    configOpened.value = new Set();
    configDiff.value = await api.getServerInstanceConfigDiff(uuid).catch(() => null);
    if (uuid !== currentUuid.value) return;
    result.value = null;
    changedPaths.value = new Set();
  } finally {
    loading.value = false;
  }
}

/** 切到某个实例 */
function focusInstance(uuid: string) {
  if (!instances.value.some((i) => i.uuid === uuid)) return;
  const changed = currentUuid.value !== uuid;
  currentUuid.value = uuid;
  const inst = instances.value.find((i) => i.uuid === uuid);
  if (inst) name.value = inst.name;
  // 切回来还是同一个实例时不重铺，别把用户刚挑好的东西清掉
  if (changed) void loadInstance(uuid);
}

/** 下拉换实例 */
function pickInstance(uuid: string) {
  // 选了同一个实例不用重铺：用户刚挑好的模组 / 配置目录不能被清掉
  if (currentUuid.value === uuid) return;
  currentUuid.value = uuid;
  const inst = current.value;
  if (inst) name.value = inst.name;
  void loadInstance(uuid);
}

/** 定位到 openWindow 带入的目标实例 */
function applyTarget() {
  const uuid = targetUuid();
  if (uuid && instances.value.some((i) => i.uuid === uuid)) focusInstance(uuid);
}

/** 清掉目标实例与它带出来的勾选：实例没了，界面上不能留着上一份快照 */
function clearInstance() {
  // 在途的加载结果作废，否则它回来又会把已删实例的数据铺上
  loadSeq += 1;
  currentUuid.value = "";
  name.value = "";
  mods.value = [];
  baseEntries.value = [];
  pickedBase.value = new Set();
  baseArchive.value = "";
  baseArchiveType.value = "archive";
  baseMode.value = "package";
  pickedMods.value = new Set();
  optionalMods.value = new Set();
  optionalPacks.value = new Set();
  modUrls.value = new Map();
  modPids.value = new Map();
  modFids.value = new Map();
  modIdEdits.value = new Set();
  modPidEdits.value = new Set();
  modIdTypes.value = new Map();
  modIdTypeEdits.value = new Set();
  lockedProjectIds.value = new Set();
  packs.value = [];
  pickedPacks.value = new Set();
  packUrls.value = new Map();
  packPids.value = new Map();
  packFids.value = new Map();
  packIdEdits.value = new Set();
  packPidEdits.value = new Set();
  packIdTypes.value = new Map();
  packIdTypeEdits.value = new Set();
  configModes.value = new Map();
  configDeleteOld.value = new Map();
  configExcluded.value = new Set();
  configDeleted.value = new Set();
  modTexts.value = new Map();
  modQuery.value = "";
  packQuery.value = "";
  packView.value = "normal";
  modView.value = "normal";
  configDiff.value = null;
  configsRestored.value = false;
  configQuery.value = "";
  configView.value = "normal";
  updateOnce.value = [];
  configDirs.value = [];
  configChildren.value = new Map();
  configOpened.value = new Set();
  configLoading.value = new Set();
  result.value = null;
  lastSnapshot.value = null;
  progress.value = null;
  changedPaths.value = new Set();
}

/** 重新拉实例列表并定位目标实例；当前实例被删掉时落到第一个 */
async function syncInstances() {
  try {
    // 服务器实例本身已经是同步结果，不能再当源实例导出
    instances.value = (await api.getInstances()).filter((item) => item.modpackType !== "serverpack");
  } catch (e) {
    console.error("[ServerInstanceWindow] 读取实例列表失败", e);
    return;
  }
  // 当前实例可能在别的窗口里被删掉了：先清空再重新定位，别留一个不存在的选中项
  if (currentUuid.value && !instances.value.some((i) => i.uuid === currentUuid.value)) {
    clearInstance();
  }
  const uuid = targetUuid();
  if (uuid && instances.value.some((i) => i.uuid === uuid)) {
    focusInstance(uuid);
    return;
  }
  if (!currentUuid.value && instances.value.length) focusInstance(instances.value[0].uuid);
}

/** 选一个输出文件夹 */
async function pickFolder() {
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("serverInstance.folder"),
      directory: true,
      multiple: false,
    });
    if (typeof picked === "string") folder.value = picked;
  } catch (e) {
    showError(tErr(e));
  }
}

/**
 * 从本机任意位置挑一个文件，作为一次更新的添加来源
 *
 * 只记路径，生成时复制进输出文件夹；客户端上的目标路径用上面那行填，
 * 没填时默认用文件名放到游戏目录根下。
 *
 * - `index`: 一次更新条目的下标
 */
async function pickOnceLocalFile(index: number) {
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("serverInstance.oncePickLocal"),
      multiple: false,
      directory: false,
    });
    if (typeof picked !== "string") return;
    const entry = updateOnce.value[index];
    entry.local = picked;
    if (!entry.path.trim()) {
      entry.path = picked.replace(/\\/g, "/").split("/").pop() ?? "";
    }
  } catch (e) {
    showError(tErr(e));
  }
}

/**
 * 从实例的游戏目录里挑一个一次更新文件
 *
 * 选完把绝对路径转成相对游戏目录的写法；选在目录外的文件不认。
 *
 * - `index`: 一次更新条目的下标
 */
async function pickOnceFile(index: number) {
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const dir = await api.getServerInstanceGameDir(currentUuid.value);
    const picked = await open({
      title: t("serverInstance.oncePick"),
      defaultPath: dir,
      multiple: false,
      directory: false,
    });
    if (typeof picked !== "string") return;
    const root = dir.replace(/\\/g, "/").replace(/\/+$/, "") + "/";
    const file = picked.replace(/\\/g, "/");
    if (!file.toLocaleLowerCase().startsWith(root.toLocaleLowerCase())) {
      showError(t("serverInstance.onceOutside"));
      return;
    }
    updateOnce.value[index].path = file.slice(root.length);
  } catch (e) {
    showError(tErr(e));
  }
}

/** 生成成功后重读已保存编号：新条目从这一轮开始锁项目编号 */
async function refreshSavedIds() {
  if (!currentUuid.value) return;
  try {
    const list = await api.getServerInstanceIds(currentUuid.value);
    const byPath = new Map(list.map((item) => [item.path, item]));
    lockedProjectIds.value = new Set(byPath.keys());
    modPids.value = new Map(
      mods.value.map((item) => [
        item.path,
        item.customId
          ? (byPath.get(item.path)?.projectId ?? modPids.value.get(item.path) ?? "")
          : (modPids.value.get(item.path) ?? item.modId ?? ""),
      ]),
    );
    modFids.value = new Map(
      mods.value.map((item) => [
        item.path,
        item.customId
          ? (byPath.get(item.path)?.fileId ?? modFids.value.get(item.path) ?? "")
          : (modFids.value.get(item.path) ?? item.fileId ?? ""),
      ]),
    );
    packPids.value = new Map(
      packs.value.map((item) => [
        item.path,
        item.customId
          ? (byPath.get(item.path)?.projectId ?? packPids.value.get(item.path) ?? "")
          : (packPids.value.get(item.path) ?? item.modId ?? ""),
      ]),
    );
    packFids.value = new Map(
      packs.value.map((item) => [
        item.path,
        item.customId
          ? (byPath.get(item.path)?.fileId ?? packFids.value.get(item.path) ?? "")
          : (packFids.value.get(item.path) ?? item.fileId ?? ""),
      ]),
    );
  } catch {
    // 读不到就保留当前值；下一轮生成仍由后端锁定项目编号
  }
}

/** 检查当前表格里是否有重复的自定义项目编号 */
function hasDuplicateProjectId(): boolean {
  const seen = new Map<string, boolean>();
  for (const row of mods.value) {
    if (!isCustomType(row.path, row.customId)) continue;
    const projectId = displayId((modPids.value.get(row.path) ?? "").trim());
    if (!projectId) continue;
    const edited = modPidEdits.value.has(row.path);
    if (seen.has(projectId)) {
      if (edited || seen.get(projectId)) return true;
    } else {
      seen.set(projectId, edited);
    }
  }
  for (const row of packs.value) {
    if (!isPackCustomType(row.path, row.customId)) continue;
    const projectId = displayId((packPids.value.get(row.path) ?? "").trim());
    if (!projectId) continue;
    const edited = packPidEdits.value.has(row.path);
    if (seen.has(projectId)) {
      if (edited || seen.get(projectId)) return true;
    } else {
      seen.set(projectId, edited);
    }
  }
  return false;
}

/**
 * 按当前填表与勾选拼出生成选项，生成与导出服务器包共用
 *
 * # 返回值
 *
 * 生成选项，见 `ServerInstanceOptionsDto`
 */
function buildOptions(): ServerInstanceOptionsDto {
  return {
    folder: folder.value.trim(),
    url: url.value.trim(),
    name: name.value.trim(),
    version: version.value.trim(),
    text: text.value.trim(),
    mods: [...pickedMods.value].map((path) => {
      const edited = modIdEdits.value.has(path);
      const row = mods.value.find((item) => item.path === path);
      return {
        path,
        exclude: false,
        url: urlOf(path),
        text: modTextOf(path),
        pid: edited ? modPidOf(path) : "",
        fid: edited ? modFidOf(path) : "",
        custom: isCustomType(path, row?.customId ?? false),
        edited,
        typeChanged: modIdTypeEdits.value.has(path),
        optional: optionalMods.value.has(path),
      };
    }),
    // 被上级递归方式覆盖的子目录不重复下发，交给上级那一条；
    // 不同步的条目也要带上——父目录整包时靠它把这块子目录从压缩包里排出去
    configs: [...configModes.value]
      .filter(([path, mode]) => configEmits(path, mode))
      .map(([dir, mode]) => ({
        dir,
        mode,
        // 压缩包解压前先删旧目录；界面上的勾选，删除目录恒为真
        deleteOld: configDeleteOldOf(dir),
        // 只把这条目录负责的范围里的取消勾选传下去，子目录自己的条目另算
        exclude: [...configExcluded.value].filter(
          (path) => path === dir || path.startsWith(`${dir}/`),
        ),
        // 删除标记只跟着文件的实际归属下发，避免父目录重复带一份
        delete: [...configDeleted.value].filter(
          (path) => configFileOwner(path)?.dir === dir,
        ),
      })),
    custom: [],
    baseFiles: [...pickedBase.value],
    baseArchive: baseMode.value === "archive" ? baseArchive.value.trim() : "",
    baseArchiveType: baseMode.value === "archive" ? baseArchiveType.value : "",
    sources: sources.value.map((item) => item.trim()).filter(Boolean),
    mirrors: mirrors.value
      .map((item) => ({ from: item.from.trim(), to: item.to.trim() }))
      .filter((item) => item.to),
    chunkThreshold: chunkThreshold.value,
    chunkSize: chunkSize.value > 0 ? Math.min(8, chunkSize.value) : 8,
    updateOnce: updateOnce.value
      .map((item) => ({
        file: item.path.trim(),
        generation: item.generation,
        enabled: item.enabled,
        action: item.action,
        // 删除条目只带路径与校验哈希，不写内容
        content: item.action === "add" && item.mode === "content" ? item.text : null,
        local: item.action === "add" && item.mode === "local" ? item.local.trim() : "",
        optional: item.action === "add" && item.optional,
        sha1: item.action === "delete" ? item.sha1.trim() : "",
        sha256: item.action === "delete" ? item.sha256.trim() : "",
        // 说明跟着添加条目走；删除条目没有
        text: item.action === "add" ? item.desc.trim() : "",
        archive: item.action === "add" && item.archive,
        unpack: item.action === "add" && item.archive ? item.unpack.trim() : "",
        over: item.action === "add" && item.archive ? item.over : false,
      }))
      .filter((item) => item.file),
    resourcePacks: packs.value
      .filter((row) => pickedPacks.value.has(row.path))
      .map((row) => {
        const edited = packIdEdits.value.has(row.path);
        return {
          path: row.path,
          exclude: false,
          url: packUrlOf(row.path),
          pid: edited ? packPidOf(row.path) : "",
          fid: edited ? packFidOf(row.path) : "",
          text: modTextOf(row.path),
          custom: isPackCustomType(row.path, row.customId),
          edited,
          typeChanged: packIdTypeEdits.value.has(row.path),
          optional: optionalPacks.value.has(row.path),
        };
      }),
  };
}

/** 开始生成，进度经 server-instance-progress 上报 */
async function generate() {
  if (busy.value || packing.value || !ready.value) return;
  if (hasDuplicateProjectId()) {
    showError(t("err.serverInstanceProjectIdDuplicate"));
    return;
  }
  busy.value = true;
  result.value = null;
  progress.value = null;
  changedPaths.value = new Set();
  section.value = "start";
  try {
    result.value = await api.generateServerInstance(currentUuid.value, buildOptions());
    changedPaths.value = new Set(result.value.changed);
    await refreshSavedIds();
    const snapshot = await api.getServerInstanceSnapshot(currentUuid.value).catch(() => null);
    if (snapshot) lastSnapshot.value = snapshot;
    showToast(t("serverInstance.done", { path: folder.value.trim() }));
  } catch (e) {
    showError(tErr(e));
  } finally {
    busy.value = false;
  }
}

/**
 * 把当前实例导出成服务器包 zip
 *
 * 导出前要先生成过一次：包里会附带生成出来的 `server.json`，没有时后端直接报错。
 *
 * - `complete`: 为 true 时导出完整服务器包，否则只带基础文件
 */
async function exportPack(complete: boolean) {
  if (busy.value || packing.value || !ready.value) return;
  let picked: string | null;
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    picked = await save({
      title: t("serverInstance.packSaveTitle"),
      defaultPath: `${name.value || "server"}-${complete ? "full" : "server"}.zip`,
      filters: [{ name: "zip", extensions: ["zip"] }],
    });
  } catch (e) {
    showError(tErr(e));
    return;
  }
  if (!picked) return;
  packing.value = true;
  progress.value = null;
  try {
    await api.exportServerPack(currentUuid.value, buildOptions(), picked, complete);
    showToast(t("serverInstance.packSaved", { file: picked }));
  } catch (e) {
    showError(tErr(e));
  } finally {
    packing.value = false;
  }
}

// 兼容旧的切回刷新入口（现为空实现）；每次进入页面由 onMounted 拉取列表与定位
useWindowRefresh(() => {
  if (!busy.value) {
    result.value = null;
    progress.value = null;
  }
  return syncInstances();
});

// 实例在别的窗口里被增删改（删掉的那个）→ 下拉与勾选跟着变
useInstanceChange(syncInstances);

// 已经停在本窗口时又被打开：openWindow 只更新参数、不换组件，跟着参数换实例
watch(() => windowParams.value.uuid, applyTarget);

// 生成后改了勾选，旧结果就不再代表当前选择；清掉后走快照预览
watch([pickedMods, pickedPacks], () => {
  if (result.value) {
    result.value = null;
    changedPaths.value = new Set();
  }
});

// 切到网络压缩包就不再用基础文件：清掉旧勾选，界面上不留下已选数量
watch(baseMode, (value) => {
  if (value === "archive") pickedBase.value = new Set();
});

onMounted(async () => {
  await syncInstances();

  unlistenProgress = await onServerInstanceProgress((p) => {
    progress.value = p;
  });
  unlistenFocus = await onServerInstanceFocus((uuid) => {
    if (instances.value.some((i) => i.uuid === uuid)) focusInstance(uuid);
  });
});

onBeforeUnmount(() => {
  unlistenProgress?.();
  unlistenFocus?.();
});

  return {
    instances, currentUuid, section, sections, busy, loading, refreshMods, refreshPacks,
    name, version, text, url, folder, pickFolder,
    sources, mirrors, chunkOn, chunkThreshold, chunkSize, updateOnce, pickOnceFile,
    baseEntries, pickedBase, baseArchive, baseArchiveType, baseMode, pickAllBase, toggleBase, refreshBase,
    mods, modsShown, modQuery, modView, modGroups, pickedMods, pickAllMods, toggled, modPidOf, modFidOf, setModId, baseName,
    modIdTypeOf, isCustomType, setModIdType,
    optionalMods, optionalOf, toggleModOptional,
    optionalPacks, optionalPackOf, togglePackOptional,
    urlOf, setModUrl, modTextOf, setModText, lockedProjectIds, changedPaths,
    packs, packsShown, packQuery, packView, packGroups, pickedPacks, pickAllPacks, packPidOf, packFidOf, packUrlOf,
    setPackId, setPackUrl, packIdTypeOf, isPackCustomType, setPackIdType,
    configDirs, configModes, configRows, configCount, configModeOf, configAncestorLock,
    configDiff, configView, configQuery, configRowChange, configSearchRows, configGroups,
    addOnceEntry, removeOnceEntry, pickOnceLocalFile,
    configDeleteLocked, configFileState, setConfigFile, setConfigFileAction, toggleConfigFile,
    configDirOn, configDirEditable, setConfigDir,
    configDeleteOldOf, setConfigDeleteOld, configArchiveOwner, configRowDeleteOld,
    configUnderRecursive, configModeSelect,
    setAllConfigs, setConfigMode,
    toggleConfigExpand, isConfigOpen, isConfigLoading, refreshConfigs,
    pickInstance, openGuide,
    current, ready, pickedCount, generate, exportPack, packing, percent, progress, result,
    modChanges, addedMods, removedMods, modifiedMods,
    packChanges, addedPacks, removedPacks, modifiedPacks,
  };
}
