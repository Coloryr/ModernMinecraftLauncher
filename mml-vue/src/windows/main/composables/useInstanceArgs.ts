// 主窗口的实例启动参数：内存 / JVM 与游戏参数 / 服务器地址 / 代理等，经 IPC 读写核心实例配置。
//
// 两条约定：
// - `argsOf` 对**尚未加载**的实例返回骨架默认值并塞进 argsMap，模板可以直接读、不必到处判空；
// - 编辑走**防抖写回**：每个按键都写盘会产生大量 I/O，窗口内只发最后一次。
// - 编辑走**防抖写回**：每个按键都写盘会产生大量 I/O，窗口内只发最后一次。
import { ref, watch, type Ref } from "vue";

import { api } from "../../../lib/api";
import { t, tErr } from "../../../lib/i18n";
import { showError } from "../../../lib/errorDialog";

import type { InstanceArgsDto, InstanceInfoDto } from "../../../lib/bindings";

/** 写回后端的防抖窗口，单位 ms */
const SAVE_DEBOUNCE = 600;

/** 未加载时的骨架默认值，字段与后端 InstanceArgsDto 一一对应 */
const ARGS_DEFAULTS: InstanceArgsDto = {
  memory: 4096,
  minMemory: 512,
  fullscreen: false,
  width: 1280,
  height: 720,
  // 骨架值也按"跟随全局"来：真值没拉回来之前，界面上显示的就是这一档
  memoryInherit: true,
  windowInherit: true,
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
  mmlEnv: true,
  colorasm: false,
  lang: "zh_cn",
  logEncoding: "utf8",
  preEnabled: false,
  preCmd: "",
  postEnabled: false,
  postCmd: "",
  proxyIp: "",
  proxyPort: 1080,
  proxyUser: "",
  proxyPass: "",
  serverIp: "",
  serverPort: 25565,
  joinServer: false,
};

/**
 * 主窗口的实例启动参数状态
 *
 * - `selected`: 当前选中实例；参数按实例 uuid 分别缓存
 *
 * # 返回值
 *
 * - `argsMap`: 实例 uuid → 启动参数
 * - `argsLoaded`: 实例 uuid → 是否已从后端拉到真实值
 * - `argsOf`: 取某实例的参数，未加载时先落一份骨架默认值
 * - `loadArgs`: 拉取某实例的参数并覆盖骨架值
 * - `updateArgs`: 更新参数并防抖写回后端
 * - `patchArgs`: 只改部分字段，内部转 `updateArgs`
 * - `onServerIp` / `onServerJoin`: 服务器地址与"启动时加入"两个输入的写入口
 */
export function useInstanceArgs(opts: { selected: Ref<InstanceInfoDto | null> }) {
  const { selected } = opts;

  const argsMap = ref<Record<string, InstanceArgsDto>>({});
  const argsLoaded = ref<Record<string, boolean>>({});

  /** 取实例参数，未加载时先落一份骨架默认值 */
  function argsOf(uuid: string): InstanceArgsDto {
    if (!argsMap.value[uuid]) {
      argsMap.value[uuid] = { ...ARGS_DEFAULTS };
    }
    return argsMap.value[uuid];
  }

  async function loadArgs(uuid: string) {
    try {
      argsMap.value[uuid] = await api.getInstanceArgs(uuid);
      argsLoaded.value[uuid] = true;
    } catch {
      showError(t("args.loadFailed"));
    }
  }

  // 切换选中实例后拉取该实例的启动参数
  watch(
    () => selected.value?.uuid,
    (uuid) => {
      if (uuid && !argsLoaded.value[uuid]) loadArgs(uuid);
    },
    { immediate: true },
  );

  // 每个实例各一个定时器：共用一个的话，快速切换实例并各改一处时，前一个实例的写回会被取消
  const argsSaveTimers = new Map<string, ReturnType<typeof setTimeout>>();

  /**
   * 更新参数并防抖写回后端
   *
   * 注意**故意不做卸载清理**：窗口 / 页面关掉时若还有待写回的一次编辑，
   * 让定时器照常跑完才是对的 —— 清掉它就等于把用户刚改的设置丢了。
   *
   * - `v`: 该实例的整份启动参数
   */
  function updateArgs(v: InstanceArgsDto) {
    const uuid = selected.value?.uuid;
    if (!uuid) return;
    argsMap.value[uuid] = v;
    const pending = argsSaveTimers.get(uuid);
    if (pending) clearTimeout(pending);
    argsSaveTimers.set(
      uuid,
      setTimeout(() => {
        argsSaveTimers.delete(uuid);
        api.updateInstanceArgs(uuid, argsMap.value[uuid]).catch((e) => showError(tErr(e)));
      }, SAVE_DEBOUNCE),
    );
  }

  /** 只改部分字段，经 updateArgs 防抖写回 */
  function patchArgs(patch: Partial<InstanceArgsDto>) {
    if (selected.value) updateArgs({ ...argsOf(selected.value.uuid), ...patch });
  }

  function onServerIp(value: string) {
    patchArgs({ serverIp: value });
  }

  function onServerJoin(checked: boolean) {
    patchArgs({ joinServer: checked });
  }

  return {
    argsMap,
    argsLoaded,
    argsOf,
    loadArgs,
    updateArgs,
    patchArgs,
    onServerIp,
    onServerJoin,
  };
}
