// 截图场景的公共命令数据：只覆盖界面真正会读到的字段。
// 新闻、整合包、模组、资源、收藏、Java 列表从 real-data.json 读真实公开列表快照；
// 头像取自公开档案、方块图标取自实际运行目录缓存，其余窗口状态按界面需要构造。
// 新增窗口 / 新状态时优先改这里，scenarios.mjs 只负责"用哪份数据 + 怎么点"。
import { Buffer } from "node:buffer";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

/** 简单的 SVG 占位图，转成 data URI；避免截图时去请求外网图片 */
export function svgImage(color, text = "") {
  const label = text.replace(/[<>&]/g, "");
  const svg =
    '<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128">' +
    '<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">' +
    '<stop offset="0" stop-color="' + color + '"/><stop offset="1" stop-color="#ffffff"/>' +
    "</linearGradient></defs>" +
    '<rect width="128" height="128" rx="18" fill="url(#g)"/>' +
    (label ? '<text x="64" y="78" font-size="44" text-anchor="middle" fill="#ffffff" font-family="sans-serif">' + label + "</text>" : "") +
    "</svg>";
  return "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
}

// 真实列表快照由 sync-real.mjs 经允许后生成到已忽略的 target/temp/screenshot-real（不进仓库）。
// 这里的图片只从该缓存读，截图运行时不联网；刷新快照跑 npm run shots:sync -- --allow-network。
const SCREENSHOT_DIR = path.dirname(fileURLToPath(import.meta.url));
const REAL_CACHE = process.env.MML_SCREENSHOT_REAL_DIR
  ? path.resolve(process.env.MML_SCREENSHOT_REAL_DIR)
  : path.resolve(SCREENSHOT_DIR, "../../../target/temp/screenshot-real");
const REAL_ASSET_ROOT = path.join(REAL_CACHE, "assets");
const REAL_DATA_FILE = path.join(REAL_CACHE, "real-data.json");
if (!existsSync(REAL_DATA_FILE)) {
  throw new Error("缺少截图真实数据缓存：" + REAL_DATA_FILE + "；请先确认允许访问网络后运行 npm run shots:sync -- --allow-network");
}
const real = JSON.parse(readFileSync(REAL_DATA_FILE, "utf8"));
const REAL_MIME = { ".png": "image/png", ".jpg": "image/jpeg", ".webp": "image/webp", ".gif": "image/gif", ".svg": "image/svg+xml" };

/** 把 real-data.json 里的相对资源路径读成 data URI。 */
export function realImage(rel) {
  if (!rel) return "";
  const ext = rel.slice(rel.lastIndexOf(".")).toLowerCase();
  const bytes = readFileSync(path.join(REAL_ASSET_ROOT, rel));
  return "data:" + (REAL_MIME[ext] || "application/octet-stream") + ";base64," + bytes.toString("base64");
}

/** 把快照里图标 / 头像类字段的资源路径统一内嵌成 data URI。 */
function embedReal(value) {
  if (Array.isArray(value)) return value.map(embedReal);
  if (!value || typeof value !== "object") return value;
  const out = {};
  for (const [key, item] of Object.entries(value)) {
    out[key] =
      (key === "image" || key === "icon" || key === "logo") && typeof item === "string" && item
        ? realImage(item)
        : embedReal(item);
  }
  return out;
}

/** 主题 / 窗口 / 客户端设置：与 Rust GuiConfigDto 同形 */
export const baseConfig = {
  theme: "Light",
  gradient: true,
  accent: "Default",
  customAccent: "",
  locale: "zh_cn",
  windowMode: "Multi",
  mainWindow: {
    sidebarSide: "Left",
    sidebarCollapsed: false,
    viewMode: "list",
    startupPage: "List",
    selectedInstance: "inst-1",
  },
  head: { headType: "Head2DB", x: 0, y: 0 },
  collect: { modpack: true, showMod: true, resourcePack: true, shaderpack: true },
  client: {
    motdCard: false,
    motdInterval: 0,
    loginLockOn: false,
    loginLock: [],
    autoJoin: false,
    accountCheck: false,
    autoSaveNotice: false,
    commandNotice: false,
    autoJoinServer: "",
    motdServer: "",
    lockInstances: [],
    lockClient: false,
    customHome: false,
    customHomeUrl: "",
    customCssOn: false,
    customCss: [],
    customPageOn: false,
    customPageId: "",
    customPages: [],
    animations: true,
    programIcon: "",
    musicOn: false,
    musicSource: "",
    windowEffect: "none",
    windowOpacity: 100,
  },
  experimental: { launcherAdmin: false, instanceAdmin: false, uriLaunch: true, sandboxLaunch: false, resourceLink: false },
  launchCheck: { checkLoader: true, checkMemory: true },
  font: "",
  skin: { display: "Skin2DB", pitch: 15, yaw: 45 },
  cape: { display: "Cape2D", pitch: 0, yaw: 30 },
  bgMode: "None",
  bgSource: "",
  bgOpacity: 100,
  bgBlur: 0,
  bgNativeSize: 0,
};

export const groups = [
  { uuid: "group-1", name: "生存" },
  { uuid: "group-2", name: "模组测试" },
];

const instance = (uuid, name, version, loader, loaderVersion, group, extra = {}) => ({
  uuid,
  name,
  group,
  version,
  versionType: "release",
  quickPlay: false,
  autoSave: null,
  loader,
  loaderVersion,
  dir: "C:\\Users\\shot\\instances\\" + name,
  running: false,
  modpackType: null,
  pid: null,
  fid: null,
  serverUrl: null,
  lang: "zh_cn",
  logEncoding: "utf8",
  source: null,
  order: 0,
  busy: false,
  blockIcon: false,
  customIcon: false,
  ...extra,
});

export const instances = [
  instance("inst-1", "1.21.4 NeoForge", "1.21.4", "neoforge", "21.4.100", "group-1"),
  instance("inst-2", "1.20.1 Forge", "1.20.1", "forge", "47.3.0", "group-1", { running: true }),
  instance("inst-3", "Fabric 1.21.1", "1.21.1", "fabric", "0.16.9", "group-2"),
  instance("inst-4", "纯净 1.20.4", "1.20.4", "normal", null, null),
  instance("inst-5", "整合包 · Better MC", "1.20.1", "forge", "47.2.0", "group-2", {
    modpackType: "curseforge",
    pid: "better-mc",
    fid: "1234567",
    serverUrl: "https://example.com/server.json",
  }),
];

export const addVersions = [
  { id: "1.21.4", versionType: "release" },
  { id: "1.21.1", versionType: "release" },
  { id: "1.20.1", versionType: "release" },
  { id: "1.20.4", versionType: "release" },
  { id: "1.19.2", versionType: "release" },
  { id: "24w14a", versionType: "snapshot" },
];

export const accounts = {
  accounts: [
    {
      userName: "jeb_",
      uuid: "853c80ef3c3749fdaa49938b674adae6",
      authType: "microsoft",
      loginTime: "2026-12-19 10:42:00",
      avatarColor: "#f59e0b",
      skin: "",
      tokenStatus: "valid",
      avatar: null,
      server: null,
      ext1: null,
      ext2: null,
      canRefresh: true,
      canRelogin: true,
      canEdit: false,
    },
    {
      userName: "Alex",
      uuid: "36532b5ec4423dbba24cc7e55d0f979a",
      authType: "offline",
      loginTime: "2026-12-18 23:10:00",
      avatarColor: "#34d399",
      skin: "",
      tokenStatus: "valid",
      avatar: null,
      server: null,
      ext1: null,
      ext2: null,
      canRefresh: false,
      canRelogin: true,
      canEdit: true,
    },
    {
      userName: "Dinnerbone",
      uuid: "61699b2ed3274a019f1e0ea8c3f06bc6",
      authType: "microsoft",
      loginTime: "2026-12-15 20:30:00",
      avatarColor: "#fb923c",
      skin: "",
      tokenStatus: "valid",
      avatar: null,
      server: null,
      ext1: null,
      ext2: null,
      canRefresh: true,
      canRelogin: true,
      canEdit: false,
    },
  ],
  currentUuid: "853c80ef3c3749fdaa49938b674adae6",
  locked: false,
};

export const javaList = [
  { name: "Java 17", path: "C:\\Program Files\\Java\\jdk-17\\bin\\java.exe", version: "17.0.12", major: 17, javaType: "openjdk", vendor: "Temurin", arch: "x86_64" },
  { name: "Java 21", path: "C:\\Program Files\\Java\\jdk-21\\bin\\java.exe", version: "21.0.4", major: 21, javaType: "java", vendor: "Oracle", arch: "x86_64" },
  { name: "Java 8", path: "C:\\Program Files\\Java\\jre-8\\bin\\java.exe", version: "1.8.0_421", major: 8, javaType: "openjdk", vendor: "OpenJDK", arch: "x86_64" },
];

/** 服务器包内置 Java 列表：只列启动器 java/ 目录里的运行时 */
export const downloadedJavaList = [
  { name: "Java 21", path: "E:\\M2L\\java\\java-21\\bin\\java.exe", version: "21.0.4", major: 21, javaType: "java", vendor: "Oracle", arch: "x86_64" },
  { name: "Java 17", path: "E:\\M2L\\java\\java-17\\bin\\java.exe", version: "17.0.12", major: 17, javaType: "openjdk", vendor: "Temurin", arch: "x86_64" },
];

/** 首次启动 · 探测到的 ColorMC 工作目录 */
export const colorMcInfo = {
  path: "D:\\ColorMC\\.minecraft",
  from: "run",
  instances: 6,
  entries: ["instances", "config", "resources", "schemas", "servers.dat", "options.txt"],
  authPath: "D:\\ColorMC\\auth.json",
};

/** 首次启动 · 探测到的官方 .minecraft */
export const minecraftInfo = {
  path: "C:\\Users\\Steve\\AppData\\Roaming\\.minecraft",
  versions: [
    { id: "1.21.4", known: true, loader: "neoforge" },
    { id: "1.20.1", known: true, loader: "forge" },
    { id: "1.19.2", known: true, loader: "fabric" },
    { id: "1.16.5", known: true, loader: "normal" },
  ],
};

// 官网新闻：标题、副标题、分类、配图与链接均来自 Minecraft 官网当前列表。
export const news = embedReal(real.news);

export const instanceArgs = {
  memory: 4096,
  minMemory: 1024,
  fullscreen: false,
  width: 1280,
  height: 720,
  memoryInherit: false,
  windowInherit: false,
  javaName: "",
  javaPath: "",
  gc: "auto",
  gcCustom: "",
  mainClass: "",
  jvmArgs: [],
  gameArgs: [],
  classPath: [],
  envVars: [],
  isolateHome: true,
  mmlEnv: false,
  colorasm: false,
  lang: "zh_cn",
  logEncoding: "utf8",
  preEnabled: false,
  preCmd: "",
  postEnabled: false,
  postCmd: "",
  proxyIp: "",
  proxyPort: 0,
  proxyUser: "",
  proxyPass: "",
  serverIp: "",
  serverPort: 0,
  joinServer: false,
};

export const customUiStatus = {
  cssOn: false,
  css: [],
  pageOn: false,
  pageId: "",
  pages: [
    { id: "page-1", name: "示例整页主题", fileCount: 12, kind: "page", version: "1.0.0", declared: true },
  ],
  pageInstalled: false,
  kind: "page",
  name: "",
  version: "",
  declared: false,
  pageEntryUrl: "",
  pageScriptUrl: "",
  pageStyleUrl: "",
  pageVersion: "",
  pageFileCount: 0,
};

export const customHomeStatus = {
  installed: false,
  enabled: false,
  kind: "home",
  name: "",
  version: "",
  declared: false,
  entryUrl: "",
  scriptUrl: "",
  styleUrl: "",
  contentVersion: "",
  fileCount: 0,
};

// 当前版本从 docs/version 读，帮助窗口不再显示占位的 0.0.1。
const appVersion = readFileSync(new URL("../../../docs/version", import.meta.url), "utf8").trim();
export const buildInfo = { version: appVersion, channel: "prerelease" };

/** 每个窗口启动时都会用到的公共命令：各场景都带上 */

/* ---------- 其余窗口的公共假数据 ---------- */

export const settingsLaunch = {
  removeJvmArg: false,
  removeGameArg: false,
  jvmArgs: "-XX:+UseG1GC",
  gameArgs: "",
  jvmEnv: "",
  isolateHome: true,
  gcMode: "auto",
  minMemory: 1024,
  maxMemory: 4096,
  colorasm: false,
  mmlEnv: true,
  launchPreRun: false,
  preRunWithGame: true,
  launchPostRun: false,
  preRunArg: "",
  postRunArg: "",
};

export const settingsWindow = {
  fullScreen: false,
  width: 1280,
  height: 720,
  editTitle: false,
  gameTitle: "",
  randomTitle: false,
  cycleTitle: false,
  titleDelay: 3,
};

export const settingsNetwork = {
  source: "default",
  downloadThread: 64,
  proxyIp: "",
  proxyPort: 0,
  proxyUser: "",
  proxyPassword: "",
  workProxy: "",
  workProxyType: "http",
  loginProxy: "",
  loginProxyType: "http",
  checkFile: true,
  autoDownload: true,
  dns: { enable: false, https: ["https://1.1.1.1/dns-query"], httpProxy: false },
  check: { core: true, lib: true, assets: true, gameMod: true, coreSha1: false, libSha1: false, assetsSha1: false, modSha1: false },
};

// 已安装模组取真实 Modrinth 列表：NeoForge 1.21.4 下载量最高的 8 个项目，版本 / 文件名 / 作者 / 图标都来自接口。
export const mods = embedReal(real.mods);

export const resourceView = { order: [], category: "mods", modView: "list", modColWidths: {} };
export const modGroups = [];
export const blockGroups = { order: ["custom-1"], groups: [{ uuid: "custom-1", name: "我的方块" }], members: { "custom-1": ["minecraft:stone", "minecraft:glass"] }, favorites: [] };

/** 方块图标来自真实运行目录的方块缓存（256×256 渲染图），名称取游戏语言表；没有 2D 缓存时 faces2d 为空。 */
const blockItem = (id, name, catId, cat, file) => ({
  id: "minecraft:" + id,
  name,
  cat,
  catId,
  catUuid: "cat-" + catId,
  image: realImage("blocks/" + file),
  faces2d: [],
});
export const blockItems = [
  blockItem("stone", "石头", "building", "建筑方块", "minecraft_stone.png"),
  blockItem("oak_planks", "橡木木板", "building", "建筑方块", "minecraft_oak_planks.png"),
  blockItem("glass", "玻璃", "colored", "彩色方块", "minecraft_glass.png"),
  blockItem("grass_block", "草方块", "natural", "自然方块", "minecraft_grass_block.png"),
  blockItem("jack_o_lantern", "南瓜灯", "natural", "自然方块", "minecraft_jack_o_lantern.png"),
  blockItem("bookshelf", "书架", "functional", "功能方块", "minecraft_bookshelf.png"),
  blockItem("crafting_table", "工作台", "functional", "功能方块", "minecraft_crafting_table.png"),
  blockItem("furnace", "熔炉", "functional", "功能方块", "minecraft_furnace.png"),
];
export const collectData = { items: [], groups: {}, groupOrder: [] };

export const lobbyView = {
  account: "jeb_",
  accountUuid: "853c80ef3c3749fdaa49938b674adae6",
  version: "1.21.4",
  sessionGeneration: 1,
  ready: true,
  downloading: false,
  downloadPercent: 0,
  nodes: [],
  installed: true,
  localGames: [],
  localScanning: false,
  state: { state: "idle", index: -1, room: null, address: null, difficulty: null, exception: null, profiles: [] },
  frp: { running: false, kind: "", tunnel: "", address: "", log: [], downloading: false, downloadPercent: 0 },
};

/** 联机大厅 · 两只局域网存档：一条有名字、一条没名字（界面上回落成「未命名存档」） */
export const lobbyLocalGames = [
  { motd: "生存服 · 1.21.4", port: 25565, address: "192.168.1.20:25565" },
  { motd: "", port: 25566, address: "192.168.1.31:25566" },
];

/** 联机大厅 · 已存的 FRP 凭据：切到对应页会自动拉隧道、节点与账户 */
export const lobbyFrpKeys = { natfrp: "natfrp-access-token", openfrp: "openfrp-auth-token" };

/** 联机大厅 · 两个平台的隧道列表 */
export const lobbyFrpTunnels = [
  { id: "tun-1", name: "mc-survival", kind: "tcp", remote: "frp.example.com:25565", local: "127.0.0.1:25565" },
  { id: "tun-2", name: "mc-creative", kind: "tcp", remote: "frp.example.com:25566", local: "127.0.0.1:25566" },
];

/** 联机大厅 · 建隧道可选的节点：普通与 VIP 各一个，VIP 档位高于账户等级时下拉里禁用 */
export const lobbyFrpNodes = [
  { id: 1, name: "上海 1", host: "sh1.example.com", vip: 0, description: "", creatable: true, publicGame: true, http: false },
  { id: 2, name: "广州 VIP", host: "gz1.example.com", vip: 1, description: "", creatable: true, publicGame: true, http: false },
];

/** 联机大厅 · FRP 账户信息 */
export const lobbyFrpAccount = { name: "Steve", group: "默认用户组", level: 1, maxTunnels: 4 };

/** 联机大厅 · 自定义 frps 条目 */
export const lobbyCustomEntries = [
  { id: "custom-1", name: "家里的服务器", server: "frp.home.example.com", serverPort: 7000, token: "secret-token", remotePort: 25565 },
];

export const gamepadActions = [
  "KeyW", "KeyA", "KeyS", "KeyD", "Space", "ShiftLeft", "ControlLeft", "Escape",
  "Digit1", "Digit2", "F1", "F5", "Enter", "Tab",
  "MouseLeft", "MouseRight", "MouseMiddle", "MouseX", "MouseY",
  "ScrollUp", "ScrollDown",
];
export const gamepadProfiles = [{ name: "默认配置", active: true, error: null }];
export const gamepadConfig = {
  selected: true,
  enabled: true,
  device: null,
  layout: "xbox",
  swapAb: false,
  // 鼠标模式单独一套按钮：默认打开，界面上的表跟着分段切
  separateCursor: true,
  buttons: [
    { button: "south", modifier: null, action: "Space" },
    { button: "east", modifier: null, action: "Escape" },
    { button: "leftTrigger", modifier: null, action: "ShiftLeft" },
    { button: "rightTrigger", modifier: null, action: "MouseLeft" },
  ],
  // 鼠标模式那套：翻背包 / 开菜单时用来点界面
  cursorButtons: [
    { button: "south", modifier: null, action: "MouseLeft" },
    { button: "east", modifier: null, action: "MouseRight" },
    { button: "leftTrigger", modifier: null, action: "LeftShift" },
  ],
  axes: [
    { axis: "leftStickX", from: -0.6, to: -0.3, action: "KeyA" },
    { axis: "leftStickX", from: 0.3, to: 0.6, action: "KeyD" },
    { axis: "rightStickX", from: -1, to: 1, action: "MouseX" },
  ],
  mouse: { cursorStick: "left", turnStick: "right", cursorSpeed: 50, turnSpeed: 50, deadzone: 0.2 },
};

const modEntry = (path, size, modId, fileId, url = "") => ({
  path,
  dir: false,
  size,
  url,
  modId,
  fileId,
  sha1: "",
});
const entry = (path, size, dir = false) => ({
  path,
  dir,
  size,
  url: "",
  modId: null,
  fileId: null,
  sha1: "",
});
export const exportInfo = {
  canBundleLauncher: true,
  name: "1.21.4 NeoForge",
  customLoader: false,
  mods: [
    modEntry("mods/appliedenergistics2-15.2.1.jar", 4_200_000, "238222", "5821001", "https://example.com/mods/ae2.jar"),
    modEntry("mods/jei-1.21.4.jar", 2_400_000, "238222", "5821002", "https://example.com/mods/jei.jar"),
    modEntry("mods/jade-15.10.0.jar", 1_100_000, "324717", "5821003", "https://example.com/mods/jade.jar"),
  ],
};

export const exportRoot = [
  { ...entry("mods", 0, true), dir: true },
  { ...entry("config", 0, true), dir: true },
  { ...entry("saves", 0, true), dir: true },
  entry("options.txt", 2048),
  entry("servers.dat", 512),
];

export const exportInstanceRoot = [
  { ...entry(".minecraft", 0, true), dir: true },
  { ...entry("instance.json", 1024), dir: false },
  { ...entry("screenshots", 0, true), dir: true },
];

// 服务器实例窗口的假数据：模组、配置目录、资源包与编号都取自本机 All the Mods 10-8.6 实例，
// 与 modfileinfo.json 记下来的项目号 / 文件号 / 下载地址 / SHA1 一致。
const siMod = (file, size, modId, fileId, url, sha1) => ({
  path: "mods/" + file,
  dir: false,
  size,
  url,
  modId,
  fileId,
  customProjectId: null,
  customFileId: null,
  customId: false,
  sha1,
});

/** 服务器实例窗口能选的实例：列表里排除 serverpack 类型的那些 */
export const serverInstanceList = [
  instance("inst-1", "All the Mods 10-8.6", "1.21.1", "neoforge", "21.1.266", "group-1", {
    modpackType: "curseforge",
    pid: "276951",
    fid: "7515858",
  }),
  instance("inst-2", "GTNH 2.9.0", "1.7.10", "forge", "10.13.4.161", "group-2"),
];

/** mods 目录：平台来源的走在线编号，最后一条是本地补丁，走自定义编号 */
export const serverInstanceMods = [
  siMod("the_bumblezone-7.17.3+1.21.1-neoforge.jar", 83641779, "362479", "9339264", "https://edge.forgecdn.net/files/9339/264/the_bumblezone-7.17.3%2b1.21.1-neoforge.jar", "7d79d1c61a1c90ee622773bfe4b2311c29519783"),
  siMod("minecolonies-1.1.1420-1.21.1-snapshot.jar", 78356173, "245506", "9558582", "https://edge.forgecdn.net/files/9558/582/minecolonies-1.1.1420-1.21.1-snapshot.jar", "374f7095c4664e1b93bd306d08d222b34c419790"),
  siMod("L_Ender's Cataclysm 1.21.1-3.33.jar", 73375667, "551586", "8931182", "https://edge.forgecdn.net/files/8931/182/L_Ender%27s%20Cataclysm%201.21.1-3.33.jar", "f0310277167c82fd16a5c2bab220b5c5c262f133"),
  siMod("eternalstarlight-0.9.1+1.21.1+neoforge.jar", 59325382, "1080592", "8931080", "https://edge.forgecdn.net/files/8931/80/eternalstarlight-0.9.1%2b1.21.1%2bneoforge.jar", "5b9235c764787242085de386aaeb02372b1ab03c"),
  siMod("towntalk-1.2.0.jar", 52301863, "900364", "5653504", "https://edge.forgecdn.net/files/5653/504/towntalk-1.2.0.jar", "6866d898938bdde1a17fadee16983c0c6071eac6"),
  siMod("aether-1.21.1-1.5.10-neoforge.jar", 40223909, "255308", "7043502", "https://edge.forgecdn.net/files/7043/502/aether-1.21.1-1.5.10-neoforge.jar", "5b5592989c6d2aabf80a9f100e18c258813db497"),
  siMod("twilightforest-1.21.1-4.8.3345-universal.jar", 27154121, "227639", "7797302", "https://edge.forgecdn.net/files/7797/302/twilightforest-1.21.1-4.8.3345-universal.jar", "9cfd4154928433e2f1f6cfc3deb48c284debb580"),
  siMod("ars_nouveau-1.21.1-5.13.5.jar", 19874860, "401955", "9521184", "https://edge.forgecdn.net/files/9521/184/ars_nouveau-1.21.1-5.13.5.jar", "cdc946c63e1eb676f0e29e4640335c0ce68d7de3"),
  siMod("create-1.21.1-6.0.10.jar", 19123767, "328085", "7963363", "https://edge.forgecdn.net/files/7963/363/create-1.21.1-6.0.10.jar", "0e97e49837bed766e6f28a4c95b04885d6acc353"),
  siMod("chipped-neoforge-1.21.1-4.0.2.jar", 15020578, "456956", "5813117", "https://edge.forgecdn.net/files/5813/117/chipped-neoforge-1.21.1-4.0.2.jar", "6f5395f58139802edfde7cb9170279f92f291971"),
  {
    path: "mods/atm10_questfix-1.0.2.jar",
    dir: false,
    size: 8412,
    url: "",
    modId: null,
    fileId: null,
    customProjectId: "custom-atm10-questfix",
    customFileId: "custom-1712",
    customId: true,
    sha1: "",
  },
];

/** 导出信息：窗口用 name 与 mods 两张表 */
export const serverInstanceInfo = {
  canBundleLauncher: true,
  name: "All the Mods 10",
  customLoader: false,
  mods: serverInstanceMods,
};

/** 资源包目录：真实条目，带平台编号与下载地址 */
export const serverInstancePacks = [
  {
    path: "resourcepacks/Neo Vitae - Bloodborn.zip",
    dir: false,
    size: 1517153,
    url: "https://edge.forgecdn.net/files/9273/135/Neo%20Vitae%20-%20Bloodborn.zip",
    modId: "1757067",
    fileId: "9273135",
    customProjectId: null,
    customFileId: null,
    customId: false,
    sha1: "887c2beae2a7fab26ac4307ecdfa06dd2b05cc46",
  },
];

/** 顶层目录：模组 / 存档这类运行目录不列，体积是整棵子树的大小 */
export const serverInstanceConfigDirs = [
  { ...entry("config", 32633683, true) },
  { ...entry("defaultconfigs", 10296, true) },
  { ...entry("datapacks", 604, true) },
  { ...entry("kubejs", 202424817, true) },
  { ...entry("shaderpacks", 2638679, true) },
];

/** 配置目录展开后的直接子项，按路径取 */
export const serverInstanceConfigChildren = {
  config: [
    entry("config/atm", 0, true),
    entry("config/create", 0, true),
    entry("config/fancymenu", 0, true),
    entry("config/jei", 0, true),
    entry("config/old", 0, true),
    entry("config/accessories.json5", 2048),
    entry("config/almostunified.json", 1536),
  ],
  "config/jei": [
    entry("config/jei/jei-client.toml", 2048),
    entry("config/jei/jei-world.toml", 4096),
  ],
};

/** 实例根目录里可当基础文件的条目 */
export const serverInstanceBase = [
  { ...entry(".minecraft", 0, true), dir: true },
  { ...entry("libraries", 0, true), dir: true },
  { ...entry("patches", 0, true), dir: true },
  entry("eula.txt", 168),
  entry("run.sh", 356),
  entry("server.properties", 1248),
  entry("start.bat", 402),
];

/** 基础文件树展开目录时返回的直接子项 */
export const serverInstanceBaseChildren = {
  ".minecraft": [
    { ...entry(".minecraft/config", 0, true), path: ".minecraft/config", dir: true },
    { ...entry(".minecraft/mods", 0, true), path: ".minecraft/mods", dir: true },
    entry(".minecraft/options.txt", 4096),
    entry(".minecraft/servers.dat", 1024),
  ],
};

/** 上次生成保存的选项：总体设定、基础文件、配置文件与一次更新都按它回填 */
export const serverInstanceMeta = {
  name: "All the Mods 10",
  version: "8.6.1",
  text: "All the Mods 10 服务端，NeoForge 1.21.1",
  url: "https://example.com/mml/atm10",
  folder: "E:\\M2L\\publish\\atm10",
  baseFiles: [".minecraft", "server.properties"],
  baseArchive: "",
  baseArchiveType: "archive",
  configs: [
    { dir: "config", mode: "archiveAll", exclude: [], delete: [], deleteOld: true },
    { dir: "defaultconfigs", mode: "archiveAll", exclude: [], delete: [], deleteOld: true },
    { dir: "kubejs", mode: "filesAll", exclude: [], delete: [], deleteOld: false },
    { dir: "shaderpacks", mode: "none", exclude: [], delete: [], deleteOld: null },
    { dir: "datapacks", mode: "none", exclude: [], delete: [], deleteOld: null },
  ],
  modTexts: {
    "mods/minecolonies-1.1.1420-1.21.1-snapshot.jar": "殖民地核心，首次进服会在聊天栏提示",
    "mods/towntalk-1.2.0.jar": "聊天频道扩展，装了更好用",
    "resourcepacks/Neo Vitae - Bloodborn.zip": "血族材质包，建议开启",
  },
  custom: [],
  sources: ["https://mirror.example.com/mml/atm10/server.json"],
  mirrors: [{ from: "", to: "https://cdn.example.com/mml/atm10" }],
  chunkThreshold: 64,
  chunkSize: 8,
  updateOnce: [
    {
      file: "server.properties", generation: 1, enabled: true, action: "add",
      content: null, optional: false, sha1: "", sha256: "",
    },
    {
      file: "config/atm10-server/local-override.cfg", generation: 1, enabled: true, action: "add",
      content: null, local: "D:\\server-files\\local-override.cfg", optional: false, sha1: "", sha256: "",
    },
    {
      file: "config/atm10-server/packmenu.json", generation: 2, enabled: true, action: "delete",
      content: null, optional: false,
      sha1: "9f2c5d8a4b7e1c0d3a6f9e2b5c8d1a4f7b0e3c6d", sha256: "",
    },
    {
      file: "packs/update.zip", generation: 3, enabled: true, action: "add",
      content: null, local: "D:\\server-files\\update.zip", archive: true,
      unpack: "config/atm10-server", over: true, optional: false, text: "", sha1: "", sha256: "",
    },
    {
      file: "config/atm10-server/motd.txt", generation: 1, enabled: true, action: "add",
      content: "欢迎来到 All the Mods 10 服务器\n", optional: true, text: "服务器 MOTD，玩家可以自己改", sha1: "", sha256: "",
    },
  ],
};

/** 上次生成写进清单的模组 / 资源包：create 换了内容，towntalk 标了可选，oculus 已被删掉 */
export const serverInstanceSnapshot = {
  generated: true,
  mods: [
    ...serverInstanceMods
      .filter((row) => !row.path.includes("questfix") && !row.path.includes("create-1.21.1"))
      .map((row) => ({
        path: row.path,
        sha1: row.sha1,
        optional: row.path.includes("towntalk"),
      })),
    {
      path: "mods/create-1.21.1-6.0.10.jar",
      sha1: "7f3f2b9e0d8c1a4b6f5e2d3c4b5a6f708192a3b4",
      optional: false,
    },
    { path: "mods/oculus-1.8.0.jar", sha1: "3b1d2c4e5f60718293a4b5c6d7e8f9012345678a", optional: false },
  ],
  packs: [
    { path: "resourcepacks/Neo Vitae - Bloodborn.zip", sha1: "887c2beae2a7fab26ac4307ecdfa06dd2b05cc46", optional: true },
    { path: "resourcepacks/FreshAnimations-1.8.6.zip", sha1: "4c5d6e7f80912a3b4c5d6e7f80912a3b4c5d6e7f", optional: false },
  ],
};

/** 已保存的自定义编号：自定义项目编号生成过一次后锁定 */
export const serverInstanceIds = [
  { path: "mods/atm10_questfix-1.0.2.jar", projectId: "custom-atm10-questfix", fileId: "custom-1712" },
];

/** 配置文件相对上次生成的变化 */
export const serverInstanceDiff = {
  generated: true,
  added: ["config/jei/jei-world.toml"],
  modified: ["config/atm/global.cfg"],
  deleted: ["config/old/pack.toml"],
  files: [
    "config/atm/global.cfg",
    "config/create/create-common.toml",
    "config/fancymenu/config.txt",
    "config/jei/jei-client.toml",
    "config/jei/jei-world.toml",
    "defaultconfigs/atm.snbt",
    "kubejs/config/common.properties",
    "shaderpacks/BSL_v10.1.1.zip",
  ],
};

/** 服务器实例窗口这一屏要用的全部命令；其它窗口仍用 commonCommands 的默认值 */
export function serverInstanceCommands(extra = {}) {
  return {
    main_get_instances: serverInstanceList,
    export_get_info: serverInstanceInfo,
    export_list_dir: {
      __dirs: {
        resourcepacks: serverInstancePacks,
        ...serverInstanceConfigChildren,
      },
    },
    export_list_dir_sized: serverInstanceConfigDirs,
    export_list_instance_dir: { __dirs: { "": serverInstanceBase, ...serverInstanceBaseChildren } },
    server_instance_get_meta: serverInstanceMeta,
    server_instance_get_ids: serverInstanceIds,
    server_instance_get_snapshot: serverInstanceSnapshot,
    server_instance_config_diff: serverInstanceDiff,
    server_instance_game_dir: "E:\\M2L\\instances\\All the Mods 10-8.6\\.minecraft",
    add_get_pack_types: ["curseforge", "modrinth", "mmc", "hmcl", "hmcl_server", "archive", "launcher_pack"],
    ...extra,
  };
}

export const statsData = {
  launchCount: 42,
  launchDoneCount: 35,
  launchErrorCount: 7,
  totalSeconds: 248400,
  instances: [
    { uuid: "inst-1", name: "1.21.4 NeoForge", count: 20, failed: 3, seconds: 108000, first: 1760000000000, last: 1761390000000, running: false, deleted: false, version: "1.21.4", loader: "neoforge", loaderVersion: "21.4.100" },
    { uuid: "inst-2", name: "1.20.1 Forge", count: 12, failed: 2, seconds: 75600, first: 1757000000000, last: 1761290000000, running: false, deleted: false, version: "1.20.1", loader: "forge", loaderVersion: "47.3.0" },
    { uuid: "inst-3", name: "Fabric 1.21.1", count: 7, failed: 1, seconds: 46800, first: 1760000000000, last: 1761190000000, running: false, deleted: false, version: "1.21.1", loader: "fabric", loaderVersion: "0.16.9" },
    { uuid: "other", name: "其他", count: 3, failed: 1, seconds: 18000, first: 1759000000000, last: 1761000000000, running: false, deleted: false, version: "1.20.4", loader: "", loaderVersion: "" },
    { uuid: "gone", name: "已删整合包", count: 2, failed: 0, seconds: 7200, first: 1758000000000, last: 1760900000000, running: false, deleted: true, version: "1.19.2", loader: "forge", loaderVersion: "43.2.0" },
  ],
};

export const statsSingleDay = {
  days: [{ date: "2026-10-27", seconds: 28800, count: 5, failed: 1 }],
  totalSeconds: 28800,
  activeDays: 1,
  byInstance: [
    { uuid: "inst-1", name: "1.21.4 NeoForge", seconds: 18000, count: 3, failed: 0 },
    { uuid: "inst-2", name: "1.20.1 Forge", seconds: 7200, count: 1, failed: 1 },
    { uuid: "other", name: "其他", seconds: 3600, count: 1, failed: 0 },
  ],
};

export const statsPlaytime = {
  days: [
    { date: "2026-10-20", seconds: 5400, count: 2, failed: 0 },
    { date: "2026-10-21", seconds: 12600, count: 3, failed: 1 },
    { date: "2026-10-22", seconds: 0, count: 0, failed: 0 },
    { date: "2026-10-23", seconds: 7200, count: 1, failed: 0 },
    { date: "2026-10-24", seconds: 18000, count: 4, failed: 0 },
    { date: "2026-10-25", seconds: 9600, count: 2, failed: 0 },
    { date: "2026-10-26", seconds: 3600, count: 1, failed: 0 },
  ],
  totalSeconds: 68400,
  activeDays: 6,
  byInstance: [
    { uuid: "inst-1", name: "1.21.4 NeoForge", seconds: 43200, count: 8, failed: 1 },
    { uuid: "inst-2", name: "1.20.1 Forge", seconds: 18000, count: 3, failed: 0 },
    { uuid: "inst-3", name: "Fabric 1.21.1", seconds: 7200, count: 2, failed: 0 },
  ],
};

export const logRuntime = [
  { time: "19:58:01", text: "[main/INFO] [NeoForge] Mod loading complete", thread: "main", level: "INFO", category: "NeoForge" },
  { time: "19:58:02", text: "[Render thread/INFO] [Minecraft] Setting user: Steve", thread: "Render thread", level: "INFO", category: "Minecraft" },
  { time: "19:58:03", text: "[Worker-Main-1/WARN] [AE2] Missing optional dependency", thread: "Worker-Main-1", level: "WARN", category: "AE2" },
  { time: "19:58:05", text: "[Render thread/INFO] [Minecraft] Loaded 124 mods", thread: "Render thread", level: "INFO", category: "Minecraft" },
];
/** 日志窗口的崩溃分析样例：主因模组初始化失败，另有一条次级发现，供截图走查 */
export const crashAnalysis = {
  kind: "crash_report",
  description: "Mod loading error has occurred",
  exception: "net.minecraftforge.fml.ModLoadingException: Loading errors encountered: [gtladditions]",
  causes: [
    "java.lang.IllegalStateException: Failed to load mod gtladditions",
    "java.lang.NoSuchMethodError: 'void net.minecraft.client.gui.screens.Screen.render(...)'",
  ],
  findings: [
    {
      id: "mod_init_failure",
      severity: "error",
      confidence: "medium",
      evidence: [
        "Mod loading error has occurred",
        "Failed to load mod gtladditions",
        "java.lang.IllegalStateException: Failed to load mod gtladditions",
        "    at net.minecraftforge.fml.ModLoader.waitForTransition(ModLoader.java:239)",
        "    at net.minecraftforge.fml.ModLoader.waitForTransition(ModLoader.java:227)",
        "    at net.minecraftforge.fml.ModLoader.load(ModLoader.java:162)",
        "    at net.minecraftforge.fml.javafmlmod.FMLModContainer.constructMod(FMLModContainer.java:70)",
        "    at net.minecraftforge.fml.ModLoader.gatherAndInitializeMods(ModLoader.java:96)",
        "    at net.minecraftforge.fml.ModLauncher.launch(ModLauncher.java:35)",
        "    at net.minecraftforge.fml.ModLoader.waitForTransition(ModLoader.java:214)",
        "    at net.minecraftforge.fml.ModLoader.load(ModLoader.java:147)",
        "    at net.minecraftforge.fml.ModLoader.collectModClasses(ModLoader.java:382)",
        "    at java.base/java.lang.reflect.Method.invoke(Method.java:580)",
        "    at cpw.mods.modlauncher.Launcher.run(Launcher.java:109)",
        "    ... 18 more",
      ],
      mods: ["gtladditions"],
      details: [
        "stage=Mod loading error has occurred",
        "location=at net.minecraftforge.logging.CrashReportExtender.dumpModLoadingCrashReport(CrashReportExtender.java:60) ~[forge-1.20.1-47.4.16-universal.jar%23231!/:?]",
      ],
    },
    {
      id: "mod_errored",
      severity: "warning",
      confidence: "low",
      evidence: ["Errored mods: gtladditions, oculus, embeddium_extra"],
      mods: ["gtladditions", "oculus", "embeddium_extra"],
      details: [
        "location=at net.minecraftforge.fml.ModLoader.handleCrash(ModLoader.java:288)",
      ],
    },
  ],
  suspectedMods: ["gtladditions", "oculus", "embeddium_extra"],
  minecraftVersion: "1.20.1",
  loader: "forge",
  loaderVersion: "47.4.16",
  javaVersion: "25.0.1",
  memoryMaxMb: 8192,
};

/** 崩溃报告正文（log_read_file 返回）：与上面分析结果同一份崩溃报告 */
export const crashReportLogs = [
  { time: "20:15:31", text: "---- Minecraft Crash Report ----", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "// Embeddium instance tainted by mods: [gtladditions, oculus, embeddium_extra]", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "// Please do not reach out for Embeddium support without removing these mods first.", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "// -------", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "// Don't be sad, have a hug! <3", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "Time: 2026-12-21 20:15:31", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "Description: Mod loading error has occurred", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "java.lang.RuntimeException: Failed to load mod gtladditions", thread: "", level: "Error", category: "" },
  { time: "20:15:31", text: "    at net.minecraftforge.fml.ModLoader.waitForTransition(ModLoader.java:239)", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "    at net.minecraftforge.fml.ModLoader.waitForTransition(ModLoader.java:227)", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "    at net.minecraftforge.fml.ModLoader.load(ModLoader.java:162)", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "Caused by: java.lang.IllegalStateException: Failed to load mod gtladditions", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "    at net.minecraftforge.fml.javafmlmod.FMLModContainer.constructMod(FMLModContainer.java:70)", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "    ... 12 more", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "-- System Details --", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "Minecraft Version: 1.20.1", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "Java Version: 25.0.1, Microsoft", thread: "", level: "None", category: "" },
  { time: "20:15:31", text: "Mem: 8192 MiB", thread: "", level: "None", category: "" },
];

/** SNBT 示例：键、字符串、带后缀的数字、布尔、类型数组与注释各有形态，供截图检查着色 */
export const snbtSample = [
  "{",
  "    # 配置文件示例：JSON 换成 SNBT 后仍要按语法着色",
  "    DataVersion: 3465,",
  "    \"quoted key\": '单引号字符串',",
  "    // 字符串、数字、布尔值",
  "    name: \"新的世界\",",
  "    escaped: \"line\\nnext\",",
  "    enabled: true,",
  "    count: 128b,",
  "    small: 7s,",
  "    seed: 8423456789012L,",
  "    speed: 0.25f,",
  "    ratio: 0.75d,",
  "    mod-id: \"example\",",
  "    blocks: [",
  "        {",
  "            pos: [I; 0, 64, -3],",
  "            state: 0,",
  "            tags: [\"stone\", \"minecraft:stone\"]",
  "        },",
  "        [B; 1b, 0b, 2B],",
  "        [L; 42L, -7L]",
  "    ],",
  "    data: {},",
  "    empty: []",
  "}",
].join("\n");
/** JavaScript 示例：模板字符串、箭头函数、可选链与各类赋值运算符 */
export const jsSample = [
  "// KubeJS 客户端脚本",
  "import { Utils } from \"kubejs\"",
  "",
  "const MAX_COUNT = 64",
  "const config = {",
  "  enabled: true,",
  "  names: [\"Steve\", \"Alex\"],",
  "  port: 25565,",
  "  rate: 0.25,",
  "}",
  "",
  "/**",
  " * 玩家登录时更新设置",
  " */",
  "ClientPlayerEvents.loggedIn((event) => {",
  "  const player = event.player",
  "  const names = config.names.filter((name) => name?.length > 0)",
  "  for (const name of names) {",
  "    player.tell(`Hello, ${name}!`)",
  "    player.tell('count = ' + (MAX_COUNT + 1))",
  "  }",
  "  let count = 0",
  "  count += 1",
  "  count ||= 2",
  "  count &&= 3",
  "  count ??= 4",
  "  const found = names.find((name) => name === \"Alex\") ?? null",
  "  if (!found) return",
  "  console.log(/hello\\/\\d+/i.test(\"hello/12\"))",
  "  setTimeout(() => console.log(\"ready\"), 1000)",
  "})",
].join("\n");
export const configFiles = [
  { name: "options.txt", fileType: "text" },
  { name: "servers.dat", fileType: "nbt" },
  { name: "level.dat", fileType: "nbt" },
  { name: "region/r.0.0.mca", fileType: "mca" },
  { name: "screenshots/2026-10-25.png", fileType: "image" },
  { name: "config/neoforge.toml", fileType: "toml" },
  { name: "logs/latest.log", fileType: "text" },
  { name: "data/cache.bin", fileType: "archive" },
];

const nbt = (name, kind, value, children = [], items = []) => ({
  name, kind, value,
  length: kind === "List" ? items.length : kind === "Compound" ? children.length : 0,
  children, items,
});
export const configNbt = {
  sha1: "nbt-sha1",
  node: nbt("", "Compound", "", [
    nbt("servers", "List", "", [], [
      nbt("", "Compound", "", [
        nbt("name", "String", "Hypixel"),
        nbt("ip", "String", "mc.hypixel.net"),
        nbt("acceptTextures", "Byte", "1"),
      ]),
      nbt("", "Compound", "", [
        nbt("name", "String", "2b2t"),
        nbt("ip", "String", "2b2t.org"),
        nbt("acceptTextures", "Byte", "0"),
      ]),
    ]),
    nbt("DataVersion", "Int", "4189"),
  ]),
};

export const configChunkNbt = {
  sha1: "chunk-sha1",
  node: nbt("", "Compound", "", [
    nbt("Level", "Compound", "", [
      nbt("xPos", "Int", "0"),
      nbt("zPos", "Int", "0"),
      nbt("Status", "String", "minecraft:full"),
      nbt("LastUpdate", "Long", "1761390000"),
      nbt("InhabitedTime", "Long", "128000"),
      nbt("biomes", "Compound", "", [
        nbt("palette", "List", "", [], [nbt("", "String", "minecraft:plains")]),
      ]),
      nbt("block_entities", "List", "", [], []),
    ]),
  ]),
};

export const configMca = [
  { index: 0, x: 0, z: 0, pos: 4096, sectors: 2, time: 1761390000 },
  { index: 1, x: 1, z: 0, pos: 12288, sectors: 3, time: 1761390120 },
  { index: 2, x: 0, z: 1, pos: 20480, sectors: 1, time: 1761390240 },
  { index: 34, x: 2, z: 1, pos: 28672, sectors: 2, time: 1761390360 },
];
export const saves = [
  { dir: "世界一", levelName: "新的世界", lastPlayed: 1761390000, gameType: 0, hardCore: false, difficulty: 2, broken: false, seed: "123456789", icon: "", backups: 2, autoEnter: false },
  { dir: "创造测试", levelName: "创造测试", lastPlayed: 1761290000, gameType: 1, hardCore: false, difficulty: 1, broken: false, seed: "-987654321", icon: "", backups: 0, autoEnter: false },
];


export const packs = [
  { file: "Faithful 32x.zip", description: "经典风格的 32x 材质包", packFormat: 34, minFormat: 34, maxFormat: 34, fail: false, enable: true, icon: "" },
  { file: "FreshAnimations.zip", description: "让生物动作更自然", packFormat: 34, minFormat: 34, maxFormat: 34, fail: false, enable: true, icon: "" },
  { file: "Stay True.zip", description: "保留原版风格的细节增强", packFormat: 34, minFormat: 34, maxFormat: 15, fail: false, enable: false, icon: "" },
];
export const servers = [
  { name: "Hypixel", ip: "mc.hypixel.net", acceptTextures: true, icon: "" },
  { name: "2b2t", ip: "2b2t.org", acceptTextures: false, icon: "" },
  { name: "本地测试服", ip: "127.0.0.1:25565", acceptTextures: true, icon: "" },
];
export const shaders = [
  { file: "ComplementaryReimagined_r5.3.zip", name: "Complementary Reimagined", comment: "综合观感与性能的常用光影", selected: true },
  { file: "BSL_v8.2.08.zip", name: "BSL Shaders", comment: "色彩鲜艳", selected: false },
];
export const schematics = [
  { file: "castle.litematic", name: "中世纪城堡", author: "Steve", description: "带城墙与塔楼的城堡", typeName: "Litematica", width: 64, height: 42, length: 64, blockCount: 182340, blockTypes: 47, fail: false },
  { file: "farm.schem", name: "自动农场", author: "Alex", description: "小型自动甘蔗农场", typeName: "Schematic", width: 12, height: 8, length: 9, blockCount: 864, blockTypes: 6, fail: false },
];
export const datapacks = [
  { name: "更好的合成", file: "better_recipes.zip", description: "增加一批实用合成配方", packFormat: 48, enable: true },
  { name: "平衡调整", file: "balance.zip", description: "调整部分原版数值", packFormat: 48, enable: false },
];
// 收藏：从 Modrinth 真实项目元数据取 Sodium、Complementary Reimagined、Create，图标用项目原始图标。
export const collectItems = embedReal(real.collectItems);
export const collectWithData = {
  items: collectItems,
  groups: { "我的分组": ["col-1"], "模组": ["col-1", "col-3"], "光影包": ["col-2"] },
  groupOrder: ["我的分组", "模组", "光影包"],
};

// 整合包搜索：Modrinth 当前下载量排序的真实列表（标题、简介、作者、分类、图标、下载量与日期均来自接口）。
export const modpackItems = embedReal(real.modpacks.items);

// 添加资源弹窗：NeoForge 1.21.4 的 Modrinth 真实模组搜索命中（含 Iris Shaders、Sodium 等）。
export const resourceItems = embedReal(real.resourceItems);

// 资源详情里的版本列表：Iris Shaders 在 NeoForge 1.21.4 下的真实版本与文件大小。
export const resourceFiles = embedReal(real.resourceFiles);

/** 下载资源前的前置列表：按 Iris Shaders 真实版本元数据（required Sodium）生成。 */
export const resourceDeps = embedReal(real.resourceDeps);

/** 依赖检测结果一屏放不下：`.dep-list` 会滚起来，带滚动条的渲染场景用它 */
export const resourceDepProblemsLong = [
  { modid: "ae2", kind: "missing", required: "geckolib", installed: "", requiredBy: ["Applied Energistics 2"] },
  { modid: "create", kind: "missing", required: "flywheel", installed: "", requiredBy: ["Create"] },
  { modid: "farmersdelight", kind: "missing", required: "jei", installed: "", requiredBy: ["Farmer's Delight"] },
  { modid: "waystones", kind: "missing", required: "balm", installed: "", requiredBy: ["Waystones"] },
  { modid: "sodium", kind: "disabled", required: "0.6.0", installed: "0.6.5", requiredBy: ["Iris Shaders"] },
  { modid: "lithium", kind: "disabled", required: "0.14.0", installed: "0.14.3", requiredBy: ["Sodium Extra"] },
  { modid: "ferritecore", kind: "disabled", required: "6.0.1", installed: "6.0.1", requiredBy: ["ModernFix"] },
  { modid: "architectury", kind: "disabled", required: "13.0.0", installed: "13.0.8", requiredBy: ["Create", "Farmer's Delight"] },
  { modid: "jei", kind: "mismatch", required: "19.20", installed: "19.21.0.247", requiredBy: ["Jade"] },
  { modid: "geckolib", kind: "mismatch", required: "4.7", installed: "4.5.1", requiredBy: ["Applied Energistics 2"] },
  { modid: "iris", kind: "mismatch", required: "1.8.8", installed: "1.8.5", requiredBy: ["Complementary Shaders"] },
  { modid: "cloth_config", kind: "mismatch", required: "15.0.140", installed: "15.0.130", requiredBy: ["Sodium Extra", "Iris Shaders"] },
];

/** 下载中的资源任务：卡片上出「下载中」角标 */
export const resourceStatusRunning = {
  windowOpen: true,
  tasks: [
    { pid: real.mods[0].projectId, fid: real.mods[0].fileId, name: real.mods[0].name, icon: realImage(real.mods[0].icon), progress: 32, done: false, failed: false, cancelled: false },
    { pid: real.mods[1].projectId, fid: real.mods[1].fileId, name: real.mods[1].name, icon: realImage(real.mods[1].icon), progress: 68, done: false, failed: false, cancelled: false },
  ],
};

// 整合包详情：Fabulously Optimized 的真实正文、团队成员、分类与三张实际画廊截图。
export const modpackDetail = embedReal(real.modpacks.detail);

// 资源搜索：Iris Shaders 的真实简介、成员、分类、三张画廊图；版本取自 NeoForge 1.21.4 的接口结果。
export const resourceDetail = embedReal(real.resourceDetail);

export const modpackFiles = embedReal(real.modpacks.files);

// 任务条与失败 / 完成状态沿用真实整合包名、项目图标、版本号与该项目的实际文件名。
const primaryPack = real.modpacks.items[0];
const primaryPackIcon = realImage(primaryPack.image);
const primaryPackFid = (real.modpacks.files.list[0] && real.modpacks.files.list[0].source.fid) || "";
const primaryModFile = "mods/" + real.mods[0].file;

export const modpackStatusFailed = {
  windowOpen: true,
  tasks: [
    { uuid: "task-2", source: primaryPack.source.source, pid: primaryPack.source.pid, fid: primaryPackFid, name: primaryPack.name, icon: primaryPackIcon, kind: "install", state: "downloadFile", now: 18, total: 100, subText: "连接超时", subNow: 0, subTotal: 0, done: false, failed: true, cancelled: false, error: "网络超时", instanceUuid: null },
  ],
};

export const modpackStatus = {
  windowOpen: true,
  tasks: [
    { uuid: "task-1", source: primaryPack.source.source, pid: primaryPack.source.pid, fid: primaryPackFid, name: primaryPack.name, icon: primaryPackIcon, kind: "install", state: "downloadFile", now: 42, total: 100, subText: primaryModFile, subNow: 50, subTotal: 100, done: false, failed: false, cancelled: false, error: null, instanceUuid: null },
  ],
};

export const modpackStatusDone = {
  windowOpen: true,
  tasks: [
    { uuid: "task-3", source: primaryPack.source.source, pid: primaryPack.source.pid, fid: primaryPackFid, name: primaryPack.name, icon: primaryPackIcon, kind: "install", state: "done", now: 100, total: 100, subText: "", subNow: 0, subTotal: 0, done: true, failed: false, cancelled: false, error: null, instanceUuid: "inst-new" },
  ],
};

// 下载管理：文件用兼容 1.21.4 NeoForge 的真实模组文件名，大小、当前字节都按实际版本文件计算。
const sodium = real.mods[0];
const iris = real.mods[1];
const sodiumNow = Math.round(sodium.size * 0.62);
const irisNow = Math.round(iris.size * 0.31);
export const downloadStatus = {
  tasks: [
    { id: 1, total: 1, completed: 0, failed: 0, allBytes: sodium.size, nowBytes: sodiumNow, elapsedMs: 42000, paused: false },
    { id: 2, total: 1, completed: 0, failed: 0, allBytes: iris.size, nowBytes: irisNow, elapsedMs: 42000, paused: false },
  ],
  threads: [
    // state 是内核的口径（winDownload.state.* 的后半段），不是翻译好的文案
    { thread: 0, name: sodium.file, state: "download", progress: 62, nowBytes: sodiumNow, allBytes: sodium.size, speed: 3145728 },
    { thread: 1, name: iris.file, state: "download", progress: 31, nowBytes: irisNow, allBytes: iris.size, speed: 2097152 },
  ],
  speed: 5242880,
  paused: false,
};
// 各 Java 下载源的真实选项与列表：默认筛选为 jdk / 最新主版本 / windows / 本机架构
export const javaDownloadSources = real.javaSources;
export const javaDownloadList = javaDownloadSources.adoptium?.list ?? [];
export const javaDownloadOptionsBySource = Object.fromEntries(
  Object.entries(javaDownloadSources).map(([source, data]) => [
    source,
    data.options ?? { types: [], majors: [], systems: [], archs: [], distributions: [] },
  ]),
);
export const javaDownloadListBySource = Object.fromEntries(
  Object.entries(javaDownloadSources).map(([source, data]) => [source, data.list ?? []]),
);

/** 其余窗口启动时会问到的命令；给空值也让界面能画出来 */
export function moreCommands(extra = {}) {
  return {
    settings_get_launch: { javaList, run: settingsLaunch, window: settingsWindow, client: baseConfig.client, launchCheck: baseConfig.launchCheck },
    settings_get_defaults: { network: settingsNetwork, run: settingsLaunch, window: settingsWindow, client: baseConfig.client, launchCheck: baseConfig.launchCheck },
    main_get_motd: null,
    settings_get_network: settingsNetwork,
    settings_get_local_files: [
      { id: "cache", path: "E:\\M2L\\cache", size: 73400320, deletable: true, children: [] },
      { id: "image", path: "E:\\M2L\\image", size: 12582912, deletable: true, children: [] },
      { id: "download", path: "E:\\M2L\\download", size: 268435456, deletable: true, children: [] },
      { id: "webview", path: "E:\\M2L\\webview", size: 10485760, deletable: true, children: [] },
      { id: "instances", path: "E:\\M2L\\instances", size: 3221225472, deletable: false, children: [] },
      { id: "java", path: "E:\\M2L\\java", size: 536870912, deletable: false, children: [] },
    ],
    settings_get_system_fonts: ["Microsoft YaHei UI", "Segoe UI", "Consolas"],
    resource_view_get: resourceView,
    resource_mod_groups: modGroups,
    resource_mods_update_log: [
      {
        projectId: "sodium",
        name: "Sodium",
        update: [
          { time: 1761400000000, oldVersion: "0.5.8", version: "0.5.11", oldFileId: "4101", fileId: "4288", sha1: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678" },
          { time: 1760200000000, oldVersion: "0.5.5", version: "0.5.8", oldFileId: "3900", fileId: "4101", sha1: "b2c3d4e5f60718293a4b5c6d7e8f901234567890" },
        ],
      },
      {
        projectId: "iris",
        name: "Iris Shaders",
        update: [
          { time: 1761100000000, oldVersion: "1.7.0", version: "1.7.3", oldFileId: "5120", fileId: "5301", sha1: "c3d4e5f60718293a4b5c6d7e8f90123456789012" },
        ],
      },
    ],
    resource_mod_groups_collapsed: [],
    resource_list_mods: mods,
    resource_mods_update_check: {
      checked: 8,
      failed: 0,
      updates: [
        { uuid: "mod-1", file: "appliedenergistics2-15.2.1.jar", disable: false, name: "Applied Energistics 2", version: "15.2.1", source: "curseforge", projectId: "238222", fileId: "5821001", newFileId: "5822001", newVersion: "15.3.0", newFile: "appliedenergistics2-15.3.0.jar", date: "2026-10-22" },
        { uuid: "mod-7", file: "create-6.0.4.jar", disable: false, name: "Create", version: "6.0.4", source: "modrinth", projectId: "create", fileId: "f-1", newFileId: "f-2", newVersion: "6.1.0", newFile: "create-6.1.0.jar", date: "2026-10-21" },
      ],
    },
    resource_mods_dep_test: [
      { modid: "ae2", kind: "missing", required: "geckolib", installed: "", requiredBy: ["Applied Energistics 2"] },
      { modid: "jei", kind: "mismatch", required: "19.20", installed: "19.21.0.247", requiredBy: ["Jade"] },
      { modid: "sodium", kind: "disabled", required: "0.6.0", installed: "0.6.5", requiredBy: ["Iris Shaders"] },
    ],
    // 依赖图取真实版本元数据：Iris Shaders 1.8.8 在 1.21.4 NeoForge 上必装 Sodium。
    resource_mods_dep_tree: (() => {
      const irisMod = mods.find((m) => m.modId === "iris");
      const sodiumMod = mods.find((m) => m.modId === "sodium");
      const node = (m, root) => ({
        key: m.modId,
        label: m.name,
        modId: m.modId,
        version: m.version,
        icon: m.icon,
        root,
        nested: false,
        virtual: false,
        installed: true,
        missing: false,
        disabled: false,
        mandatory: true,
        required: root ? [] : [irisMod.modId],
        problem: null,
      });
      return {
        nodes: [node(irisMod, true), node(sodiumMod, false)],
        edges: [{ id: "dep-" + irisMod.modId + "-" + sodiumMod.modId, from: irisMod.modId, to: sodiumMod.modId, optional: false, required: sodiumMod.version }],
      };
    })(),
    resource_view_set: null,
    resource_mod_groups_collapsed_set: null,
    add_get_version_types: ["release", "snapshot", "old_beta", "old_alpha"],
    add_get_pack_types: ["curseforge", "modrinth", "mmc", "hmcl"],
    add_get_support_loaders: ["normal", "forge", "neoforge", "fabric", "quilt", "optifine", "liteloader", "cleanroom"],
    add_set_close_guard: null,
    add_create_new: "new-instance-uuid",
    window_ensure_model: null,
    window_drop_model: null,
    add_modpack_last_source: "modrinth",
    add_modpack_set_last_source: null,
    add_resource_set_last_source: null,
    add_resource_categories: { adventure: "冒险", tech: "科技" },
    add_resource_game_versions: ["1.21.4", "1.21.1", "1.20.1", "1.19.2"],
    add_resource_sort_type: ["relevance", "downloads", "follows", "newest", "updated"],
    resource_mod_group_order: [],
    resource_mod_group_order_set: null,
    settings_save_launch: null,
    account_get_textures: {
      skins: [
        { sha1: "skin-1", name: "经典 Steve", variant: "classic", active: true },
        { sha1: "skin-2", name: "纤细 Alex", variant: "slim", active: false },
      ],
      capes: [
        { sha1: "cape-1", name: "Migrator", active: true },
      ],
    },
    add_resource_last_source: "modrinth",
    add_resource_source_type: ["curseforge", "modrinth"],
    collect_get_data: collectData,
    collect_project_icon: null,
    collect_image_url: null,
    collect_set_group_items: null,
    collect_remove_items: null,
    collect_add_group: null,
    collect_remove_group: null,
    // 搜索源是六个下载源；get_options 的 types 是包类型 jdk / jre，别混用
    java_download_get_types: ["adoptium", "zulu", "openj9", "foojay", "liberica", "custom"],
    // 按 source 参数取该源的真实选项与列表；自定义源没有下载列表
    java_download_get_options: { __bySource: javaDownloadOptionsBySource },
    java_download_get_list: { __bySource: javaDownloadListBySource },
    block_get_groups: blockGroups,
    block_skin_cat: [],
    block_set_groups: null,
    block_list: blockItems,
    log_get_files: [],
    log_get_runtime: logRuntime,
    log_set_setting: null,
    export_get_info: exportInfo,
    // 导出 / 服务器包生成：截图里不真的落盘
    export_run: null,
    export_list_dir: {
      __dirs: {
        "": exportRoot,
        mods: [entry("mods/sodium-0.6.5.jar", 2_400_000), entry("mods/iris-1.8.8.jar", 1_800_000)],
        config: [entry("config/neoforge.toml", 1200)],
        saves: [entry("saves/世界一/level.dat", 2048)],
        resourcepacks: [entry("resourcepacks/FreshAnimations.zip", 4_800_000), entry("resourcepacks/Faithful 32x.zip", 12_000_000)],
      }
    },
    // 服务器实例窗口按顶层目录列"要同步的文件"，目录大小算整棵子树
    export_list_dir_sized: [
      { path: "mods", dir: true, size: 24117248, url: "", modId: null, fileId: null, customProjectId: null, customFileId: null, customId: false, sha1: "" },
      { path: "config", dir: true, size: 1048576, url: "", modId: null, fileId: null, customProjectId: null, customFileId: null, customId: false, sha1: "" },
      { path: "defaultconfigs", dir: true, size: 524288, url: "", modId: null, fileId: null, customProjectId: null, customFileId: null, customId: false, sha1: "" },
      { path: "resourcepacks", dir: true, size: 8388608, url: "", modId: null, fileId: null, customProjectId: null, customFileId: null, customId: false, sha1: "" },
    ],
    window_log_frontend: null,
    export_list_instance_dir: {
      __dirs: {
        "": exportInstanceRoot,
        ".minecraft": [entry(".minecraft/options.txt", 2048), entry(".minecraft/servers.dat", 512)],
      }
    },
    lobby_prepare: lobbyView,
    lobby_status: lobbyView,
    config_tree_width: 240,
    config_get_files: configFiles,
    config_open_nbt: { __byIndex: { null: configNbt, default: configNbt, "0": configChunkNbt } },
    config_get_nbt: configNbt,
    config_get_mca: configMca,
    config_get_image: realImage("blocks/minecraft_grass_block.png"),
    // 二进制视图：256 字节（16 行）× 16，凑一个看得出列对齐的十六进制块
  config_get_bytes_slice: {
    offset: 0,
    length: 256,
    total: 8192,
    data: Buffer.from(
      Array.from({ length: 256 }, (_, i) => (i % 16 === 0 ? 0x30 + ((i / 16) % 10) : 0x20 + (i % 0x5f))),
    ).toString("base64"),
  },
    config_delete_file: null,
    config_close_nbt: null,
    config_get_file: {
      text: "{\n  \"version\": 1,\n  \"ingredientDedupe\": true,\n  \"entitySectionCME\": false,\n  \"debugItemStackModifications\": false,\n  \"scoreboardDebug\": false,\n  \"debugNativeImage\": false,\n  \"disableEternalStarlightProgress\": false,\n  \"skipTickingUnloadedFluxNetworks\": true\n}\n",
      sha1: "2e9b17b40d77c3107b50327b4793041093e550cc",
    },
    resource_list_saves: saves,
    gamepad_get_actions: gamepadActions,
    gamepad_list: [],
    gamepad_get_profiles: gamepadProfiles,
    gamepad_get_config: gamepadConfig,
    app_build_exe_info: { path: "E:\\code\\ModernMinecraftLauncher\\target\\prerelease\\mml-gui-x64.exe", sha1: "425d55ceb3f48a53637796b4afb6b66304e0900a" },
    stats_get_playtime: statsPlaytime,
    add_modpack_list: { items: modpackItems, count: modpackItems.length },
    add_modpack_detail: modpackDetail,
    add_modpack_file: modpackFiles,
    add_modpack_status: { windowOpen: false, tasks: [] },
    add_modpack_cancel: null,
    add_modpack_clear_done: null,
    add_resource_list: { items: [], count: 0 },
    resource_list_resourcepacks: packs,
    resource_list_servers: servers,
    resource_list_shaderpacks: shaders,
    resource_list_schematics: schematics,
    resource_list_datapacks: datapacks,
    resource_list_screenshots: [],
    download_get_status: { tasks: [], threads: [], speed: 0, paused: false },
    ...extra,
  };
}

export function commonCommands(extra = {}) {
  return {
    window_get_gui_config: baseConfig,
    // 升级浮层 / 主窗口顶栏的 Java 安装指示 / .minecraft 探测：App 级组件每屏都会读
    window_upgrade_status: { running: false, done: false, cancelled: false, now: 0, total: 0 },
    java_download_status: [],
    window_check_minecraft: null,
    settings_resource_map_running: false,
    server_instance_get_meta: {
      name: "Better MC",
      version: "1.20.1",
      text: "服务端整合包",
      url: "https://example.com/pack",
      format: "mml",
      folder: "E:\\M2L\\server\\Better MC",
      baseFiles: [],
      configs: null,
    },
    server_instance_get_ids: [],
    server_instance_config_diff: { generated: true, added: ["server.properties"], modified: ["ops.json"], deleted: [], files: ["server.properties", "ops.json", "whitelist.json"] },
    server_instance_get_snapshot: { generated: false, mods: [], packs: [] },
    custom_ui_status: customUiStatus,
    custom_home_status: customHomeStatus,
    app_build_info: buildInfo,
    account_get_accounts: accounts,
    account_refresh_account_token: true,
    main_get_java_list: javaList,
    export_get_java_list: downloadedJavaList,
    main_get_running: [],
    main_get_news: news,
    main_get_system_memory: { total: 32768, free: 16384 },
    main_load_state: { ok: true, error: null },
    // 主窗口挂载时会探测调试器；返回没装，避免截图报告里记一条未 mock
    main_detect_debuggers: { nsight: null },
    main_get_instance_args: instanceArgs,
    main_get_instance_langs: [
      { code: "zh_cn", name: "简体中文" },
      { code: "en_us", name: "English" },
    ],
    add_modpack_status: { windowOpen: false, tasks: [] },
    add_resource_status: { windowOpen: false, tasks: [] },
    main_music_base_url: "",
    // 账号头像由 run.mjs 用独立本地服务提供（target/temp/screenshot-real/assets/accounts），避免 Vite 把无扩展名文件当模块解析。
    main_image_base_url: "",
    main_take_start_arg: null,
    // 启动命令预览：null 表示不弹「确认命令」
    main_launch_commands: null,
    main_launch_state: null,
    // 启动流程会按顺序问这几个：默认都不用问，场景里再覆盖
    main_check_launch: null,
    main_gamepad_needs_asm: false,
    main_auto_save_target: null,
    account_add_account: null,
    main_get_versions: addVersions,
    main_refresh_versions: addVersions,
    add_get_loader_versions: ["0.16.10", "0.16.9", "0.15.11"],
    // 一次打开压缩包的结果：条目 + 类型 + 名字 + 是否服务器包
    add_list_archive: {
      entries: [
        "manifest.json",
        "mods/",
        "mods/sodium.jar",
        "mods/iris.jar",
        "config/",
        "config/sodium-options.json",
      ],
      packType: "curseforge",
      name: "Better MC",
      serverPack: false,
    },
    add_scan_folder: [
      { path: "E:\\M2L\\instances\\Better MC", name: "Better MC" },
      { path: "E:\\M2L\\instances\\RLCraft", name: "RLCraft" },
    ],
    add_list_dir: [
      { name: "mods", isDir: true },
      { name: "config", isDir: true },
      { name: "options.txt", isDir: false },
    ],
    add_probe_server_pack: {
      url: "https://example.com/pack/server.json",
      name: "Better MC Server",
      version: "1.20.1",
      loader: "forge",
      loaderVersion: "47.2.0",
      packVersion: "1.0.0",
      text: "服务端整合包，包含 128 个模组",
      fileCount: 132,
      archiveCount: 4,
      // 清单里的可选模组：首次导入前让玩家挑这次下哪些
      mods: [],
    },
    main_get_custom_json: [],
    settings_get_bg: { mode: "None", source: "", dataUrl: "", opacity: 100, blur: 0, frosted: true, nativeSize: 0 },
    // 云服务器测速与联机大厅背景：都在 App 级组件上，每个窗口挂载时就会问
    settings_cloud_servers: [],
    lobby_frp_keys: { natfrp: "", openfrp: "" },
    settings_cloud_test_servers: [],
    settings_cloud_server_statuses: [],
    lobby_background: null,
    // 加载背景图：用真实整合包画廊里的游戏截图，不再用 8×8 占位色块
    settings_set_bg: realImage("gallery/1KVo5zza-0.webp"),
    // 复制进启动器目录：返回副本的相对路径（不写配置，随后由 settings_set_bg 生效）
    settings_bg_copy_source: "bg/bg_source.png",
    // 没设自定义程序图标：预览位是占位字形
    settings_get_program_icon: null,
    log_get_setting: {
      wordWrap: false,
      auto: true,
      enableNone: true,
      enableInfo: true,
      enableWarn: true,
      enableError: true,
      enableDebug: false,
      autoShow: false,
    },
    download_get_status: { tasks: [], threads: [], speed: 0, paused: false },
    stats_get_data: statsData,
    stats_get_playtime_single: statsSingleDay,
    block_status: { rendered: false, version: "", running: false, now: 0, total: 0, text: null, error: null },
    window_save_gui_config: null,
    window_check_colormc: null,
    window_is_maximized: false,
    window_is_fullscreen: false,
    window_set_title: null,
    window_activate_decoration: "custom",
    ...moreCommands(),
    ...extra,
  };
}

// ---------------- 实例云同步 ----------------

/** 标题栏的云服务器：一台自建 MML、一台网盘（网盘才有「压缩包」同步选项） */
export const cloudServers = [
  {
    id: "srv-mml",
    kind: "mml",
    name: "自建云同步",
    server: "https://cloud.example.com",
    serverKey: "srv-key",
    clientKey: "client-key",
    username: "steve",
    email: "steve@example.com",
  },
  {
    id: "srv-pan",
    kind: "openlist",
    name: "OpenList 网盘",
    server: "https://openlist.example.com",
    serverKey: "",
    clientKey: "",
    username: "steve",
    email: "",
  },
];

/** 已绑定的云端实例配置 */
export const cloudConfig = {
  server: "https://cloud.example.com",
  serverKey: "srv-key",
  clientKey: "client-key",
  remoteUuid: "9f3a-c21d-77b0",
  serverId: "srv-mml",
};

/** 云端状态里的存档行（实例页签与存档页签共用） */
export const cloudWorlds = [
  { uuid: "save-1", name: "新的世界", time: "2026-12-10 21:04", files: 128, size: 48234496, backups: 2, icon: "" },
  { uuid: "save-2", name: "创造测试", time: "2026-12-08 19:22", files: 64, size: 18874368, backups: 0, icon: "" },
];

/** 云端实例状态：已启用，占用约 700 MB / 5 GB */
export const cloudStatus = {
  enabled: true,
  used: 734003200,
  quota: 5368709120,
  instance: { exists: true, time: "2026-12-10 21:04", size: 48234496, files: 128 },
  worlds: cloudWorlds,
  running: false,
};

/** 云端配置清单：目录 + 模组 / 资源包 / 配置文件，勾选状态按它推 */
export const cloudConfigFiles = [
  { path: ".minecraft", size: 0, modified: "", synced: false, locked: false, pid: "", fid: "", source: "", selectable: false, dir: true },
  { path: ".minecraft/mods", size: 0, modified: "", synced: false, locked: false, pid: "", fid: "", source: "", selectable: false, dir: true },
  { path: ".minecraft/mods/sodium-0.5.11.jar", size: 874496, modified: "2026-12-10 20:58", synced: true, locked: false, pid: "a1b2c3", fid: "4101", source: "modrinth", selectable: true, dir: false },
  { path: ".minecraft/mods/iris-1.7.3.jar", size: 1285120, modified: "2026-12-10 20:58", synced: true, locked: false, pid: "d4e5f6", fid: "5301", source: "modrinth", selectable: true, dir: false },
  { path: ".minecraft/mods/create-6.1.0.jar", size: 1588224, modified: "2026-12-10 20:58", synced: false, locked: false, pid: "0a1b2c", fid: "7712", source: "curseforge", selectable: true, dir: false },
  { path: ".minecraft/config", size: 0, modified: "", synced: false, locked: false, pid: "", fid: "", source: "", selectable: false, dir: true },
  { path: ".minecraft/config/sodium-options.json", size: 2252, modified: "2026-12-09 22:41", synced: true, locked: false, pid: "", fid: "", source: "", selectable: true, dir: false },
  { path: ".minecraft/config/iris.properties", size: 780, modified: "2026-12-09 22:41", synced: false, locked: false, pid: "", fid: "", source: "", selectable: true, dir: false },
  { path: ".minecraft/resourcepacks", size: 0, modified: "", synced: false, locked: false, pid: "", fid: "", source: "", selectable: false, dir: true },
  { path: ".minecraft/resourcepacks/Stay True.zip", size: 18874368, modified: "2026-12-05 18:12", synced: false, locked: false, pid: "3c4d5e", fid: "8821", source: "curseforge", selectable: true, dir: false },
  { path: ".minecraft/options.txt", size: 4210, modified: "2026-12-10 21:02", synced: true, locked: false, pid: "", fid: "", source: "", selectable: false, dir: false },
];

/** 云端实例的备份 */
export const cloudBackups = [
  { id: "bk-1", time: "2026-12-09 20:10", note: "手动备份", size: 47185920, files: 126, icon: "" },
  { id: "bk-2", time: "2026-12-01 22:35", note: "", size: 45088768, files: 120, icon: "" },
];

/**
 * 云同步窗口的公共命令
 *
 * 场景只覆盖需要改的那几条（没服务器 / 没实例 / 未绑定 / 同步中），其余沿用这里的已连接状态。
 *
 * - `extra`: 覆盖项
 */
export function cloudCommands(extra = {}) {
  return {
    settings_cloud_servers: cloudServers,
    resource_cloud_bound_server: "srv-mml",
    resource_cloud_select_server: cloudConfig,
    resource_cloud_get_config: cloudConfig,
    resource_cloud_status: cloudStatus,
    resource_cloud_config_files: cloudConfigFiles,
    resource_cloud_checked: cloudConfigFiles.filter((file) => !file.dir && file.selectable).map((file) => file.path),
    resource_cloud_list_backups: cloudBackups,
    resource_cloud_sync_mode: false,
    resource_list_saves: saves,
    ...extra,
  };
}

// ---------------- OpenList / OneDrive 文件源 ----------------

/** OpenList 服务器（标题栏下拉的第一项） */
export const openlistServers = [
  {
    id: "ol-main",
    name: "OpenList · 主节点",
    server: "https://openlist.example.com",
    username: "steve",
    hasPassword: true,
    hasToken: true,
  },
];

/** OneDrive 账户（与 OpenList 并列成来源列表） */
export const oneDriveAccounts = [{ id: "od-1", name: "个人网盘", email: "steve@outlook.com" }];

/** /mml 目录：两个文件夹 + 三个文件 */
export const openlistNodes = [
  { name: "整合包", path: "/mml/整合包", isDir: true, size: 0, modified: "2026-12-10T21:04:00+08:00", thumb: "" },
  { name: "服务端", path: "/mml/服务端", isDir: true, size: 0, modified: "2026-12-08T19:22:00+08:00", thumb: "" },
  { name: "Better MC 1.20.1.zip", path: "/mml/Better MC 1.20.1.zip", isDir: false, size: 612368384, modified: "2026-12-10T21:04:00+08:00", thumb: "" },
  { name: "RLCraft 2.9.3.zip", path: "/mml/RLCraft 2.9.3.zip", isDir: false, size: 289406976, modified: "2026-12-06T11:37:00+08:00", thumb: "" },
  { name: "instance.json", path: "/mml/instance.json", isDir: false, size: 1840, modified: "2026-12-10T21:04:00+08:00", thumb: "" },
];

/**
 * OpenList 窗口的公共命令
 *
 * - `extra`: 覆盖项
 */
export function openlistCommands(extra = {}) {
  return {
    settings_openlist_servers: openlistServers,
    settings_onedrive_accounts: [],
    openlist_ensure_root: true,
    openlist_instances: [],
    openlist_list: { write: true, nodes: openlistNodes },
    onedrive_ensure_root: true,
    onedrive_instances: [],
    onedrive_list: { write: true, nodes: openlistNodes },
    // 文件管理写操作：截图里不真的改动远端
    openlist_mkdir: null,
    openlist_rename: null,
    openlist_remove: null,
    openlist_upload: null,
    onedrive_mkdir: null,
    onedrive_rename: null,
    onedrive_remove: null,
    onedrive_upload: null,
    ...extra,
  };
}

/** 年度报告用的整年每日数据（2026）：报告页签按年拉一次 */
export const statsReportPlaytime = {
  days: [
    { date: "2026-01-12", seconds: 7200, count: 1, failed: 0 },
    { date: "2026-02-03", seconds: 14400, count: 2, failed: 0 },
    { date: "2026-03-18", seconds: 21600, count: 3, failed: 1 },
    { date: "2026-04-07", seconds: 10800, count: 2, failed: 0 },
    { date: "2026-05-21", seconds: 28800, count: 4, failed: 1 },
    { date: "2026-06-11", seconds: 18000, count: 2, failed: 0 },
    { date: "2026-07-02", seconds: 36000, count: 5, failed: 1 },
    { date: "2026-07-28", seconds: 25200, count: 3, failed: 0 },
    { date: "2026-08-15", seconds: 32400, count: 4, failed: 0 },
    { date: "2026-09-09", seconds: 19800, count: 2, failed: 1 },
    { date: "2026-10-27", seconds: 28800, count: 5, failed: 1 },
    { date: "2026-11-14", seconds: 16200, count: 2, failed: 0 },
    { date: "2026-12-10", seconds: 21600, count: 3, failed: 0 },
  ],
  totalSeconds: 295200,
  activeDays: 13,
  byInstance: [
    { uuid: "inst-1", name: "1.21.4 NeoForge", seconds: 108000, count: 20, failed: 3 },
    { uuid: "inst-2", name: "1.20.1 Forge", seconds: 75600, count: 12, failed: 2 },
    { uuid: "inst-3", name: "Fabric 1.21.1", seconds: 46800, count: 7, failed: 1 },
    { uuid: "other", name: "其他", seconds: 18000, count: 3, failed: 1 },
    { uuid: "gone", name: "已删整合包", seconds: 7200, count: 2, failed: 0 },
  ],
};
