// 设置窗口 · 客户端设置标签：服务器 / MOTD / 登录方式锁定 / 实例锁定 / 自定义主页面
//
// 这一片基本都是 `gui_config.client`（即改即存，整对象提交），加上实例列表与自定义主页面的导入状态。
// 游戏标题那组虽然显示在这个标签里，但数据属于 `window`，由 useSettingsLaunch 持有。
// 游戏标题那组虽然显示在这个标签里，但数据属于 `window`，由 useSettingsLaunch 持有。
import { computed, ref } from "vue";
import { t, tErr } from "../../../lib/i18n";
import { showError } from "../../../lib/errorDialog";

import { commands, type CustomHomeInfoDto, type CustomUiInfoDto, type InstanceInfoDto } from "../../../lib/bindings";
import {
  defaultConfig,
  loadGuiConfig,
  saveGuiConfig,
  type ClientConfig,
  type ExperimentalConfig,
  type LaunchCheckConfig,
} from "../../../lib/guiConfig";
import { applyWindowAlpha, applyWindowMaterial } from "../../../lib/appearance";
import { KEYS, readString, writeString } from "../../../lib/storage";
import { typeLabelKey } from "../../../lib/accountStore";
import { useSaveState } from "./useSaveState";
import { useInstanceChange } from "../../../composables/useInstanceChange";

/** 登录方式锁定的候选（复用账户添加类型的文案） */
const LOGIN_TYPES = ["offline", "microsoft", "littleskin", "selflittleskin", "authlib", "nide8"];

/** 需要服务器信息的类型：外置登录 / 自定义皮肤站填服务器地址，统一通行证填服务器 UUID；
 *  这些类型可重复添加，条目带「登录模型名字」，添加账户时直接下拉选择 */
const SERVER_LOCK_TYPES = ["authlib", "selflittleskin", "nide8"];

/** 统一通行证的服务器 UUID（nide8 的 serverId），允许省略连字符 */
const NIDE8_UUID_RE = /^[0-9a-f]{8}(?:-?[0-9a-f]{4}){3}-?[0-9a-f]{12}$/i;
/**
 * 统一通行证的服务器 UUID 归一成小写带连字符
 *
 * - `raw`: 用户输入；调用方保证已过 {@link NIDE8_UUID_RE}
 *
 * # 返回值
 *
 * `8-4-4-4-12` 形式，与账户侧存的 serverId 同一口径
 */
function normalizeNide8Uuid(raw: string): string {
  const hex = raw.replace(/-/g, "").toLowerCase();
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/**
 * 客户端设置的共享状态与保存：客户端设置页与界面页的窗口外观都用这一份
 *
 * # 返回值
 *
 * - `client`: `gui_config.client` 的副本，即改即存
 * - `serverAddr`: 自动进服与 MOTD 共用的服务器地址，可双向绑定
 * - `loginTypeLabel` / `addLock*` / `checkLockServerUuid` / `lockServerError` / `lockServerPlaceholder`: 登录方式锁定的添加表单
 * - `lockInstances` / `refreshLockInstances` / `lockMissingUuids` / `addLockInstance` / `removeLockInstance` / `clearLockInstances`: 实例锁定
 * - `customHome` / `importingCustomHome` / `customHomeState` / `refreshCustomHome` / `importCustomHome` / `removeCustomHome`: 自定义主页面
 * - `customUi` / `customPageState` / `refreshCustomUi` / `importCustomPage` / `removeCustomPage`: 完全自定义界面的整页包
 * - `addCustomCss` / `setCustomCssEnabled` / `moveCustomCss` / `removeCustomCss` / `openCustomUiDir`: 自定义 CSS 的安装、启停、排序与删除
 * - `pickMusicFile`: 选一个本地音频文件填进"自定义音乐"
 * - `programIcon` / `pickProgramIcon` / `clearProgramIcon`: 自定义程序图标（落成运行目录下的图标文件）
 * - `experimental` / `applyExperimental`: 启动器功能 / 实验性开关（资源映射已接线）
 * - `applyWindowOpacity`: 透明度写进 CSS 变量并落盘，界面页的窗口外观用
 * - `load` / `applyClient` / `saveState` / `resetGroup`: 加载、落盘与分组级恢复默认
 */
export function useSettingsClient() {
  const client = ref<ClientConfig>({ ...defaultConfig().client });
  /** 启动器功能 / 实验性开关：资源映射已接线，URI / 沙盒待实现 */
  const experimental = ref<ExperimentalConfig>({ ...defaultConfig().experimental });
  /** .minecraft 兼容模式指定的 .minecraft / HMCL / PCL 文件夹；空串表示自动探测 */
  const mcFolder = ref("");
  /** 启动前检查开关：加载器 / 内存 */
  const launchCheck = ref<LaunchCheckConfig>({ ...defaultConfig().launchCheck });
  const { state, track } = useSaveState();

  // ---------- 加载 ----------

  async function load() {
    const cfg = await loadGuiConfig();
    // 用默认值兜底再覆盖：老配置文件 / 精简过的假数据可能少字段，
    // 缺字段直接铺到界面就是开关拿到 undefined（BaseSwitch 的 modelValue 只收布尔）
    if (cfg?.client) client.value = { ...defaultConfig().client, ...cfg.client };
    if (cfg?.experimental) experimental.value = { ...defaultConfig().experimental, ...cfg.experimental };
    mcFolder.value = cfg?.mcFolder ?? readString(KEYS.mcFolder);
    if (cfg?.launchCheck) launchCheck.value = { ...defaultConfig().launchCheck, ...cfg.launchCheck };
    await loadProgramIcon();
  }

  // ---------- 即改即存 ----------

  /** 整份 client 提交（与原来一致）；失败时把保存状态标红 */
  async function applyClient() {
    try {
      await track(() => saveGuiConfig({ client: { ...client.value } }));
    } catch (e) {
      showError(tErr(e));
    }
  }

  /** 设置密码并锁定客户端设置 */
  async function setClientLock(password: string) {
    try {
      await commands.windows.clientLockSet(password);
      await load();
    } catch (e) {
      showError(tErr(e));
      throw e;
    }
  }

  /** 解除客户端设置锁定 */
  async function clearClientLock() {
    try {
      await commands.windows.clientLockClear();
      await load();
    } catch (e) {
      showError(tErr(e));
      throw e;
    }
  }

  /** 校验解锁密码；命令失败按不通过处理 */
  async function verifyClientLock(password: string) {
    return commands.windows.clientLockVerify(password).catch(() => false);
  }

  /** 透明度改完立刻反映到本窗口，再落盘；别的窗口靠 client-config-change 自己跟上 */
  function applyWindowOpacity(v: number) {
    applyWindowAlpha(v);
    void applyClient();
  }

  /** 材质改用同一个口径：本窗口先换表面透明度，再落盘广播 */
  function applyWindowEffect() {
    applyWindowMaterial(client.value.windowEffect);
    void applyClient();
  }

  /** 整份 experimental 提交；同样失败时把保存状态标红 */
  async function applyExperimental() {
    try {
      await track(() => saveGuiConfig({ experimental: { ...experimental.value } }));
    } catch (e) {
      showError(tErr(e));
    }
  }

  /** 选择 .minecraft 兼容文件夹：选 .minecraft、含它的 HMCL/PCL 文件夹，或直接选游戏根目录 */
  async function pickMcFolder() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked !== "string") return;
    mcFolder.value = picked;
    writeString(KEYS.mcFolder, picked);
    await track(() => saveGuiConfig({ mcFolder: picked }));
  }

  /** 清空兼容文件夹设置，恢复自动探测 */
  async function clearMcFolder() {
    mcFolder.value = "";
    writeString(KEYS.mcFolder, "");
    await track(() => saveGuiConfig({ mcFolder: "" }));
  }

  /** 整份启动前检查开关提交 */
  async function applyLaunchCheck() {
    try {
      await track(() => saveGuiConfig({ launchCheck: { ...launchCheck.value } }));
    } catch (e) {
      showError(tErr(e));
    }
  }

  // ---------- 服务器地址：自动进服与 MOTD 共用 ----------

  const serverAddr = computed({
    get: () => client.value.motdServer,
    // 只回写内存；落盘由输入框的 change 触发，别每敲一个字符写一次配置
    set: (v: string) => {
      client.value.motdServer = v;
      client.value.autoJoinServer = v;
    },
  });

  // ---------- 登录方式锁定 ----------

  const addLockType = ref<string>("offline");
  const addLockName = ref("");
  const addLockServer = ref("");
  /** 非空 = 服务器输入框红框 + 提示文字 */
  const lockServerError = ref("");

  const addLockHasServer = computed(() => SERVER_LOCK_TYPES.includes(addLockType.value));

  /** 带服务器的类型始终可加（可添加不同地址）；其余类型加过就不再出现在下拉里 */
  const addLockOptions = computed(() =>
    LOGIN_TYPES.filter(
      (ty) =>
        SERVER_LOCK_TYPES.includes(ty) || !client.value.loginLock.some((e) => e.ty === ty),
    ),
  );

  /** 登录类型标签：key 走 accountStore 的标准映射，别手拼 */
  function loginTypeLabel(ty: string): string {
    return t(typeLabelKey(ty));
  }

  /** 服务器输入框的占位文案：统一通行证要的是服务器 UUID，其余是服务器地址 */
  const lockServerPlaceholder = computed(() =>
    addLockType.value === "nide8"
      ? t("winSettings.lockNide8Uuid")
      : addLockType.value === "selflittleskin"
        ? t("winSettings.lockSelfServerHint")
        : t("winSettings.lockAuthlibServerHint"),
  );


  /** 校验服务器输入：通过则清空错误，否则把原因写进 `lockServerError` */
  function validateLockServer(): boolean {
    if (!addLockHasServer.value) {
      lockServerError.value = "";
      return true;
    }
    const v = addLockServer.value.trim();
    if (!v) {
      lockServerError.value = t("winSettings.loginLockServerRequired");
      return false;
    }
    if (addLockType.value === "nide8" && !NIDE8_UUID_RE.test(v)) {
      lockServerError.value = t("winSettings.loginLockServerUuid");
      return false;
    }
    const server = addLockType.value === "nide8" ? normalizeNide8Uuid(v) : v;
    if (client.value.loginLock.some((e) => e.ty === addLockType.value && e.server === server)) {
      lockServerError.value = t("winSettings.loginLockServerDup");
      return false;
    }
    lockServerError.value = "";
    return true;
  }

  /** 添加一个锁定条目 */
  function addLock() {
    const ty = addLockType.value;
    if (!ty) return;
    if (!validateLockServer()) return;
    const name = addLockName.value.trim();
    if (addLockHasServer.value && !name) {
      lockServerError.value = t("winSettings.loginLockNameRequired");
      return;
    }
    const server =
      ty === "nide8" ? normalizeNide8Uuid(addLockServer.value.trim()) : addLockServer.value.trim();
    client.value.loginLock = [...client.value.loginLock, { ty, name, server }];
    addLockName.value = "";
    addLockServer.value = "";
    lockServerError.value = "";
    void applyClient();
  }

  /** 失焦时就检查统一通行证的服务器 UUID，不必等点「添加」才报错 */
  function checkLockServerUuid(): void {
    if (addLockType.value !== "nide8" || !addLockServer.value.trim()) return;
    lockServerError.value = NIDE8_UUID_RE.test(addLockServer.value.trim())
      ? ""
      : t("winSettings.loginLockServerUuid");
  }

  /** 删掉第 `i` 条锁定条目并保存 */
  function removeLock(i: number) {
    client.value.loginLock.splice(i, 1);
    void applyClient();
  }

  // ---------- 实例锁定 ----------

  const lockInstances = ref<InstanceInfoDto[]>([]);

  /** 拉取实例列表；进客户端设置页时刷新，避免锁定的实例已被删掉 */
  async function refreshLockInstances() {
    lockInstances.value = await commands.main.getInstances().catch(() => []);
  }

  // 实例在别的窗口里被增删改：锁定候选跟着刷新，已删掉的锁定项改为缺失占位
  useInstanceChange(refreshLockInstances);

  /** 锁定的 uuid 在实例列表里找不到（实例被删 / 改名）：列表末尾补占位项供移除 */
  const lockMissingUuids = computed(() =>
    client.value.lockInstances.filter(
      (uuid) => !lockInstances.value.some((i) => i.uuid === uuid),
    ),
  );

  /** 添加一个锁定实例；已在列表里或 uuid 为空时忽略 */
  function addLockInstance(uuid: string) {
    const list = client.value.lockInstances;
    if (!uuid || list.includes(uuid)) return;
    client.value.lockInstances = [...list, uuid];
    void applyClient();
  }

  /** 从锁定列表移除一个实例（已不存在的锁定项也按 uuid 移除） */
  function removeLockInstance(uuid: string) {
    const list = client.value.lockInstances;
    if (!list.includes(uuid)) return;
    client.value.lockInstances = list.filter((id) => id !== uuid);
    void applyClient();
  }

  /** 清空实例锁定列表 */
  function clearLockInstances() {
    if (!client.value.lockInstances.length) return;
    client.value.lockInstances = [];
    void applyClient();
  }

  // ---------- 自定义主页面 ----------

  /** 已导入情况；未导入或后端不可用时为 null */
  const customHome = ref<CustomHomeInfoDto | null>(null);
  /** 导入进行中；导入只是校验加复制压缩包，通常瞬间完成 */
  const importingCustomHome = ref(false);

  /** 状态行：未导入 / 已保存压缩包（n 个文件）/ 启用中 */
  const customHomeState = computed(() => {
    const info = customHome.value;
    if (!info?.installed) return t("winSettings.customHomeNone");
    const parts = [t("winSettings.customHomeInstalled", { count: info.fileCount })];
    if (client.value.customHome) parts.push(t("winSettings.customHomeEnabled"));
    return parts.join(" · ");
  });

  /** 重拉状态（进页面 / 删除后调用） */
  async function refreshCustomHome() {
    customHome.value = await commands.customHome.status().catch(() => null);
  }

  /** 选一个 zip 导入；只保存压缩包，页面请求时从包里现读，不落盘解压 */
  async function importCustomHome() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("winSettings.customHomeImport"),
      multiple: false,
      filters: [{ name: "Zip", extensions: ["zip"] }],
    });
    if (typeof picked !== "string") return;
    importingCustomHome.value = true;
    try {
      customHome.value = await commands.customHome.import(picked);
    } catch (e) {
      showError(`${t("winSettings.customHomeImportFailed")}${t("common.detailSep")}${tErr(e)}`);
    } finally {
      importingCustomHome.value = false;
    }
  }

  // ---------- 自定义程序图标 ----------

  /** 已设置图标的 data URL，空串表示还在用内置图标 */
  const programIcon = ref("");

  /** 读一次已设置的图标，打开设置页时显示预览 */
  async function loadProgramIcon() {
    programIcon.value = (await commands.settings.getProgramIcon().catch(() => null)) ?? "";
  }

  /** 选一张图当程序图标：后端转 PNG、落进运行目录，再把文件名写进配置 */
  async function pickProgramIcon() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("winSettings.programIconPick"),
      multiple: false,
      filters: [{ name: t("winSettings.programIconFilter"), extensions: ["png", "jpg", "jpeg", "webp", "bmp", "ico"] }],
    });
    if (typeof picked !== "string") return;
    try {
      const name = await commands.settings.setProgramIcon(picked);
      client.value.programIcon = name;
      await applyClient();
      await loadProgramIcon();
    } catch (e) {
      showError(tErr(e));
    }
  }

  /** 恢复内置图标：删掉运行目录里的图标文件并清空配置 */
  async function clearProgramIcon() {
    try {
      await commands.settings.clearProgramIcon();
      client.value.programIcon = "";
      await applyClient();
      programIcon.value = "";
    } catch (e) {
      showError(tErr(e));
    }
  }

  /** 选一个音频文件填进"自定义音乐"；只把路径写进配置，播放由标题栏那枚按钮管 */
  async function pickMusicFile() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("winSettings.musicPick"),
      multiple: false,
      filters: [{ name: t("winSettings.musicFilter"), extensions: ["mp3", "m4a", "wav", "ogg", "flac"] }],
    });
    if (typeof picked !== "string") return;
    client.value.musicSource = picked;
    await applyClient();
  }

  /** 删除已保存的包；配置里的启用开关不动，主窗口会自动回落到内置主页 */
  async function removeCustomHome() {
    try {
      await commands.customHome.remove();
      await refreshCustomHome();
    } catch (e) {
      showError(tErr(e));
    }
  }

  // ---------- 自定义界面 ----------
  //
  // CSS 条目与两个开关都是 gui_config.client 的字段，由这里整份提交；整页包的已导入情况问后端，存在 customUi 里。

  /** 整页包状态；CSS 条目的名字与开关直接看 client */
  const customUi = ref<CustomUiInfoDto | null>(null);
  /** 整页包导入进行中 */
  const importingCustomPage = ref(false);

  /** 主题包状态行：列表为空 / 未选中 / 选中包的文件数 */
  const customPageState = computed(() => {
    const info = customUi.value;
    if (!info?.pages.length) return t("winSettings.customPageEmpty");
    if (!info.pageId) return t("winSettings.customPageUnselected");
    if (!info.pageInstalled) return t("winSettings.customPageNone");
    return t("winSettings.customPageInstalled", { count: info.pageFileCount });
  });

  /** 重拉整页包状态：进页面、导入或删除之后调用 */
  async function refreshCustomUi() {
    customUi.value = await commands.customUi.status().catch(() => null);
  }

  /** 选一个 CSS 包装上；文件由后端落盘，条目追加进配置并保存 */
  async function addCustomCss() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("winSettings.customCssImport"),
      multiple: false,
      filters: [{ name: "Zip", extensions: ["zip"] }],
    });
    if (typeof picked !== "string") return;
    try {
      const item = await commands.customUi.importCss(picked);
      client.value.customCss = [...client.value.customCss, item];
      await applyClient();
    } catch (e) {
      showError(`${t("winSettings.customUiImportFailed")}${t("common.detailSep")}${tErr(e)}`);
    }
  }

  /** 改某条 CSS 的启用状态；停用的条目保留文件，只是不再注入 */
  function setCustomCssEnabled(id: string, enabled: boolean) {
    client.value.customCss = client.value.customCss.map((item) =>
      item.id === id ? { ...item, enabled } : item,
    );
    void applyClient();
  }

  /**
   * 调整一份 CSS 的注入顺序，列表顺序就是注入顺序
   *
   * - `id`: 条目 id
   * - `delta`: 正数往后、负数往前；越界时不动
   */
  function moveCustomCss(id: string, delta: number) {
    const list = [...client.value.customCss];
    const from = list.findIndex((item) => item.id === id);
    const to = from + delta;
    if (from < 0 || to < 0 || to >= list.length) return;
    const [moved] = list.splice(from, 1);
    list.splice(to, 0, moved);
    client.value.customCss = list;
    void applyClient();
  }

  /** 删除一条 CSS：先删文件，再从配置里去掉；文件删失败就不动配置 */
  async function removeCustomCss(id: string) {
    try {
      await commands.customUi.removeCss(id);
      client.value.customCss = client.value.customCss.filter((item) => item.id !== id);
      await applyClient();
    } catch (e) {
      showError(tErr(e));
    }
  }

  /** 导入主题包：可以装多份，导入后自动选中新的一份并启用 */
  async function importCustomPage() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("winSettings.customPageImport"),
      multiple: false,
      filters: [{ name: "Zip", extensions: ["zip"] }],
    });
    if (typeof picked !== "string") return;
    importingCustomPage.value = true;
    try {
      const item = await commands.customUi.importPage(picked);
      client.value.customPages = [
        ...client.value.customPages,
        { id: item.id, name: item.name },
      ];
      client.value.customPageId = item.id;
      client.value.customPageOn = true;
      await applyClient();
      await refreshCustomUi();
    } catch (e) {
      showError(`${t("winSettings.customUiImportFailed")}${t("common.detailSep")}${tErr(e)}`);
    } finally {
      importingCustomPage.value = false;
    }
  }

  /**
   * 选中一个主题包；只能有一个，选中即启用
   *
   * - `id`: 主题包条目 id
   */
  function selectCustomPage(id: string) {
    client.value.customPageId = id;
    client.value.customPageOn = true;
    void applyClient();
  }

  /**
   * 删除一个主题包
   *
   * - `id`: 主题包条目 id
   */
  async function removeCustomPage(id: string) {
    try {
      await commands.customUi.removePage(id);
      client.value.customPages = client.value.customPages.filter((item) => item.id !== id);
      if (client.value.customPageId === id) {
        client.value.customPageId = "";
      }
      await applyClient();
      await refreshCustomUi();
    } catch (e) {
      showError(tErr(e));
    }
  }

  /** 在文件管理器里打开 custom_ui/ */
  async function openCustomUiDir() {
    try {
      await commands.customUi.openDir();
    } catch (e) {
      showError(tErr(e));
    }
  }

  // ---------- 恢复默认 ----------

  /** 这一片全部属于 gui_config.client，默认值取前端镜像 guiConfig.defaultConfig */

  async function resetGroup(id: string): Promise<boolean> {
    const d = defaultConfig().client;
    switch (id) {
      case "servers":
        client.value.autoJoin = d.autoJoin;
        client.value.autoJoinServer = d.autoJoinServer;
        client.value.motdServer = d.motdServer;
        client.value.motdCard = d.motdCard;
        client.value.motdInterval = d.motdInterval;
        break;
      case "window":
        // 窗口组里属于 client 的那部分：材质与透明度
        client.value.windowEffect = d.windowEffect;
        client.value.windowOpacity = d.windowOpacity;
        break;
      case "loginLock":
        client.value.loginLockOn = d.loginLockOn;
        client.value.loginLock = [];
        break;
      case "instanceLock":
        client.value.lockInstances = [...d.lockInstances];
        break;
      case "launchCmd":
        // 启动命令组里属于 client 的那一项：执行命令前是否确认
        client.value.commandNotice = d.commandNotice;
        break;
      case "customHome":
        // 只把开关与网络地址恢复成默认；导入的压缩包是用户的东西，恢复默认不动它
        client.value.customHome = d.customHome;
        client.value.customHomeUrl = d.customHomeUrl;
        client.value.customHomeAutoUpdate = d.customHomeAutoUpdate;
        break;
      case "music":
        client.value.musicOn = d.musicOn;
        client.value.musicSource = d.musicSource;
        break;
      case "customUi":
        // 只恢复两个总开关；已安装的样式与主题包是用户的东西，恢复默认不动它们
        client.value.customCssOn = d.customCssOn;
        client.value.customPageOn = d.customPageOn;
        break;
      case "launchCheck":
        // 这一组里有两份数据：检查开关在 launchCheck，自动进入存档在 client
        launchCheck.value = { ...defaultConfig().launchCheck };
        client.value.autoSaveNotice = d.autoSaveNotice;
        client.value.autoEnterSave = d.autoEnterSave;
        break;
      default:
        return false;
    }
    if (id === "launchCheck") {
      // 启动前检查开关不在 client 里，走自己那份提交；同一组里的自动进入存档要跟着一起落盘
      await applyLaunchCheck();
      await applyClient();
    } else {
      await applyClient();
    }
    // 透明度是纯 CSS 变量，恢复默认后要把窗口里的实际效果一起改回来
    if (id === "window") {
      applyWindowAlpha(client.value.windowOpacity);
      applyWindowMaterial(client.value.windowEffect);
    }
    return true;
  }

  return {
    client,
    applyClient,
    setClientLock,
    clearClientLock,
    verifyClientLock,
    applyWindowOpacity,
    applyWindowEffect,
    experimental,
    applyExperimental,
    mcFolder,
    pickMcFolder,
    clearMcFolder,
    launchCheck,
    applyLaunchCheck,
    serverAddr,
    pickMusicFile,
    programIcon,
    pickProgramIcon,
    clearProgramIcon,
    LOGIN_TYPES,
    loginTypeLabel,
    addLockType,
    addLockName,
    addLockServer,
    addLockHasServer,
    addLockOptions,
    addLock,
    removeLock,
    lockServerError,
    lockServerPlaceholder,
    checkLockServerUuid,
    lockInstances,
    refreshLockInstances,
    lockMissingUuids,
    addLockInstance,
    removeLockInstance,
    clearLockInstances,
    customHome,
    importingCustomHome,
    customHomeState,
    refreshCustomHome,
    importCustomHome,
    removeCustomHome,
    customUi,
    importingCustomPage,
    customPageState,
    refreshCustomUi,
    addCustomCss,
    setCustomCssEnabled,
    moveCustomCss,
    removeCustomCss,
    importCustomPage,
    selectCustomPage,
    removeCustomPage,
    openCustomUiDir,
    load,
    saveState: state,
    resetGroup,
  };
}
