// 预览里的 window.mml 假实现
//
// 组件预览（Vite 的 invoke shim）与两个 HTML 模板共用这一份：命令名、参数与返回形状
// 对着启动器的 Rust 源码，数据只留在当前页面内存里，不连后端、不落盘。
//
// 两条硬约束：
// - 不写 import、不碰 DOM：HTML 预览把源码原样塞进 classic script，只去掉行首的 export；
// - 不写反引号、美元符加花括号、反斜杠：源码会被拼进模板字符串，这几种字面量会破坏拼接
//   （tests/mocks.test.mjs 守着这一条）。

/** 顶部栏入口，顺序与 mml-vue/src/lib/topbar.ts 的 TOPBAR_ITEMS 一致 */
export const TOPBAR_ITEMS = [
  "home",
  "settings",
  "stats",
  "collect",
  "help",
  "account",
  "gamepad",
  "download",
  "modpack",
  "resource",
  "java",
  "lobby",
];

/** 无皮肤账户的头像配色，与 mml-gui/src-tauri/src/dtos/account_dto.rs 的配色表一致 */
const AVATAR_PALETTE = [
  ["#3f8cff", "#5f6cff"],
  ["#34d399", "#22d3ee"],
  ["#a855f7", "#ec4899"],
  ["#f59e0b", "#ef4444"],
  ["#06b6d4", "#6366f1"],
  ["#f472b6", "#8b5cf6"],
];

/** 预览里的假版本号，只用于展示，不跟随启动器发版 */
const PREVIEW_VERSION = "0.1.15";

/** 补零到两位 */
function pad2(value) {
  return String(value).padStart(2, "0");
}

/** 登录时间，口径同启动器：YYYY-MM-DD HH:mm */
function loginTimeText(date) {
  return date.getFullYear() + "-" + pad2(date.getMonth() + 1) + "-" + pad2(date.getDate()) +
    " " + pad2(date.getHours()) + ":" + pad2(date.getMinutes());
}

/** null / undefined / 非字符串统一按空串处理，返回去掉首尾空白的值 */
function clean(value) {
  return value === undefined || value === null ? "" : String(value).trim();
}

/** 按 uuid 取头像配色，同一 uuid 每次一致 */
function paletteOf(uuid) {
  let hash = 0;
  for (let index = 0; index < uuid.length; index += 1) {
    hash = (hash * 31 + uuid.charCodeAt(index)) >>> 0;
  }
  return AVATAR_PALETTE[hash % AVATAR_PALETTE.length];
}

/** 预览里的客户端设置：字段与启动器 ClientConfig 一致，顶栏取当前三态开关 */
function defaultClientConfig(topbar, template) {
  return {
    motdCard: true,
    motdInterval: 15,
    loginLockOn: false,
    loginLock: [],
    autoJoin: false,
    accountCheck: true,
    autoSaveNotice: true,
    autoEnterSave: false,
    commandNotice: true,
    autoJoinServer: "",
    animations: true,
    windowEffect: "none",
    windowOpacity: 85,
    motdServer: "",
    lockInstance: "",
    lockClient: false,
    customHome: template === "home",
    customHomeUrl: "",
    customHomeAutoUpdate: true,
    customCssOn: false,
    customCss: [],
    customPageOn: false,
    customPageId: "",
    customPages: [],
    topbar: topbar,
    musicOn: false,
    musicSource: "",
    programIcon: "",
  };
}

/**
 * 建一份预览假实现
 *
 * - options.template: demo 类型，只写进假客户端设置的 customHome；顶栏默认值由宿主按自定义主页面状态推
 * - options.instances: 假实例列表；默认空，保持启动器空实例状态
 * - options.notify: 发事件的回调，参数是 (事件名, payload)；组件预览接 @tauri-apps/api/event 的 emit
 * - options.unsupported: 未知命令的报错文案，参数是命令名
 *
 * # 返回值
 *
 * invoke 与顶栏开关的读写口
 */
export function createPreviewMocks(options) {
  const settings = options || {};
  const template = settings.template || "home";
  const notify = settings.notify || function () {};
  const unsupported = settings.unsupported || function (command) {
    return "Preview mock does not support this command: " + command;
  };
  const instances = Array.isArray(settings.instances) ? settings.instances : [];

  const state = {
    /** uuid -> AccountStoreDto */
    accounts: new Map(),
    /** 当前账户 uuid，null 表示未选 */
    currentUuid: null,
    /** .custom_config 的内存副本 */
    customConfig: "",
    /** 顶栏三态：null 自动 / true 显示 / false 隐藏 */
    topbar: {},
  };
  for (const key of TOPBAR_ITEMS) state.topbar[key] = null;

  /** 顶栏三态开关的当前值 */
  function topbar() {
    const copy = {};
    for (const key of TOPBAR_ITEMS) copy[key] = state.topbar[key];
    return copy;
  }

  /** 当前客户端设置；顶栏之外都是启动器默认值 */
  function clientConfig() {
    return defaultClientConfig(topbar(), template);
  }

  /** 组装一条自定义账户 DTO，字段口径同启动器 AccountStoreDto::from_login */
  function customAccount(args) {
    const uuid = clean(args.uuid);
    let server = clean(args.server);
    while (server.endsWith("/")) server = server.slice(0, -1);
    const customType = clean(args.customType);
    const palette = paletteOf(uuid);
    return {
      userName: clean(args.name),
      uuid: uuid,
      authType: "custom",
      customType: customType === "" ? null : customType,
      loginTime: loginTimeText(new Date()),
      avatarColor: "linear-gradient(135deg, " + palette[0] + ", " + palette[1] + ")",
      skin: palette[0],
      tokenStatus: "valid",
      server: server === "" ? null : server,
      ext1: server === "" ? null : server,
      ext2: customType === "" ? null : customType,
      canRefresh: false,
      canRelogin: false,
      canEdit: false,
    };
  }

  /** 账户列表视图，形状同 AccountStoreViewDto */
  function accountsView() {
    return {
      accounts: Array.from(state.accounts.values()),
      currentUuid: state.currentUuid,
      locked: false,
    };
  }

  /**
   * 调一条启动器命令
   *
   * - `command`: 命令名，与 Rust 函数名一致
   * - `args`: 参数对象，键名与 mml-ipc 一致
   *
   * # 返回值
   *
   * 命令结果；未识别的命令 reject
   */
  async function invoke(command, args) {
    const params = args || {};
    switch (command) {
      case "main_load_state":
        return { ok: true, error: null };
      case "main_get_instances":
        return instances.map(function (item) {
          return Object.assign({}, item);
        });
      case "main_get_running":
        return instances.filter(function (item) {
          return item.running;
        }).map(function (item) {
          return item.uuid;
        });
      case "main_launch_game":
        console.info("[mml-preview] main_launch_game", params.uuid);
        return undefined;
      case "main_stop_game":
        console.info("[mml-preview] main_stop_game", params.uuid);
        return undefined;
      // 没有可检查的内容时启动器也返回 null
      case "main_check_launch":
        return null;
      case "app_build_info":
        return { version: PREVIEW_VERSION, channel: "release" };
      case "window_open_window":
        console.info("[mml-preview] window_open_window", params.kind, params.instance === undefined || params.instance === null ? null : params.instance);
        return undefined;
      case "read_custom_config":
      case "read_cutsom_config":
        return state.customConfig;
      case "write_custom_config":
        state.customConfig = typeof params.data === "string" ? params.data : "";
        return undefined;
      case "account_get_accounts":
        return accountsView();
      case "account_add_custom_account": {
        const account = customAccount(params);
        state.accounts.set(account.uuid, account);
        if (!state.currentUuid) state.currentUuid = account.uuid;
        notify("account-change", null);
        return account;
      }
      case "account_set_current_account": {
        const uuid = clean(params.uuid);
        if (uuid === "") {
          state.currentUuid = null;
          notify("account-change", null);
          return true;
        }
        if (!state.accounts.has(uuid)) return false;
        state.currentUuid = uuid;
        notify("account-change", null);
        return true;
      }
      case "account_remove_account": {
        const uuid = clean(params.uuid);
        if (!state.accounts.delete(uuid)) return false;
        if (state.currentUuid === uuid) {
          const first = state.accounts.keys().next();
          state.currentUuid = first.done ? null : first.value;
        }
        notify("account-change", null);
        return true;
      }
      default:
        throw new Error(unsupported(command));
    }
  }

  /**
   * 写入顶栏三态开关并广播客户端设置
   *
   * - `patch`: 只给要改的项；true 显示 / false 隐藏 / 其它值按自动
   *
   * # 返回值
   *
   * 写入后的开关表
   */
  function setTopbar(patch) {
    if (patch && typeof patch === "object") {
      for (const key of TOPBAR_ITEMS) {
        if (!(key in patch)) continue;
        const value = patch[key];
        state.topbar[key] = value === true || value === false ? value : null;
      }
      notify("client-config-change", clientConfig());
    }
    return topbar();
  }

  return {
    invoke: invoke,
    setTopbar: setTopbar,
    topbar: topbar,
    clientConfig: clientConfig,
  };
}
