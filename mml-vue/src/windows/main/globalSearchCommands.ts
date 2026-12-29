// 主窗口 / 资源管理 / 设置共用的全局搜索指令清单
//
// 指令尽量覆盖应用里的常用入口：当前实例的文件夹与操作、资源管理各分类、全局窗口导航、
// 设置标签页，以及设置搜索索引里的每一项。没有选中实例时，依赖实例的指令置灰；
// 全局窗口、启动器文件夹与设置项不依赖实例，始终可执行。
// 三个窗口共用同一套指令：其它窗口不传主窗口专属操作（启动、重命名等），
// 但文件夹、资源管理分类、窗口导航与设置项都在，保证搜索体验一致。

import { api, openInstanceDir, openResourceFolder } from "../../lib/api";
import { commands, type GroupDto, type InstanceInfoDto } from "../../lib/bindings";
import { showError } from "../../lib/errorDialog";
import type { GlobalSearchCommand } from "../../lib/globalSearch";
import { t, tErr } from "../../lib/i18n";
import type { GlyphName } from "../../components/ui/glyphs";
import { openWindow } from "../windowManager";
import type { WindowKind } from "../registry";
import { settingsEntries } from "../settings/search";
import { SETTINGS_TABS } from "../settings/types";
import { RESOURCE_CATEGORIES, type CategoryId } from "../resource/types";

/** 全局搜索里需要主窗口自己执行的动作 */
export type GlobalSearchActionId =
  | "launch"
  | "stop"
  | "cancelLaunch"
  | "cancelPrepare"
  | "launchDebugger"
  | "manageResource"
  | "addResource"
  | "viewMods"
  | "viewLog"
  | "editConfig"
  | "export"
  | "cloudSync"
  | "serverInstance"
  | "openServerPack"
  | "shortcut"
  | "copy"
  | "rename"
  | "delete"
  | "changeIcon"
  | "clearBlockIcon"
  | "clearCustomIcon";

/** 主窗口当前的运行状态，用来决定启动 / 取消类指令是否可执行 */
export interface GlobalSearchAvailability {
  /** 现在能否启动：未运行、未在启动 / 补全、未被离线限制挡住 */
  launch: boolean;
  /** 现在能否打开调试启动：平台支持且启动附加动作可用 */
  debugger: boolean;
  /** 正在启动，可执行「取消启动」 */
  launching: boolean;
  /** 正在补全文件，可执行「取消补全」 */
  preparing: boolean;
}

/** 全局搜索上下文里的实例，只需要 uuid、显示名与是否为服务器包实例 */
export interface GlobalSearchInstance {
  /** 实例 uuid */
  uuid: string;
  /** 实例显示名 */
  name: string;
  /** 整合包来源；服务器包实例不提供「生成服务器实例」 */
  modpackType?: string | null;
}

/** 主窗口专属的实例动作：只有主窗口传，其它窗口不显示这些指令 */
export interface GlobalSearchMainActions {
  /** 主窗口当前选中的实例 */
  instance: InstanceInfoDto | null;
  /** 执行主窗口实例动作（启动、重命名等） */
  run: (id: GlobalSearchActionId) => void | Promise<void>;
  /** 主窗口当前运行状态，决定启动 / 取消类指令是否可用 */
  availability: GlobalSearchAvailability;
  /** 主窗口实例列表，用于搜索实例 */
  instances?: InstanceInfoDto[];
  /** 主窗口分组列表，用于搜索分组 */
  groups?: GroupDto[];
  /** 实例所在分组的 uuid，用于分组计数与实例副标题 */
  groupIdOf?: (instance: InstanceInfoDto) => string;
  /** 实例所在分组的显示名，用于实例副标题 */
  groupNameOf?: (instance: InstanceInfoDto) => string;
  /** 选中某个实例 */
  selectInstance?: (uuid: string) => void;
  /** 展开并定位某个分组 */
  revealGroup?: (groupId: string) => void;
  /** 展开实例设置并定位到某个设置项 */
  revealSetting?: (anchor: string) => void;
}

/** 构建全局搜索指令的上下文 */
export interface GlobalSearchContext {
  /** 当前窗口锁定的实例；没有时传 null，依赖实例的指令置灰 */
  instance?: GlobalSearchInstance | null;
  /** 主窗口专属动作；只有主窗口传，其它窗口不传则不出这些指令 */
  main?: GlobalSearchMainActions;
  /** 资源管理窗口里直接切分类；不传则打开 / 聚焦资源管理窗口 */
  openResource?: (category: CategoryId) => void;
}

/** 打开文件夹指令的落点类型 */
type FolderTarget =
  | { type: "instance" }
  | { type: "resource"; kind: string }
  | { type: "logs" }
  | { type: "local"; id: "cache" | "download" | "instances" | "java" };

/** 一条打开文件夹指令的静态定义 */
interface FolderCommandDef {
  /** 指令唯一 id */
  id: string;
  /** 标题文案键 */
  titleKey: string;
  /** 左侧图标 */
  icon: GlyphName;
  /** 打开哪里 */
  target: FolderTarget;
  /** 是否依赖当前选中的实例 */
  needsInstance: boolean;
  /** 搜索别名：中英文关键词，标题与「打开文件夹」由构建时自动补 */
  keywords: string[];
}

/** 一条实例动作指令的静态定义 */
interface InstanceActionDef {
  /** 交给主窗口执行的动作 id */
  action: GlobalSearchActionId;
  /** 标题文案键 */
  titleKey: string;
  /** 左侧图标 */
  icon: GlyphName;
  /** 搜索别名：中英文关键词 */
  keywords: string[];
  /** 当前实例是否满足显示 / 可执行条件；缺省为始终可执行 */
  when?: (instance: InstanceInfoDto, availability: GlobalSearchAvailability) => boolean;
}

/** 一条全局导航指令的静态定义 */
interface NavCommandDef {
  /** 目标窗口 */
  kind: WindowKind;
  /** 标题文案键 */
  titleKey: string;
  /** 左侧图标 */
  icon: GlyphName;
  /** 搜索别名：中英文关键词 */
  keywords: string[];
}

/** 打开文件夹：当前实例目录、游戏根目录、各类资源目录与日志目录 */
const INSTANCE_FOLDER_DEFS: FolderCommandDef[] = [
  {
    id: "openInstanceFolder",
    titleKey: "globalSearch.openInstanceFolder",
    icon: "folder",
    target: { type: "instance" },
    needsInstance: true,
    keywords: ["instance", "instance folder", "instance directory", "实例", "实例目录", "游戏实例"],
  },
  {
    id: "openGameFolder",
    titleKey: "globalSearch.openGameFolder",
    icon: "folder",
    target: { type: "resource", kind: "servers" },
    needsInstance: true,
    keywords: [".minecraft", "game", "game folder", "game directory", "游戏", "游戏目录", "游戏根目录"],
  },
  {
    id: "openModsFolder",
    titleKey: "globalSearch.openModsFolder",
    icon: "package",
    target: { type: "resource", kind: "mods" },
    needsInstance: true,
    keywords: ["mod", "mods", "mod folder", "mods folder", "模组", "模组目录"],
  },
  {
    id: "openSavesFolder",
    titleKey: "globalSearch.openSavesFolder",
    icon: "archive",
    target: { type: "resource", kind: "saves" },
    needsInstance: true,
    keywords: ["save", "saves", "world", "worlds", "存档", "世界"],
  },
  {
    id: "openResourcepacksFolder",
    titleKey: "globalSearch.openResourcepacksFolder",
    icon: "palette",
    target: { type: "resource", kind: "resourcepacks" },
    needsInstance: true,
    keywords: ["resource pack", "resource packs", "resourcepacks", "资源包"],
  },
  {
    id: "openShaderpacksFolder",
    titleKey: "globalSearch.openShaderpacksFolder",
    icon: "sun",
    target: { type: "resource", kind: "shaderpacks" },
    needsInstance: true,
    keywords: ["shader", "shaders", "shader pack", "shader packs", "shaderpacks", "光影", "光影包"],
  },
  {
    id: "openScreenshotsFolder",
    titleKey: "globalSearch.openScreenshotsFolder",
    icon: "image",
    target: { type: "resource", kind: "screenshots" },
    needsInstance: true,
    keywords: ["screenshot", "screenshots", "截图"],
  },
  {
    id: "openSchematicsFolder",
    titleKey: "globalSearch.openSchematicsFolder",
    icon: "cube",
    target: { type: "resource", kind: "schematics" },
    needsInstance: true,
    keywords: ["schematic", "schematics", "结构", "结构文件"],
  },
  {
    id: "openLogsFolder",
    titleKey: "globalSearch.openLogsFolder",
    icon: "log",
    target: { type: "logs" },
    needsInstance: true,
    keywords: ["log", "logs", "log folder", "logs folder", "日志", "日志目录"],
  },
];

/** 打开启动器自己的本地文件夹，不依赖选中实例 */
const LAUNCHER_FOLDER_DEFS: FolderCommandDef[] = [
  {
    id: "openLauncherInstancesFolder",
    titleKey: "globalSearch.openLauncherInstancesFolder",
    icon: "archive",
    target: { type: "local", id: "instances" },
    needsInstance: false,
    keywords: ["instances", "instance folder", "instances folder", "实例", "实例列表", "所有实例"],
  },
  {
    id: "openLauncherDownloadsFolder",
    titleKey: "globalSearch.openLauncherDownloadsFolder",
    icon: "download",
    target: { type: "local", id: "download" },
    needsInstance: false,
    keywords: ["download", "downloads", "downloads folder", "下载", "下载内容"],
  },
  {
    id: "openLauncherCacheFolder",
    titleKey: "globalSearch.openLauncherCacheFolder",
    icon: "box",
    target: { type: "local", id: "cache" },
    needsInstance: false,
    keywords: ["cache", "cache folder", "缓存", "缓存目录"],
  },
  {
    id: "openLauncherJavaFolder",
    titleKey: "globalSearch.openLauncherJavaFolder",
    icon: "coffee",
    target: { type: "local", id: "java" },
    needsInstance: false,
    keywords: ["java", "java runtime", "java runtimes", "java folder", "java 运行时"],
  },
];

/** 当前实例可执行的动作 */
const INSTANCE_ACTION_DEFS: InstanceActionDef[] = [
  {
    action: "launch",
    titleKey: "launch.play",
    icon: "play",
    keywords: ["launch", "start", "play", "run", "启动", "开始游戏", "运行"],
    when: (inst, availability) => !inst.running && availability.launch,
  },
  {
    action: "stop",
    titleKey: "launch.stop",
    icon: "stop",
    keywords: ["stop", "close", "kill", "shutdown", "停止", "关闭游戏", "结束"],
    when: (inst) => inst.running,
  },
  {
    action: "cancelLaunch",
    titleKey: "launch.cancel",
    icon: "close",
    keywords: ["cancel", "cancel launch", "取消", "取消启动"],
    when: (_inst, availability) => availability.launching,
  },
  {
    action: "cancelPrepare",
    titleKey: "launch.cancelPrepare",
    icon: "close",
    keywords: ["cancel", "cancel download", "取消", "取消补全"],
    when: (_inst, availability) => availability.preparing,
  },
  {
    action: "launchDebugger",
    titleKey: "debugger.entry",
    icon: "terminal",
    keywords: ["debug", "debugger", "renderdoc", "nsight", "jvm debug", "调试", "调试器"],
    when: (_inst, availability) => availability.debugger,
  },
  {
    action: "manageResource",
    titleKey: "globalSearch.manageResource",
    icon: "package",
    keywords: ["resource manager", "resources", "resource", "资源管理", "管理资源"],
  },
  {
    action: "addResource",
    titleKey: "globalSearch.addResource",
    icon: "plus",
    keywords: ["add resource", "add resources", "download resources", "添加资源", "下载资源"],
  },
  {
    action: "viewMods",
    titleKey: "actions.viewMods",
    icon: "package",
    keywords: ["mods", "mod", "view mods", "manage mods", "模组", "查看模组", "管理模组"],
  },
  {
    action: "viewLog",
    titleKey: "actions.viewLog",
    icon: "log",
    keywords: ["log", "logs", "view logs", "instance logs", "open logs", "日志", "实例日志"],
  },
  {
    action: "editConfig",
    titleKey: "actions.editConfig",
    icon: "sliders",
    keywords: ["config", "config file", "edit config", "configuration", "配置", "配置文件", "编辑配置"],
  },
  {
    action: "export",
    titleKey: "actions.export",
    icon: "export",
    keywords: ["export", "export instance", "backup instance", "导出", "导出实例", "备份实例"],
  },
  {
    action: "cloudSync",
    titleKey: "globalSearch.openCloudSync",
    icon: "cloud",
    keywords: ["cloud", "cloud sync", "sync", "云同步", "实例云同步"],
  },
  {
    action: "serverInstance",
    titleKey: "actions.serverInstance",
    icon: "server",
    keywords: ["server instance", "server pack", "generate server", "服务器实例", "生成服务器实例", "服务端"],
  },
  {
    action: "openServerPack",
    titleKey: "winTitle.serverPack",
    icon: "export",
    keywords: ["server pack", "export server pack", "服务器包", "导出服务器包"],
  },
  {
    action: "shortcut",
    titleKey: "actions.shortcut",
    icon: "export",
    keywords: ["shortcut", "desktop", "快捷方式", "桌面快捷方式"],
  },
  {
    action: "copy",
    titleKey: "actions.copyInstance",
    icon: "copy",
    keywords: ["copy", "duplicate", "clone", "复制", "复制实例", "克隆"],
  },
  {
    action: "rename",
    titleKey: "actions.rename",
    icon: "pencil",
    keywords: ["rename", "重命名", "改名"],
  },
  {
    action: "delete",
    titleKey: "actions.delete",
    icon: "trash",
    keywords: ["delete", "remove", "删除", "删除实例"],
  },
  {
    action: "changeIcon",
    titleKey: "actions.changeIcon",
    icon: "image",
    keywords: ["icon", "change icon", "pick image", "图标", "修改图标", "更换图标"],
  },
  {
    action: "clearBlockIcon",
    titleKey: "actions.blockIconClear",
    icon: "close",
    keywords: ["block icon", "clear block icon", "方块图标", "移除方块图标"],
    when: (inst) => inst.blockIcon === true,
  },
  {
    action: "clearCustomIcon",
    titleKey: "actions.customIconClear",
    icon: "close",
    keywords: ["custom icon", "clear custom icon", "自定义图标", "移除自定义图标"],
    when: (inst) => inst.customIcon === true,
  },
];

/** 全局窗口导航：不依赖选中实例 */
const NAV_COMMAND_DEFS: NavCommandDef[] = [
  {
    kind: "settings",
    titleKey: "winTitle.settings",
    icon: "gear",
    keywords: ["settings", "options", "preferences", "设置", "偏好设置"],
  },
  {
    kind: "stats",
    titleKey: "features.stats",
    icon: "bars",
    keywords: ["stats", "statistics", "playtime", "统计", "游戏统计", "游玩时间"],
  },
  {
    kind: "collect",
    titleKey: "features.collect",
    icon: "star",
    keywords: ["collect", "favorites", "favourites", "收藏", "资源收藏"],
  },
  {
    kind: "help",
    titleKey: "features.help",
    icon: "document",
    keywords: ["help", "manual", "docs", "documentation", "帮助", "帮助手册", "手册"],
  },
  {
    kind: "account",
    titleKey: "winTitle.account",
    icon: "user",
    keywords: ["account", "accounts", "login", "账户", "账户管理", "登录"],
  },
  {
    kind: "add",
    titleKey: "winTitle.add",
    icon: "plus",
    keywords: ["add instance", "new instance", "create instance", "添加实例", "新建实例", "创建实例"],
  },
  {
    kind: "add_modpack",
    titleKey: "winTitle.addModpack",
    icon: "archive",
    keywords: ["add modpack", "modpack", "download modpack", "添加整合包", "下载整合包", "整合包"],
  },
  {
    kind: "download",
    titleKey: "features.download",
    icon: "download",
    keywords: ["download", "downloads", "tasks", "下载", "下载管理", "下载任务"],
  },
  {
    kind: "downloaded_resources",
    titleKey: "winTitle.downloadedResources",
    icon: "archive",
    keywords: ["downloaded", "downloaded resources", "resources", "已下载", "已下载资源"],
  },
  {
    kind: "java_download",
    titleKey: "winTitle.javaDownload",
    icon: "coffee",
    keywords: ["java", "download java", "jdk", "jre", "下载 java", "java 下载"],
  },
  {
    kind: "lobby",
    titleKey: "winTitle.lobby",
    icon: "globe",
    keywords: ["lobby", "multiplayer", "联机", "联机大厅", "多人游戏"],
  },
  {
    kind: "block",
    titleKey: "winTitle.block",
    icon: "cube",
    keywords: ["block", "blocks", "block list", "方块", "方块列表"],
  },
  {
    kind: "openlist",
    titleKey: "winTitle.openlist",
    icon: "server",
    keywords: ["openlist", "onedrive", "google drive", "googledrive", "file source", "file sources", "文件源", "网盘", "谷歌云盘", "谷歌网盘"],
  },
];

/** 当前实例的动作指令：需要主窗口执行 */
function instanceActions(
  main: GlobalSearchMainActions,
): GlobalSearchCommand[] {
  const { instance, run: runAction, availability } = main;
  const group = t("globalSearch.groupInstance");
  return INSTANCE_ACTION_DEFS.map((def) => ({
    id: `action:${def.action}`,
    title: t(def.titleKey),
    subtitle: instance?.name ?? "",
    matchSubtitle: false,
    group,
    icon: def.icon,
    keywords: [t("globalSearch.aliasAction"), ...def.keywords],
    enabled: !!instance && (def.when ? def.when(instance, availability) : true),
    run: async () => {
      if (!instance) return;
      try {
        await runAction(def.action);
      } catch (e) {
        showError(tErr(e));
      }
    },
  }));
}

/** 一条直接在其它窗口打开的实例功能窗口指令 */
interface WindowLinkDef {
  /** 指令唯一 id */
  id: string;
  /** 标题文案键 */
  titleKey: string;
  /** 左侧图标 */
  icon: GlyphName;
  /** 目标窗口 */
  kind: WindowKind;
  /** 资源管理窗口要带上的分类 */
  category?: CategoryId;
  /** 搜索别名：中英文关键词 */
  keywords: string[];
  /** 服务器包实例不提供该项 */
  skipForServerPack?: boolean;
}

/** 一条实例设置项的搜索定义：命中后展开实例设置并滚到对应行 */
interface InstanceSettingDef {
  /** 指令唯一 id */
  id: string;
  /** 标题文案键 */
  titleKey: string;
  /** 左侧图标 */
  icon: GlyphName;
  /** 设置面板里的 DOM 锚点 id */
  anchor: string;
  /** 搜索别名：中英文关键词 */
  keywords: string[];
}

/** 主窗口实例设置里可搜索的设置项 */
const INSTANCE_SETTING_DEFS: InstanceSettingDef[] = [
  {
    id: "windowSize",
    titleKey: "args.windowSize",
    icon: "maximize",
    anchor: "inst-setting-window-size",
    keywords: ["窗口大小", "分辨率", "全屏", "window size", "resolution", "fullscreen", "width", "height", "宽", "高"],
  },
  {
    id: "memory",
    titleKey: "args.memory",
    icon: "bars",
    anchor: "inst-setting-memory",
    keywords: ["内存", "内存大小", "最小内存", "最大内存", "memory", "ram"],
  },
  {
    id: "java",
    titleKey: "args.java",
    icon: "coffee",
    anchor: "inst-setting-java",
    keywords: ["java", "使用的 java", "java 路径", "java path", "jdk", "jre"],
  },
  {
    id: "advanced",
    titleKey: "args.advanced",
    icon: "wrench",
    anchor: "inst-setting-advanced",
    keywords: ["扩展参数", "高级参数", "advanced", "jvm", "gc", "colorasm", "隔离用户目录", "环境变量"],
  },
  {
    id: "version",
    titleKey: "meta.version",
    icon: "cube",
    anchor: "inst-setting-version",
    keywords: ["游戏版本", "版本", "game version", "version", "minecraft"],
  },
  {
    id: "loader",
    titleKey: "meta.loader",
    icon: "puzzle",
    anchor: "inst-setting-loader",
    keywords: ["加载器", "loader", "forge", "fabric", "neoforge", "quilt"],
  },
  {
    id: "lang",
    titleKey: "meta.lang",
    icon: "globe",
    anchor: "inst-setting-lang",
    keywords: ["游戏内语言", "语言", "language", "lang"],
  },
  {
    id: "renderer",
    titleKey: "meta.renderer",
    icon: "palette",
    anchor: "inst-setting-renderer",
    keywords: ["渲染器", "renderer", "opengl", "vulkan"],
  },
  {
    id: "logEncoding",
    titleKey: "meta.logEncoding",
    icon: "log",
    anchor: "inst-setting-log-encoding",
    keywords: ["日志编码", "编码", "log encoding", "utf8", "gbk"],
  },
  {
    id: "logAutoOpen",
    titleKey: "meta.logWindowAutoOpen",
    icon: "log",
    anchor: "inst-setting-log-auto-open",
    keywords: ["日志窗口自动打开", "自动打开日志", "log window", "auto open log"],
  },
  {
    id: "modpack",
    titleKey: "meta.modpack",
    icon: "archive",
    anchor: "inst-setting-modpack",
    keywords: ["整合包类型", "整合包", "modpack", "modpack type"],
  },
  {
    id: "gc",
    titleKey: "args.gc",
    icon: "refresh",
    anchor: "inst-setting-gc",
    keywords: ["gc", "垃圾回收", "回收器", "garbage collector", "zgc", "g1gc"],
  },
  {
    id: "mainClass",
    titleKey: "args.mainClass",
    icon: "terminal",
    anchor: "inst-setting-main-class",
    keywords: ["主类", "自定义主类", "main class"],
  },
  {
    id: "jvmExtra",
    titleKey: "args.jvmExtra",
    icon: "terminal",
    anchor: "inst-setting-jvm-extra",
    keywords: ["jvm 参数", "附加 jvm 参数", "jvm args", "jvm extra"],
  },
];

/** 添加资源窗口可直达的资源类型：mod / resourcepack / shaderpack / save / dataPacks */
const ADD_RESOURCE_TYPE_DEFS: Array<{
  /** 传给 add_resource 窗口的类型线串 */
  type: string;
  /** 类型名文案键 */
  labelKey: string;
  /** 左侧图标 */
  icon: GlyphName;
  /** 搜索别名：中英文关键词，标题里的「添加」由构建时自动补 */
  keywords: string[];
}> = [
  {
    type: "mod",
    labelKey: "addResource.mods",
    icon: "package",
    keywords: ["mod", "mods", "mods download", "download mods", "安装模组", "下载模组", "模组下载"],
  },
  {
    type: "resourcepack",
    labelKey: "addResource.resourcepacks",
    icon: "palette",
    keywords: ["resource pack", "resource packs", "resourcepacks", "texture pack", "texture packs", "材质包", "资源包", "添加资源包", "下载材质包"],
  },
  {
    type: "shaderpack",
    labelKey: "addResource.shaders",
    icon: "sun",
    keywords: ["shader", "shaders", "shader pack", "shader packs", "shaderpacks", "光影", "光影包", "添加光影", "下载光影包"],
  },
  {
    type: "save",
    labelKey: "addResource.saves",
    icon: "archive",
    keywords: ["save", "saves", "world", "worlds", "map", "maps", "存档", "地图", "下载存档"],
  },
  {
    type: "dataPacks",
    labelKey: "addResource.datapacks",
    icon: "package",
    keywords: ["data pack", "data packs", "datapack", "datapacks", "数据包", "下载数据包"],
  },
];

/** 添加资源窗口的分类直达指令：选中「添加模组 / 添加材质包 / ...」后打开窗口并预选对应类型 */
function addResourceCommands(instance: GlobalSearchInstance | null): GlobalSearchCommand[] {
  const group = t("globalSearch.groupInstance");
  return ADD_RESOURCE_TYPE_DEFS.map((def) => {
    const name = t(def.labelKey);
    return {
      id: `add-resource:${def.type}`,
      title: t("globalSearch.addResourceType", { name }),
      subtitle: instance?.name ?? "",
      matchSubtitle: false,
      group,
      icon: def.icon,
      keywords: [
        t("globalSearch.aliasAction"),
        t("globalSearch.addResource"),
        `添加${name}`,
        `下载${name}`,
        `安装${name}`,
        `add ${name}`,
        `download ${name}`,
        ...def.keywords,
      ],
      enabled: !!instance,
      run: async () => {
        if (!instance) return;
        try {
          await openWindow("add_resource", { uuid: instance.uuid, addType: def.type });
        } catch (e) {
          showError(tErr(e));
        }
      },
    };
  });
}

/** 其它窗口也能直接打开的实例功能窗口 */
function windowLinkCommands(
  instance: GlobalSearchInstance | null,
  openResource?: (category: CategoryId) => void,
): GlobalSearchCommand[] {
  const defs: WindowLinkDef[] = [
    {
      id: "manageResource",
      titleKey: "globalSearch.manageResource",
      icon: "package",
      kind: "resource",
      keywords: ["resource manager", "resources", "resource", "资源管理", "管理资源"],
    },
    {
      id: "addResource",
      titleKey: "globalSearch.addResource",
      icon: "plus",
      kind: "add_resource",
      keywords: ["add resource", "add resources", "download resources", "添加资源", "下载资源"],
    },
    {
      id: "viewMods",
      titleKey: "actions.viewMods",
      icon: "package",
      kind: "resource",
      category: "mods",
      keywords: ["mods", "mod", "view mods", "manage mods", "模组", "查看模组", "管理模组"],
    },
    {
      id: "viewLog",
      titleKey: "actions.viewLog",
      icon: "log",
      kind: "log",
      keywords: ["log", "logs", "view logs", "instance logs", "open logs", "日志", "实例日志"],
    },
    {
      id: "editConfig",
      titleKey: "actions.editConfig",
      icon: "sliders",
      kind: "config",
      keywords: ["config", "config file", "edit config", "configuration", "配置", "配置文件", "编辑配置"],
    },
    {
      id: "export",
      titleKey: "actions.export",
      icon: "export",
      kind: "export",
      keywords: ["export", "export instance", "backup instance", "导出", "导出实例", "备份实例"],
    },
    {
      id: "cloudSync",
      titleKey: "globalSearch.openCloudSync",
      icon: "cloud",
      kind: "cloud",
      keywords: ["cloud", "cloud sync", "sync", "云同步", "实例云同步"],
    },
    {
      id: "serverInstance",
      titleKey: "actions.serverInstance",
      icon: "server",
      kind: "server_instance",
      keywords: ["server instance", "generate server", "服务器实例", "生成服务器实例", "服务端"],
      skipForServerPack: true,
    },
    {
      id: "openServerPack",
      titleKey: "winTitle.serverPack",
      icon: "export",
      kind: "server_pack",
      keywords: ["server pack", "export server pack", "服务器包", "导出服务器包"],
    },
  ];
  const group = t("globalSearch.groupInstance");
  return defs.map((def) => ({
    id: `link:${def.id}`,
    title: t(def.titleKey),
    subtitle: instance?.name ?? "",
    matchSubtitle: false,
    group,
    icon: def.icon,
    keywords: [t("globalSearch.aliasAction"), ...def.keywords],
    enabled: !!instance && !(def.skipForServerPack && instance.modpackType === "serverpack"),
    run: async () => {
      if (!instance) return;
      if (def.kind === "resource" && def.category && openResource) {
        openResource(def.category);
        return;
      }
      try {
        const params: { uuid: string; category?: CategoryId } = { uuid: instance.uuid };
        if (def.category) params.category = def.category;
        await openWindow(def.kind, params);
      } catch (e) {
        showError(tErr(e));
      }
    },
  }));
}

/** 打开文件夹类指令 */
function folderCommands(instance: GlobalSearchInstance | null): GlobalSearchCommand[] {
  const group = t("globalSearch.groupFolder");
  const openFolder = t("globalSearch.aliasOpenFolder");
  const subtitle = instance?.name ?? "";
  return [...INSTANCE_FOLDER_DEFS, ...LAUNCHER_FOLDER_DEFS].map((def) => ({
    id: `folder:${def.id}`,
    title: t(def.titleKey),
    subtitle: def.needsInstance ? subtitle : t("globalSearch.groupLauncherFolder"),
    matchSubtitle: false,
    group,
    icon: def.icon,
    keywords: [openFolder, ...def.keywords],
    enabled: !def.needsInstance || !!instance,
    run: async () => {
      try {
        if (def.target.type === "local") {
          await commands.settings.openLocalFile(def.target.id);
          return;
        }
        if (!instance) return;
        if (def.target.type === "instance") {
          await openInstanceDir(instance.uuid);
        } else if (def.target.type === "logs") {
          await api.openLogDir(instance.uuid, null);
        } else {
          await openResourceFolder(instance.uuid, def.target.kind, null, null);
        }
      } catch (e) {
        showError(tErr(e));
      }
    },
  }));
}

/** 资源管理各分类页的直达指令 */
function resourcePageCommands(
  instance: GlobalSearchInstance | null,
  openResource?: (category: CategoryId) => void,
): GlobalSearchCommand[] {
  const group = t("globalSearch.groupResource");
  return RESOURCE_CATEGORIES.map((cat) => {
    const label = t(cat.labelKey);
    return {
      id: `resource:${cat.id}`,
      title: t("globalSearch.resourcePageTitle", { name: label }),
      subtitle: instance?.name ?? "",
      matchSubtitle: false,
      group,
      icon: cat.icon,
      keywords: [
        t("globalSearch.aliasResourcePage"),
        label,
        cat.id,
        "resource manager",
        "resource",
        "资源管理",
      ],
      enabled: !!instance,
      run: async () => {
        if (!instance) return;
        if (openResource) {
          openResource(cat.id);
          return;
        }
        try {
          await openWindow("resource", { uuid: instance.uuid, category: cat.id });
        } catch (e) {
          showError(tErr(e));
        }
      },
    };
  });
}

/** 全局窗口导航 */
function navCommands(): GlobalSearchCommand[] {
  const group = t("globalSearch.groupNav");
  return NAV_COMMAND_DEFS.map((def) => ({
    id: `nav:${def.kind}`,
    title: t(def.titleKey),
    group,
    icon: def.icon,
    keywords: [t("globalSearch.aliasOpenWindow"), ...def.keywords],
    enabled: true,
    run: async () => {
      try {
        await openWindow(def.kind);
      } catch (e) {
        showError(tErr(e));
      }
    },
  }));
}

/** 设置标签页直达指令 */
function settingsTabCommands(): GlobalSearchCommand[] {
  const group = t("globalSearch.groupSettings");
  return SETTINGS_TABS.map((tab) => ({
    id: `settings-tab:${tab.id}`,
    title: t("globalSearch.settingsTabTitle", { name: t(`winSettings.tab.${tab.id}`) }),
    subtitle: t(`winSettings.tabDesc.${tab.id}`),
    group,
    icon: tab.icon as GlyphName,
    keywords: [
      t("globalSearch.aliasOpenSettings"),
      tab.id,
      t(`winSettings.tab.${tab.id}`),
      t(`winSettings.tabDesc.${tab.id}`),
      "settings",
      "设置",
    ],
    enabled: true,
    run: async () => {
      try {
        await openWindow("settings", { tab: tab.id });
      } catch (e) {
        showError(tErr(e));
      }
    },
  }));
}

/** 设置搜索索引里的每一项：打开设置并滚到对应分组 */
function settingsItemCommands(): GlobalSearchCommand[] {
  const group = t("globalSearch.groupSettings");
  const iconByTab = new Map<string, GlyphName>(SETTINGS_TABS.map((tab) => [tab.id, tab.icon as GlyphName]));
  return settingsEntries().map((entry, index) => ({
    id: `settings-item:${entry.tab}:${entry.group}:${index}`,
    title: entry.label,
    subtitle: t("globalSearch.settingsBreadcrumb", { tab: entry.tabLabel, group: entry.groupLabel }),
    group,
    icon: iconByTab.get(entry.tab) ?? "gear",
    keywords: [
      t("globalSearch.aliasOpenSettings"),
      t("winSettings.tab." + entry.tab),
      entry.groupLabel,
      ...entry.keywords,
    ],
    enabled: true,
    run: async () => {
      try {
        await openWindow("settings", { tab: entry.tab, settingsGroup: entry.group, settingsItem: entry.labelKey });
      } catch (e) {
        showError(tErr(e));
      }
    },
  }));
}

/** 主窗口实例列表：搜索实例名 / 版本 / 加载器 / 分组，选中后切到该实例 */
function instanceSearchCommands(main: GlobalSearchMainActions): GlobalSearchCommand[] {
  const group = t("globalSearch.groupInstanceSearch");
  return (main.instances ?? []).map((inst) => {
    const groupName = main.groupNameOf?.(inst) ?? "";
    return {
      id: `instance:${inst.uuid}`,
      title: inst.name,
      subtitle: [inst.version, groupName].filter(Boolean).join(" · "),
      group,
      icon: "cube",
      keywords: [
        t("globalSearch.aliasInstance"),
        inst.name,
        inst.version,
        inst.loader,
        inst.loaderVersion ?? "",
        groupName,
        inst.uuid,
        "instance",
        "实例",
      ],
      enabled: true,
      run: () => {
        main.selectInstance?.(inst.uuid);
      },
    };
  });
}

/** 主窗口分组列表：搜索分组名，展开并定位到该分组 */
function groupSearchCommands(main: GlobalSearchMainActions): GlobalSearchCommand[] {
  const group = t("globalSearch.groupGroupSearch");
  const instances = main.instances ?? [];
  return (main.groups ?? []).map((item) => {
    const name = item.name.trim() ? item.name : t("group.default");
    const count = instances.filter((inst) => main.groupIdOf?.(inst) === item.uuid).length;
    return {
      id: `group:${item.uuid}`,
      title: name,
      subtitle: t("globalSearch.groupSubtitle", { count }),
      group,
      icon: "folder",
      keywords: [t("globalSearch.aliasGroup"), name, "group", "分组", "组", String(count)],
      enabled: true,
      run: () => {
        main.revealGroup?.(item.uuid);
      },
    };
  });
}

/** 主窗口实例设置项：搜索窗口大小 / 内存 / Java 等，展开设置并滚到对应行 */
function instanceSettingCommands(main: GlobalSearchMainActions): GlobalSearchCommand[] {
  if (!main.revealSetting) return [];
  const group = t("globalSearch.groupInstanceSettings");
  return INSTANCE_SETTING_DEFS.map((def) => ({
    id: `instance-setting:${def.id}`,
    title: t(def.titleKey),
    subtitle: main.instance?.name ?? "",
    group,
    icon: def.icon,
    keywords: [t("globalSearch.aliasInstanceSetting"), ...def.keywords],
    enabled: !!main.instance,
    run: () => {
      if (main.instance) main.revealSetting?.(def.anchor);
    },
  }));
}

/**
 * 构建全局搜索指令
 *
 * - `context`: 当前窗口的实例上下文、主窗口专属动作与资源分类切换回调
 *
 * # 返回值
 *
 * 已本地化的指令列表，按 文件夹 → 实例操作 → 资源管理分类 → 窗口导航 → 设置 排列
 */
export function buildGlobalSearchCommands(context: GlobalSearchContext): GlobalSearchCommand[] {
  const instance = context.instance ?? null;
  return [
    ...folderCommands(instance),
    ...addResourceCommands(instance),
    ...(context.main
      ? [
          ...instanceSearchCommands(context.main),
          ...groupSearchCommands(context.main),
          ...instanceActions(context.main),
          ...instanceSettingCommands(context.main),
        ]
      : windowLinkCommands(instance, context.openResource)),
    ...resourcePageCommands(instance, context.openResource),
    ...navCommands(),
    ...settingsTabCommands(),
    ...settingsItemCommands(),
  ];
}
