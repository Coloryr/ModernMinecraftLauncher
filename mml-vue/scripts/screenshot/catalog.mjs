// 截图场景的名称与中文说明：docs/screenshots.md 与 `--list=md` 共用这一份。
//
// 说明由场景 id 按「窗口前缀 + 词元」拼出来；词元表覆盖当前全部场景，
// 新增场景若用了生词，`node scripts/screenshot/docs.mjs` 会原样输出该词，方便发现漏项。
import { viewportOf as sceneViewport } from "./windowSizes.mjs";

/** 窗口前缀 → 中文窗口名 */
const WINDOW_LABEL = {
  main: "主窗口",
  settings: "设置",
  resource: "资源管理",
  account: "账户",
  add: "添加实例",
  addmodpack: "下载整合包",
  "add-resource": "添加资源",
  collect: "收藏",
  download: "下载",
  downloaded: "已下载资源",
  java: "Java 下载",
  block: "方块与物品",
  log: "游戏日志",
  export: "导出实例",
  lobby: "联机大厅",
  config: "配置文件",
  "server-instance": "服务器实例",
  "server-instance-mod-meta": "服务器实例 · 模组 · 编号与下载地址",
  "server-instance-mods-group": "服务器实例 · 模组 · 修改模式",
  "server-instance-packs-group": "服务器实例 · 资源包 · 修改模式",
  "server-pack": "服务器包",
  help: "帮助",
  stats: "统计",
  cloud: "实例云同步",
  openlist: "文件源",
  control: "控件",
};

/** 场景 id 里的词元 → 中文；表里没有的按原词输出 */
const TOKEN = {
  account: "账户",
  add: "添加",
  advanced: "扩展参数",
  all: "全部",
  archive: "压缩包",
  authlib: "外置登录",
  auto: "自动",
  bar: "工具条",
  block: "方块",
  card: "卡片",
  bg: "背景图",
  browse: "浏览目录",
  check: "检查",
  create: "创建云端实例",
  onedrive: "OneDrive",
  worlds: "存档",
  chunk: "区块",
  clear: "清空",
  client: "客户端",
  close: "关闭",
  collect: "收藏",
  config: "配置",
  configs: "配置",
  confirm: "确认",
  conflict: "冲突",
  continue: "继续",
  context: "右键",
  copy: "复制",
  crash: "崩溃",
  ctx: "右键",
  curseforge: "CurseForge",
  custom: "自定义",
  day: "日期",
  delete: "删除",
  dep: "依赖",
  detail: "详情",
  done: "完成",
  download: "下载",
  drop: "下拉",
  edit: "编辑",
  empty: "空状态",
  error: "错误",
  experimental: "实验性功能",
  export: "导出",
  fail: "失败",
  file: "文件",
  files: "文件",
  filled: "已填充",
  folder: "文件夹",
  gamepad: "手柄",
  graph: "图表",
  grid: "网格",
  group: "分组",
  help: "帮助",
  hex: "十六进制",
  hmcl: "HMCL",
  icon: "程序图标",
  home: "主页",
  image: "图片",
  install: "安装",
  instance: "实例",
  java: "Java",
  launch: "游戏启动",
  list: "列表",
  littleskin: "LittleSkin",
  loaded: "已加载",
  loader: "加载器",
  loading: "加载中",
  local: "本地",
  lock: "锁定",
  log: "日志",
  main: "主窗口",
  manual: "手动",
  mark: "标记",
  max: "占满",
  mca: "MCA",
  menu: "菜单",
  meta: "元数据",
  microsoft: "微软",
  mmc: "MMC",
  mml: "直接压缩",
  mod: "模组",
  modal: "弹窗",
  modrinth: "Modrinth",
  mcmod: "MC百科",
  mods: "模组",
  move: "移动",
  multi: "多选",
  name: "名称",
  nbt: "NBT",
  network: "网络",
  new: "新建",
  note: "备注",
  oauth: "设备码登录",
  online: "在线地址",
  other: "其他",
  pack: "包",
  packs: "资源包",
  paused: "已暂停",
  popup: "弹窗",
  probing: "探测中",
  profile: "档案",
  progress: "进度",
  read: "读取",
  relogin: "重新登录",
  remove: "移除",
  rename: "重命名",
  rendered: "已渲染",
  rendering: "渲染中",
  reset: "恢复默认",
  resource: "资源",
  row: "行",
  saves: "存档",
  scan: "扫描",
  scanning: "扫描中",
  schematics: "投影",
  screenshots: "截图",
  scroll: "滚动",
  search: "搜索",
  server: "服务器",
  servers: "服务器",
  set: "设置",
  settings: "设置",
  shaders: "光影",
  single: "单",
  skin: "皮肤",
  start: "启动",
  stats: "统计",
  stop: "停止",
  table: "表格",
  test: "测试",
  token: "令牌",
  tooltip: "提示",
  tree: "目录树",
  type: "类型",
  ui: "界面",
  unstar: "取消收藏",
  update: "更新",
  upload: "上传",
  version: "版本",
  waiting: "等待中",
  xbox: "Xbox",
  xsts: "XSTS",
};

/** 几个按词拼接读着别扭的固定搭配，拼完再合并 */
const PHRASE = [
  ["右键 · 菜单", "右键菜单"],
  ["分组 · 弹窗", "分组弹窗"],
  ["分组 · 菜单", "分组菜单"],
  ["分组 · 下拉", "分组下拉"],
  ["类型 · 下拉", "类型下拉"],
  ["更新 · 检查", "更新检查"],
  ["更新 · 日志", "更新日志"],
  ["删除 · 分组", "删除分组"],
  ["移除 · 全部", "全部移除"],
  ["多选 · 工具条", "多选工具条"],
  ["移动 · 分组", "移动分组"],
  ["读取 · 错误", "读取失败"],
  ["扫描 · 错误", "扫描失败"],
  ["令牌 · 交换", "令牌交换"],
  ["拉取 · 档案", "拉取档案"],
  ["重命名 · 弹窗", "重命名弹窗"],
  ["复制 · 弹窗", "复制弹窗"],
  ["添加 · 分组弹窗", "添加分组弹窗"],
  ["新建 · 分组", "新建分组"],
  ["设置 · 分组", "设置分组"],
  ["分组 · 重命名", "分组重命名"],
  ["分组 · 移除", "移除分组"],
  ["卡片 · 菜单", "卡片菜单"],
  ["移除 · 弹窗", "移除弹窗"],
  ["清空 · 弹窗", "清空弹窗"],
  ["停止 · 弹窗", "停止弹窗"],
  ["上传 · 弹窗", "上传弹窗"],
  ["导出 · 弹窗", "导出弹窗"],
  ["安装 · 错误", "安装失败"],
];

/** 单独给出的完整说明，优先于词元拼接 */
const OVERRIDE = {
  // 0.1.15 补漏：云同步 / 文件源 / 年度报告
  "cloud-no-server": "实例云同步 · 未添加服务器",
  "cloud-no-instance": "实例云同步 · 没有实例",
  "cloud-create": "实例云同步 · 创建 / 绑定云端实例",
  "cloud-instance": "实例云同步 · 实例页签",
  "cloud-worlds": "实例云同步 · 存档页签",
  "cloud-mods": "实例云同步 · 模组页签",
  "cloud-loading": "实例云同步 · 连接中",
  "openlist-no-server": "文件源 · 未添加来源",
  "openlist-browse": "文件源 · 目录浏览",
  "openlist-loading": "文件源 · 读取中",
  "openlist-empty": "文件源 · 空目录",
  "openlist-error": "文件源 · 读取失败",
  "openlist-onedrive": "文件源 · OneDrive 来源",
  "openlist-download": "文件源 · 下载进度",
  "stats-report": "统计 · 年度游玩报告",
  // 0.1.14 补漏：整窗与各处弹窗
  "downloaded-resources": "已下载资源 · 列表",
  "downloaded-resources-empty": "已下载资源 · 空列表",
  "downloaded-resources-no-match": "已下载资源 · 搜索无结果",
  "downloaded-resources-tidy": "已下载资源 · 整理项目名进度",
  "lobby-mapping": "联机大厅 · 映射大厅",
  "lobby-verifying": "联机大厅 · 账户验证中",
  "lobby-verify-failed": "联机大厅 · 账户验证失败",
  "config-find-chunk": "配置文件 · 查找实体 / 方块",
  "settings-gamepad-key": "设置 · 手柄 · 选择按键",
  "settings-gamepad-action": "设置 · 手柄 · 选择键盘 / 鼠标动作",
  "main-account-menu": "主窗口 · 账户下拉",
  "main-gamepad-popup": "主窗口 · 手柄弹窗",
  "main-download-indicator": "主窗口 · 标题栏下载指示器",
  "main-upgrade-overlay": "主窗口 · 更新数据浮层",
  "main-debugger": "主窗口 · 使用调试器启动",
  "main-icon-pick": "主窗口 · 修改实例图标 · 截图范围",
  "main-block-icon-clear": "主窗口 · 移除方块图标 · 悬停入口",
  "main-block-icon-clear-menu": "主窗口 · 移除方块图标 · 右键菜单",
  "main-modpack-update": "主窗口 · 整合包有新版本",
  "main-launch-check": "主窗口 · 启动前检查 · 加载器",
  "main-launch-check-memory": "主窗口 · 启动前检查 · 内存",
  "main-gamepad-asm": "主窗口 · 手柄需要 ColorASM",
  "main-launch-command": "主窗口 · 启动命令确认",
  "main-autosave": "主窗口 · 自动进入存档确认",
  "main-account-lock": "主窗口 · 账户被占用",
  "main-launch-cancel": "主窗口 · 同步服务器包时取消",
  "main-server-pack-update": "主窗口 · 服务器包有新版本",
  "main-server-pack-mods": "主窗口 · 选择要更新的模组",
    // 0.1.14 补漏：弹窗
  "main-stop-modal": "主窗口 · 关闭运行中的游戏",
  "main-close-ask": "主窗口 · 退出启动器确认",
  "account-login-error": "账户 · 登录失败",
  "collect-add-to-group-modal": "收藏 · 移动到分组",
  "log-upload-done": "游戏日志 · 上传完成",
  "settings-gamepad-reset": "设置 · 手柄 · 恢复默认键位",
  "settings-gamepad-delete": "设置 · 手柄 · 删除配置",
  "resource-save-edit": "资源管理 · 编辑存档",
  "export-lock-warn": "服务器包 · 实例 / 登录未锁住的提醒",
  "server-pack-instances": "服务器包 · 实例多选",
  "export-close-confirm": "服务器包 · 导出中关窗确认",
  "resource-schematic-detail": "资源管理 · 结构文件详情",
  "resource-save-restore": "资源管理 · 选择要还原的备份",
  "settings-client-unlock": "设置 · 解锁客户端设置",

  "server-instance-base": "服务器实例 · 基础文件",
  "server-instance-base-archive": "服务器实例 · 基础文件 · 网络压缩包",
  "server-instance-once": "服务器实例 · 一次更新",
  "server-instance-once-edit": "服务器实例 · 一次更新 · 编辑条目",
  "server-instance-once-add": "服务器实例 · 一次更新 · 添加条目",
  "server-instance-result": "服务器实例 · 生成完成",
  "resource-rename": "资源管理 · 重命名",
  "resource-delete-confirm": "资源管理 · 删除确认",
  "resource-mod-replace": "资源管理 · 更换模组版本",
  "resource-drop-conflict": "资源管理 · 拖入重名（覆盖 / 跳过 / 重命名）",
  "resource-mod-targets": "资源管理 · 模组改写目标（Mixin / ASM）",
  "block-set-icon": "方块与物品 · 设为实例图标 · 选实例",
  "main-group": "主窗口 · 分组视图",
  "main-java-missing": "主窗口 · 启动缺少 Java",
  "java-download-required": "Java 下载 · 缺 Java 时预选版本",
  "main-first-run-lang": "主窗口 · 首次启动 · 语言与窗口模式",
  "main-first-run-old-data": "主窗口 · 首次启动 · 发现旧数据",
  "main-first-run-old-data-compat": "主窗口 · 首次启动 · .minecraft 文件夹兼容",
  "main-first-run-old-data-import": "主窗口 · 首次启动 · .minecraft 导入模式",
  "main-first-run-old-data-import-many": "主窗口 · 首次启动 · 导入模式版本滚动",
  "main-first-run-setup": "主窗口 · 首次启动 · 主页面设置",
  "main-first-run-finish": "主窗口 · 首次启动 · 完成处理并询问重启",
  "main-detail": "主窗口 · 实例详情",
  "main-detail-scroll": "主窗口 · 实例详情 · 滚动",
  "main-advanced": "主窗口 · 实例设置 · 扩展参数",
  "main-advanced-scroll": "主窗口 · 实例设置 · 扩展参数 · 滚动",
  "main-move-group": "主窗口 · 转移分组",
  "main-multi-bar": "主窗口 · 多选工具条",
  "main-launching": "主窗口 · 启动中",
  "main-running": "主窗口 · 运行中",
  "resource-datapacks": "资源管理 · 数据包",
  "help-licenses": "帮助 · 开源许可",
  "help-services": "帮助 · 第三方服务与平台",
  "main-multi-delete": "主窗口 · 批量删除",
  "settings-client-lock": "设置 · 客户端设置 · 登录方式锁定",
  "settings-local-clear": "设置 · 本地文件 · 清理确认",
  "settings-gamepad-new": "设置 · 手柄 · 新建配置",
  "settings-reset-modal": "设置 · 恢复默认弹窗",
  "settings-java-remove-all": "设置 · Java · 删除全部",
  "settings-client": "设置 · 客户端设置",
  "settings-bg": "设置 · 背景图",
  "settings-bg-copy-ask": "设置 · 复制背景图确认",
  "settings-bg-copied": "设置 · 背景图已复制（相对路径）",
  "settings-local": "设置 · 本地文件",
  "settings-network": "设置 · 网络与下载",
  "settings-skin": "设置 · 皮肤与头像",
  "resource-row-menu": "资源管理 · 行右键菜单",
  "resource-update-log": "资源管理 · 更新记录",
  "resource-dep-test": "资源管理 · 依赖检测",
  "resource-dep-test-scroll": "资源管理 · 依赖检测 · 结果滚动（显示滚动条）",
  "resource-dep-graph": "资源管理 · 依赖图",
  "resource-auto-mark": "资源管理 · 自动标记",
  "account-list": "账户 · 列表视图",
  "account-detail": "账户 · 详情视图",
  "account-list-no-match": "账户 · 列表视图 · 无匹配",
  "account-detail-no-match": "账户 · 详情视图 · 无匹配",
  "account-add-invalid": "账户 · 添加 · 未填用户名",
  "account-add-invalid-authlib": "账户 · 添加 · 未填服务器与账密",
  "account-add-ok": "账户 · 添加成功（断言命令）",
  "settings-custom-css": "设置 · 界面 · 自定义样式包",
  "addmodpack-install-done": "下载整合包 · 安装完成",
  "add-resource": "添加资源 · 默认页",
  "add-resource-loaded": "添加资源 · 搜索结果",
  "add-resource-loading": "添加资源 · 加载中",
  "add-resource-error": "添加资源 · 加载失败",
  "add-resource-detail": "添加资源 · 项目详情",
  "add-resource-downloading": "添加资源 · 下载中",
  "add-resource-save": "添加资源 · 存档类型",
  "add-resource-save-pick": "添加资源 · 选择存档",
  "add-resource-instance-pick": "添加资源 · 选择实例",
  "add-cloud": "添加实例 · 云同步 · 未配置服务器",
  "add-cloud-instances": "添加实例 · 云同步 · 云端实例列表",
  "add-cloud-empty": "添加实例 · 云同步 · 服务器上没有实例",
  "add-cloud-loading": "添加实例 · 云同步 · 读取中",
  "add-cloud-error": "添加实例 · 云同步 · 读取失败",
  "add-resource-deps": "添加资源 · 前置选择",
  "add-resource-deps-skip": "添加资源 · 跳过前置确认",
  "main-launch": "主窗口 · 点击启动（断言命令）",
  "main-create-group": "主窗口 · 新建分组（断言命令）",
  "settings-save": "设置 · 改动保存",
  "java-download-start": "Java 下载 · 点击下载（断言命令）",
  "download-pause": "下载 · 暂停全部",
  "java-download-empty": "Java 下载 · 无匹配",
  "download-failed": "下载 · 有失败任务",
  "stats-empty": "统计 · 无数据",
  "log-empty": "日志 · 无输出",
  "account-oauth": "账户 · 设备码登录",
  "account-oauth-xbox": "账户 · 设备码登录 · Xbox",
  "account-oauth-xsts": "账户 · 设备码登录 · XSTS",
  "account-oauth-token": "账户 · 设备码登录 · 令牌交换",
  "account-oauth-profile": "账户 · 设备码登录 · 拉取档案",
  "account-oauth-fail": "账户 · 设备码登录 · 失败",
  "add-continue-modal": "添加实例 · 继续安装弹窗",
  "add-name-conflict-modal": "添加实例 · 重名弹窗",
  "add-pack-progress-modal": "添加实例 · 整合包进度弹窗",
  "add-archive-read-error": "添加实例 · 压缩包读取失败",
  "add-online-optional-mods": "添加实例 · 首次导入挑选可选模组",
  "add-folder-scan-error": "添加实例 · 文件夹扫描失败",
  "add-folder-data-ask": "添加实例 · 文件夹 · 复制资源与运行库",
  "add-folder-read-error": "添加实例 · 文件夹读取失败",
  "addmodpack-install-popup": "下载整合包 · 安装进度弹窗",
  "collect-group-pick": "收藏 · 选中分组",
  "collect-group-empty": "收藏 · 空分组",
  "collect-group-menu": "收藏 · 分组菜单",
  "collect-drag-group": "收藏 · 拖到分组",
  "collect-multi-select": "收藏 · 多选模式",
  "collect-install-modal": "收藏 · 安装确认弹窗",
  "download-stop-modal": "下载 · 停止确认弹窗",
  "log-crash-modal": "游戏日志 · 崩溃分析",
  "log-analysis": "游戏日志 · 崩溃分析",
  "log-analysis-evidence": "游戏日志 · 崩溃分析 · 日志证据",
  "log-analysis-others": "游戏日志 · 崩溃分析 · 其它发现",
  "log-analysis-resized": "游戏日志 · 崩溃分析 · 拖动调整分区",
  "config-snbt": "配置文件 · SNBT 语法高亮",
  "config-js": "配置文件 · JavaScript 语法高亮",
  "config-folder-context": "配置文件 · 文件夹右键菜单",
  "stats-single-day": "统计 · 单日",
  "block-skin-add": "方块与物品 · 添加皮肤",
  "block-close-confirm": "方块与物品 · 关闭确认",
  "java-download": "Java 下载 · 列表",
  "java-loading": "Java 下载 · 加载中",
  "export-meta-filled": "导出实例 · 元数据已填",
  "control-buttons": "控件 · 按钮",
  "control-inputs": "控件 · 输入框",
  "control-selects": "控件 · 下拉框",
  "control-select-open": "控件 · 下拉框 · 展开",
  "control-switches": "控件 · 开关",
  "control-segmented": "控件 · 分段切换",
  "control-steppers": "控件 · 数字步进器",
  "control-search": "控件 · 搜索框",
  "control-form": "控件 · 表单行",
  "control-date": "控件 · 日期选择",
  "control-date-open": "控件 · 日期选择 · 展开",
  "control-modal": "控件 · 弹窗",
  "control-collapse": "控件 · 折叠面板",
  "control-tabs": "控件 · 图标页签",
  "control-icons": "控件 · 图标",
  "control-placeholders": "控件 · 占位符图标",
};

/** 场景分组：docs 里按这个顺序分节 */
export const GROUPS = [
  { key: "main", title: "主窗口" },
  { key: "settings", title: "设置" },
  { key: "resource", title: "资源管理" },
  { key: "account", title: "账户" },
  { key: "add", title: "添加实例" },
  { key: "addmodpack", title: "下载整合包" },
  { key: "add-resource", title: "添加资源" },
  { key: "collect", title: "收藏" },
  { key: "download", title: "下载" },
  { key: "downloaded", title: "已下载资源" },
  { key: "java", title: "Java 下载" },
  { key: "block", title: "方块与物品" },
  { key: "log", title: "游戏日志" },
  { key: "export", title: "导出实例" },
  { key: "lobby", title: "联机大厅" },
  { key: "config", title: "配置文件" },
  { key: "server-instance", title: "服务器实例" },
  { key: "server-pack", title: "服务器包" },
  { key: "cloud", title: "实例云同步" },
  { key: "openlist", title: "OpenList / OneDrive 文件源" },
  { key: "help", title: "帮助" },
  { key: "stats", title: "统计" },
  { key: "control", title: "控件" },
];

/**
 * 取场景所属分组
 *
 * - `id`: 场景 id
 *
 * # 返回值
 *
 * 见 [`GROUPS`] 的 key；未知前缀按第一段返回
 */
export function groupOf(id) {
  if (id === "add-resource") return "add-resource";
  if (id.startsWith("addmodpack")) return "addmodpack";
  if (id.startsWith("add-")) return "add";
  if (id.startsWith("downloaded-")) return "downloaded";
  if (id.startsWith("server-instance")) return "server-instance";
  if (id.startsWith("server-pack")) return "server-pack";
  return id.split("-")[0];
}

/** 场景 id 对应的窗口前缀，长的先匹配，避免 `add-resource` 被当成 `add` */
function prefixOf(id) {
  for (const prefix of ["server-instance", "server-pack", "add-resource", "addmodpack", "downloaded-resources"]) {
    if (id === prefix || id.startsWith(prefix + "-")) return prefix;
  }
  if (id.startsWith("add-")) return "add";
  return id.split("-")[0];
}

/**
 * 场景的中文说明
 *
 * - `id`: 场景 id，即图片文件名去掉 `.png`
 *
 * # 返回值
 *
 * 形如 `主窗口 · 实例详情 · 滚动` 的一行说明
 */
export function describe(id) {
  if (OVERRIDE[id]) return OVERRIDE[id];

  const prefix = prefixOf(id);
  const rest = id.slice(prefix.length).replace(/^-/, "");
  const parts = [WINDOW_LABEL[prefix] ?? prefix];
  if (rest) {
    for (const token of rest.split("-")) parts.push(TOKEN[token] ?? token);
  }
  let text = parts.join(" · ");
  for (const [from, to] of PHRASE) text = text.replaceAll(from, to);
  return text;
}

/** 场景视口，形如 `920×600`：窗口类场景取该窗口的最小尺寸，见 windowSizes.mjs */
export function viewportOf(scenario) {
  const [w, h] = sceneViewport(scenario);
  return w + "×" + h;
}

/**
 * Markdown 表格
 *
 * - `items`: 场景表
 * - `describeFn`: id → 说明，默认用 [`describe`]
 *
 * # 返回值
 *
 * 带表头的多行 Markdown
 */
export function markdownTable(items, describeFn = describe) {
  const lines = [
    "| 图片 | 画面 | 窗口 | 视口 |",
    "| --- | --- | --- | --- |",
  ];
  for (const s of items) {
    lines.push("| `" + s.id + "` | " + describeFn(s.id) + " | `" + s.kind + "` | " + viewportOf(s) + " |");
  }
  return lines.join("\n");
}
