// 截图场景表：一个场景 = 一个窗口 + 一份数据 + 可选的操作序列。
//
// - kind / label: 决定挂哪个窗口（label 是 Tauri 窗口标签，见 windowManager 的 resolveKind）
// - size: 视口尺寸；不同窗口按实际最小尺寸给
// - query: 附加到 URL 的参数（窗口族要 uuid）
// - commands: 覆盖 data.mjs 的公共命令
// - actions: 字符串按 JS 执行；{ wait } 等待；{ eval } 执行后等一会
import {
  addVersions, blockItems, collectItems, collectWithData, commonCommands, downloadStatus, groups, instances, javaDownloadSources, lobbyView,
  lobbyLocalGames, lobbyFrpKeys, lobbyFrpTunnels, lobbyFrpNodes, lobbyFrpAccount, lobbyCustomEntries,
  statsSingleDay, customHomeStatus, customUiStatus, modpackDetail, modpackFiles, modpackItems, modpackStatus, modpackStatusDone, modpackStatusFailed,
  resourceDeps, resourceDepProblemsLong, resourceDetail, resourceFiles, resourceItems, resourceStatusRunning,
  colorMcInfo, minecraftInfo,
  datapacks, javaList, resourceView, saves, schematics, servers, shaders, svgImage, mods, baseConfig,
  serverInstanceCommands, serverInstanceMeta,
  cloudCommands, cloudStatus, cloudConfig,
  openlistCommands, openlistNodes, statsReportPlaytime,
  crashAnalysis, crashReportLogs,
  configFiles, snbtSample,
  jsSample,
} from "./data.mjs";

/** Adoptium 默认列表的第一项：下载中状态要按它的 uuid 匹配 */
const javaAdoptiumFirst = javaDownloadSources.adoptium?.list?.[0] ?? { uuid: "", name: "" };

function base(extra = {}, view = {}) {
  const cfg = commonCommands().window_get_gui_config;
  return commonCommands({
    main_get_instances: instances,
    main_get_groups: groups,
    settings_scan_java: javaList,
    ...extra,
    window_get_gui_config: {
      ...cfg,
      mainWindow: { ...cfg.mainWindow, ...view },
      ...(extra.window_get_gui_config || {}),
    },
  });
}

/** 已设置方块图标的实例，及方块列表已渲染的状态：主窗口的移除入口截图共用 */
const blockIconInstances = instances.map((item) => ({ ...item, blockIcon: true }));
const blockRendered = { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null };

const withView = (category, extra = {}, modView = "list") =>
  base({
    resource_view_get: { ...resourceView, category, modView },
    ...extra,
  });

/** 崩溃分析截图共用的崩溃报告路径与命令 */
const logAnalysisCrashFile = "E:\\M2L\\instances\\inst-1\\crash-reports\\crash-2026-12-21_20.15.32-client.txt";
const logAnalysisCommands = () => base({
  log_get_files: [logAnalysisCrashFile],
  log_read_file: crashReportLogs,
  log_analyze: crashAnalysis,
});

/** 在日志来源菜单里点中那份崩溃报告 */
const pickCrashLog =
  "(() => { const b = [...document.querySelectorAll('.source-menu .source-option')].find((x) => x.textContent.includes('crash-2026-12-21_20.15.32-client.txt')); if (!b) return false; b.click(); return true; })()";

/** 选择崩溃报告后等读取与分析都回来 */
const pickCrashLogActions = () => [
  { eval: click(".frame-head .log-source-select .source-btn"), after: 400 },
  { eval: pickCrashLog },
  { wait: 700 },
];


/** 添加实例 · 云同步页签用的已配置服务器（只服务这一屏，与云同步窗口那份 mock 无关） */
const addCloudServers = [
  { id: "srv-mml", kind: "mml", name: "自建云同步", server: "https://cloud.example.com", serverKey: "srv-key", clientKey: "client-key", username: "steve", email: "" },
];

/** 添加实例 · 云同步页签的云端实例：两条可下载、一条已在本机 */
const addCloudRemote = [
  { uuid: "cloud-a", name: "Better MC 1.21", downloaded: false, localUuid: "", localName: "" },
  { uuid: "cloud-b", name: "原版生存", downloaded: false, localUuid: "", localName: "" },
  { uuid: "cloud-c", name: "Create 机械", downloaded: true, localUuid: "inst-1", localName: "Create 机械（本地）" },
];

/** 联机大厅：准备与轮询用同一份快照，页面上再覆盖 state / nodes 之类 */
const lobbyBase = (extra) => ({
  lobby_prepare: { ...lobbyView, ...extra },
  lobby_status: { ...lobbyView, ...extra },
});

/** 联机大厅 · 建房完成后的快照：邀请码 / 地址 / 难度 / 两位成员 */
const lobbyRoomState = {
  state: "host-ok",
  index: 3,
  room: "A1B2C3",
  address: "192.168.1.20:25565",
  difficulty: "普通",
  exception: null,
  profiles: [
    { id: "p1", name: "jeb_", kind: "HOST", vendor: "" },
    { id: "p2", name: "Alex", kind: "GUEST", vendor: "Terracotta" },
  ],
};

/** 联机大厅 · FRP 三个平台页的公共假数据：切过去自动拉的隧道 / 节点 / 账户 */
const lobbyFrpCommands = {
  lobby_frp_tunnels: lobbyFrpTunnels,
  lobby_frp_nodes: lobbyFrpNodes,
  lobby_frp_account: lobbyFrpAccount,
  // 拉完隧道顺手测一轮节点延迟，两个节点各给一个毫秒数
  lobby_frp_ping: [12, 48],
};

const click = (selector) =>
  "(() => { const el = document.querySelector(" + JSON.stringify(selector) + "); if (el) { el.click(); return true; } return false; })()";

const clickTab = (text) =>
  "(() => { const b = [...document.querySelectorAll('.tab-rail .tab-item')].find((x) => x.textContent.includes(" +
  JSON.stringify(text) +
  ")); if (b) { b.click(); return true; } return false; })()";

/** 在指定容器里按可见文字点按钮；先精确匹配，再退回包含匹配 */
const clickText = (text, scope = "body") =>
  "(() => { const root = document.querySelector(" + JSON.stringify(scope) + "); if (!root) return false;" +
  " const els = [...root.querySelectorAll('button, [role=\"button\"], .tab-item, .seg-item')];" +
  " const el = els.find((x) => x.textContent.trim() === " + JSON.stringify(text) + ") ||" +
  " els.find((x) => x.textContent.includes(" + JSON.stringify(text) + "));" +
  " if (!el) return false; el.click(); return true; })()";

/** 点 IconTabs 的图标页签（导出窗口那种整行等分的选项卡） */
const clickIconTab = (text) =>
  "(() => { const b = [...document.querySelectorAll('.tabs .tab-btn')].find((x) => x.textContent.includes(" +
  JSON.stringify(text) +
  ")); if (b) { b.click(); return true; } return false; })()";
/** 给下拉框设值并触发 change，绕开原生弹层 */
const selectValue = (selector, value) =>
  "(() => { const el = document.querySelector(" + JSON.stringify(selector) + "); if (!el) return false;" +
  " el.value = " + JSON.stringify(value) + "; el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()";

/** 给第 index 个匹配的下拉设值 */
const selectAt = (selector, index, value) =>
  "(() => { const el = [...document.querySelectorAll(" + JSON.stringify(selector) + ")][" + index + "]; if (!el) return false;" +
  " el.value = " + JSON.stringify(value) + "; el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()";

/** 点树里某一行的名字：基础文件树看 .ft-name，配置表看 .si-name */
const clickRowText = (text, rowSel = ".ft-row") =>
  "(() => { const rows = [...document.querySelectorAll(" + JSON.stringify(rowSel) + ")];" +
  " const row = rows.find((x) => (x.querySelector('.ft-name, .si-name')?.textContent || '').trim() === " + JSON.stringify(text) + ");" +
  " if (!row) return false; (row.querySelector('.ft-name, .si-name') || row).click(); return true; })()";

/** 给输入框填值并触发 input / change */
const setInput = (selector, value) =>
  "(() => { const el = document.querySelector(" + JSON.stringify(selector) + "); if (!el) return false;" +
  " el.value = " + JSON.stringify(value) + "; el.dispatchEvent(new Event('input', { bubbles: true }));" +
  " el.dispatchEvent(new Event('change', { bubbles: true })); return true; })()";

/** 向页面派发一条后端事件 */
const emit = (name, payload) => "window.__SHOT__.emit(" + JSON.stringify(name) + ", " + JSON.stringify(payload) + ")";

/** McMod 整合包搜索：真实百科条目字段，卡片图 / 简介沿用现有假数据 */
const mcmodModpacks = [
  ["Create 101", "10", "381231", "围绕机械动力的整合包。", ["Snownee", "纪华裕"]],
  ["Create 101 第二季", "172", "446674", "机械动力整合包第二季。", ["Snownee", "尤里的猫", "MalayP", "Cannoner_RSBR"]],
  ["Create Live", "209", "374941", "机械动力主题整合包。", ["Blizzor"]],
  ["CreateTogether", "265", "478526", "适合多人游玩的机械动力整合包。", ["Niels Pilgaard Grøndahl"]],
].map(([name, mcmodId, curseforgeId, summary, authors], i) => ({
  ...modpackItems[i],
  name,
  summary,
  authors: authors.map((name) => ({ name, logo: null })),
  url: `https://www.curseforge.com/minecraft/modpacks/${curseforgeId}`,
  source: { fileType: "modpack", source: "curseforge", pid: curseforgeId, fid: "" },
  mcmod: {
    mcmodId,
    mcmodName: name,
    curseforgeId,
    curseforgeUrl: `https://www.curseforge.com/minecraft/modpacks/${curseforgeId}`,
    modrinthId: "",
    modrinthUrl: "",
    mcmodUrl: `https://www.mcmod.cn/Modpack/${mcmodId}.html`,
  },
}));

export const scenarios = [
  /* ---------------- 主窗口 ---------------- */
  { id: "main-group", kind: "main", label: "mml-main", commands: base({}, { viewMode: "group", startupPage: "List" }) },
  {
    id: "main-global-search",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: click('.topbar-icon-btn[aria-label="搜索指令"]'), after: 450 },
      { eval: setInput('.topbar .search-box input', '打开文件夹'), after: 450 },
    ],
  },
  // 标题栏输入框内的按钮：把当前输入带进弹窗搜索
  {
    id: "main-global-search-modal",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: click('.topbar-icon-btn[aria-label="搜索指令"]'), after: 450 },
      { eval: setInput('.topbar .search-box input', '打开文件夹'), after: 350 },
      { eval: click('.topbar .gs-action'), after: 500 },
    ],
  },
  {
    id: "main-global-search-settings",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: click('.topbar-icon-btn[aria-label="搜索指令"]'), after: 450 },
      { eval: setInput('.topbar .search-box input', '设置'), after: 450 },
    ],
  },
  // 主窗口全局搜索：实例、分组与实例设置（窗口大小）也能搜到
  {
    id: "main-global-search-instance",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: click('.topbar-icon-btn[aria-label="搜索指令"]'), after: 450 },
      { eval: setInput('.topbar .search-box input', '1.21.4'), after: 450 },
    ],
  },
  {
    id: "main-global-search-group",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: click('.topbar-icon-btn[aria-label="搜索指令"]'), after: 450 },
      { eval: setInput('.topbar .search-box input', '生存'), after: 450 },
    ],
  },
  {
    id: "main-global-search-window-size",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: click('.topbar-icon-btn[aria-label="搜索指令"]'), after: 450 },
      { eval: setInput('.topbar .search-box input', '窗口大小'), after: 450 },
    ],
  },
  { id: "main-detail", kind: "main", label: "mml-main", commands: base({}, { viewMode: "list", startupPage: "List" }) },
  {
    id: "main-detail-scroll",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: clickText("实例设置"), after: 1000 },
      { eval: "(() => { const el = [...document.querySelectorAll('.meta-label')].find((x) => x.textContent.includes('使用的 Java')); if (!el) return false; el.scrollIntoView({ block: 'start' }); return true; })()", after: 600 },
    ],
  },
  {
    id: "main-advanced",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "list", startupPage: "List" }),
    actions: [
      { eval: clickText("实例设置"), after: 1000 },
      { eval: "(() => { const el = [...document.querySelectorAll('button')].find((b) => b.textContent.includes('扩展参数')); if (!el) return false; el.scrollIntoView({ block: 'center' }); el.click(); return true; })()", after: 900 },
    ],
  },
  {
    id: "main-advanced-scroll",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: clickText("实例设置"), after: 900 },
      { eval: "(() => { const el = [...document.querySelectorAll('button')].find((b) => b.textContent.includes('扩展参数')); if (!el) return false; el.scrollIntoView({ block: 'center' }); el.click(); return true; })()", after: 700 },
      { eval: "(() => { const el = [...document.querySelectorAll('.meta-label')].find((x) => x.textContent.includes('GC 回收器')); if (!el) return false; el.scrollIntoView({ block: 'start' }); return true; })()", after: 500 },
    ],
  },
  { id: "main-home", kind: "main", label: "mml-main", commands: base({}, { viewMode: "group", startupPage: "Home" }) },
  {
    id: "main-launching",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "list", startupPage: "List" }),
    actions: [
      { eval: emit("launch-state", { uuid: "inst-1", state: "download", progress: 42 }), after: 800 },
    ],
  },
  {
    id: "main-running",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: emit("launch-state", { uuid: "inst-1", state: "end", progress: null }), after: 800 }],
  },
  { id: "main-empty", kind: "main", label: "mml-main", commands: base({ main_get_instances: [], main_get_groups: [] }, { viewMode: "group" }) },
  {
    id: "main-ctx-menu",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [{ eval: "(() => { const row = [...document.querySelectorAll('.inst-row')].find((x) => x.textContent.includes('纯净 1.20.4')) || document.querySelector('.inst-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 320, clientY: 520, button: 2 })); return true; })()", after: 400 }],
  },
  {
    id: "main-rename-modal",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const row = [...document.querySelectorAll('.inst-row')].find((x) => x.textContent.includes('纯净 1.20.4')) || document.querySelector('.inst-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 320, clientY: 520, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("重命名", ".row-ctx-menu"), after: 450 },
    ],
  },
  {
    id: "main-copy-modal",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const row = [...document.querySelectorAll('.inst-row')].find((x) => x.textContent.includes('纯净 1.20.4')) || document.querySelector('.inst-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 320, clientY: 520, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("复制实例", ".row-ctx-menu"), after: 450 },
    ],
  },
  {
    id: "main-group-menu",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [{
      eval: "(() => { const g = [...document.querySelectorAll('.group-title-row')].find((x) => x.textContent.includes('模组测试')); if (!g) return false; g.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 210, clientY: 360, button: 2 })); return true; })()",
      after: 400,
    }],
  },
  {
    id: "main-move-group",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const g = [...document.querySelectorAll('.group-title-row')].find((x) => x.textContent.includes('模组测试')); if (!g) return false; g.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 210, clientY: 360, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("转移分组", ".row-ctx-menu"), after: 450 },
    ],
  },
  {
    id: "main-delete-group",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const g = [...document.querySelectorAll('.group-title-row')].find((x) => x.textContent.includes('模组测试')); if (!g) return false; g.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 210, clientY: 360, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("删除分组", ".row-ctx-menu"), after: 450 },
    ],
  },
  {
    id: "main-multi-bar",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const g = [...document.querySelectorAll('.group-title-row')].find((x) => x.textContent.includes('生存')); if (!g) return false; g.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 150, clientY: 250, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("全选", ".row-ctx-menu"), after: 450 },
    ],
  },
  {
    id: "main-multi-delete",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const g = [...document.querySelectorAll('.group-title-row')].find((x) => x.textContent.includes('生存')); if (!g) return false; g.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 150, clientY: 250, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("全选", ".row-ctx-menu"), after: 400 },
      { eval: clickText("删除实例", ".multi-bar"), after: 450 },
    ],
  },
  {
    id: "main-search-empty",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [{ eval: setInput(".search-input", "zzzz"), after: 500 }],
  },
  {
    id: "main-add-group-modal",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group" }),
    actions: [{ eval: click(".sidebar-slot .add-group-row"), after: 450 }],
  },
  // 启动时缺 Java：主窗口弹「下载 Java」提示
  {
    id: "main-java-missing",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "list", startupPage: "List" }),
    actions: [
      { wait: 800 },
      { eval: emit("java-missing", 17), after: 500 },
    ],
  },
  /* ---------------- 首次启动向导 ---------------- */
  // 第一步：界面语言与窗口模式（fresh = 运行目录里还没有 gui_config.json）
  {
    id: "main-first-run-lang",
    kind: "main",
    label: "mml-main",
    commands: base({
      window_get_gui_config: { fresh: true },
      window_check_colormc: null,
      window_check_minecraft: null,
    }),
  },
  // 第二步：发现旧数据（ColorMC 迁移 + 官方 .minecraft 导入）
  {
    id: "main-first-run-old-data",
    kind: "main",
    label: "mml-main",
    commands: base({
      window_get_gui_config: { fresh: true },
      window_check_colormc: colorMcInfo,
      window_check_minecraft: minecraftInfo,
    }),
    actions: [
      { wait: 900 },
      { eval: clickText("下一步"), after: 1200 },
    ],
  },
  // 首次启动只检测到 .minecraft：显示文件夹兼容开关，切到开启态展示启用并重启入口
  {
    id: "main-first-run-old-data-compat",
    kind: "main",
    label: "mml-main",
    commands: base({
      window_get_gui_config: { fresh: true },
      window_check_colormc: null,
      window_check_minecraft: minecraftInfo,
    }),
    actions: [
      { wait: 900 },
      { eval: clickText("下一步"), after: 1100 },
      { eval: click(".mc-mode-grid .mc-mode-card"), after: 500 },
      { assert: "document.querySelector('.mc-mode-card.active')?.textContent.includes('兼容模式')", label: "选择兼容模式" },
      { assert: "document.body.innerText.includes('下一步')", label: "兼容模式通过下一步继续" },
    ],
  },
  // 首次启动只检测到 .minecraft：默认展示导入模式及其版本 / 实例名表单
  {
    id: "main-first-run-old-data-import",
    kind: "main",
    label: "mml-main",
    commands: base({
      window_get_gui_config: { fresh: true },
      window_check_colormc: null,
      window_check_minecraft: minecraftInfo,
    }),
    actions: [
      { wait: 900 },
      { eval: clickText("下一步"), after: 1100 },
      { assert: "document.querySelectorAll('.mc-mode-card').length === 2", label: "导入 / 兼容模式两个选项" },
      { assert: "document.querySelector('.mc-mode-card.active')?.textContent.includes('导入模式')", label: "默认展示导入模式" },
      { assert: "document.querySelectorAll('.mc-version-row input:checked').length === 1", label: "默认勾选最新一个版本，可继续多选" },
      { assert: "document.querySelector('.old-skip')?.textContent.includes('跳过')", label: "旧数据弹窗提供跳过" },
    ],
  },
  // 导入模式版本很多：列表必须有内部滚动条，不能把弹窗撑出屏幕
  {
    id: "main-first-run-old-data-import-many",
    kind: "main",
    label: "mml-main",
    scrollbars: true,
    commands: base({
      window_get_gui_config: { fresh: true },
      window_check_colormc: null,
      window_check_minecraft: {
        ...minecraftInfo,
        versions: [
          { id: "1.21.4", known: true, loader: "neoforge" },
          { id: "1.20.6", known: true, loader: "fabric" },
          { id: "1.20.1", known: true, loader: "forge" },
          { id: "1.19.4", known: true, loader: "quilt" },
          { id: "1.19.2", known: true, loader: "fabric" },
          { id: "1.18.2", known: true, loader: "forge" },
          { id: "1.16.5", known: true, loader: "normal" },
          { id: "1.12.2", known: true, loader: "normal" },
          { id: "1.7.10", known: true, loader: "normal" },
        ],
      },
    }),
    actions: [
      { wait: 900 },
      { eval: clickText("下一步"), after: 1100 },
      { assert: "(() => { const el = document.querySelector('.mc-version-list'); return !!el && el.scrollHeight > el.clientHeight && getComputedStyle(el).overflowY === 'auto'; })()", label: "版本过多时列表内部滚动" },
    ],
  },
  // 第三步：主页面设置（没有旧数据时点「继续」直接到这里）
  {
    id: "main-first-run-setup",
    kind: "main",
    label: "mml-main",
    commands: base({
      window_get_gui_config: { fresh: true },
      window_check_colormc: null,
      window_check_minecraft: null,
    }),
    actions: [
      { wait: 900 },
      { eval: clickText("下一步"), after: 1500 },
    ],
  },
  // 走到最后一步「完成」才执行选中的 .minecraft 导入，完成后直接完成、不询问重启
  {
    id: "main-first-run-finish",
    kind: "main",
    label: "mml-main",
    commands: base({
      window_get_gui_config: { fresh: true },
      window_check_colormc: null,
      window_check_minecraft: minecraftInfo,
      window_import_minecraft: { value: { name: "1.16.5", version: "1.16.5", files: 42, failed: [] } },
      window_skip_minecraft: null,
    }),
    actions: [
      { wait: 900 },
      { eval: clickText("下一步"), after: 1100 },
      { eval: click('.mc-version-row input[value="1.21.4"]'), after: 300 },
      { assert: "document.querySelectorAll('.mc-version-row input:checked').length === 2", label: "导入模式可多选版本" },
      // 静态 mock 不能按版本返回不同结果，最终执行只留一个版本，截图结果里不重复同一行名字
      { eval: click('.mc-version-row input[value="1.21.4"]'), after: 200 },
      { eval: clickText("下一步"), after: 900 },
      { assert: "document.body.innerText.includes('主页面设置')", label: "旧数据步骤完成后进入主页面设置" },
      { eval: clickText("完成"), after: 1200 },
      { assert: "document.body.innerText.includes('首次设置已完成')", label: "导入完成后显示完成结果" },
      { assert: "!document.body.innerText.includes('是否立即重启启动器以应用这些更改？')", label: "导入模式不询问重启" },
      { assert: "!document.body.innerText.includes('立即重启')", label: "导入模式不显示立即重启按钮" },
    ],
  },
  // 侧栏向右占满：实例列表占满整宽，右侧详情区收起
  {
    id: "main-group-max",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: click('[aria-label="占满窗口"]'), after: 700 },
      { assert: "document.querySelector('.main.pane-max') !== null", label: "分组已向右占满" },
    ],
  },
  // 多选固定占满：进多选自动铺满，左上角的收回入口置灰
  {
    id: "main-multi-max",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const g = [...document.querySelectorAll('.group-title-row')].find((x) => x.textContent.includes('生存')); if (!g) return false; g.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 150, clientY: 250, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("全选", ".row-ctx-menu"), after: 700 },
      { assert: "document.querySelector('.main.pane-max') !== null", label: "多选时固定占满" },
      { assert: "document.querySelector('.sidebar-head button[aria-label=\"收回右侧详情\"]').disabled", label: "占满期间不允许收回" },
    ],
  },

  /* ---------------- 设置 ---------------- */
  { id: "settings-ui", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("界面"), after: 400 }] },
  // 设置里的全局搜索：同一套指令面板，设置项可直接跳到对应标签分组
  {
    id: "settings-global-search",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [
      { eval: click('.frame-head button[aria-label="搜索指令"]'), after: 450 },
      { eval: setInput('.frame-head .search-box input', '语言'), after: 450 },
    ],
  },
  // 设了背景图：三条滑杆直接浮在图上（不再套卡片底色），并给出「复制到启动器目录」开关
  {
    id: "settings-bg",
    kind: "settings",
    label: "mml-settings",
    commands: base({
      settings_get_bg: {
        mode: "Custom",
        source: "C:\\Users\\User\\Pictures\\bg.png",
        dataUrl: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAJUlEQVR4nGP8z8Dwn4EIwESMolGFlCscVUiyQoYRrIBAYRg5CgEAPi0EAcHZ5fEAAAAASUVORK5CYII=",
        opacity: 100,
        blur: 0,
        frosted: true,
        nativeSize: 100,
      },
    }),
    actions: [
      { eval: clickTab("界面"), after: 500 },
      { eval: "(() => { const el = [...document.querySelectorAll('.group-title')].find((x) => x.textContent.includes('背景图')); if (!el) return false; el.scrollIntoView({ block: 'start' }); return true; })()", after: 500 },
      { assert: "document.querySelector('#set-bgImage .row-card.is-plain') !== null", label: "滑杆行不再套卡片底色" },
      { assert: "getComputedStyle(document.querySelectorAll('#set-bgImage .row-card.is-plain')[1]).marginTop === '4px'", label: "三条滑杆之间隔 4px" },
      {
        assert: "(() => { const y = [...document.querySelectorAll('#set-bgImage .row-card.is-plain .range-label')].map((el) => el.getBoundingClientRect().top); return y.length === 3 && Math.abs(y[1] - y[0] - (y[2] - y[1])) <= 2; })()",
        label: "三条滑杆等距",
      },
    ],
  },
  // 选完本地图后弹窗问是否复制进启动器目录
  {
    id: "settings-bg-copy-ask",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [
      { eval: clickTab("界面"), after: 500 },
      { eval: "(() => { const el = [...document.querySelectorAll('.group-title')].find((x) => x.textContent.includes('背景图')); if (!el) return false; el.scrollIntoView({ block: 'start' }); return true; })()", after: 400 },
      { eval: clickText("自定义背景图", "#set-bgImage"), after: 250 },
      { eval: setInput(".bg-url-input", "C:\\Users\\User\\Pictures\\bg.png"), after: 200 },
      { eval: clickText("加载"), after: 700 },
      { assert: "document.body.innerText.includes('复制背景图')", label: "弹窗询问是否复制" },
      { assert: "document.querySelector('.bg-url-input').value === 'C:\\\\Users\\\\User\\\\Pictures\\\\bg.png'", label: "还没生效：输入框仍是原路径" },
    ],
  },
  // 复制到启动器目录后：地址是相对路径（跟整个目录一起搬也还能用）
  {
    id: "settings-bg-copied",
    kind: "settings",
    label: "mml-settings",
    commands: base({
      settings_get_bg: {
        mode: "Custom",
        source: "bg/bg_source.png",
        dataUrl: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAJUlEQVR4nGP8z8Dwn4EIwESMolGFlCscVUiyQoYRrIBAYRg5CgEAPi0EAcHZ5fEAAAAASUVORK5CYII=",
        opacity: 100,
        blur: 0,
        frosted: true,
        nativeSize: 100,
      },
    }),
    actions: [
      { eval: clickTab("界面"), after: 500 },
      { eval: "(() => { const el = [...document.querySelectorAll('.group-title')].find((x) => x.textContent.includes('背景图')); if (!el) return false; el.scrollIntoView({ block: 'start' }); return true; })()", after: 400 },
      { assert: "document.querySelector('.bg-url-input').value === 'bg/bg_source.png'", label: "复制后地址为相对路径" },
    ],
  },
  { id: "settings-java", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("Java"), after: 500 }] },
  { id: "settings-network", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("网络与下载"), after: 500 }] },
  { id: "settings-launch", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("游戏启动"), after: 500 }] },
  { id: "settings-client", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("客户端设置"), after: 500 }] },
  // 自定义程序图标：滚到那一组，预览位放一张 8×8 的占位图
  {
    id: "settings-client-icon",
    kind: "settings",
    label: "mml-settings",
    commands: base({
      settings_get_program_icon:
        "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAJUlEQVR4nGP8z8Dwn4EIwESMolGFlCscVUiyQoYRrIBAYRg5CgEAPi0EAcHZ5fEAAAAASUVORK5CYII=",
    }),
    actions: [
      { eval: clickTab("客户端设置"), after: 500 },
      {
        eval: "(() => { const el = [...document.querySelectorAll('.group-title')].find((x) => x.textContent.includes('程序图标')); if (!el) return false; el.scrollIntoView({ block: 'start' }); return true; })()",
        after: 500,
      },
      { assert: "document.querySelector('.program-icon-preview img') !== null", label: "预览位显示已设置的图标" },
    ],
  },
  { id: "settings-gamepad", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("手柄"), after: 600 }] },
  { id: "settings-skin", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("皮肤与头像"), after: 600 }] },
  { id: "settings-local", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("本地文件"), after: 500 }] },
  { id: "settings-experimental", kind: "settings", label: "mml-settings", commands: base(), actions: [{ eval: clickTab("实验性功能"), after: 500 }] },
  {
    id: "settings-search",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [
      { eval: click('.frame-head button[aria-label="搜索指令"]'), after: 350 },
      { eval: setInput(".frame-head .search-box input", "手柄"), after: 700 },
    ],
  },
  {
    id: "settings-java-scanning",
    kind: "settings",
    label: "mml-settings",
    commands: base({ settings_scan_java: { __delay: 2200, value: javaList } }),
    actions: [
      { eval: clickTab("Java"), after: 500 },
      { eval: clickText("扫描系统 Java"), after: 400 },
    ],
  },
  {
    id: "settings-reset-modal",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [{ eval: clickTab("界面"), after: 400 }, { eval: clickText("恢复本页默认"), after: 450 }],
  },
  {
    id: "settings-java-remove-all",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [{ eval: clickTab("Java"), after: 500 }, { eval: clickText("删除全部"), after: 450 }],
  },
  {
    id: "settings-client-lock",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [{ eval: clickTab("客户端设置"), after: 500 }, { eval: clickText("设置密码并锁定"), after: 450 }],
  },
  {
    id: "settings-local-clear",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [{ eval: clickTab("本地文件"), after: 700 }, { eval: clickText("清理", ".local-files-list"), after: 450 }],
  },
  {
    id: "settings-gamepad-new",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [{ eval: clickTab("手柄"), after: 600 }, { eval: clickText("新建", ".gp-side"), after: 450 }],
  },

  /* ---------------- 资源管理 ---------------- */
  { id: "resource-mods", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("mods") },
  // 资源管理里的全局搜索：与主窗口、设置共用同一套指令面板与命中高亮
  {
    id: "resource-global-search",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      { eval: click('.frame-head button[aria-label="搜索指令"]'), after: 450 },
      { eval: setInput('.frame-head .search-box input', '打开文件夹'), after: 450 },
    ],
  },
  { id: "resource-mods-table", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("mods", {}, "table") },
  { id: "resource-packs", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("resourcepacks") },
  { id: "resource-saves", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("saves", { resource_list_saves: saves }) },
  {
    id: "resource-datapacks",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("saves", { resource_list_saves: saves, resource_list_datapacks: datapacks }),
    actions: [
      { eval: clickText("数据包", ".seg-tabs"), after: 400 },
      { eval: selectAt(".dp-select", 0, "世界一"), after: 500 },
    ],
  },
  { id: "resource-shaders", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("shaders", { resource_list_shaderpacks: shaders }) },
  { id: "resource-servers", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("servers", { resource_list_servers: servers }) },
  { id: "resource-schematics", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("schematics", { resource_list_schematics: schematics }) },
  { id: "resource-screenshots", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("screenshots") },
  { id: "resource-empty", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("mods", { resource_list_mods: [] }) },
  // 某个分组没有内容：已启用有模组、已禁用为空，空分组那块虚线占位也出一张
  {
    id: "resource-mods-group-empty",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    // 只留两条：空分组（已禁用）要在窗口最小高度里看得到
    commands: withView("mods", { resource_list_mods: mods.filter((m) => !m.disable).slice(0, 2) }),
  },
  { id: "resource-saves-empty", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("saves", { resource_list_saves: [] }) },
  { id: "resource-packs-empty", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("resourcepacks", { resource_list_resourcepacks: [] }) },
  { id: "resource-shaders-empty", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("shaders", { resource_list_shaderpacks: [] }) },
  { id: "resource-schematics-empty", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("schematics", { resource_list_schematics: [] }) },
  { id: "resource-servers-empty", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("servers", { resource_list_servers: [] }) },
  { id: "resource-screenshots-empty", kind: "resource", label: "mml-resource-inst-1", query: "uuid=inst-1", commands: withView("screenshots", { resource_list_screenshots: [] }) },
  {
    id: "resource-datapacks-empty",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("saves", { resource_list_saves: saves, resource_list_datapacks: [] }),
    actions: [
      { eval: clickText("数据包", ".seg-tabs"), after: 400 },
      { eval: selectAt(".dp-select", 0, "世界一"), after: 500 },
    ],
  },
  {
    id: "resource-group-modal",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [{ eval: click('[aria-label="添加分组"]'), after: 450 }],
  },
  {
    id: "resource-mod-note",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      {
        eval: "(() => { const row = document.querySelector('.mod-rows > *'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()",
        after: 400,
      },
      { eval: clickText("备注"), after: 450 },
    ],
  },
  {
    id: "resource-auto-mark",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      { eval: click('[aria-label="更多操作"]'), after: 350 },
      { eval: clickText("自动标记", ".row-ctx-menu"), after: 450 },
    ],
  },
  {
    id: "resource-row-menu",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [{ eval: "(() => { const row = document.querySelector('.mod-rows > *'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 450 }],
  },
  {
    id: "resource-server-edit",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("servers"),
    actions: [
      { eval: "(() => { const row = document.querySelector('.sv-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("编辑", ".row-ctx-menu"), after: 500 },
    ],
  },
  {
    id: "resource-group-menu",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [{ eval: "(() => { const g = document.querySelector('.mod-group-head'); if (!g) return false; g.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 360, clientY: 180, button: 2 })); return true; })()", after: 450 }],
  },
  {
    id: "resource-update-check",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      { eval: click('[aria-label="更多操作"]'), after: 350 },
      { eval: clickText("更新检查", ".row-ctx-menu"), after: 900 },
    ],
  },
  {
    id: "resource-update-log",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      { eval: click('[aria-label="更多操作"]'), after: 350 },
      { eval: clickText("更新记录", ".row-ctx-menu"), after: 600 },
    ],
  },
  {
    id: "resource-dep-test",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      { eval: click('[aria-label="更多操作"]'), after: 350 },
      { eval: clickText("依赖检测", ".row-ctx-menu"), after: 900 },
    ],
  },
  {
    // 结果一屏放不下，弹窗里的列表滚起来；这张单独保留滚动条，看它落在哪
    id: "resource-dep-test-scroll",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    scrollbars: true,
    commands: withView("mods", { resource_mods_dep_test: resourceDepProblemsLong }),
    actions: [
      { eval: click('[aria-label="更多操作"]'), after: 350 },
      { eval: clickText("依赖检测", ".row-ctx-menu"), after: 900 },
    ],
  },
  {
    id: "resource-dep-graph",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      { eval: "(() => { const row = [...document.querySelectorAll('.mod-rows > *')].find((el) => el.textContent.includes('Iris Shaders')); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 300 },
      { eval: clickText("依赖图", ".row-ctx-menu"), after: 900 },
    ],
  },
  {
    id: "resource-server-add",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("servers"),
    actions: [{ eval: clickText("添加服务器", ".resource-layout"), after: 500 }],
  },
  {
    id: "resource-export-modal",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      { eval: click('[aria-label="更多操作"]'), after: 350 },
      { eval: clickText("导出模组列表", ".row-ctx-menu"), after: 450 },
    ],
  },

  /* ---------------- 账户 ---------------- */
  { id: "account-loaded", kind: "account", label: "mml-account", commands: base() },
  { id: "account-empty", kind: "account", label: "mml-account", commands: base({ account_get_accounts: { accounts: [], currentUuid: null, locked: false } }) },
  { id: "account-list", kind: "account", label: "mml-account", commands: base(), actions: [{ eval: click(".head-tabs .seg-btn:nth-of-type(2)"), after: 450 }] },
  { id: "account-detail", kind: "account", label: "mml-account", commands: base(), actions: [{ eval: click(".head-tabs .seg-btn:nth-of-type(3)"), after: 450 }] },
  { id: "account-list-no-match", kind: "account", label: "mml-account", commands: base(), actions: [{ eval: click(".head-tabs .seg-btn:nth-of-type(2)"), after: 300 }, { eval: setInput(".search-box .sb-input", "zzz"), after: 450 }] },
  { id: "account-detail-no-match", kind: "account", label: "mml-account", commands: base(), actions: [{ eval: click(".head-tabs .seg-btn:nth-of-type(3)"), after: 300 }, { eval: setInput(".search-box .sb-input", "zzz"), after: 450 }] },
  { id: "account-add", kind: "account", label: "mml-account", commands: base(), actions: [{ eval: click(".frame-head .ui-btn.v-primary"), after: 450 }] },
  {
    id: "account-add-littleskin",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [
      { eval: click(".frame-head .ui-btn.v-primary"), after: 300 },
      { eval: selectValue(".modal select", "littleskin"), after: 350 },
    ],
  },
  {
    id: "account-add-authlib",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [
      { eval: click(".frame-head .ui-btn.v-primary"), after: 300 },
      { eval: selectValue(".modal select", "authlib"), after: 350 },
    ],
  },
  {
    id: "account-add-invalid",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [
      { eval: click(".frame-head .ui-btn.v-primary"), after: 300 },
      { eval: clickText("添加", ".modal"), after: 400 },
    ],
  },
  {
    id: "account-add-invalid-authlib",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [
      { eval: click(".frame-head .ui-btn.v-primary"), after: 300 },
      { eval: selectValue(".modal select", "authlib"), after: 350 },
      { eval: clickText("添加", ".modal"), after: 400 },
    ],
  },
  {
    id: "account-edit",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{
      eval: "(() => { const c = [...document.querySelectorAll('.acc-card')].find((x) => x.textContent.includes('Alex')); const b = c?.querySelector('.acc-actions button'); if (b) { b.click(); return true; } return false; })()",
      after: 450,
    }],
  },
  {
    id: "account-delete",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{
      eval: "(() => { const c = [...document.querySelectorAll('.acc-card')].find((x) => x.textContent.includes('Alex')); const bs = c?.querySelectorAll('.acc-actions button'); if (bs?.length) { bs[bs.length - 1].click(); return true; } return false; })()",
      after: 450,
    }],
  },
  {
    id: "account-relogin",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{
      eval: "(() => { const c = [...document.querySelectorAll('.acc-card')].find((x) => x.textContent.includes('Dinnerbone')); const bs = c?.querySelectorAll('.acc-actions button'); if (bs?.length) { bs[bs.length - 2].click(); return true; } return false; })()",
      after: 450,
    }],
  },
  {
    id: "account-oauth",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{
      eval: "window.__SHOT__.emit('account-oauth', { code: 'K7Q2-9XPM', url: 'https://www.microsoft.com/link' })",
      after: 600,
    }],
  },
  {
    id: "account-tooltip",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{
      eval: "(() => { const b = document.querySelector('.acc-card .acc-actions button'); if (!b) return false; const r = b.getBoundingClientRect(); const o = { bubbles: true, clientX: r.left + 12, clientY: r.top + 12 }; b.dispatchEvent(new MouseEvent('mouseenter', o)); document.dispatchEvent(new MouseEvent('mousemove', o)); return true; })()",
      after: 700,
    }],
  },
  {
    id: "account-context",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{
      eval: "(() => { const c = [...document.querySelectorAll('.acc-card')].find((x) => x.textContent.includes('Alex')); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 330, clientY: 470, button: 2 })); return true; })()",
      after: 500,
    }],
  },
  {
    id: "account-oauth-xbox",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{ eval: emit("account-oauth-state", { state: "xbox" }), after: 500 }],
  },
  {
    id: "account-oauth-xsts",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{ eval: emit("account-oauth-state", { state: "xsts" }), after: 500 }],
  },
  {
    id: "account-oauth-token",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{ eval: emit("account-oauth-state", { state: "token" }), after: 500 }],
  },
  {
    id: "account-oauth-profile",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{ eval: emit("account-oauth-state", { state: "profile" }), after: 500 }],
  },
  {
    id: "account-oauth-fail",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{ eval: emit("account-oauth-state", { state: "fail", message: "Xbox 账户受到家长控制限制" }), after: 500 }],
  },
  {
    id: "account-skin",
    kind: "account",
    label: "mml-account",
    commands: base(),
    actions: [{
      eval: "(() => { const c = [...document.querySelectorAll('.acc-card')].find((x) => x.textContent.includes('jeb_')); const b = c?.querySelector('.acc-actions button'); if (b) { b.click(); return true; } return false; })()",
      after: 900,
    }],
  },

  /* ---------------- 添加实例 / 下载资源 ---------------- */
  { id: "add-new", kind: "add", label: "mml-add", commands: base() },
  { id: "add-archive", kind: "add", label: "mml-add", commands: base(), actions: [{ eval: clickText("导入压缩包"), after: 450 }] },
  { id: "add-folder", kind: "add", label: "mml-add", commands: base(), actions: [{ eval: clickText("添加文件夹"), after: 450 }] },
  { id: "add-online", kind: "add", label: "mml-add", commands: base(), actions: [{ eval: clickText("在线实例"), after: 450 }] },
  // 云同步页签：没有配服务器时页签不出现，停在新模式
  {
    id: "add-cloud",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [
      { assert: "![...document.querySelectorAll('.tabs .tab-btn')].some((b) => b.textContent.includes('云同步实例'))", label: "未配置服务器：不显示云同步实例页签" },
      { wait: 200 },
    ],
  },
  // 云同步页签：配好服务器后的四种状态（列表 / 空 / 读取中 / 失败）
  {
    id: "add-cloud-instances",
    kind: "add",
    label: "mml-add",
    commands: base({ settings_cloud_servers: addCloudServers, add_cloud_instances: addCloudRemote }),
    actions: [{ eval: clickText("云同步实例"), after: 600 }],
  },
  {
    id: "add-cloud-empty",
    kind: "add",
    label: "mml-add",
    commands: base({ settings_cloud_servers: addCloudServers, add_cloud_instances: [] }),
    actions: [{ eval: clickText("云同步实例"), after: 600 }],
  },
  {
    id: "add-cloud-loading",
    kind: "add",
    label: "mml-add",
    commands: base({
      settings_cloud_servers: addCloudServers,
      add_cloud_instances: { __delay: 5000, value: addCloudRemote },
    }),
    actions: [{ eval: clickText("云同步实例"), after: 500 }],
  },
  {
    id: "add-cloud-error",
    kind: "add",
    label: "mml-add",
    commands: base({
      settings_cloud_servers: addCloudServers,
      add_cloud_instances: { __error: "err.cloudAuth" },
    }),
    actions: [{ eval: clickText("云同步实例"), after: 600 }],
  },


  {
    id: "add-new-loading",
    kind: "add",
    label: "mml-add",
    commands: base({ main_get_versions: { __delay: 2200, value: addVersions } }),
  },
  {
    id: "add-new-loaded",
    kind: "add",
    label: "mml-add",
    commands: base({ main_get_versions: { __delay: 1600, value: addVersions } }),
    actions: [{ wait: 2000 }],
  },
  {
    id: "add-new-type-drop",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [{ eval: click(".type-trigger"), after: 400 }],
  },
  {
    id: "add-new-group-drop",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [{ eval: "document.querySelector('.group-combo input')?.focus()", after: 400 }],
  },
  {
    id: "add-new-version-loading",
    kind: "add",
    label: "mml-add",
    commands: base({ add_get_support_loaders: { __delay: 2200, value: ["normal", "forge", "neoforge", "fabric"] } }),
    actions: [
      { eval: selectAt(".add-card-content select", 0, "1.21.4"), after: 250 },
      { eval: emit("add-loader-progress", { step: 2, total: 8 }), after: 350 },
    ],
  },
  {
    id: "add-new-version-loaded",
    kind: "add",
    label: "mml-add",
    commands: base({ add_get_support_loaders: { __delay: 900, value: ["normal", "forge", "neoforge", "fabric"] } }),
    actions: [
      { eval: selectAt(".add-card-content select", 0, "1.21.4"), after: 1200 },
      { eval: emit("add-loader-progress", { step: 8, total: 8 }), after: 300 },
    ],
  },
  {
    id: "add-new-loader-version-loading",
    kind: "add",
    label: "mml-add",
    commands: base({
      add_get_support_loaders: ["normal", "forge", "neoforge", "fabric"],
      add_get_loader_versions: { __delay: 2200, value: ["0.16.10", "0.16.9"] },
    }),
    actions: [
      { eval: selectAt(".add-card-content select", 0, "1.21.4"), after: 500 },
      { eval: selectAt(".add-card-content select", 1, "fabric"), after: 350 },
    ],
  },
  {
    id: "add-new-loader-version-loaded",
    kind: "add",
    label: "mml-add",
    commands: base({
      add_get_support_loaders: ["normal", "forge", "neoforge", "fabric"],
      add_get_loader_versions: { __delay: 700, value: ["0.16.10", "0.16.9"] },
    }),
    actions: [
      { eval: selectAt(".add-card-content select", 0, "1.21.4"), after: 500 },
      { eval: selectAt(".add-card-content select", 1, "fabric"), after: 1000 },
    ],
  },
  {
    id: "add-new-empty-error",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [{ eval: clickText("创建"), after: 500 }],
  },
  {
    id: "add-new-version-error",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [
      { eval: setInput("#add-name", "测试实例"), after: 250 },
      { eval: clickText("创建"), after: 500 },
    ],
  },
  {
    id: "add-archive-loading",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\packs\\BetterMC.zip",
    commands: base({
      add_list_archive: {
        __delay: 2200,
        value: { entries: ["manifest.json", "mods/", "mods/sodium.jar"], packType: "curseforge", name: "Better MC", serverPack: false },
      },
    }),
    actions: [
      { eval: clickText("导入压缩包"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 300 },
    ],
  },
  {
    id: "add-archive-loaded",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\packs\\BetterMC.zip",
    commands: base({
      add_list_archive: {
        __delay: 700,
        value: {
          entries: ["manifest.json", "mods/", "mods/sodium.jar", "config/", "config/sodium-options.json"],
          packType: "curseforge",
          name: "Better MC",
          serverPack: false,
        },
      },
    }),
    actions: [
      { eval: clickText("导入压缩包"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 1200 },
    ],
  },
  {
    id: "add-archive-empty-error",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [
      { eval: clickText("导入压缩包"), after: 250 },
      { eval: setInput("#add-name", "整合包测试"), after: 250 },
      { eval: click(".add-body .modal-actions .v-primary"), after: 500 },
    ],
  },
  {
    id: "add-archive-read-error",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\packs\\broken.zip",
    commands: base({ add_list_archive: { __error: "压缩包已损坏" } }),
    actions: [
      { eval: clickText("导入压缩包"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 700 },
    ],
  },
  {
    id: "add-folder-confirm",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\M2L\\instances",
    commands: base(),
    actions: [
      { eval: clickText("添加文件夹"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 600 },
    ],
  },
  {
    id: "add-folder-loading",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\M2L\\instances",
    commands: base({ add_scan_folder: { __delay: 2200, value: [{ path: "E:\\M2L\\instances\\Better MC", name: "Better MC" }] } }),
    actions: [
      { eval: clickText("添加文件夹"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 450 },
      { eval: clickText("允许", ".modal"), after: 350 },
    ],
  },
  {
    id: "add-folder-loaded",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\M2L\\instances",
    commands: base({ add_scan_folder: { __delay: 700, value: [{ path: "E:\\M2L\\instances\\Better MC", name: "Better MC" }, { path: "E:\\M2L\\instances\\RLCraft", name: "RLCraft" }] } }),
    actions: [
      { eval: clickText("添加文件夹"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 450 },
      { eval: clickText("允许", ".modal"), after: 1200 },
    ],
  },
  {
    id: "add-folder-tree-loaded",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\M2L\\one-instance",
    commands: base({ add_scan_folder: { value: [] } }),
    actions: [
      { eval: clickText("添加文件夹"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 450 },
      { eval: clickText("允许", ".modal"), after: 1200 },
    ],
  },
  // 导入前发现源目录带 assets / libraries：问是否合并到启动器自己的目录
  {
    id: "add-folder-data-ask",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\M2L\\.minecraft",
    commands: base({
      add_scan_folder: { value: [] },
      add_list_dir: {
        value: [
          { name: "assets", isDir: true },
          { name: "libraries", isDir: true },
          { name: "mods", isDir: true },
          { name: "options.txt", isDir: false },
        ],
      },
    }),
    actions: [
      { eval: clickText("添加文件夹"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 450 },
      { eval: clickText("允许", ".modal"), after: 900 },
      { eval: setInput("#add-name", "旧启动器"), after: 250 },
      { eval: click(".add-body .modal-actions .v-primary"), after: 700 },
    ],
  },
  {
    id: "add-folder-scan-error",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\M2L\\denied",
    commands: base({ add_scan_folder: { __error: "没有权限读取该目录" } }),
    actions: [
      { eval: clickText("添加文件夹"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 450 },
      { eval: clickText("允许", ".modal"), after: 700 },
    ],
  },
  {
    id: "add-folder-read-error",
    kind: "add",
    label: "mml-add",
    openPath: "E:\\M2L\\instances",
    commands: base({ add_scan_folder: { value: [] }, add_list_dir: { __error: "没有权限读取该目录" } }),
    actions: [
      { eval: clickText("添加文件夹"), after: 250 },
      { eval: click(".add-card-content .pick-btn"), after: 450 },
      { eval: clickText("允许", ".modal"), after: 900 },
    ],
  },
  {
    id: "add-folder-empty-error",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [
      { eval: clickText("添加文件夹"), after: 250 },
      { eval: setInput("#add-name", "文件夹测试"), after: 250 },
      { eval: clickText("添加"), after: 500 },
    ],
  },
  {
    id: "add-online-optional-mods",
    kind: "add",
    label: "mml-add",
    commands: base({
      add_probe_server_pack: {
        url: "https://example.com/pack/server.json",
        name: "GTNH290",
        version: "1.7.10",
        loader: "forge",
        loaderVersion: "10.13.4.1614",
        packVersion: "1.6",
        text: "GTNH-2.9.x-深空矩阵 · 电脑端",
        fileCount: 18395,
        archiveCount: 0,
        mods: [
          {
            path: "mods/[C][自选][FPS减帧器]FpsReducer-mc1.7.10-1.10.3.jar",
            name: "FpsReducer-mc1.7.10-1.10.3.jar",
            text: "降低帧率上限来减少显卡负载；掉帧明显时再开，默认关闭。",
            added: false,
            enabled: false,
          },
          {
            path: "mods/[C][自选][NEI合成树]neirecipe-tree-0.0.5-fix.jar",
            name: "neirecipe-tree-0.0.5-fix.jar",
            text: "在 NEI 里展开物品的合成树，需要同时装 NEI 本体。",
            added: false,
            enabled: false,
          },
          {
            path: "mods/[C][自选][光影补丁]EuphoriaPatcher-1.10.5-r5.9.3-forge1.7.10.jar",
            name: "EuphoriaPatcher-1.10.5-r5.9.3-forge1.7.10.jar",
            text: "",
            added: false,
            enabled: false,
          },
        ],
      },
    }),
    actions: [
      { eval: clickText("在线实例"), after: 250 },
      { eval: setInput(".add-card-content input", "https://example.com/pack/server.json"), after: 900 },
      { eval: click(".add-body .modal-actions .v-primary"), after: 700 },
    ],
  },
  {
    id: "add-online-probing",
    kind: "add",
    label: "mml-add",
    commands: base({ add_probe_server_pack: { __delay: 2200, value: { url: "https://example.com/pack/server.json", name: "Better MC Server", version: "1.20.1", loader: "forge", loaderVersion: "47.2.0", packVersion: "1.0.0", text: "服务端整合包", fileCount: 132, archiveCount: 4 } } }),
    actions: [
      { eval: clickText("在线实例"), after: 250 },
      { eval: setInput(".add-card-content input", "https://example.com/pack/server.json"), after: 900 },
    ],
  },
  {
    id: "add-online-loaded",
    kind: "add",
    label: "mml-add",
    commands: base({ add_probe_server_pack: { __delay: 700, value: { url: "https://example.com/pack/server.json", name: "Better MC Server", version: "1.20.1", loader: "forge", loaderVersion: "47.2.0", packVersion: "1.0.0", text: "服务端整合包，包含 128 个模组", fileCount: 132, archiveCount: 4 } } }),
    actions: [
      { eval: clickText("在线实例"), after: 250 },
      { eval: setInput(".add-card-content input", "https://example.com/pack/server.json"), after: 1800 },
    ],
  },
  {
    id: "add-online-error",
    kind: "add",
    label: "mml-add",
    commands: base({ add_probe_server_pack: { __error: "add.probeFail" } }),
    actions: [
      { eval: clickText("在线实例"), after: 250 },
      { eval: setInput(".add-card-content input", "https://example.com/pack/broken.json"), after: 900 },
    ],
  },
  {
    id: "add-online-empty-error",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [
      { eval: clickText("在线实例"), after: 250 },
      { eval: setInput("#add-name", "在线实例测试"), after: 250 },
      { eval: clickText("下载"), after: 500 },
    ],
  },
  {
    id: "add-continue-modal",
    kind: "add",
    label: "mml-add",
    commands: base({ add_create_new: "new-instance-uuid" }),
    actions: [
      { eval: setInput("#add-name", "继续添加测试"), after: 250 },
      { eval: selectAt(".add-card-content select", 0, "1.21.4"), after: 500 },
      { eval: clickText("创建"), after: 800 },
    ],
  },
  {
    id: "add-name-conflict-modal",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [{ eval: emit("add-name-conflict", { id: 1, kind: "instance", name: "1.21.4" }), after: 600 }],
  },
  {
    id: "add-pack-progress-modal",
    kind: "add",
    label: "mml-add",
    commands: base(),
    actions: [{ eval: emit("add-pack-progress", { state: "extract", now: 42, total: 100, subText: "mods/sodium-0.5.11.jar", subNow: 50, subTotal: 100 }), after: 600 }],
  },
  { id: "addmodpack", kind: "add_modpack", label: "mml-add_modpack", commands: base() },
  // 添加整合包 · McMod：整合包页签能搜到百科整合包条目，并展示在线源图标 / 简介 / 下载量
  {
    id: "addmodpack-mcmod",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({
      add_modpack_last_source: "mcmod",
      add_modpack_list: { items: mcmodModpacks, count: mcmodModpacks.length },
      add_modpack_mcmod_info: mcmodModpacks,
      add_resource_sort_type: ["relevance"],
      add_resource_categories: {},
      add_resource_game_versions: ["1.21.4", "1.20.1", "1.19.2"],
    }),
    actions: [
      { wait: 1000 },
      { assert: "document.querySelectorAll('.pack-main').length === 4", label: "McMod 来源列出整合包" },
      { assert: "document.querySelector('.seg-btn.active')?.textContent.includes('McMod')", label: "当前选中的是 McMod" },
    ],
  },
  {
    id: "addmodpack-detail",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_detail: modpackDetail, add_modpack_file: modpackFiles }),
    actions: [
      { eval: click(".pack-main"), after: 1000 },
      { assert: "(() => { const e = document.querySelector('.sel-file-version'); if (!e) return false; const c = getComputedStyle(e); return c.paddingRight === '28px' && c.fontSize === '12.5px' && Math.abs(e.getBoundingClientRect().height - 32) < 1; })()", label: "版本筛选下拉与标准下拉一致" },
    ],
  },
  {
    id: "addmodpack-manual",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_detail: modpackDetail, add_modpack_file: modpackFiles }),
    actions: [{ eval: "(() => { const p = document.querySelectorAll('.pack-main')[1]; if (p) { p.click(); return true; } return false; })()", after: 1000 }],
  },
  {
    id: "addmodpack-unstar",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base(),
    actions: [{
      eval: "(() => { const s = document.querySelector('.pack-star'); if (!s) return false; const r = s.getBoundingClientRect(); const o = { bubbles: true, clientX: r.left + 10, clientY: r.top + 10 }; s.dispatchEvent(new MouseEvent('mouseenter', o)); s.dispatchEvent(new MouseEvent('mousemove', o)); return true; })()",
      after: 500,
    }],
  },
  {
    id: "addmodpack-loading",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_list: { __delay: 2200, value: { items: [], count: 0 } } }),
  },
  {
    id: "addmodpack-error",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_list: { __error: "modpack.sourceFail" } }),
  },
  {
    id: "addmodpack-install",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_status: modpackStatus }),
    actions: [{ eval: emit("add-modpack-status", modpackStatus), after: 700 }],
  },
  {
    id: "addmodpack-install-popup",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_status: modpackStatus }),
    actions: [
      { eval: emit("add-modpack-status", modpackStatus), after: 500 },
      { eval: click(".mp-indicator"), after: 500 },
      // 安装条的弹窗改过结构：右下角有「关闭」，右上角不再单独放 ✕
      { assert: "document.body.innerText.includes('关闭')", label: "关闭按钮在右下角" },
      { assert: "!document.querySelector('.modal-x')", label: "右上角关闭按钮已移除" },
    ],
  },
  {
    id: "addmodpack-install-done",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_status: modpackStatusDone }),
    actions: [
      { eval: emit("add-modpack-status", modpackStatusDone), after: 500 },
      { eval: click(".mp-indicator"), after: 500 },
      // 安装条现在是"标题栏指示器 + 弹窗"，内部类名随改造变过，断言改成看用户能看到的字
      { assert: "document.body.innerText.includes('完成')", label: "完成标签已出现" },
      { assert: "document.body.innerText.includes('清除已完成')", label: "清除已完成在弹窗里" },
      { assert: "document.body.innerText.includes('关闭')", label: "有关闭入口" },
    ],
  },
  {
    id: "addmodpack-files",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_detail: modpackDetail, add_modpack_file: modpackFiles }),
    actions: [
      { eval: click(".pack-main"), after: 900 },
      // 滚动容器是 .detail-scroll（.detail-page 本身不滚），以前滚的是外层，等于没滚
      { eval: "(() => { const s = document.querySelector('.detail-scroll'); if (s) { s.scrollTo(0, 9999); return true; } return false; })()", after: 500 },
    ],
  },
  {
    id: "addmodpack-install-error",
    kind: "add_modpack",
    label: "mml-add_modpack",
    commands: base({ add_modpack_status: modpackStatusFailed }),
    actions: [
      { eval: emit("add-modpack-status", modpackStatusFailed), after: 500 },
      { eval: click(".mp-indicator"), after: 500 },
    ],
  },
  { id: "add-resource", kind: "add_resource", label: "mml-add_resource-inst-1", query: "uuid=inst-1", commands: base() },

  /* ---------------- 收藏 ---------------- */
  {
    id: "collect-loaded",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { assert: "(() => { const names = [...document.querySelectorAll('.cat-rail .cat-item .cat-name')].map((x) => x.textContent.trim()); return names.includes('全部') && names.includes('模组') && names.includes('光影包'); })()", label: "左栏列出全部与默认分组" },
      { assert: "!!document.querySelector('.collect-card')", label: "收藏卡片已渲染" },
    ],
  },
  {
    id: "collect-group-pick",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: '(() => { const el = [...document.querySelectorAll(\'.cat-rail .cat-item\')].find((x) => x.textContent.includes("模组")); if (!el) return false; el.click(); return true; })()', after: 400 },
      { assert: "document.querySelectorAll('.collect-card').length === 2 && !!document.querySelector('.cat-item.on')", label: "只显示选中分组的卡片" },
    ],
  },
  {
    id: "collect-group-empty",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: '(() => { const el = [...document.querySelectorAll(\'.cat-rail .cat-item\')].find((x) => x.textContent.includes("我的分组")); if (!el) return false; el.click(); return true; })()', after: 400 },
      { assert: "!document.querySelector('.collect-card') && !!document.querySelector('.collect-empty')", label: "空分组给出提示" },
    ],
  },
  {
    id: "collect-card-menu",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: "(() => { const c = document.querySelector('.collect-card'); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 300, button: 2 })); return true; })()", after: 450 },
      { assert: "['多选', '安装', '打开网址', '移动到分组', '删除收藏'].every((text) => [...document.querySelectorAll('.row-ctx-menu-item')].some((b) => b.textContent.trim() === text))", label: "卡片菜单包含多选 / 安装 / 打开 / 移动 / 删除" },
    ],
  },
  {
    id: "collect-card-menu-group",
    kind: "collect",
    label: "mml-collect",
    commands: base({
      collect_get_data: {
        items: collectItems,
        groups: { "我的分组": ["col-1"], "模组": ["col-3"], "光影包": ["col-2"] },
        groupOrder: ["我的分组", "模组", "光影包"],
      },
    }),
    actions: [
      { eval: "(() => { const c = document.querySelector('.collect-card'); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 300, button: 2 })); return true; })()", after: 450 },
      { assert: "document.querySelectorAll('.row-ctx-menu-item').length === 6 && [...document.querySelectorAll('.row-ctx-menu-item')].some((b) => b.textContent.trim() === '移出分组')", label: "自建分组里的条目菜单多出移出分组" },
    ],
  },
  {
    id: "collect-remove-modal",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: "(() => { const c = document.querySelector('.collect-card'); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 300, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("删除收藏", ".row-ctx-menu"), after: 450 },
      { assert: "!!document.querySelector('.modal .modal-actions')", label: "删除确认弹窗已打开" },
    ],
  },
  {
    id: "collect-group-menu",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: '(() => { const el = [...document.querySelectorAll(\'.cat-rail .cat-item\')].find((x) => x.textContent.includes("我的分组")); if (!el) return false; el.dispatchEvent(new MouseEvent(\'contextmenu\', { bubbles: true, cancelable: true, clientX: 110, clientY: 260, button: 2 })); return true; })()', after: 450 },
      { assert: "document.querySelectorAll('.row-ctx-menu-item').length === 2", label: "分组菜单有清空 / 删除" },
    ],
  },
  {
    id: "collect-drag-group",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: "(() => { const card = document.querySelector('.collect-card'); const rail = [...document.querySelectorAll('.cat-rail .cat-item')].find((x) => x.textContent.includes('我的分组')); if (!card || !rail) return false; const c = card.getBoundingClientRect(), r = rail.getBoundingClientRect(); const x = r.left + r.width / 2, y = r.top + r.height / 2; const send = (el, type, cx, cy) => el.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, button: 0, pointerId: 1, isPrimary: true, clientX: cx, clientY: cy })); send(card, 'pointerdown', c.left + 60, c.top + 20); send(window, 'pointermove', c.left + 80, c.top + 40); send(window, 'pointermove', x, y); send(window, 'pointerup', x, y); return true; })()", after: 800 },
      { assert: "window.__SHOT__.callsOf('collect_set_group_items').length > 0", label: "拖到左栏分组后发出了归组命令" },
    ],
  },
  {
    id: "collect-clear-modal",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: '(() => { const el = [...document.querySelectorAll(\'.cat-rail .cat-item\')].find((x) => x.textContent.includes("模组")); if (!el) return false; el.dispatchEvent(new MouseEvent(\'contextmenu\', { bubbles: true, cancelable: true, clientX: 110, clientY: 260, button: 2 })); return true; })()', after: 350 },
      { eval: clickText("清空", ".row-ctx-menu"), after: 450 },
      { assert: "!!document.querySelector('.modal .modal-actions')", label: "清空确认弹窗已打开" },
    ],
  },
  {
    id: "collect-delete-group-modal",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: '(() => { const el = [...document.querySelectorAll(\'.cat-rail .cat-item\')].find((x) => x.textContent.includes("我的分组")); if (!el) return false; el.dispatchEvent(new MouseEvent(\'contextmenu\', { bubbles: true, cancelable: true, clientX: 110, clientY: 260, button: 2 })); return true; })()', after: 350 },
      { eval: clickText("删除分组", ".row-ctx-menu"), after: 450 },
      { assert: "!!document.querySelector('.modal .modal-actions')", label: "删除分组确认弹窗已打开" },
    ],
  },
  {
    id: "collect-add-group-modal",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: clickText("添加分组", ".cat-rail"), after: 450 },
      { assert: "!!document.querySelector('.modal input.field-input')", label: "添加分组弹窗已打开" },
    ],
  },
  {
    id: "collect-multi-select",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: "(() => { const c = document.querySelector('.collect-card'); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 300, button: 2 })); return true; })()", after: 400 },
      { eval: clickText("多选", ".row-ctx-menu"), after: 400 },
      // 多选条已挪进标题栏：认标题栏里的计数，不再认内容区的 .multi-bar
      { assert: "!!document.querySelector('.frame-head .multi-count') && document.querySelectorAll('.card-check').length > 0", label: "从右键菜单进入多选模式" },
    ],
  },
  {
    id: "collect-install-modal",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: "(() => { const c = document.querySelector('.collect-card'); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 300, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("安装", ".row-ctx-menu"), after: 600 },
      { assert: "!!document.querySelector('.modal .field-select, .modal select, .modal .instance-row')", label: "右键菜单的安装按钮打开选实例弹窗" },
    ],
  },
  {
    id: "collect-empty",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: { items: [], groups: {}, groupOrder: [] } }),
    actions: [{ assert: "!!document.querySelector('.collect-empty-box')", label: "一个收藏都没有时显示空状态" }],
  },

  /* ---------------- 下载 / Java ---------------- */
  { id: "download-loaded", kind: "download", label: "mml-download", commands: base({ download_get_status: downloadStatus }) },
  { id: "download-empty", kind: "download", label: "mml-download", commands: base({ download_get_status: { tasks: [], threads: [], speed: 0, paused: false } }) },
  {
    id: "download-paused",
    kind: "download",
    label: "mml-download",
    commands: base({ download_get_status: { ...downloadStatus, paused: true } }),
  },
  {
    id: "download-stop-modal",
    kind: "download",
    label: "mml-download",
    commands: base({ download_get_status: downloadStatus }),
    actions: [{ eval: clickText("停止"), after: 450 }],
  },
  { id: "java-download", kind: "java_download", label: "mml-java_download", commands: base() },
  // 每种搜索源各一张：选项与列表都来自 sync-real.mjs 抓取的真实接口
  {
    id: "java-download-zulu",
    kind: "java_download",
    label: "mml-java_download",
    commands: base(),
    actions: [{ eval: selectValue("#java-source", "zulu"), after: 900 }],
  },
  {
    id: "java-download-openj9",
    kind: "java_download",
    label: "mml-java_download",
    commands: base(),
    actions: [{ eval: selectValue("#java-source", "openj9"), after: 900 }],
  },
  {
    id: "java-download-foojay",
    kind: "java_download",
    label: "mml-java_download",
    commands: base(),
    actions: [{ eval: selectValue("#java-source", "foojay"), after: 900 }],
  },
  {
    id: "java-download-liberica",
    kind: "java_download",
    label: "mml-java_download",
    commands: base(),
    actions: [{ eval: selectValue("#java-source", "liberica"), after: 900 }],
  },
  {
    id: "java-download-custom",
    kind: "java_download",
    label: "mml-java_download",
    openPath: javaDownloadSources.custom.archive,
    commands: base({
      java_download_extract_archive: { dir: javaDownloadSources.custom.dir, exes: javaDownloadSources.custom.exes },
    }),
    actions: [
      { eval: selectValue("#java-source", "custom"), after: 500 },
      { eval: clickText("选择压缩包"), after: 900 },
      // 解压后的 exe 下拉与添加按钮在 420 高度下要滚动才看得到，截图滚到底展示选 exe 这一步
      { eval: "(() => { const el = document.querySelector('.custom-import'); if (el) { el.scrollTop = el.scrollHeight; return true; } return false; })()", after: 300 },
      { assert: "!!document.querySelector('#java-custom-exe') && document.querySelector('#java-custom-exe').value.includes('javaw.exe')", label: "自定义 Java 已解压并列出 exe" },
    ],
  },
  // 从「缺少 Java 17」提示打开：主版本应预选 17
  {
    id: "java-download-required",
    kind: "java_download",
    label: "mml-java_download",
    query: "jmajor=17",
    // 真实列表按主版本筛选；这里直接给 17 的真实列表，截图里能看出预选对了
    commands: base({ java_download_get_list: javaDownloadSources.adoptium.byMajor[17] ?? [] }),
  },
  {
    id: "java-loading",
    kind: "java_download",
    label: "mml-java_download",
    commands: base({
      java_download_get_options: { __delay: 2200, value: javaDownloadSources.adoptium.options },
    }),
  },
  // 获取列表失败：错误弹窗显示本地化提示（后端只回短键，完整原因写日志）
  {
    id: "java-download-error",
    kind: "java_download",
    label: "mml-java_download",
    commands: base({ java_download_get_list: { __error: "err.javaListFailed" } }),
    actions: [
      { assert: "!!document.querySelector('.modal .error-dialog-text')", label: "错误弹窗已显示" },
      { assert: "document.querySelector('.modal .error-dialog-text').textContent.includes('获取 Java 下载列表失败')", label: "弹窗显示本地化提示" },
    ],
  },
  // 获取选项失败：同样走错误弹窗，下拉没有候选
  {
    id: "java-download-options-error",
    kind: "java_download",
    label: "mml-java_download",
    commands: base({ java_download_get_options: { __error: "err.javaOptionsFailed" } }),
    actions: [
      { assert: "!!document.querySelector('.modal .error-dialog-text')", label: "错误弹窗已显示" },
      { assert: "document.querySelector('.modal .error-dialog-text').textContent.includes('获取 Java 下载选项失败')", label: "弹窗显示本地化提示" },
    ],
  },

  /* ---------------- 其它窗口 ---------------- */
  { id: "block-empty", kind: "block", label: "mml-block", commands: base() },
  {
    id: "block-rendered",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
  },
  {
    id: "block-rendering",
    kind: "block",
    label: "mml-block",
    commands: base({ block_status: { rendered: false, version: "", running: true, now: 42, total: 100, text: "正在渲染方块图标", error: null } }),
  },
  {
    id: "block-error",
    kind: "block",
    label: "mml-block",
    commands: base({ block_status: { rendered: false, version: "", running: false, now: 0, total: 0, text: null, error: "渲染失败，请重试" } }),
  },
  {
    id: "block-detail",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [{ eval: click(".block-cell"), after: 500 }],
  },
  {
    id: "block-multi",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    // 多选的入口在方块右键菜单里（标题栏没有这个按钮）：右键第一块 → 点「多选」→ 再点两块
    actions: [
      {
        eval: "(() => { const cell = document.querySelector('.block-cell'); if (!cell) return false; cell.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 380, clientY: 280, button: 2 })); return true; })()",
        after: 350,
      },
      { eval: clickText("多选", ".row-ctx-menu"), after: 400 },
      {
        eval: "(() => { const cells = [...document.querySelectorAll('.block-cell')]; cells[1]?.click(); cells[2]?.click(); return true; })()",
        after: 400,
      },
    ],
  },
  {
    id: "block-group-menu",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [{
      eval: "(() => { const cell = document.querySelector('.block-cell'); if (!cell) return false; cell.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 380, clientY: 280, button: 2 })); return true; })()",
      after: 500,
    }],
  },
  {
    id: "block-new-group",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [{ eval: click(".cat-new"), after: 500 }],
  },
  {
    id: "block-set-group",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [
      { eval: "(() => { const cell = document.querySelector('.block-cell'); if (!cell) return false; cell.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 380, clientY: 280, button: 2 })); return true; })()", after: 300 },
      { eval: clickText("设置分组", ".group-menu"), after: 500 },
    ],
  },
  {
    id: "block-group-menu-custom",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [{
      eval: "(() => { const c = [...document.querySelectorAll('.cat-item')].find((x) => x.textContent.includes('我的方块')); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 110, clientY: 260, button: 2 })); return true; })()",
      after: 500,
    }],
  },
  {
    id: "block-group-rename",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [
      { eval: "(() => { const c = [...document.querySelectorAll('.cat-item')].find((x) => x.textContent.includes('我的方块')); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 110, clientY: 260, button: 2 })); return true; })()", after: 300 },
      { eval: clickText("重命名", ".group-menu"), after: 500 },
    ],
  },
  {
    id: "block-group-remove",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [
      { eval: "(() => { const c = [...document.querySelectorAll('.cat-item')].find((x) => x.textContent.includes('我的方块')); if (!c) return false; c.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 110, clientY: 260, button: 2 })); return true; })()", after: 300 },
      { eval: clickText("删除分组", ".group-menu"), after: 500 },
    ],
  },
  {
    id: "block-skin-add",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [{ eval: click('[aria-label="添加玩家头颅"]'), after: 500 }],
  },
  {
    id: "block-close-confirm",
    kind: "block",
    label: "mml-block",
    commands: base({ block_status: { rendered: false, version: "", running: true, now: 42, total: 100, text: "正在渲染方块图标", error: null } }),
    actions: [{ eval: emit("close-blocked", ""), after: 500 }],
  },
  {
    id: "log",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    // Monaco 日志视图是异步组件，等它挂上并画出正文再截，否则是空白
    actions: [{ wait: 800 }],
  },
  {
    id: "log-stop-modal",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: base({ main_get_running: ["inst-1"] }),
    actions: [
      { eval: emit("launch-state", { uuid: "inst-1", state: "end", progress: 100 }), after: 600 },
      { eval: click('[aria-label="停止"]'), after: 450 },
    ],
  },
  {
    id: "log-crash-modal",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: emit("game-exit", { uuid: "inst-1", code: 1 }), after: 600 }],
  },
  {
    id: "log-filter",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: click('[aria-label="过滤"]'), after: 500 }],
  },
  {
    id: "log-upload-modal",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: click('[aria-label="上传日志"]'), after: 450 }],
  },
  {
    id: "log-analysis",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: logAnalysisCommands(),
    actions: [
      ...pickCrashLogActions(),
      { assert: "Boolean(document.querySelector('.analysis-card'))", label: "崩溃分析卡片出现" },
      { assert: "(() => { const h = document.querySelector('.analysis-splitter'); if (!h) return false; const r = h.getBoundingClientRect(); const e = document.elementFromPoint(r.left + 10, r.top); return e === h || h.contains(e); })()", label: "分界处的透明拖动热区可命中" },
    ],
  },
  {
    id: "log-analysis-evidence",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: logAnalysisCommands(),
    actions: [
      ...pickCrashLogActions(),
      { eval: clickText("查看日志证据", ".analysis-card"), after: 500 },
      { eval: "(() => { const c = document.querySelector('.analysis-card'); if (!c) return false; c.scrollTop = c.scrollHeight; return true; })()", after: 200 },
      { assert: "Boolean(document.querySelector('.analysis-evidence'))", label: "日志证据与异常链展开" },
      { assert: "[...document.querySelectorAll('.analysis-card .analysis-pre')].every((el) => el.scrollHeight <= el.clientHeight + 1)", label: "证据文本框不再内部滚动" },
    ],
  },
  {
    id: "log-analysis-others",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: logAnalysisCommands(),
    actions: [
      ...pickCrashLogActions(),
      { eval: clickText("展开其它发现", ".analysis-card"), after: 500 },
      { eval: "(() => { const c = document.querySelector('.analysis-card'); if (!c) return false; c.scrollTop = c.scrollHeight; return true; })()", after: 200 },
      { assert: "Boolean(document.querySelector('.analysis-others'))", label: "其它发现展开" },
    ],
  },
  {
    id: "log-analysis-resized",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: logAnalysisCommands(),
    actions: [
      ...pickCrashLogActions(),
      { eval: "(() => { const h = document.querySelector('.analysis-splitter'); const p = document.querySelector('.analysis-pane'); if (!h || !p) return false; window.__analysisBefore = p.getBoundingClientRect().height; const y = h.getBoundingClientRect().top + h.getBoundingClientRect().height / 2; const ev = (type, cy) => new PointerEvent(type, { bubbles: true, cancelable: true, button: 0, buttons: 1, isPrimary: true, pointerId: 9, clientY: cy }); h.dispatchEvent(ev('pointerdown', y)); window.dispatchEvent(ev('pointermove', y + 170)); window.dispatchEvent(ev('pointerup', y + 170)); return true; })()", after: 300 },
      { assert: "document.querySelector('.analysis-pane').getBoundingClientRect().height > window.__analysisBefore + 100", label: "拖动分割线后分析区变高" },
      { eval: clickText("查看日志证据", ".analysis-card"), after: 500 },
      { assert: "Boolean(document.querySelector('.analysis-evidence'))", label: "拖动后仍可展开证据" },
    ],
  },


  // 导出格式是原生 <select>，点选项文字改不了值 —— 之前这些场景全停在「直接压缩」上，
  // 十几张图一模一样。一律用 selectValue 设值；页签是 IconTabs，用 clickIconTab 点
  { id: "export", kind: "export", label: "mml-export", query: "uuid=inst-1", commands: base() },
  {
    id: "export-meta-filled",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: selectValue("#export-format", "curseforge"), after: 500 },
      { eval: setInput("#export-meta-name", "Better MC"), after: 120 },
      { eval: setInput("#export-meta-author", "Luna"), after: 120 },
      { eval: setInput("#export-meta-version", "1.0.0"), after: 120 },
      { eval: setInput("#export-meta-summary", "一个用于截图测试的完整整合包"), after: 300 },
    ],
  },
  // 每个格式 × 每个页签各一张：模组页只有 CurseForge / Modrinth 有；
  // 「直接压缩」没有页签（只有文件一页），就是上面那张 export
  {
    id: "export-mods",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: selectValue("#export-format", "curseforge"), after: 500 },
      { eval: clickIconTab("模组"), after: 500 },
    ],
  },
  {
    id: "export-curseforge",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: selectValue("#export-format", "curseforge"), after: 500 }],
  },
  {
    id: "export-curseforge-files",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: selectValue("#export-format", "curseforge"), after: 500 },
      { eval: clickIconTab("文件"), after: 700 },
    ],
  },
  {
    id: "export-modrinth",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: selectValue("#export-format", "modrinth"), after: 500 }],
  },
  {
    id: "export-modrinth-mods",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: selectValue("#export-format", "modrinth"), after: 500 },
      { eval: clickIconTab("模组"), after: 500 },
    ],
  },
  {
    id: "export-modrinth-files",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: selectValue("#export-format", "modrinth"), after: 500 },
      { eval: clickIconTab("文件"), after: 700 },
    ],
  },
  {
    id: "export-mmc",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: selectValue("#export-format", "mmc"), after: 500 }],
  },
  {
    id: "export-mmc-files",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: selectValue("#export-format", "mmc"), after: 500 },
      { eval: clickIconTab("文件"), after: 700 },
    ],
  },
  {
    id: "export-hmcl",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: selectValue("#export-format", "hmcl"), after: 500 }],
  },
  {
    id: "export-hmcl-files",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: selectValue("#export-format", "hmcl"), after: 500 },
      { eval: clickIconTab("文件"), after: 700 },
    ],
  },
  {
    id: "export-progress",
    kind: "export",
    label: "mml-export",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{
      eval: "window.__SHOT__.emit('export-progress', { state: 'running', now: 42, total: 100, text: 'mods/sodium-0.5.11.jar', error: null, file: 'mods/sodium-0.5.11.jar' })",
      after: 600,
    }],
  },
  // 联机大厅默认停在「本地游戏」页；其余五个页面各点一次页签进去出图
  { id: "lobby", kind: "lobby", label: "mml-lobby", commands: base() },
  // 进入大厅：账户验证期间页面先出来，显示「正在验证」；验证失败就地给原因与重试
  {
    id: "lobby-verifying",
    kind: "lobby",
    label: "mml-lobby",
    commands: base({ lobby_prepare: { __delay: 5000, value: lobbyView } }),
    actions: [{ assert: "document.body.innerText.includes('正在验证正版账户')", label: "验证期间页面已显示" }],
  },
  {
    id: "lobby-verify-failed",
    kind: "lobby",
    label: "mml-lobby",
    commands: base({ lobby_prepare: { __error: "err.lobbyAccount" } }),
    actions: [{ assert: "!![...document.querySelectorAll('button')].find((b) => b.textContent.trim() === '重试')", label: "验证失败显示重试" }],
  },
  // 本地游戏 · 实时扫描开着、扫到两台
  {
    id: "lobby-local-games",
    kind: "lobby",
    label: "mml-lobby",
    commands: base(lobbyBase({ localScanning: true, localGames: lobbyLocalGames })),
  },
  // 陶瓦联机 · 准备就绪：一栏刷新节点、一栏建房与加入
  {
    id: "lobby-terracotta",
    kind: "lobby",
    label: "mml-lobby",
    commands: base(),
    actions: [{ eval: clickText("陶瓦联机", ".tab-rail"), after: 700 }],
  },
  // 陶瓦联机 · 等待建房或加入：节点可勾选
  {
    id: "lobby-waiting",
    kind: "lobby",
    label: "mml-lobby",
    commands: base(lobbyBase({
      nodes: ["cn-1.terracotta.example.com", "cn-2.terracotta.example.com"],
      state: { ...lobbyView.state, state: "waiting" },
    })),
    actions: [{ eval: clickText("陶瓦联机", ".tab-rail"), after: 700 }],
  },
  // 陶瓦联机 · 房间已就绪：邀请码、地址、难度与成员一人一行
  {
    id: "lobby-room",
    kind: "lobby",
    label: "mml-lobby",
    commands: base(lobbyBase({ state: lobbyRoomState })),
    actions: [{ eval: clickText("陶瓦联机", ".tab-rail"), after: 700 }],
  },
  // 陶瓦联机 · 连不上房主：异常文案标红。exception 是编号，键是 lobby.exception.<n>
  {
    id: "lobby-error",
    kind: "lobby",
    label: "mml-lobby",
    commands: base(lobbyBase({ state: { ...lobbyView.state, state: "exception", exception: 0 } })),
    actions: [{ eval: clickText("陶瓦联机", ".tab-rail"), after: 700 }],
  },
  // NATFRP / OpenFRP · 有已存凭据：切过去自动拉隧道、节点与账户
  {
    id: "lobby-natfrp",
    kind: "lobby",
    label: "mml-lobby",
    commands: base({ ...lobbyFrpCommands, lobby_frp_keys: { ...lobbyFrpKeys, openfrp: "" } }),
    actions: [{ eval: clickText("NATFRP", ".tab-rail"), after: 900 }],
  },
  {
    id: "lobby-openfrp",
    kind: "lobby",
    label: "mml-lobby",
    commands: base({ ...lobbyFrpCommands, lobby_frp_keys: { ...lobbyFrpKeys, natfrp: "" } }),
    actions: [{ eval: clickText("OpenFRP", ".tab-rail"), after: 900 }],
  },
  // 自定义 FRP · 已有一条条目 + 空表单 + 直接填配置
  {
    id: "lobby-custom",
    kind: "lobby",
    label: "mml-lobby",
    commands: base({ lobby_frp_custom_list: lobbyCustomEntries }),
    actions: [{ eval: clickText("自定义 FRP", ".tab-rail"), after: 700 }],
  },
  // 自定义 FRP · 添加条目弹窗：页面上只留条目列表，表单在弹窗里填
  {
    id: "lobby-custom-form",
    kind: "lobby",
    label: "mml-lobby",
    commands: base({ lobby_frp_custom_list: lobbyCustomEntries }),
    actions: [
      { eval: clickText("自定义 FRP", ".tab-rail"), after: 700 },
      { eval: clickText("添加条目", ".page-scope"), after: 500 },
    ],
  },
  // 自定义 FRP · 条目弹窗里的高级区：展开后直接粘贴 frpc 配置
  {
    id: "lobby-custom-advanced",
    kind: "lobby",
    label: "mml-lobby",
    commands: base({ lobby_frp_custom_list: lobbyCustomEntries }),
    actions: [
      { eval: clickText("自定义 FRP", ".tab-rail"), after: 700 },
      { eval: clickText("添加条目", ".page-scope"), after: 500 },
      { eval: selectValue("#lobby-custom-mode", "advanced"), after: 400 },
      { eval: setInput(".modal textarea", 'serverAddr = "frp.home.example.com"\nserverPort = 7000\nauth.token = "secret-token"\n\n[[proxies]]\nname = "mc-survival"\ntype = "tcp"\nlocalIP = "127.0.0.1"\nlocalPort = 25565\nremotePort = 25565\n'), after: 400 },
    ],
  },
  // FRP 进程 · frpc 在跑：页签栏多出「FRP 进程」；新外网地址会弹一次弹窗，点掉再拍
  {
    id: "lobby-process",
    kind: "lobby",
    label: "mml-lobby",
    commands: base(lobbyBase({
      frp: {
        running: true,
        kind: "natfrp",
        tunnel: "mc-survival",
        address: "frp.example.com:25565",
        log: [
          "[I] [service.go:123] login to server success, get run id [abc123]",
          "[I] [proxy_manager.go:144] proxy added: [mc-survival]",
          "[I] [proxy_manager.go:305] [mc-survival] start proxy success",
        ],
        downloading: false,
        downloadPercent: 0,
      },
    })),
    actions: [
      { eval: clickText("FRP 进程", ".tab-rail"), after: 900 },
      { eval: clickText("取消", ".modal"), after: 400 },
    ],
  },
  { id: "config", kind: "config", label: "mml-config-inst-1", query: "uuid=inst-1", commands: base() },
  {
    id: "config-file",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: clickText("options.txt"), after: 700 }],
  },
  {
    id: "config-snbt",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base({
      config_get_files: [...configFiles, { name: "example.snbt", fileType: "snbt" }],
      config_get_file: { text: snbtSample, sha1: "snbt-sample" },
    }),
    actions: [
      { eval: clickText("example.snbt"), after: 900 },
      { assert: "(() => { const spans = [...document.querySelectorAll('.monaco-editor .view-lines span[class*=\"mtk\"]')]; const tones = new Set(spans.map((el) => el.className)); return tones.size >= 4; })()", label: "SNBT 着色出现多种 token 样式" },
    ],
    // 有了 SNBT 着色器后，注释 / 键 / 字符串 / 数字 / 布尔会落到不同的 token 样式
    // （这里只数样式种数，具体配色由 vs / vs-dark 主题决定）。
  },

  {
    id: "config-js",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base({
      config_get_files: [...configFiles, { name: "example.js", fileType: "javascript" }],
      config_get_file: { text: jsSample, sha1: "js-sample" },
    }),
    actions: [
      { eval: clickText("example.js"), after: 900 },
      { assert: "(() => { const tones = new Set([...document.querySelectorAll('.monaco-editor .view-lines span[class*=\"mtk\"]')].map((el) => el.className)); return tones.size >= 5; })()", label: "JS 着色出现多种 token 样式" },
    ],
  },
  {
    id: "config-tree",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: clickText("region", ".cfg-tree"), after: 500 }],
  },
  {
    id: "config-nbt",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: clickText("servers.dat", ".cfg-tree"), after: 900 }],
  },
  {
    id: "config-mca",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: clickText("region", ".cfg-tree"), after: 300 },
      { eval: clickText("r.0.0.mca", ".cfg-tree"), after: 800 },
    ],
  },
  {
    id: "config-mca-chunk",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: clickText("region", ".cfg-tree"), after: 300 },
      { eval: clickText("r.0.0.mca", ".cfg-tree"), after: 600 },
      { eval: click(".mca-row"), after: 700 },
    ],
  },
  {
    id: "config-image",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: clickText("screenshots", ".cfg-tree"), after: 300 },
      { eval: clickText("2026-10-25.png", ".cfg-tree"), after: 800 },
    ],
  },
  {
    id: "config-hex",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: clickText("data", ".cfg-tree"), after: 300 },
      { eval: clickText("cache.bin", ".cfg-tree"), after: 800 },
    ],
  },
  {
    id: "config-context",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{
      eval: "(() => { const row = [...document.querySelectorAll('.cfg-row')].find((x) => x.textContent.includes('servers.dat')); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 180, clientY: 260, button: 2 })); return true; })()",
      after: 500,
    }],
  },
  {
    id: "config-folder-context",
    kind: "config",
    label: "mml-config-inst-1",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{
      eval: "(() => { const row = [...document.querySelectorAll('.cfg-dir')].find((x) => x.textContent.includes('region')); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 180, clientY: 260, button: 2 })); return true; })()",
      after: 500,
    }],
  },
  {
    id: "server-instance",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    // 假数据取自本机 All the Mods 10-8.6 实例：模组、配置目录、资源包与编号都是真实条目
    commands: base(serverInstanceCommands()),
  },
  {
    id: "server-instance-base",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [
      { eval: clickText("基础文件", ".tab-rail"), after: 600 },
      { eval: clickRowText(".minecraft"), after: 600 },
    ],
  },
  {
    // 网络压缩包：只填地址与类型，不再勾选文件
    id: "server-instance-base-archive",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands({
      server_instance_get_meta: {
        ...serverInstanceMeta,
        baseArchive: "https://example.com/base/atm10-server.zip",
        baseArchiveType: "archive",
        baseFiles: [],
      },
    })),
    actions: [{ eval: clickText("基础文件", ".tab-rail"), after: 600 }],
  },
  {
    id: "server-instance-mods",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [{ eval: clickText("模组", ".tab-rail"), after: 600 }],
  },
  {
    // 模组页 · 分组模式：按新增 / 修改 / 删除回顾
    id: "server-instance-mods-group",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [
      { eval: clickText("模组", ".tab-rail"), after: 600 },
      { eval: clickText("分组", ".seg-tabs"), after: 500 },
    ],
  },
  {
    // 主表只留常用列，编号与下载地址在行尾的弹窗里
    id: "server-instance-mod-meta",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [
      { eval: clickText("模组", ".tab-rail"), after: 600 },
      { eval: click(".si-meta-btn"), after: 500 },
    ],
  },
  {
    id: "server-instance-packs",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [{ eval: clickText("资源包", ".tab-rail"), after: 600 }],
  },
  {
    // 资源包页 · 修改模式：按新增 / 修改 / 删除回顾
    id: "server-instance-packs-group",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [
      { eval: clickText("资源包", ".tab-rail"), after: 600 },
      { eval: clickText("修改", ".seg-tabs"), after: 500 },
    ],
  },
  {
    // 配置页：展开 config 与 config/jei，能看到子目录、同步方式与变化着色
    id: "server-instance-configs",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [
      { eval: clickText("配置文件", ".tab-rail"), after: 600 },
      { eval: clickRowText("config/", ".si-config-row"), after: 500 },
      { eval: clickRowText("jei/", ".si-config-row"), after: 500 },
    ],
  },
  {
    id: "server-instance-once",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [{ eval: clickText("一次更新", ".tab-rail"), after: 600 }],
  },
  {
    // 一次更新：简化列表 + 编辑条目弹窗
    id: "server-instance-once-edit",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [
      { eval: clickText("一次更新", ".tab-rail"), after: 600 },
      { eval: click(".si-once-edit"), after: 500 },
    ],
  },
  {
    // 一次更新：添加条目弹窗
    id: "server-instance-once-add",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [
      { eval: clickText("一次更新", ".tab-rail"), after: 600 },
      { eval: clickText("添加条目", ".si-section-head"), after: 500 },
    ],
  },
  {
    id: "server-instance-start",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands()),
    actions: [{ eval: clickText("开始生成", ".tab-rail"), after: 600 }],
  },
  {
    // 生成完成：结果区列出清单、附带文件与同步文件数
    id: "server-instance-result",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands({
      server_instance_generate: {
        value: {
          manifest: "server.json",
          files: ["config.zip", "defaultconfigs.zip", "kubejs", "mods", "resourcepacks", "icon.png"],
          count: 528,
          changed: ["config"],
          modChanges: {
            added: ["mods/atm10_questfix-1.0.2.jar"],
            removed: ["mods/oculus-1.8.0.jar"],
            modified: ["mods/towntalk-1.2.0.jar"],
          },
          packChanges: { added: [], removed: ["resourcepacks/FreshAnimations-1.8.6.zip"], modified: [] },
        },
      },
    })),
    actions: [
      { eval: clickText("开始生成", ".tab-rail"), after: 400 },
      { eval: clickText("生成", ".si-actions"), after: 1200 },
    ],
  },
  {
    id: "server-instance-progress",
    kind: "server_instance",
    label: "mml-server_instance",
    query: "uuid=inst-1",
    commands: base(serverInstanceCommands({
      server_instance_generate: { __delay: 60000, value: { manifest: "server.json", files: [], count: 0 } },
    })),
    actions: [
      { eval: clickText("开始生成", ".tab-rail"), after: 400 },
      { eval: clickText("生成", ".si-actions"), after: 300 },
      { eval: emit("server-instance-progress", { now: 372, total: 528, text: "mods/the_bumblezone-7.17.3+1.21.1-neoforge.jar" }), after: 500 },
    ],
  },
  { id: "server-pack", kind: "server_pack", label: "mml-server_pack", query: "uuid=inst-1", commands: base() },
  {
    id: "server-pack-filled",
    kind: "server_pack",
    label: "mml-server_pack",
    query: "uuid=inst-1",
    commands: base({
      custom_ui_status: { ...customUiStatus, pageInstalled: true, css: [{ id: "css-1", name: "暗色主题", enabled: true }] },
      custom_home_status: { ...customHomeStatus, installed: true, enabled: true },
    }),
    actions: [
      {
        eval: "(() => { const boxes = [...document.querySelectorAll('.check-row-group input')]; if (!boxes.length) return false; boxes.forEach((b) => { if (!b.disabled && !b.checked) b.click(); }); return true; })()",
        after: 500,
      },
    ],
  },
  // 实例：按设置式分组放在「实例」页签下
  {
    id: "server-pack-instances",
    kind: "server_pack",
    label: "mml-server_pack",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: clickTab("实例"), after: 500 }],
  },
  // 内置 Java：与实例同一套多选，勾一个运行时（导出时才真正打进包）
  {
    id: "server-pack-java",
    kind: "server_pack",
    label: "mml-server_pack",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: clickTab("运行环境"), after: 500 },
      {
        eval: "(() => { const card = [...document.querySelectorAll('.page-group')].find((c) => c.textContent.includes('内置 Java')); const box = card && card.querySelector('.instance-row input'); if (!box) return false; box.click(); return true; })()",
        after: 500,
      },
      { assert: "[...document.querySelectorAll('.page-group')].find((c) => c.textContent.includes('内置 Java')).querySelectorAll('.instance-row.is-on').length === 1", label: "选中的运行时高亮" },
    ],
  },
  {
    id: "server-pack-progress",
    kind: "server_pack",
    label: "mml-server_pack",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: emit("export-progress", { state: "running", now: 42, total: 100, text: "正在写入服务端文件", error: null, file: "" }), after: 600 }],
  },
  {
    id: "server-pack-done",
    kind: "server_pack",
    label: "mml-server_pack",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: emit("export-progress", { state: "done", now: 100, total: 100, text: "", error: null, file: "server-pack.zip" }), after: 600 }],
  },
  {
    id: "server-pack-error",
    kind: "server_pack",
    label: "mml-server_pack",
    query: "uuid=inst-1",
    commands: base(),
    actions: [{ eval: emit("export-progress", { state: "error", now: 12, total: 100, text: "复制失败", error: "目标目录不可写", file: "" }), after: 600 }],
  },
  { id: "help", kind: "help", label: "mml-help", commands: base() },
  {
    id: "help-licenses",
    kind: "help",
    label: "mml-help",
    commands: base(),
    actions: [{ eval: clickText("开源许可"), after: 500 }],
  },
  {
    id: "help-services",
    kind: "help",
    label: "mml-help",
    commands: base(),
    actions: [{ eval: clickText("第三方服务与平台"), after: 500 }],
  },
  { id: "stats", kind: "stats", label: "mml-stats", commands: base() },
  {
    id: "stats-other",
    kind: "stats",
    label: "mml-stats",
    commands: base(),
    actions: [
      // 从游玩时间工具条的统计方式分段切到按实例统计，总结卡片仍要显示
      { eval: clickText("按实例统计"), after: 300 },
      { assert: "document.querySelector('.summary') !== null", label: "按实例统计时总结仍显示" },
      { eval: click(".instance-select"), after: 300 },
      { eval: clickText("其他", ".select-menu"), after: 500 },
    ],
  },
  {
    id: "stats-single-day",
    kind: "stats",
    label: "mml-stats",
    commands: base({ stats_get_playtime: statsSingleDay }),
  },

  /* ---------------- 控件 ---------------- */
  // 控件预览是 scripts/screenshot/controls 下的独立页面，不走 ?window=<kind>
  {
    id: "control-buttons",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=buttons",
    size: [1000, 620],
  },
  {
    id: "control-inputs",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=inputs",
    size: [1000, 360],
    actions: [{ eval: "document.querySelector('#input-focus').focus()", after: 300 }],
  },
  {
    id: "control-selects",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=selects",
    size: [1000, 380],
  },
  {
    id: "control-select-open",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=select-open",
    size: [1000, 600],
    actions: [{ eval: "document.querySelector('#select-open').showPicker()", after: 500 }],
  },
  {
    id: "control-switches",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=switches",
    size: [1000, 300],
  },
  {
    id: "control-segmented",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=segmented",
    size: [1000, 380],
  },
  {
    id: "control-steppers",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=steppers",
    size: [1000, 300],
  },
  {
    id: "control-search",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=search",
    size: [1000, 300],
  },
  {
    id: "control-form",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=form",
    size: [1000, 520],
  },
  {
    id: "control-date",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=date",
    size: [1000, 340],
  },
  {
    id: "control-date-open",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=date-open",
    size: [1000, 620],
    actions: [{ eval: "document.querySelector('.date-open .dp-trigger').click()", after: 500 }],
  },
  {
    id: "control-modal",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=modal",
    size: [1000, 700],
  },
  {
    id: "control-collapse",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=collapse",
    size: [1000, 380],
  },
  {
    id: "control-tabs",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=tabs",
    size: [1000, 400],
  },
  {
    id: "control-icons",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=icons",
    size: [1100, 580],
  },
  {
    id: "control-placeholders",
    kind: "control",
    path: "/scripts/screenshot/controls/index.html?section=placeholders",
    size: [1000, 580],
  },

  /* ---------------- 交互断言：点完之后确认命令真的发出去了 ---------------- */
  // 截图只能证明"画出来了"，这一组点下去再用 __SHOT__.callsOf 断言命令已发出
  {
    id: "main-launch",
    kind: "main",
    label: "mml-main",
    commands: base(
      { main_check_launch: null, main_auto_save_target: null, main_launch_game: null },
      { viewMode: "list", startupPage: "List" },
    ),
    actions: [
      { eval: click(".launch-main-btn"), after: 1400 },
      { assert: "window.__SHOT__.callsOf('main_launch_game').length > 0", label: "启动命令已发出" },
    ],
  },
  {
    id: "main-delete-confirm",
    kind: "main",
    label: "mml-main",
    commands: base({ main_delete_instance: null }, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const g = [...document.querySelectorAll('.group-title-row')].find((x) => x.textContent.includes('生存')); if (!g) return false; g.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 150, clientY: 250, button: 2 })); return true; })()", after: 350 },
      { eval: clickText("全选", ".row-ctx-menu"), after: 400 },
      { eval: clickText("删除实例", ".multi-bar"), after: 450 },
      { eval: click(".modal-actions .v-danger"), after: 1000 },
      { assert: "window.__SHOT__.callsOf('main_delete_instance').length > 0", label: "删除实例命令已发出" },
    ],
  },
  {
    id: "main-create-group",
    kind: "main",
    label: "mml-main",
    commands: base({ main_add_group: "grp-smoke" }, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: click(".sidebar-slot .add-group-row"), after: 400 },
      { eval: setInput(".modal .field-input", "冒烟分组"), after: 250 },
      { eval: clickText("添加分组", ".modal"), after: 800 },
      { assert: "window.__SHOT__.callsOf('main_add_group').length > 0", label: "新增分组命令已发出" },
    ],
  },
  {
    id: "account-add-ok",
    kind: "account",
    label: "mml-account",
    commands: base({
      account_add_account: {
        userName: "冒烟账户",
        uuid: "acc-smoke",
        authType: "offline",
        loginTime: "2026-10-28 12:00:00",
        avatarColor: "#8b5cf6",
        skin: "",
        tokenStatus: "ok",
        avatar: null,
        server: null,
        ext1: null,
        ext2: null,
        canRefresh: false,
        canRelogin: true,
        canEdit: true,
      },
    }),
    actions: [
      { eval: click(".frame-head .ui-btn.v-primary"), after: 300 },
      // 默认类型是微软账户：它没有输入框，点「添加」只会起设备码流程。要验真正写账户的命令，
      // 先切到离线账户 —— 否则这条和 account-add 截出来一模一样
      { eval: selectValue(".modal select", "offline"), after: 350 },
      { eval: setInput(".modal .field-input", "冒烟账户"), after: 250 },
      { eval: clickText("添加", ".modal"), after: 900 },
      {
        assert: "window.__SHOT__.callsOf('account_add_account').some((c) => JSON.stringify(c.args).includes('offline'))",
        label: "新增离线账户命令已发出",
      },
    ],
  },
  {
    id: "settings-custom-css",
    kind: "settings",
    label: "mml-settings",
    commands: base({
      window_get_gui_config: {
        client: {
          ...commonCommands().window_get_gui_config.client,
          customCssOn: true,
          customCss: [
            { id: "css-1", name: "深色青柠.zip", enabled: true },
            { id: "css-2", name: "圆角卡片.zip", enabled: false },
          ],
        },
      },
    }),
    actions: [{ eval: clickTab("界面"), after: 600 }],
  },
  {
    id: "settings-save",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [
      { eval: clickTab("界面"), after: 500 },
      { eval: click(".switch"), after: 1200 },
    ],
  },
  {
    id: "java-download-start",
    kind: "java_download",
    label: "mml-java_download",
    commands: base({ java_download_start: null }),
    actions: [
      { eval: click(".item-card .ui-btn"), after: 800 },
      // 按钮只在 javaTasks 里有这条任务时才变「下载中」：点完补一条安装进度事件，
      // 否则这张图与 java-download 一模一样
      { eval: emit("java-install-status", [{ id: javaAdoptiumFirst.uuid, name: javaAdoptiumFirst.name, stage: "download", progress: 0.42, error: null }]), after: 500 },
      { assert: "window.__SHOT__.callsOf('java_download_start').length > 0", label: "Java 下载命令已发出" },
    ],
  },
  {
    id: "download-pause",
    kind: "download",
    label: "mml-download",
    ready: ".download-body",
    commands: base({
      download_get_status: downloadStatus,
      download_pause_all: null,
      window_get_gui_config: { windowMode: "Single" },
    }),
    actions: [{ eval: click(".ov-actions button"), after: 800 }],
  },

  /* ---------------- 补状态 ---------------- */
  {
    id: "java-download-empty",
    kind: "java_download",
    label: "mml-java_download",
    commands: base({ java_download_get_list: [] }),
  },
  {
    id: "download-failed",
    kind: "download",
    label: "mml-download",
    commands: base({
      download_get_status: {
        tasks: [
          { id: 1, total: 3, completed: 1, failed: 2, allBytes: 73400320, nowBytes: 20971520, elapsedMs: 12000, paused: false },
          { id: 2, total: 5, completed: 2, failed: 0, allBytes: 52428800, nowBytes: 20971520, elapsedMs: 8000, paused: false },
        ],
        threads: [
          { thread: 1, name: "sodium-0.6.5.jar", state: "下载中", progress: 40, nowBytes: 1048576, allBytes: 2097152, speed: 0 },
        ],
        speed: 0,
        paused: false,
      },
    }),
  },
  {
    id: "add-resource-loaded",
    kind: "add_resource",
    label: "mml-add_resource",
    commands: base({ add_resource_list: { items: modpackItems.slice(0, 6), count: 6 } }),
    actions: [
      { eval: setInput(".search-input, .search-box .sb-input", "优化"), after: 200 },
      { eval: click(".search-btn"), after: 700 },
    ],
  },
  {
    id: "add-resource-loading",
    kind: "add_resource",
    label: "mml-add_resource",
    commands: base({ add_resource_list: { __delay: 4000, value: { items: resourceItems, count: resourceItems.length } } }),
    actions: [{ assert: "!!document.querySelector('.sk-row')", label: "骨架屏已显示" }],
  },
  {
    id: "add-resource-error",
    kind: "add_resource",
    label: "mml-add_resource",
    commands: base({ add_resource_list: { __error: "modpack.sourceFail" } }),
    actions: [{ assert: "!!document.querySelector('.load-error')", label: "错误以红字显示" }],
  },
  {
    id: "add-resource-detail",
    kind: "add_resource",
    label: "mml-add_resource",
    commands: base({
      add_resource_list: { items: resourceItems, count: resourceItems.length },
      add_resource_detail: resourceDetail,
      add_resource_file: resourceFiles,
    }),
    actions: [
      { eval: click(".res-list .pack-main"), after: 900 },
      { assert: "!!document.querySelector('.detail-head')", label: "详情页已打开" },
      { assert: "(() => { const e = document.querySelector('.sel-file-version'); if (!e) return false; const c = getComputedStyle(e); return c.paddingRight === '28px' && c.fontSize === '12.5px' && Math.abs(e.getBoundingClientRect().height - 32) < 1; })()", label: "版本筛选下拉与标准下拉一致" },
    ],
  },
  {
    id: "add-resource-downloading",
    kind: "add_resource",
    label: "mml-add_resource",
    commands: base({
      add_resource_list: { items: resourceItems, count: resourceItems.length },
      add_resource_status: resourceStatusRunning,
    }),
    actions: [{ assert: "!!document.querySelector('.pack-badge.busy')", label: "卡片显示下载中" }],
  },
  {
    id: "add-resource-save",
    kind: "add_resource",
    label: "mml-add_resource",
    commands: base({
      add_resource_list: { items: resourceItems, count: resourceItems.length },
      add_resource_saves: saves,
    }),
    actions: [
      { eval: clickText("存档", ".res-filters"), after: 700 },
      { assert: "!!document.querySelector('.res-source-lock')", label: "存档类型已选中" },
    ],
  },
  {
    id: "add-resource-save-pick",
    kind: "add_resource",
    label: "mml-add_resource",
    query: "uuid=inst-1",
    commands: base({
      add_resource_list: { items: resourceItems, count: resourceItems.length },
      add_resource_detail: resourceDetail,
      add_resource_file: resourceFiles,
      add_resource_saves: saves,
    }),
    actions: [
      { eval: clickText("数据包", ".res-filters"), after: 500 },
      { eval: click(".res-list .pack-main"), after: 800 },
      { eval: click(".detail-download"), after: 800 },
      { assert: "!!document.querySelector('.save-list .save-row')", label: "存档选择弹窗已打开" },
    ],
  },
  {
    id: "add-resource-instance-pick",
    kind: "add_resource",
    label: "mml-add_resource",
    commands: base({
      add_resource_list: { items: resourceItems, count: resourceItems.length },
      add_resource_detail: resourceDetail,
      add_resource_file: resourceFiles,
    }),
    actions: [
      { eval: click(".res-list .pack-main"), after: 800 },
      { eval: click(".detail-download"), after: 800 },
      { assert: "!!document.querySelector('.modal-actions')", label: "实例选择弹窗已打开" },
    ],
  },
  {
    id: "add-resource-deps",
    kind: "add_resource",
    label: "mml-add_resource",
    query: "uuid=inst-1",
    commands: base({
      add_resource_list: { items: resourceItems, count: resourceItems.length },
      add_resource_detail: resourceDetail,
      add_resource_file: resourceFiles,
      add_resource_dependencies: resourceDeps,
    }),
    actions: [
      { eval: click(".res-list .pack-main"), after: 800 },
      { eval: click(".detail-download"), after: 900 },
      { assert: "!!document.querySelector('.dep-row')", label: "前置弹窗已打开" },
      { assert: "(() => { const s = document.querySelector('.dep-select'); const l = document.querySelector('.dep-files-label'); if (!s || !l) return false; const a = s.getBoundingClientRect(); const b = l.getBoundingClientRect(); return Math.abs((a.top + a.bottom) / 2 - (b.top + b.bottom) / 2) < 1 && Math.abs(a.height - 32) < 1; })()", label: "版本下拉与标签垂直居中且高度 32" },
    ],
  },
  {
    id: "add-resource-deps-skip",
    kind: "add_resource",
    label: "mml-add_resource",
    query: "uuid=inst-1",
    commands: base({
      add_resource_list: { items: resourceItems, count: resourceItems.length },
      add_resource_detail: resourceDetail,
      add_resource_file: resourceFiles,
      add_resource_dependencies: resourceDeps,
    }),
    actions: [
      { eval: click(".res-list .pack-main"), after: 800 },
      { eval: click(".detail-download"), after: 900 },
      { eval: clickText("不下载前置", ".modal"), after: 800 },
      { assert: "document.querySelectorAll('.modal').length >= 2", label: "跳过确认框叠在前置弹窗上" },
    ],
  },
  {
    id: "stats-empty",
    kind: "stats",
    label: "mml-stats",
    commands: base({
      stats_get_data: { launchCount: 0, launchDoneCount: 0, launchErrorCount: 0, totalSeconds: 0, instances: [] },
      stats_get_playtime: { days: [], totalSeconds: 0, activeDays: 0, byInstance: [] },
    }),
  },
  {
    id: "log-empty",
    kind: "log",
    label: "mml-log",
    commands: base({ log_get_runtime: [] }),
  },

  /* ---------------- 补漏：整窗与面板（扫描窗口代码后补齐） ---------------- */
  {
    id: "downloaded-resources",
    kind: "downloaded_resources",
    label: "mml-downloaded_resources",
    commands: base({
      settings_list_link_resources: {
        total: 6,
        totalSize: 41_943_040,
        page: 1,
        pages: 1,
        pageSize: 20,
        items: [
          { kind: "mod", pid: "238222", fid: "5821001", project: "Applied Energistics 2", name: "appliedenergistics2-15.2.1.jar", file: "E:\\M2L\\cache\\mods\\238222\\5821001.jar", hash: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678", size: 18_432_000, exists: true },
          { kind: "mod", pid: "238222", fid: "5822001", project: "Applied Energistics 2", name: "appliedenergistics2-15.3.0.jar", file: "E:\\M2L\\cache\\mods\\238222\\5822001.jar", hash: "b2c3d4e5f60718293a4b5c6d7e8f901234567800", size: 18_874_368, exists: true },
          { kind: "mod", pid: "create", fid: "f-1", project: "Create", name: "create-6.0.4.jar", file: "E:\\M2L\\cache\\mods\\create\\f-1.jar", hash: "c3d4e5f60718293a4b5c6d7e8f90123456789012", size: 1_572_864, exists: false },
          { kind: "pack", pid: "better-mc", fid: "bmc-200", project: "Better MC", name: "Better MC [FORGE] 1.20.1.zip", file: "E:\\M2L\\cache\\packs\\better-mc\\bmc-200.zip", hash: "d4e5f60718293a4b5c6d7e8f9012345678901234", size: 3_145_728, exists: true },
          { kind: "mod", pid: "sodium", fid: "sodium-1", project: "Sodium", name: "sodium-fabric-0.6.5.jar", file: "E:\\M2L\\cache\\mods\\sodium\\sodium-1.jar", hash: "e5f60718293a4b5c6d7e8f901234567890123456", size: 921_600, exists: true },
          { kind: "mod", pid: "sodium", fid: "sodium-2", project: "Sodium", name: "sodium-fabric-0.6.3.jar", file: "E:\\M2L\\cache\\mods\\sodium\\sodium-2.jar", hash: "f60718293a4b5c6d7e8f90123456789012345678", size: 917_504, exists: true },
        ],
      },
      settings_open_link_resource: null,
      settings_tidy_link_resources: { total: 0, filled: 0, failed: 0 },
    }),
  },
  {
    id: "downloaded-resources-empty",
    kind: "downloaded_resources",
    label: "mml-downloaded_resources",
    commands: base({
      settings_list_link_resources: { total: 0, totalSize: 0, page: 1, pages: 1, pageSize: 20, items: [] },
    }),
  },
  {
    id: "downloaded-resources-no-match",
    kind: "downloaded_resources",
    label: "mml-downloaded_resources",
    commands: base({
      settings_list_link_resources: { total: 0, totalSize: 0, page: 1, pages: 1, pageSize: 20, items: [] },
    }),
    actions: [{ eval: setInput(".res-head-search input", "zzzz"), after: 700 }],
  },
  {
    id: "downloaded-resources-tidy",
    kind: "downloaded_resources",
    label: "mml-downloaded_resources",
    commands: base({
      settings_list_link_resources: {
        total: 2,
        totalSize: 19_353_600,
        page: 1,
        pages: 1,
        pageSize: 20,
        items: [
          { kind: "mod", pid: "238222", fid: "5821001", project: "Applied Energistics 2", name: "appliedenergistics2-15.2.1.jar", file: "E:\\M2L\\cache\\mods\\238222\\5821001.jar", hash: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678", size: 18_432_000, exists: true },
          { kind: "mod", pid: "create", fid: "f-1", project: "", name: "create-6.0.4.jar", file: "E:\\M2L\\cache\\mods\\create\\f-1.jar", hash: "c3d4e5f60718293a4b5c6d7e8f90123456789012", size: 921_600, exists: true },
        ],
      },
      settings_tidy_link_resources: { __delay: 6000, value: { total: 12, filled: 9, failed: 3 } },
    }),
    actions: [
      { eval: click('[aria-label="整理缺失的项目名"]'), after: 300 },
      { eval: "window.__SHOT__.emit('link-resource-tidy-progress', { done: 5, total: 12 })", after: 400 },
    ],
  },
  {
    id: "lobby-mapping",
    kind: "lobby",
    label: "mml-lobby",
    commands: base({
      lobby_mapping_list: {
        available: true,
        rooms: [
          { id: "room-1", name: "生存服 · 周末开放", players: 4 },
          { id: "room-2", name: "创造建筑服", players: 1 },
          { id: "room-3", name: "暮色森林整合包", players: 7 },
        ],
      },
      lobby_mapping_action: null,
    }),
    actions: [{ eval: clickText("映射大厅"), after: 700 }],
  },
  {
    id: "config-find-chunk",
    kind: "config",
    label: "mml-config-inst-1",
    // 查找实体 / 方块的入口只在"从某个存档打开"时出现，所以带上 saveDir
    query: "uuid=inst-1&save=世界一",
    commands: base(),
    actions: [
      { eval: clickText("region", ".cfg-tree"), after: 300 },
      { eval: clickText("r.0.0.mca", ".cfg-tree"), after: 600 },
      { eval: clickText("查找实体 / 方块", ".cfg-list-head"), after: 700 },
    ],
  },
  {
    id: "settings-gamepad-key",
    kind: "settings",
    label: "mml-settings",
    commands: base({
      gamepad_list: [{ id: 1, name: "Xbox 控制器", layout: "xbox" }],
      gamepad_state: {
        id: 1,
        name: "Xbox 控制器",
        buttons: [{ button: "south", value: 1 }, { button: "leftTrigger", value: 0.7 }],
        axes: [{ axis: "leftStickX", value: 0.4 }, { axis: "leftStickY", value: -0.2 }],
        extras: [],
      },
    }),
    actions: [
      { eval: clickTab("手柄"), after: 600 },
      { eval: click(".gp-row-button .pk-chip"), after: 700 },
    ],
  },
  {
    id: "settings-gamepad-action",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [
      { eval: clickTab("手柄"), after: 600 },
      { eval: click(".gp-row-button .ap-chip"), after: 700 },
    ],
  },

  /* ---------------- 补漏：主窗口与启动相关 ---------------- */
  {
    id: "main-account-menu",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: click(".account-btn"), after: 400 }],
  },
  {
    id: "main-gamepad-popup",
    kind: "main",
    label: "mml-main",
    commands: base({
      gamepad_list: [{ id: 1, name: "Xbox 控制器", layout: "xbox" }],
      gamepad_state: { id: 1, name: "Xbox 控制器", buttons: [], axes: [], extras: [] },
    }, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: click('[aria-label="手柄"]'), after: 500 }],
  },
  {
    id: "main-download-indicator",
    kind: "main",
    label: "mml-main",
    commands: base({ download_get_status: downloadStatus }, { viewMode: "list", startupPage: "List" }),
  },
  {
    id: "main-upgrade-overlay",
    kind: "main",
    label: "mml-main",
    commands: base({
      window_upgrade_status: { running: true, done: false, cancelled: false, now: 42, total: 100 },
    }, { viewMode: "list", startupPage: "List" }),
    actions: [{ wait: 600 }],
  },
  {
    id: "main-debugger",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "list", startupPage: "List" }),
    actions: [
      { eval: click(".launch-drop-toggle"), after: 350 },
      { eval: clickText("调试启动", ".row-ctx-menu"), after: 600 },
    ],
  },
  {
    id: "main-icon-pick",
    kind: "main",
    label: "mml-main",
    openPath: "E:\\M2L\\image\\icon.png",
    commands: base({
      block_read_icon_source: { src: svgImage("#4f8cff", "图标"), width: 512, height: 512 },
      block_set_icon_area: true,
    }, { viewMode: "list", startupPage: "List" }),
    actions: [
      { eval: click('.icon-edit[aria-label="选择图片"]'), after: 700 },
    ],
  },
  {
    id: "main-block-icon-clear",
    kind: "main",
    label: "mml-main",
    commands: base({ main_get_instances: blockIconInstances, block_status: blockRendered }, { viewMode: "list", startupPage: "List" }),
    actions: [
      { eval: "(() => { const overlay = document.querySelector('.icon-edit-overlay'); const button = overlay?.querySelector('button[aria-label=\"移除方块图标\"]'); if (!overlay || !button) return false; overlay.style.opacity = '1'; overlay.style.pointerEvents = 'auto'; const rect = button.getBoundingClientRect(); button.dispatchEvent(new MouseEvent('mouseenter', { clientX: rect.left + rect.width / 2, clientY: rect.top + rect.height / 2 })); return true; })()", after: 900 },
      {
        assert: "document.querySelectorAll('.icon-edit').length === 3 && !!document.querySelector('.icon-edit[aria-label=\"移除方块图标\"]') && document.querySelector('.app-tip.show')?.textContent === '移除方块图标'",
        label: "方块图标移除入口与悬停提示可见",
      },
    ],
  },
  {
    id: "main-block-icon-clear-menu",
    kind: "main",
    label: "mml-main",
    commands: base({ main_get_instances: blockIconInstances, block_status: blockRendered }, { viewMode: "group", startupPage: "List" }),
    actions: [
      { eval: "(() => { const row = document.querySelector('.inst-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 300, clientY: 300, button: 2 })); return true; })()", after: 400 },
      {
        assert: "[...document.querySelectorAll('.row-ctx-menu-item')].some((item) => item.textContent.trim() === '移除方块图标')",
        label: "实例右键菜单出现移除方块图标",
      },
    ],
  },
  {
    id: "main-modpack-update",
    kind: "main",
    label: "mml-main",
    commands: base({
      resource_modpack_check: {
        hasUpdate: true,
        source: "curseforge",
        projectId: "better-mc",
        fileId: "bmc-200",
        newFileId: "bmc-201",
        newVersion: "15.1.0",
        newFile: "Better MC [FORGE] 1.20.1 v15.1.0.zip",
        date: "2026-10-28",
        instanceName: "Better MC",
        addedFiles: 3,
        removedFiles: 1,
        changedFiles: 12,
        mods: [],
      },
    }, { viewMode: "list", startupPage: "List" }),
    actions: [
      { eval: clickText("实例设置"), after: 1000 },
    ],
  },

  /* ---------------- 补漏：启动前后的确认弹窗 ---------------- */
  // 启动前检查：加载器是原版却带着模组
  {
    id: "main-launch-check",
    kind: "main",
    label: "mml-main",
    commands: base({
      main_check_launch: { mods: 42, loaderNormal: true, maxMemory: 4096, memoryLow: false, checkLoader: true, checkMemory: true },
      main_launch_game: null,
    }, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: click(".launch-main-btn"), after: 1200 }],
  },
  // 启动前检查：模组多而最大内存偏低
  {
    id: "main-launch-check-memory",
    kind: "main",
    label: "mml-main",
    commands: base({
      main_check_launch: { mods: 186, loaderNormal: false, maxMemory: 2048, memoryLow: true, checkLoader: true, checkMemory: true },
      main_launch_game: null,
    }, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: click(".launch-main-btn"), after: 1200 }],
  },
  // 游戏内手柄开着但实例没启用 ColorASM
  {
    id: "main-gamepad-asm",
    kind: "main",
    label: "mml-main",
    commands: base({ main_gamepad_needs_asm: true, main_launch_game: null }, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: click(".launch-main-btn"), after: 1200 }],
  },
  // 配了启动前命令，启动前问一次
  {
    id: "main-launch-command",
    kind: "main",
    label: "mml-main",
    commands: base({
      main_launch_commands: { pre: "python.exe E:\\M2L\\update\\updater.py", post: null },
      main_launch_game: null,
    }, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: click(".launch-main-btn"), after: 1200 }],
  },
  // 实例配了"启动后自动进入存档"
  {
    id: "main-autosave",
    kind: "main",
    label: "mml-main",
    commands: base({
      main_auto_save_target: { dir: "世界一", levelName: "新的世界" },
      main_launch_game: null,
    }, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: click(".launch-main-btn"), after: 1200 }],
  },
  // 账户被别的实例占用
  {
    id: "main-account-lock",
    kind: "main",
    label: "mml-main",
    commands: base({ main_launch_game: { __error: "err.accountInUse" } }, { viewMode: "list", startupPage: "List" }),
    actions: [{ eval: click(".launch-main-btn"), after: 1400 }],
  },
  // 正在同步服务器包时点取消：问跳过更新还是结束启动
  {
    id: "main-launch-cancel",
    kind: "main",
    label: "mml-main",
    commands: base({ main_launch_game: { __delay: 9000, value: null } }, { viewMode: "list", startupPage: "List" }),
    actions: [
      { eval: click(".launch-main-btn"), after: 600 },
      { eval: emit("launch-state", { uuid: "inst-1", state: "downloadserverpack", progress: 37 }), after: 500 },
      { eval: click(".launch-main-btn"), after: 900 },
    ],
  },
  // 在线服务器包有新版本：更新后启动 / 直接启动 / 取消
  {
    id: "main-server-pack-update",
    kind: "main",
    label: "mml-main",
    commands: base({
      main_get_instances: instances.map((i) => (i.uuid === "inst-5" ? { ...i, modpackType: "serverpack" } : i)),
      main_check_launch: null,
      main_gamepad_needs_asm: false,
      main_launch_commands: null,
      main_auto_save_target: null,
      resource_modpack_check: {
        hasUpdate: true,
        source: "curseforge",
        projectId: "better-mc",
        fileId: "bmc-200",
        newFileId: "bmc-201",
        newVersion: "15.1.0",
        newFile: "Better MC [FORGE] 1.20.1 v15.1.0.zip",
        date: "2026-10-28",
        instanceName: "整合包 · Better MC",
        addedFiles: 3,
        removedFiles: 1,
        changedFiles: 12,
        mods: [],
      },
      main_launch_game: null,
    }, { viewMode: "list", startupPage: "List", selectedInstance: "inst-5" }),
    actions: [{ eval: click(".launch-main-btn"), after: 1500 }],
  },
  // 选了"更新"之后再挑这次同步哪几个可选模组
  {
    id: "main-server-pack-mods",
    kind: "main",
    label: "mml-main",
    commands: base({
      main_get_instances: instances.map((i) => (i.uuid === "inst-5" ? { ...i, modpackType: "serverpack" } : i)),
      main_check_launch: null,
      main_gamepad_needs_asm: false,
      main_launch_commands: null,
      main_auto_save_target: null,
      resource_modpack_check: {
        hasUpdate: true,
        source: "curseforge",
        projectId: "better-mc",
        fileId: "bmc-200",
        newFileId: "bmc-201",
        newVersion: "15.1.0",
        newFile: "Better MC [FORGE] 1.20.1 v15.1.0.zip",
        date: "2026-10-28",
        instanceName: "整合包 · Better MC",
        addedFiles: 3,
        removedFiles: 1,
        changedFiles: 12,
        mods: [
          { path: "mods/jei-19.21.0.jar", name: "Just Enough Items", text: "新增", added: true, enabled: true },
          { path: "mods/sodium-0.6.5.jar", name: "Sodium", text: "更新", added: false, enabled: true },
        ],
      },
      main_launch_game: null,
    }, { viewMode: "list", startupPage: "List", selectedInstance: "inst-5" }),
    actions: [
      { eval: click(".launch-main-btn"), after: 1500 },
      { eval: clickText("更新", ".modal"), after: 900 },
    ],
  },

  /* ---------------- 补漏：资源管理 / 方块窗口的弹窗 ---------------- */
  {
    id: "resource-rename",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    // 重命名只在存档 / 资源包 / 数据包 / 结构文件里有，这里用存档
    commands: withView("saves"),
    actions: [
      { eval: "(() => { const row = document.querySelector('.item-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 450 },
      { eval: clickText("重命名", ".row-ctx-menu"), after: 500 },
    ],
  },
  {
    id: "resource-delete-confirm",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods"),
    actions: [
      { eval: "(() => { const row = document.querySelector('.mod-rows > *'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 450 },
      { eval: clickText("删除", ".row-ctx-menu"), after: 600 },
    ],
  },
  {
    id: "resource-mod-replace",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods", {
      // 68 条 = 两页；当前页同时有下载中 / 已使用 / 已下载三种状态，看角标配色与左下角翻页
      add_resource_file: {
        list: [
          { name: "appliedenergistics2-15.3.0.jar", download: 2845173, size: 18874368, time: "2026-10-22T10:00:00Z", isDownload: false, downloadNow: false, isDownloaded: true, source: { fileType: "mod", source: "curseforge", pid: "238222", fid: "5822001" } },
          { name: "appliedenergistics2-15.2.1.jar", download: 1902441, size: 18432000, time: "2026-09-30T08:30:00Z", isDownload: true, downloadNow: false, isDownloaded: true, source: { fileType: "mod", source: "curseforge", pid: "238222", fid: "5821001" } },
          { name: "appliedenergistics2-15.2.0.jar", download: 1208404, size: 18407424, time: "2026-09-12T08:30:00Z", isDownload: false, downloadNow: true, isDownloaded: false, source: { fileType: "mod", source: "curseforge", pid: "238222", fid: "5820881" } },
          { name: "appliedenergistics2-15.1.9.jar", download: 982311, size: 18374656, time: "2026-08-28T08:30:00Z", isDownload: false, downloadNow: false, isDownloaded: false, source: { fileType: "mod", source: "curseforge", pid: "238222", fid: "5819902" } },
        ],
        count: 68,
        name: "Applied Energistics 2",
        maxPage: 1,
      },
    }),
    actions: [
      { eval: "(() => { const row = document.querySelector('.mod-rows > *'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 450 },
      { eval: clickText("替换版本", ".row-ctx-menu"), after: 900 },
    ],
  },
  {
    id: "block-set-icon",
    kind: "block",
    label: "mml-block",
    commands: base({ block_list: blockItems, block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null } }),
    actions: [
      { eval: "(() => { const el = document.querySelector('.block-cell'); if (!el) return false; el.click(); return true; })()", after: 700 },
      { eval: clickText("设为实例图标", ".block-detail-modal, .modal"), after: 700 },
    ],
  },

  // 模组改写目标（mixin / ASM）：列表里展开父模组后按类与方法逐行列出
  {
    id: "resource-mod-targets",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods", {
      resource_list_mods: mods.map((m) =>
        m.uuid === "mod-1"
          ? {
            ...m,
            coremod: true,
            mixins: [
              { config: "sodium-neoforge.mixins.json", mixin: "net.caffeinemc.mods.sodium.mixin.platform.neoforge.LevelSliceMixin", target: "net.minecraft.world.level.Level", method: "getChunk", kind: "inject" },
              { config: "sodium-neoforge.mixins.json", mixin: "net.caffeinemc.mods.sodium.mixin.features.render.model.block.ModelBlockRendererMixin", target: "net.minecraft.client.renderer.block.ModelBlockRenderer", method: "renderModel", kind: "redirect" },
              { config: "sodium-neoforge.mixins.json", mixin: "net.caffeinemc.mods.sodium.mixin.platform.neoforge.ChunkRenderTypeSetAccessor", target: "net.minecraft.client.renderer.chunk.ChunkRenderDispatcher", method: "", kind: "accessor" },
            ],
            asm: [],
          }
          : m,
      ),
    }),
    actions: [
      {
        eval: "(() => { const row = [...document.querySelectorAll('.mod-rows > *')].find((el) => el.textContent.includes('Sodium')); if (!row) return false; const caret = row.querySelector('.mod-tree-caret'); if (!caret) return false; caret.click(); return true; })()",
        after: 700,
      },
    ],
  },

  // 拖入文件与现有文件重名：问覆盖 / 跳过 / 重命名
  {
    id: "resource-drop-conflict",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("mods", {
      resource_scan_mods: [
        {
          key: "0:sodium-0.6.5.jar",
          file: "sodium-0.6.5.jar",
          origin: "sodium-0.6.5.jar",
          size: 1234567,
          name: "Sodium",
          modId: "sodium",
          version: "0.6.5",
          author: "CaffeineMC",
          loaders: ["fabric"],
          disabled: false,
          broken: false,
          conflict: true,
        },
      ],
      resource_import_mods: { conflicts: ["sodium-0.6.5.jar"], imported: [], skipped: [] },
    }),
    actions: [
      {
        eval: "(() => { const dt = new DataTransfer(); dt.items.add(new File(['x'], 'sodium-0.6.5.jar', { type: 'application/java-archive' })); const target = document.querySelector('.mod-rows') || document.body; for (const type of ['dragenter', 'dragover']) { target.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: dt })); } target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt })); window.__SHOT__.emit('file-drop', { paths: ['E:\\M2L\\cache\\mods\\sodium-0.6.5.jar'] }); return true; })()",
        after: 900,
      },
      // 选择弹窗里确认导入，预检命中同名后进入冲突弹窗
      { eval: clickText("导入 1 个", ".modal-actions"), after: 700 },
    ],
  },

  // 标题栏四类任务指示器：整合包 / 下载 / 资源 / Java 同时有任务
  {
    id: "main-task-indicators",
    kind: "main",
    label: "mml-main",
    commands: base({
      download_get_status: downloadStatus,
      add_modpack_status: modpackStatus,
      add_resource_status: { windowOpen: false, tasks: [{ name: "Sodium", total: 12, done: 5, failed: 0, state: "run" }] },
      java_download_status: [{ name: "Java 21", total: 100, done: 40, failed: 0, state: "run" }],
    }, { viewMode: "list", startupPage: "List" }),
  },

  /* ---------------- 补漏：弹窗逐个补齐（第一批） ---------------- */
  // 关闭正在运行的游戏
  {
    id: "main-stop-modal",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "list", startupPage: "List" }),
    actions: [
      { eval: emit("launch-state", { uuid: "inst-1", state: "end", progress: null }), after: 700 },
      { eval: click(".launch-main-btn"), after: 700 },
    ],
  },
  // 关窗确认（有任务 / 运行中时退出）
  {
    id: "main-close-ask",
    kind: "main",
    label: "mml-main",
    commands: base({}, { viewMode: "list", startupPage: "List" }),
    actions: [
      // 关闭被下载任务拦住时后端发 close-blocked，带被拦下的窗口标签
      { eval: "window.__SHOT__.emit('close-blocked', 'mml-main')", after: 700 },
    ],
  },
  // 账户登录失败
  {
    id: "account-login-error",
    kind: "account",
    label: "mml-account",
    // 失败文案走 tErr：要给出后端会返回的真实错误（i18n 键或已本地化的文本），
    // 编一个不存在的键会原样显示成 "account.loginFail"
    commands: base({ account_add_account: { __error: "账户操作失败：用户名或密码错误" } }),
    actions: [
      { eval: click(".frame-head .ui-btn.v-primary"), after: 400 },
      // 离线账户：名字必填，密码可空
      { eval: selectValue(".modal select", "offline"), after: 300 },
      { eval: setInput(".modal input", "Steve"), after: 250 },
      { eval: clickText("添加", ".modal"), after: 900 },
    ],
  },
  // 收藏：移动到分组
  {
    id: "collect-add-to-group-modal",
    kind: "collect",
    label: "mml-collect",
    commands: base({ collect_get_data: collectWithData }),
    actions: [
      { eval: "(() => { const card = document.querySelector('.collect-card'); if (!card) return false; card.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 420, clientY: 320, button: 2 })); return true; })()", after: 500 },
      { eval: clickText("移动到分组", ".row-ctx-menu"), after: 700 },
    ],
  },
  // 日志上传完成（生成公开链接）
  {
    id: "log-upload-done",
    kind: "log",
    label: "mml-log-inst-1",
    query: "uuid=inst-1",
    commands: base({ log_upload: "https://mclo.gs/AbCdEfG" }),
    actions: [
      { eval: click('[aria-label="上传日志"]'), after: 500 },
      { eval: clickText("上传", ".modal"), after: 900 },
    ],
  },
  // 手柄：恢复默认键位
  {
    id: "settings-gamepad-reset",
    kind: "settings",
    label: "mml-settings",
    commands: base(),
    actions: [
      { eval: clickTab("手柄"), after: 600 },
      { eval: click('[aria-label="恢复默认"]'), after: 600 },
    ],
  },
  // 手柄：删除配置
  {
    id: "settings-gamepad-delete",
    kind: "settings",
    label: "mml-settings",
    commands: base({ gamepad_get_profiles: [{ name: "默认配置", active: true, error: null }, { name: "备用", active: false, error: null }] }),
    actions: [
      { eval: clickTab("手柄"), after: 600 },
      { eval: click('[aria-label="删除配置"]'), after: 600 },
    ],
  },
  // 存档：编辑存档信息
  {
    id: "resource-save-edit",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("saves"),
    actions: [
      { eval: "(() => { const row = document.querySelector('.item-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 450 },
      { eval: clickText("编辑存档", ".row-ctx-menu"), after: 700 },
    ],
  },

  /* ---------------- 补漏：弹窗逐个补齐（第二批） ---------------- */
  // 服务器包导出：实例 / 登录方式没锁住时先问一句
  {
    id: "export-lock-warn",
    kind: "server_pack",
    label: "mml-server_pack",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      // 等 info 与选项渲染出来，切到实例页选一个（默认没选），再点标题栏导出
      { wait: 1200 },
      { eval: clickTab("实例"), after: 500 },
      { eval: click(".instance-row input"), after: 400 },
      { eval: click(".export-head-btn"), after: 800 },
    ],
  },
  // 导出中关窗：问是否取消导出
  {
    id: "export-close-confirm",
    kind: "server_pack",
    label: "mml-server_pack",
    query: "uuid=inst-1",
    commands: base(),
    actions: [
      { eval: clickTab("实例"), after: 500 },
      { eval: click(".instance-row input"), after: 300 },
      { eval: emit("export-progress", { state: "running", now: 42, total: 100, text: "正在写入服务端文件", error: null, file: "" }), after: 500 },
      { eval: "window.__SHOT__.emit('close-blocked', 'mml-server_pack')", after: 600 },
    ],
  },
  // 结构文件详情
  {
    id: "resource-schematic-detail",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("schematics", { resource_schematic_detail: { name: "小屋", size: 12, blocks: [{ id: "minecraft:stone", count: 120 }], entities: [], tileEntities: [] } }),
    actions: [
      { eval: "(() => { const row = document.querySelector('.item-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 450 },
      { eval: clickText("查看详情", ".row-ctx-menu"), after: 800 },
    ],
  },
  // 存档：从备份还原
  {
    id: "resource-save-restore",
    kind: "resource",
    label: "mml-resource-inst-1",
    query: "uuid=inst-1",
    commands: withView("saves", {
      resource_list_save_backups: [
        { file: "2026-10-25_19-00-00.zip", time: "2026-10-25T19:00:00Z", size: 10485760 },
        { file: "2026-10-24_19-00-00.zip", time: "2026-10-24T19:00:00Z", size: 10420224 },
      ],
    }),
    actions: [
      { eval: "(() => { const row = document.querySelector('.item-row'); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 620, clientY: 320, button: 2 })); return true; })()", after: 450 },
      { eval: clickText("还原", ".row-ctx-menu"), after: 800 },
    ],
  },
  // 手柄：切换配置时丢掉未保存的改动
  {
    id: "settings-client-unlock",
    kind: "settings",
    label: "mml-settings",
    commands: base({
      window_get_gui_config: {
        ...baseConfig,
        client: { ...baseConfig.client, lockClient: true, lockInstance: "", loginLockOn: false },
      },
    }),
    actions: [
      { eval: clickTab("实验性功能"), after: 600 },
      { eval: clickText("解锁客户端设置", ".settings-layout"), after: 700 },
    ],
  },
];

/* ---------------- 实例云同步（补齐窗口） ---------------- */

/** 云同步窗口的公共包装：实例列表与分组沿用 base()，云命令用 data.mjs 的已连接状态 */
const cloudBase = (extra = {}) => base(cloudCommands(extra));

scenarios.push(
  // 没添加服务器
  { id: "cloud-no-server", kind: "cloud", label: "mml-cloud", commands: cloudBase({ settings_cloud_servers: [] }) },
  // 有服务器但没有实例
  { id: "cloud-no-instance", kind: "cloud", label: "mml-cloud", commands: cloudBase({ main_get_instances: [] }) },
  // 连上了但云端还没建实例：创建 / 绑定
  {
    id: "cloud-create",
    kind: "cloud",
    label: "mml-cloud",
    commands: cloudBase({
      resource_cloud_bound_server: null,
      resource_cloud_get_config: { ...cloudConfig, remoteUuid: "" },
      resource_cloud_status: { ...cloudStatus, enabled: false, instance: { exists: false, time: "", size: 0, files: 0 }, worlds: [] },
    }),
  },
  // 已启用：实例页签
  { id: "cloud-instance", kind: "cloud", label: "mml-cloud", commands: cloudBase() },
  // 存档页签：本地 / 云端两列
  {
    id: "cloud-worlds",
    kind: "cloud",
    label: "mml-cloud",
    commands: cloudBase(),
    actions: [{ eval: clickText("存档"), after: 800 }],
  },
  // 模组页签：云端配置清单
  {
    id: "cloud-mods",
    kind: "cloud",
    label: "mml-cloud",
    commands: cloudBase(),
    actions: [{ eval: clickText("模组"), after: 900 }],
  },
  // 还没查完状态：连接中
  {
    id: "cloud-loading",
    kind: "cloud",
    label: "mml-cloud",
    commands: cloudBase({ resource_cloud_status: { __delay: 6000 } }),
  },
);

/* ---------------- OpenList / OneDrive 文件源（补齐窗口） ---------------- */

const openlistBase = (extra = {}) => base(openlistCommands(extra));

scenarios.push(
  // 一个来源都没加
  {
    id: "openlist-no-server",
    kind: "openlist",
    label: "mml-openlist",
    commands: openlistBase({ settings_openlist_servers: [], settings_onedrive_accounts: [] }),
  },
  // /mml 目录浏览
  { id: "openlist-browse", kind: "openlist", label: "mml-openlist", commands: openlistBase() },
  // 行右键菜单：文件有下载，可写目录另有重命名 / 删除
  {
    id: "openlist-menu",
    kind: "openlist",
    label: "mml-openlist",
    commands: openlistBase(),
    actions: [
      { wait: 600 },
      { eval: "(() => { const row = [...document.querySelectorAll('.openlist-row')].find((el) => el.textContent.includes('instance.json')); if (!row) return false; row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 480, clientY: 300, button: 2 })); return true; })()", after: 500 },
    ],
  },
  // 新建文件夹弹窗
  {
    id: "openlist-mkdir",
    kind: "openlist",
    label: "mml-openlist",
    commands: openlistBase(),
    actions: [
      { wait: 600 },
      { eval: click('[aria-label="新建文件夹"]'), after: 500 },
    ],
  },
  // 读取中：骨架行
  { id: "openlist-loading", kind: "openlist", label: "mml-openlist", commands: openlistBase({ openlist_list: { __delay: 6000 } }) },
  // 空目录
  { id: "openlist-empty", kind: "openlist", label: "mml-openlist", commands: openlistBase({ openlist_list: { write: true, nodes: [] } }) },
  // 读目录失败：错误弹窗
  { id: "openlist-error", kind: "openlist", label: "mml-openlist", commands: openlistBase({ openlist_list: { __error: "err.openlistSettings" } }) },
  // OneDrive 来源：切到账户那条，走 onedrive_* 命令
  {
    id: "openlist-onedrive",
    kind: "openlist",
    label: "mml-openlist",
    commands: openlistBase({
      settings_onedrive_accounts: [{ id: "od-1", name: "个人网盘", email: "steve@outlook.com" }],
      onedrive_list: { write: true, nodes: openlistNodes },
    }),
    actions: [{ eval: selectValue(".head-select", "od:od-1"), after: 900 }],
  },
  // 下载中：进度弹窗（点压缩包，再补一条进度事件）
  {
    id: "openlist-download",
    kind: "openlist",
    label: "mml-openlist",
    commands: openlistBase({ openlist_download: { __delay: 6000 } }),
    actions: [
      { eval: "(() => { const rows = [...document.querySelectorAll('.openlist-row')]; const row = rows.find((r) => (r.textContent || '').includes('.zip')); if (!row) return false; row.click(); return true; })()", after: 600 },
      { eval: emit("file-source-progress", { received: 184549376, total: 612368384 }), after: 500 },
    ],
  },
);

/* ---------------- 年度报告（只在 12 月露出，固定时钟保证可复现） ---------------- */

scenarios.push({
  id: "stats-report",
  kind: "stats",
  label: "mml-stats",
  fakeDate: "2026-12-20T10:00:00+08:00",
  commands: base({
    block_status: { rendered: true, version: "1.21.4", running: false, now: 100, total: 100, text: null, error: null },
    settings_terrain_bg: svgImage("#8ecae6", ""),
    stats_get_playtime: statsReportPlaytime,
    stats_launcher_icon: svgImage("#3a86ff", "M"),
    block_list: blockItems,
  }),
  actions: [
    { eval: "(() => { const b = [...document.querySelectorAll('button[aria-label]')].find((x) => (x.getAttribute('aria-label') || '').includes('报告')); if (!b) return false; b.click(); return true; })()", after: 2400 },
  ],
});

/* ---------------- 背景图版本：每个窗口一张，跑图时加 --bg=<图片路径> ---------------- */

/** 每个窗口挑一张能代表主界面的场景，背景图版本沿用它的数据与操作 */
const BG_SOURCES = [
  "lobby",
  "main-home",
  "settings-ui",
  "stats",
  "help",
  "resource-mods",
  "account-loaded",
  "add-new",
  "addmodpack",
  "add-resource",
  "collect-loaded",
  "download-loaded",
  "downloaded-resources",
  "java-download",
  "block-rendered",
  "log",
  "export",
  "config",
  "server-pack",
  "server-instance",
  "cloud-instance",
  "openlist-browse",
];

for (const id of BG_SOURCES) {
  const source = scenarios.find((item) => item.id === id);
  if (!source) throw new Error("背景图场景缺少母场景: " + id);
  scenarios.push({ ...source, id: id + "-bg", bg: true });
}
