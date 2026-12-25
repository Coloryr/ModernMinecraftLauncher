<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import BaseSwitch from "../../components/ui/BaseSwitch.vue";
import LocalGameItem from "./LocalGameItem.vue";
import TabRail from "../../components/ui/TabRail.vue";
import {
  commands,
  type LobbyCustomFrpDto,
  type LobbyFrpAccountDto,
  type LobbyFrpCreateDto,
  type LobbyFrpNodeDto,
  type LobbyLocalGameDto,
  type LobbyTunnelDto,
  type LobbyViewDto,
} from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";
import { isTauri, multiWindow, prepareLobby, releaseLobby } from "../windowManager";
import { copyText } from "../../lib/clipboard";

/** 请求关闭本窗口 */
defineEmits<{ (e: "close"): void }>();

/** 左侧导航：本地游戏 / 陶瓦联机（建房与加入都在这一页）/ 三个 FRP 页面 / FRP 进程 */
type LobbySection = "local" | "terracotta" | "natfrp" | "openfrp" | "custom" | "process";
const section = ref<LobbySection>("local");
/** 左侧导航条目，顺序即显示顺序 */
const SECTIONS: {
  id: LobbySection;
  label: string;
  desc: string;
  icon: "play" | "download" | "globe" | "sliders" | "terminal";
}[] = [
  { id: "local", label: "lobby.localTitle", desc: "lobby.localDesc", icon: "play" },
  { id: "terracotta", label: "lobby.terracotta", desc: "lobby.terracottaDesc", icon: "download" },
  { id: "natfrp", label: "lobby.frp.natfrp", desc: "lobby.frp.natfrpDesc", icon: "globe" },
  { id: "openfrp", label: "lobby.frp.openfrp", desc: "lobby.frp.openfrpDesc", icon: "globe" },
  { id: "custom", label: "lobby.frp.custom", desc: "lobby.frp.customDesc", icon: "sliders" },
  { id: "process", label: "lobby.frp.process", desc: "lobby.frp.processDesc", icon: "terminal" },
];
/** NATFRP 账户访问密钥 */
const natfrpToken = ref("");
/** OpenFRP 登录后的 Authorization */
const openfrpAuth = ref("");
/** NATFRP 隧道列表 */
const natfrpTunnels = ref<LobbyTunnelDto[]>([]);
/** OpenFRP 隧道列表 */
const openfrpTunnels = ref<LobbyTunnelDto[]>([]);
/** 两个平台是否已经拉过隧道列表，用来区分"还没拉"与"拉到了空" */
const natfrpLoaded = ref(false);
const openfrpLoaded = ref(false);
/** 自定义 frpc 配置 */
const customConfig = ref("");
const view = ref<LobbyViewDto | null>(null);
const room = ref("");
const selectedNodes = ref<string[]>([]);
const busy = ref(false);
const loading = ref(true);
/** 上次进入大厅失败的提示；空串表示没有失败 */
const loadError = ref("");
/** 本机实时检测到的局域网游戏 */
const localGames = computed(() => view.value?.localGames ?? []);
/** 实时扫描是否开着 */
const scanningLocal = computed(() => view.value?.localScanning ?? false);
/** frpc 是否在跑；「FRP 进程」只在它跑起来后才出现 */
const frpRunning = computed(() => view.value?.frp.running ?? false);

/** 进程页的运行状态：映射的隧道带上通道 id，自定义来源只写来源 */
const frpRunningText = computed(() => {
  if (!frpRunning.value) return t("lobby.frp.notRunning");
  const kind = t(`lobby.frp.kind.${view.value?.frp.kind ?? ""}`);
  const tunnel = view.value?.frp.tunnel ?? "";
  return t(tunnel ? "lobby.frp.runningTunnel" : "lobby.frp.running", { kind, tunnel });
});
/** 外网地址弹窗 */
const addressOpen = ref(false);
/** 上次提示过的地址，同一地址不重复弹 */
let addressShown = "";

/** 标签栏条目：标题与说明随语言切换；进程页只在有 frpc 在跑时出现 */
const railItems = computed(() =>
  SECTIONS.filter((item) => item.id !== "process" || frpRunning.value).map((item) => ({
    id: item.id,
    icon: item.icon,
    label: t(item.label),
    desc: t(item.desc),
  })),
);
let active = false;
let generation = 0;
let timer: ReturnType<typeof setTimeout> | undefined;

/** 后端大厅状态机当前状态；拿不到快照时按 stopped 处理 */
const state = computed(() => view.value?.state.state || "stopped");
/** 处于可建房 / 可加入的等待态 */
const waiting = computed(() => state.value === "waiting");
/** 状态机文案，键为 lobby.state.* */
const stateText = computed(() => t(`lobby.state.${state.value}`));

/** NATFRP 节点列表，创建隧道时选一个 */
const natfrpNodes = ref<LobbyFrpNodeDto[]>([]);
/** NATFRP 账户信息：用户组等级决定能不能用 VIP 节点 */
const natfrpAccount = ref<LobbyFrpAccountDto | null>(null);
/** OpenFRP 节点列表 */
const openfrpNodes = ref<LobbyFrpNodeDto[]>([]);
/** OpenFRP 账户信息 */
const openfrpAccount = ref<LobbyFrpAccountDto | null>(null);
/** 两个平台各自选中的节点 id */
const createNode = ref(0);
const openfrpNode = ref(0);
/** 正在创建隧道 */
const creating = ref(false);
/** 节点延迟，单位毫秒，0 表示超时；键是节点 id */
const nodeLatency = ref<Record<number, number>>({});
const openfrpLatency = ref<Record<number, number>>({});
/** 正在测延迟 */
const pinging = ref(false);
/** 正在等浏览器完成 OpenFrp 授权：登录按钮转圈，直到拿到凭据或超时 */
const loggingIn = ref(false);
/** 正在刷新账户的平台：对应的「刷新账户」按钮转圈 */
const refreshingAccount = ref<"natfrp" | "openfrp" | "">("");
/** 正在拉隧道的平台：对应的「获取隧道」按钮转圈 */
const fetchingKind = ref<"natfrp" | "openfrp" | "">("");

/** 能建隧道的节点按 VIP 等级分组；组内保持接口给的 id 顺序 */
function groupNodes(list: LobbyFrpNodeDto[]) {
  const groups = new Map<number, LobbyFrpNodeDto[]>();
  for (const node of list) {
    if (!node.creatable) continue;
    const bucket = groups.get(node.vip) ?? [];
    bucket.push(node);
    groups.set(node.vip, bucket);
  }
  return [...groups.entries()]
    .sort(([left], [right]) => left - right)
    .map(([vip, nodes]) => ({ vip, nodes }));
}

const nodeGroups = computed(() => groupNodes(natfrpNodes.value));
const openfrpNodeGroups = computed(() => groupNodes(openfrpNodes.value));

/** 隧道固定连本机 25565，和「本地游戏」的实时扫描没有关系 */
const tunnelPort = 25565;

/** 自定义 FRP 条目 */
const customEntries = ref<LobbyCustomFrpDto[]>([]);
/** 条目是否已经载入过 */
const customLoaded = ref(false);
/** 表单：正在编辑的条目 id，空串表示新增 */
const customId = ref("");
/** 条目弹窗是否打开：添加 / 编辑 / 直接填配置都收在同一个弹窗里 */
const customFormOpen = ref(false);
/** 弹窗里的输入方式：form = 传统表单，advanced = 直接填 frpc 配置 */
const customMode = ref<"form" | "advanced">("form");
const customName = ref("");
const customServer = ref("");
const customServerPort = ref<number | string>(7000);
const customToken = ref("");
const customRemotePort = ref<number | string>("");
const savingCustom = ref(false);

/** 表单能不能保存：地址与两个端口都要填 */
const canSaveCustom = computed(
  () =>
    customServer.value.trim() !== "" &&
    Number(customServerPort.value) > 0 &&
    Number(customRemotePort.value) > 0,
);

/** 账户等级能不能用这个节点：等级不够的 VIP 节点在下拉里禁用 */
function allowedFor(account: LobbyFrpAccountDto | null, node: LobbyFrpNodeDto) {
  if (!account) return true;
  return node.vip <= account.level;
}

/** 节点延迟文案；没测过返回空串 */
function latencyOf(map: Record<number, number>, id: number) {
  const value = map[id];
  if (value === undefined) return "";
  return value > 0 ? t("lobby.frp.latencyMs", { ms: value }) : t("lobby.frp.latencyTimeout");
}

/** 下拉选项文案：名称、延迟，锁住的节点补一句要求 */
function labelFor(node: LobbyFrpNodeDto, latency: string, allowed: boolean, required: string) {
  const parts = [node.name];
  if (latency) parts.push(latency);
  if (!allowed) parts.push(required);
  return parts.join(" · ");
}

function nodeOptionLabel(node: LobbyFrpNodeDto) {
  return labelFor(
    node,
    latencyOf(nodeLatency.value, node.id),
    allowedFor(natfrpAccount.value, node),
    t("lobby.frp.nodeVipRequired", { level: node.vip }),
  );
}

/** OpenFrp 的节点档位只有普通 / VIP / SVIP 三档，2 即 SVIP */
function openfrpNeedLabel(level: number) {
  return t(level >= 2 ? "lobby.frp.nodeNeedSvip" : "lobby.frp.nodeNeedVip");
}

/** OpenFrp 节点分组标题，与档位文案同一口径 */
function openfrpGroupLabel(level: number) {
  return t(level >= 2 ? "lobby.frp.nodeGroupSvipTier" : "lobby.frp.nodeGroupVipTier");
}

function openfrpNodeLabel(node: LobbyFrpNodeDto) {
  return labelFor(
    node,
    latencyOf(openfrpLatency.value, node.id),
    allowedFor(openfrpAccount.value, node),
    openfrpNeedLabel(node.vip),
  );
}

/** 选好节点、且账户能用它就能建，其余参数由本机端口自动填 */
const canCreate = computed(() => {
  const node = natfrpNodes.value.find((item) => item.id === createNode.value);
  return (
    !busy.value &&
    !creating.value &&
    natfrpToken.value.trim() !== "" &&
    node !== undefined &&
    allowedFor(natfrpAccount.value, node)
  );
});

const canCreateOpenfrp = computed(() => {
  const node = openfrpNodes.value.find((item) => item.id === openfrpNode.value);
  return (
    !busy.value &&
    !creating.value &&
    openfrpAuth.value.trim() !== "" &&
    node !== undefined &&
    allowedFor(openfrpAccount.value, node)
  );
});

/** 节点 / 账户变了就把选择回落到第一个能用的，避免下拉显示第一项但模型值还是 0 */
function autoSelect(
  list: LobbyFrpNodeDto[],
  selected: { value: number },
  account: LobbyFrpAccountDto | null,
) {
  const usable = list.filter((node) => allowedFor(account, node));
  if (!usable.some((node) => node.id === selected.value)) {
    selected.value = usable[0]?.id ?? 0;
  }
}

watch([nodeGroups, natfrpAccount], () => autoSelect(natfrpNodes.value, createNode, natfrpAccount.value));
watch([openfrpNodeGroups, openfrpAccount], () =>
  autoSelect(openfrpNodes.value, openfrpNode, openfrpAccount.value),
);

/** 检测一批节点的延迟，按节点 id 记下来 */
async function pingList(list: LobbyFrpNodeDto[], target: { value: Record<number, number> }) {
  if (!list.length || pinging.value) return;
  pinging.value = true;
  try {
    const pings = await commands.lobby.frpPing(list.map((node) => node.host));
    const next: Record<number, number> = {};
    list.forEach((node, index) => {
      // 平台不给地址的节点没有延迟可测，空着比显示「超时」准确
      if (!node.host) return;
      next[node.id] = pings[index] ?? 0;
    });
    target.value = next;
  } catch {
    /* 延迟只是参考，测不到就不显示 */
  } finally {
    pinging.value = false;
  }
}

function pingNodes() {
  return pingList(natfrpNodes.value, nodeLatency);
}

function pingOpenfrpNodes() {
  return pingList(openfrpNodes.value, openfrpLatency);
}

/**
 * 应用一帧大厅快照
 *
 * - `next`: 后端返回的最新快照
 *
 * 轮询请求可能乱序回来，旧会话或旧状态的一帧直接丢掉，免得界面倒退。
 */
function applyView(next: LobbyViewDto) {
  const previous = view.value;
  if (previous && next.sessionGeneration < previous.sessionGeneration) return;
  // 同一会话中的慢轮询不能覆盖更新的房间状态。
  if (previous && next.sessionGeneration === previous.sessionGeneration && next.state.index < previous.state.index) {
    next.state = previous.state;
  }
  if (!previous?.nodes.length && next.nodes.length) selectedNodes.value = [...next.nodes];
  else selectedNodes.value = selectedNodes.value.filter((node) => next.nodes.includes(node));
  view.value = next;
}

/**
 * 轮询一次大厅状态，结束后再排下一轮
 *
 * - `ticket`: 本次激活的世代号，与 generation 不符说明页面已切走或换过会话，直接停
 */
async function poll(ticket: number) {
  if (!active || ticket !== generation) return;
  try {
    const next = await commands.lobby.status();
    if (active && ticket === generation) { applyView(next);  }
  } catch (cause) {
    if (active && ticket === generation) showError(tErr(cause));
  } finally {
    if (active && ticket === generation) timer = setTimeout(() => void poll(ticket), 700);
  }
}

/** 页面激活：准备大厅会话、拉实例列表，然后开始轮询 */
async function activate() {
  if (active) return;
  active = true;
  const ticket = ++generation;
  loading.value = true;
  loadError.value = "";
  view.value = null;
  busy.value = false;
  try {
    if (!isTauri()) throw new Error(t("lobby.desktopOnly"));
    const prepared = await prepareLobby();
    if (!active || ticket !== generation) return;
    applyView(prepared);
    await loadFrpKeys();
    void poll(ticket);
  } catch (cause) {
    if (active && ticket === generation) loadError.value = tErr(cause);
  } finally {
    if (active && ticket === generation) loading.value = false;
  }
}

/** 验证失败后重试：清掉上一次的激活态，再走一遍激活流程 */
function retryActivate() {
  if (loading.value) return;
  active = false;
  void activate();
}

/** 页面离开：停轮询、作废在途请求，单窗口模式下释放大厅会话 */
function deactivate() {
  if (!active) return;
  active = false;
  generation++;
  clearTimeout(timer);
  void saveFrpKeys();
  // 真实窗口由 Rust 关闭事件收尾，单窗口页面由离开动作释放。
  if (!multiWindow.value && isTauri()) releaseLobby();
}

/**
 * 执行一个大厅操作，随后刷新一次快照
 *
 * - `operation`: 要执行的后端命令
 *
 * # 返回值
 *
 * 成功返回 `true`；失败已弹错误框，返回 `false`
 */
async function run(operation: () => Promise<unknown>): Promise<boolean> {
  if (busy.value) return false;
  const ticket = generation;
  busy.value = true;
  try {
    await operation();
    const next = await commands.lobby.status();
    if (active && ticket === generation) applyView(next);
    return true;
  } catch (cause) {
    if (active && ticket === generation) {
      showError(tErr(cause));
    }
    return false;
  } finally {
    if (active && ticket === generation) busy.value = false;
  }
}

/**
 * 房间操作：建房 / 加入 / 离开
 *
 * - `action`: 后端认识的房间动作名
 */
function roomAction(action: string) {
  return run(() => commands.lobby.roomAction(action, room.value.trim(), selectedNodes.value));
}

/**
 * 开 / 关本机实时扫描
 *
 * - `enable`: 新的开关状态
 */
function toggleLocalScan(enable: boolean) {
  return run(() => commands.lobby.localScan(enable));
}

/** 复制 frpc 运行日志，方便贴出来排查 */
async function copyLog() {
  const text = view.value?.frp.log.join("\n") ?? "";
  if (!text) return;
  if (await copyText(text)) showToast(t("account.copied"));
  else showError(t("account.copyFail"));
}

/** 下载并校验陶瓦，不启动；装好后再由用户点「启动陶瓦」 */
function install() {
  return run(() => commands.lobby.install());
}

/** 启动（或按需重新拉起）陶瓦，装好后直接启动，不再弹确认 */
function start() {
  return run(() => commands.lobby.start());
}

/**
 * 获取某个平台的隧道列表
 *
 * NATFRP 顺带把节点列表与账户信息也拉回来：节点按 VIP 等级分组，账户等级决定哪些能用。
 *
 * - `kind`: natfrp / openfrp
 */
async function fetchTunnels(kind: "natfrp" | "openfrp") {
  if (busy.value) return;
  const credential = kind === "natfrp" ? natfrpToken.value.trim() : openfrpAuth.value.trim();
  if (!credential) return;
  busy.value = true;
  fetchingKind.value = kind;
  try {
    // 只给 OpenFrp 密钥时节点与账户接口用不了，只拉隧道
    if (kind === "openfrp" && openfrpTokenMode.value) {
      openfrpTunnels.value = await commands.lobby.frpTunnels(kind, credential);
      openfrpLoaded.value = true;
      return;
    }
    const [list, nodes, account] = await Promise.all([
      commands.lobby.frpTunnels(kind, credential),
      commands.lobby.frpNodes(kind, credential),
      commands.lobby.frpAccount(kind, credential),
    ]);
    if (kind === "natfrp") {
      natfrpTunnels.value = list;
      natfrpNodes.value = nodes;
      natfrpAccount.value = account;
      natfrpLoaded.value = true;
      void pingNodes();
    } else {
      openfrpTunnels.value = list;
      openfrpNodes.value = nodes;
      openfrpAccount.value = account;
      openfrpLoaded.value = true;
      void pingOpenfrpNodes();
    }
  } catch (cause) {
    showError(tErr(cause));
  } finally {
    busy.value = false;
    fetchingKind.value = "";
  }
}

/**
 * 重新拉一次账户信息，不重拉隧道与节点
 *
 * - `kind`: natfrp / openfrp
 */
async function refreshAccount(kind: "natfrp" | "openfrp") {
  if (busy.value) return;
  const credential = kind === "natfrp" ? natfrpToken.value.trim() : openfrpAuth.value.trim();
  if (!credential) return;
  busy.value = true;
  refreshingAccount.value = kind;
  try {
    const account = await commands.lobby.frpAccount(kind, credential);
    if (kind === "natfrp") natfrpAccount.value = account;
    else openfrpAccount.value = account;
  } catch (cause) {
    showError(tErr(cause));
  } finally {
    busy.value = false;
    refreshingAccount.value = "";
  }
}

/** 映射前待选本地游戏的动作；点一条游戏时把端口交给它 */
const mapPick = ref<{ apply: (port: number) => void } | null>(null);

/**
 * 真正发起映射
 *
 * - `kind`: natfrp / openfrp
 * - `tunnel`: 选中的隧道
 * - `localPort`: 本地游戏端口，null 表示沿用隧道自己的本地端口
 */
function doMap(kind: "natfrp" | "openfrp", tunnel: LobbyTunnelDto, localPort: number | null) {
  const credential = kind === "natfrp" ? natfrpToken.value.trim() : openfrpAuth.value.trim();
  // 取配置与下载 frpc 都要时间，先给一句"在做了"，不然点完像没反应
  showToast(t("lobby.frp.mapping"));
  return run(() => commands.lobby.frpMap(kind, credential, tunnel.id, localPort));
}

/**
 * 映射一条隧道：本机有几个本地游戏就带着它的端口，多个时先让用户选
 *
 * OpenFRP 用简易启动，本地端口由平台上的隧道决定，这里不传。
 *
 * - `kind`: natfrp / openfrp
 * - `tunnel`: 选中的隧道
 */
function mapTunnel(kind: "natfrp" | "openfrp", tunnel: LobbyTunnelDto) {
  // OpenFRP 的本地端口由平台隧道决定，这里不传
  const map = (port: number | null) =>
    doMap(kind, tunnel, kind === "openfrp" ? null : port);
  if (kind === "openfrp" || !localGames.value.length) return map(null);
  if (localGames.value.length === 1) return map(localGames.value[0].port);
  mapPick.value = { apply: (port) => void map(port) };
}

/**
 * 选中的本地游戏：映射到它的端口
 *
 * - `game`: 用户选的本地游戏
 */
function pickMapGame(game: LobbyLocalGameDto) {
  const pending = mapPick.value;
  if (!pending) return;
  mapPick.value = null;
  pending.apply(game.port);
}

/** 待确认删除的隧道，带上是哪个平台 */
const deletePick = ref<{ kind: "natfrp" | "openfrp"; tunnel: LobbyTunnelDto } | null>(null);

/** 删除确认后真正执行，成功后用返回的列表刷新 */
async function removeTunnel() {
  const pending = deletePick.value;
  if (!pending || busy.value) return;
  const credential =
    pending.kind === "natfrp" ? natfrpToken.value.trim() : openfrpAuth.value.trim();
  if (!credential) return;
  busy.value = true;
  try {
    const list = await commands.lobby.frpDelete(pending.kind, credential, pending.tunnel.id);
    if (pending.kind === "natfrp") {
      natfrpTunnels.value = list;
      natfrpLoaded.value = true;
    } else {
      openfrpTunnels.value = list;
      openfrpLoaded.value = true;
    }
    deletePick.value = null;
    showToast(t("lobby.frp.deleted", { name: pending.tunnel.name }));
  } catch (cause) {
    showError(tErr(cause));
  } finally {
    busy.value = false;
  }
}

/** 本地保存的 FRP 凭据是否已经载入 */
let keysLoaded = false;

/** 载入本地保存的 FRP 凭据，只在第一次进大厅时读一次 */
async function loadFrpKeys() {
  if (keysLoaded) return;
  keysLoaded = true;
  try {
    const keys = await commands.lobby.frpKeys();
    if (!natfrpToken.value) natfrpToken.value = keys.natfrp;
    if (!openfrpAuth.value) openfrpAuth.value = keys.openfrp;
  } catch {
    /* 读不到就当没保存过 */
  }
}

/** 打开浏览器完成 OpenFrp 登录，成功后填进凭据并拉一次隧道 */
async function loginOpenfrp() {
  if (busy.value) return;
  busy.value = true;
  loggingIn.value = true;
  try {
    const authorization = await commands.lobby.frpLogin();
    openfrpAuth.value = authorization;
    await commands.lobby.frpKeysSave(natfrpToken.value, authorization);
    showToast(t("lobby.frp.loginOk"));
    // 登录本身占着 busy，先放开，否则 fetchTunnels 会被它挡回去、什么也不拉
    busy.value = false;
    await fetchTunnels("openfrp");
  } catch (cause) {
    showError(tErr(cause));
  } finally {
    busy.value = false;
    loggingIn.value = false;
  }
}

/** OpenFRP 只填了密钥（16 进制）：只能拉隧道与映射，账户 / 节点 / 建删都要登录凭据 */
const openfrpTokenMode = computed(() => {
  const value = openfrpAuth.value.trim();
  return value.length >= 16 && value.length <= 64 && /^[0-9a-f]+$/i.test(value);
});

/** 把两个凭据写回本地文件，与账户数据库同目录；填完后就自动拉一次隧道 */
async function saveFrpKeys() {
  try {
    await commands.lobby.frpKeysSave(natfrpToken.value, openfrpAuth.value);
  } catch (cause) {
    showError(tErr(cause));
  }
  // 离开大厅时只保存，不再发请求
  if (!active) return;
  if (section.value === "natfrp" && natfrpToken.value.trim() && !natfrpLoaded.value) {
    void fetchTunnels("natfrp");
  } else if (section.value === "openfrp" && openfrpAuth.value.trim() && !openfrpLoaded.value) {
    void fetchTunnels("openfrp");
  }
}

/**
 * 用当前选中的节点建一条 TCP 隧道
 *
 * 平台要求隧道名是 3–20 位字母、数字或下划线，所以按「mml_端口_随机」生成；
 * 本地端口固定 25565，和「本地游戏」的实时扫描无关。
 *
 * - `kind`: natfrp / openfrp
 */
async function createTunnel(kind: "natfrp" | "openfrp") {
  const credential = kind === "natfrp" ? natfrpToken.value.trim() : openfrpAuth.value.trim();
  const node = kind === "natfrp" ? createNode.value : openfrpNode.value;
  if (!credential || !node || busy.value || creating.value) return;
  const suffix = Math.random().toString(36).slice(2, 6).padEnd(4, "0");
  const tunnel: LobbyFrpCreateDto = {
    name: `mml_${tunnelPort}_${suffix}`.slice(0, 20),
    kind: "tcp",
    node,
    localIp: "127.0.0.1",
    localPort: tunnelPort,
    remote: "",
    note: "",
  };
  creating.value = true;
  try {
    const list = await commands.lobby.frpCreate(kind, credential, tunnel);
    if (kind === "natfrp") {
      natfrpTunnels.value = list;
      natfrpLoaded.value = true;
    } else {
      openfrpTunnels.value = list;
      openfrpLoaded.value = true;
    }
    showToast(t("lobby.frp.created", { name: tunnel.name }));
  } catch (cause) {
    showError(tErr(cause));
  } finally {
    creating.value = false;
  }
}

/** 用当前配置文本启动自定义 frpc，frpc 会在启动前自动下载 */
function startFrpc() {
  return run(() => commands.lobby.frpStart("custom", customConfig.value));
}

/** 从弹窗里的高级配置启动 frpc：成功才收弹窗，失败留着配置好改 */
async function startAdvancedFrpc() {
  if (await startFrpc()) closeCustomForm();
}

/** 拉一次自定义条目 */
async function loadCustom() {
  try {
    customEntries.value = await commands.lobby.frpCustomList();
    customLoaded.value = true;
  } catch (cause) {
    showError(tErr(cause));
  }
}

/** 打开新增条目弹窗：先清成空表单，输入方式回到传统 */
function openCustomAdd() {
  resetCustomForm();
  customMode.value = "form";
  customFormOpen.value = true;
}

/** 关闭条目弹窗并清掉表单 */
function closeCustomForm() {
  customFormOpen.value = false;
  customMode.value = "form";
  resetCustomForm();
}

/** 表单回到新增状态 */
function resetCustomForm() {
  customId.value = "";
  customName.value = "";
  customServer.value = "";
  customServerPort.value = 7000;
  customToken.value = "";
  customRemotePort.value = "";
}

/** 把一条条目填进弹窗表单并打开 */
function editCustom(entry: LobbyCustomFrpDto) {
  customId.value = entry.id;
  customName.value = entry.name;
  customServer.value = entry.server;
  customServerPort.value = entry.serverPort;
  customToken.value = entry.token;
  customRemotePort.value = entry.remotePort;
  // 编辑已有条目只改表单字段，不走直接填配置
  customMode.value = "form";
  customFormOpen.value = true;
}

/** 新增或更新条目 */
async function saveCustom() {
  if (!canSaveCustom.value || savingCustom.value) return;
  savingCustom.value = true;
  try {
    const updating = customId.value !== "";
    customEntries.value = await commands.lobby.frpCustomSave({
      id: customId.value,
      name: customName.value.trim(),
      server: customServer.value.trim(),
      serverPort: Number(customServerPort.value),
      token: customToken.value.trim(),
      remotePort: Number(customRemotePort.value),
    });
    showToast(t(updating ? "lobby.frp.customUpdated" : "lobby.frp.customSaved"));
    closeCustomForm();
  } catch (cause) {
    showError(tErr(cause));
  } finally {
    savingCustom.value = false;
  }
}

/** 删除条目 */
async function removeCustom(entry: LobbyCustomFrpDto) {
  if (busy.value) return;
  try {
    customEntries.value = await commands.lobby.frpCustomRemove(entry.id);
    if (customId.value === entry.id) closeCustomForm();
    showToast(t("lobby.frp.customRemoved"));
  } catch (cause) {
    showError(tErr(cause));
  }
}

/** 映射一条自定义条目：配置由后端按条目生成，本地端口跟着本机游戏走 */
function mapCustom(entry: LobbyCustomFrpDto) {
  const map = (port: number | null) => {
    showToast(t("lobby.frp.mapping"));
    return run(() => commands.lobby.frpCustomMap(entry.id, port));
  };
  if (!localGames.value.length) return map(null);
  if (localGames.value.length === 1) return map(localGames.value[0].port);
  mapPick.value = { apply: (port) => void map(port) };
}

/** 停止 frpc */
function stopFrpc() {
  return run(() => commands.lobby.frpStop());
}

// 换凭据就丢掉旧的隧道列表，免得拿另一个账户的隧道去映射
watch(natfrpToken, () => {
  natfrpLoaded.value = false;
  natfrpTunnels.value = [];
  natfrpNodes.value = [];
  natfrpAccount.value = null;
  createNode.value = 0;
});
watch(openfrpAuth, () => {
  openfrpLoaded.value = false;
  openfrpTunnels.value = [];
  openfrpNodes.value = [];
  openfrpAccount.value = null;
  openfrpNode.value = 0;
});

// 切到 FRP 页就自动拉一次：NATFRP 连带节点与账户，省得再点「获取隧道」
watch(section, (now) => {
  if (now === "natfrp" && natfrpToken.value.trim() && !natfrpLoaded.value) {
    void fetchTunnels("natfrp");
  } else if (now === "openfrp" && openfrpAuth.value.trim() && !openfrpLoaded.value) {
    void fetchTunnels("openfrp");
  } else if (now === "custom" && !customLoaded.value) {
    void loadCustom();
  }
  // 离开自定义页时弹窗收掉，别让它留在别的页面上
  if (now !== "custom" && customFormOpen.value) closeCustomForm();
});

// 进程退出后离开「FRP 进程」页，别的页不跟着跳
watch(frpRunning, (running) => {
  if (!running && section.value === "process") section.value = "custom";
});

// frpc 报出外网地址后弹一次；同一地址不重复弹，重新启动后可以再弹
watch(
  () => [view.value?.frp.running, view.value?.frp.address] as const,
  ([running, address]) => {
    if (!running) {
      addressShown = "";
      addressOpen.value = false;
      return;
    }
    if (address && address !== addressShown) {
      addressShown = address;
      addressOpen.value = true;
    }
  },
);

/**
 * 复制房间码 / 地址到剪贴板
 *
 * - `value`: 要复制的文本
 */
async function copy(value: string) {
  if (await copyText(value)) showToast(t("account.copied"));
  else showError(t("account.copyFail"));
}

onMounted(activate);
onBeforeUnmount(deactivate);
</script>

<template>
  <WindowFrame enter=":scope > *" :title="t('winTitle.lobby')" body-fill body-flush @close="$emit('close')">
    <template #head-right>
      <span v-if="view?.account" class="lobby-account" v-tip="t('lobby.accountLocked')">{{ view.account }}</span>
    </template>

    <div class="lobby-layout flex min-h-0 flex-1">
      <TabRail v-if="view && !loading" v-model="section" :items="railItems" />

      <div class="lobby-content min-w-0 flex-1 overflow-y-scroll [scrollbar-gutter:stable]">
        <div class="page-scope flex min-h-full w-full flex-col gap-3.5 pb-[22px] pl-[26px] pr-[17px] pt-[22px]">
          <div v-if="loading" class="flex flex-1 items-center justify-center" role="status">
            <p class="empty-tip">{{ t('lobby.verifying') }}</p>
          </div>
          <!-- 验证失败不关窗、不丢页面：就地给原因和重试，免得要重新点一次大厅入口 -->
          <div v-else-if="!view" class="flex flex-1 flex-col items-center justify-center gap-3">
            <p class="empty-tip" role="alert">{{ loadError || t('lobby.verifyFailed') }}</p>
            <BaseButton variant="primary" @click="retryActivate">{{ t('lobby.retry') }}</BaseButton>
          </div>

          <template v-if="view && !loading">
            <template v-if="section === 'local'">
              <!-- 这一页只有一列内容：不套小分组标题，实时扫描开关直接放页面头右端 -->
              <div class="flex items-start justify-between gap-3">
                <header class="page-head">
                  <h2 class="page-title">{{ t('lobby.localTitle') }}</h2>
                  <p class="page-sub">{{ t('lobby.localDesc') }}</p>
                </header>
                <div class="flex shrink-0 items-center gap-2">
                  <span class="text-meta text-dim">{{ t('lobby.localScanSwitch') }}</span>
                  <BaseSwitch :model-value="scanningLocal" :disabled="busy" :aria-label="t('lobby.localScanSwitch')"
                    @update:model-value="toggleLocalScan" />
                </div>
              </div>
              <!-- 没有扫到游戏时提示放在剩余区域正中间（横向、纵向都居中），有游戏才走列表 -->
              <div v-if="!localGames.length" class="flex flex-1 items-center justify-center">
                <p v-if="scanningLocal" class="empty-tip" role="status">{{ t('lobby.localScanning') }}</p>
                <p v-else class="empty-tip">{{ t('lobby.localScanOff') }}</p>
              </div>
              <div v-else class="flex flex-col gap-2.5">
                <LocalGameItem v-for="game in localGames" :key="game.port" :game="game" />
              </div>
            </template>

            <template v-else-if="section === 'terracotta'">
              <header class="page-head">
                <h2 class="page-title">{{ t('lobby.terracotta') }}</h2>
                <p class="page-sub">{{ t('lobby.terracottaDesc') }}</p>
              </header>

              <section v-if="!view.installed" class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.install') }}</h3>
                <div class="page-row">
                  <span class="text-body">{{ t('lobby.notInstalled') }}</span>
                  <BaseButton variant="accent" :disabled="busy || view.downloading" @click="install">
                    {{ t('lobby.install') }}
                  </BaseButton>
                </div>
                <div v-if="view.downloading" class="page-row">
                  <progress class="min-w-0 flex-1 accent-accent" max="100" :value="view.downloadPercent" />
                  <span class="text-body text-dim">{{ t('lobby.downloading', { percent: view.downloadPercent }) }}</span>
                </div>
              </section>

              <template v-else>
                <section class="page-group">
                  <h3 class="page-group-title">{{ t('lobby.terracotta') }}</h3>
                  <div class="page-row">
                    <div class="flex min-w-0 flex-col gap-1">
                      <span class="text-title font-semibold">{{ view.version || t('lobby.downloadHint') }}</span>
                      <span class="text-meta text-accent" role="status">{{ stateText }}</span>
                    </div>
                    <div class="flex flex-wrap items-center justify-end gap-2">
                      <!-- 没拿到房间码/地址时（扫描中、异常）当前房间分栏不显示，退出入口留在这里 -->
                      <BaseButton v-if="view.ready && !waiting && !view.state.room && !view.state.address"
                        :disabled="busy" @click="roomAction('leave')">
                        {{ t('lobby.leave') }}
                      </BaseButton>
                      <BaseButton :disabled="busy || view.downloading" @click="start">
                        {{ t(view.ready ? 'lobby.refreshNodes' : 'lobby.start') }}
                      </BaseButton>
                    </div>
                  </div>
                  <p v-if="view.state.exception !== null" class="page-hint text-red [overflow-wrap:anywhere]">{{ t(
                    `lobby.exception.${view.state.exception}`) }}</p>
                </section>

                <section class="page-group">
                  <h3 class="page-group-title">{{ t('lobby.group.room') }}</h3>
                  <div class="page-row">
                    <div class="flex min-w-0 flex-col gap-1">
                      <span class="text-title font-semibold">{{ t('lobby.host') }}</span>
                      <span class="page-hint">{{ localGames.length ? t('lobby.localReadyHint') : t('lobby.hostHint') }}</span>
                    </div>
                    <BaseButton :disabled="busy || !waiting" @click="roomAction('host')">{{ t('lobby.createRoom') }}
                    </BaseButton>
                  </div>
                  <div class="page-field">
                    <span class="text-title font-semibold">{{ t('lobby.join') }}</span>
                    <div class="flex flex-wrap items-center gap-2.5">
                      <input id="lobby-room" class="field-input min-w-0 flex-1"
                        v-model="room" maxlength="256" :disabled="busy || !waiting" :placeholder="t('lobby.roomCode')"
                        :aria-label="t('lobby.roomCode')" @keydown.enter="waiting && room.trim() && roomAction('join')" />
                      <BaseButton :disabled="busy || !waiting || !room.trim()" @click="roomAction('join')">{{
                        t('lobby.joinRoom') }}</BaseButton>
                    </div>
                  </div>
                </section>

                <section v-if="view.state.room || view.state.address" class="page-group">
                  <h3 class="page-group-title">{{ t('lobby.currentRoom') }}</h3>
                  <!-- 邀请码、复制与退出放在同一个框里 -->
                  <div class="room-box">
                    <div class="flex min-w-0 flex-col gap-1">
                      <span class="text-meta text-dim">
                        {{ view.state.room ? t('lobby.roomCode') : t('lobby.address') }}
                      </span>
                      <code class="selectable-text [overflow-wrap:anywhere]">{{ view.state.room || view.state.address }}</code>
                    </div>
                    <div class="flex flex-wrap items-center justify-end gap-2">
                      <BaseButton @click="copy(view.state.room || view.state.address || '')">
                        {{ view.state.room ? t('lobby.copyCode') : t('lobby.copyAddress') }}
                      </BaseButton>
                      <BaseButton variant="danger" :disabled="busy" @click="roomAction('leave')">
                        {{ t('lobby.leave') }}
                      </BaseButton>
                    </div>
                  </div>
                  <div v-if="view.state.room && view.state.address" class="page-row">
                    <div class="flex min-w-0 flex-col gap-1">
                      <span class="text-meta text-dim">{{ t('lobby.address') }}</span>
                      <code class="selectable-text [overflow-wrap:anywhere]">{{ view.state.address }}</code>
                    </div>
                    <BaseButton @click="copy(view.state.address)">{{ t('lobby.copyAddress') }}</BaseButton>
                  </div>
                  <div v-if="view.state.difficulty" class="page-row">
                    <span class="text-body">{{ t('lobby.difficulty') }}</span>
                    <span class="text-body text-dim">{{ view.state.difficulty }}</span>
                  </div>
                  <div v-for="member in view.state.profiles" :key="member.id" class="page-row">
                    <strong class="min-w-0 truncate text-title">{{ member.name }}</strong>
                    <span class="page-hint">{{ member.kind === 'HOST' ? t('lobby.host') : member.vendor }}</span>
                  </div>
                  <p v-if="view.state.address" class="page-hint">{{ t('lobby.joinHint') }}</p>
                </section>

                <section v-if="view.nodes.length" class="page-group">
                  <h3 class="page-group-title">{{ t('lobby.nodes') }} · {{ selectedNodes.length }}</h3>
                  <p class="page-hint">{{ t('lobby.nodesHint') }}</p>
                  <label v-for="node in view.nodes" :key="node" class="page-row cursor-pointer">
                    <span class="min-w-0 text-body [overflow-wrap:anywhere]">{{ node }}</span>
                    <input v-model="selectedNodes" type="checkbox" :value="node" :disabled="busy || !waiting" />
                  </label>
                </section>

                <button class="credit cursor-pointer self-center border-0 bg-transparent p-1 text-body text-accent"
                  @click="commands.main.openUrl('https://github.com/burningtnt/Terracotta').catch(cause => showError(tErr(cause)))">
                  Terracotta / 陶瓦联机 © burningtnt · AGPL-3.0 + IPC exception
                </button>
              </template>
            </template>

            <template v-else-if="section === 'natfrp'">
              <header class="page-head">
                <h2 class="page-title">{{ t('lobby.frp.natfrp') }}</h2>
                <p class="page-sub">{{ t('lobby.frp.natfrpDesc') }}</p>
              </header>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.account') }}</h3>
                <div class="page-field">
                  <label class="text-meta text-dim" for="lobby-natfrp-token">{{ t('lobby.frp.token') }}</label>
                  <div class="flex flex-wrap items-center gap-2.5">
                    <input id="lobby-natfrp-token" v-model="natfrpToken" type="password" autocomplete="off"
                      class="field-input min-w-0 flex-1" :placeholder="t('lobby.frp.tokenPlaceholder')"
                      @blur="saveFrpKeys" />
                    <BaseButton size="sm" :disabled="busy || !natfrpToken.trim()"
                      :loading="refreshingAccount === 'natfrp'" @click="refreshAccount('natfrp')">
                      {{ t('lobby.frp.refreshAccount') }}
                    </BaseButton>
                  </div>
                </div>
                <div v-if="natfrpAccount" class="page-row">
                  <div class="flex min-w-0 flex-col gap-1">
                    <span class="min-w-0 truncate text-title font-semibold">{{ natfrpAccount.name }}</span>
                    <span class="page-hint">{{ t('lobby.frp.accountGroup', { group: natfrpAccount.group }) }} ·
                      {{ t('lobby.frp.accountTunnels', { count: natfrpAccount.maxTunnels }) }}</span>
                  </div>
                  <span class="shrink-0 text-meta text-dim">
                    {{ natfrpAccount.level > 0 ? t('lobby.frp.accountVip', { level: natfrpAccount.level }) : t('lobby.frp.accountNormal') }}
                  </span>
                </div>
              </section>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.tunnels') }}</h3>
                <div class="page-row">
                  <span class="page-hint">{{ t('lobby.frp.natfrpHint') }}</span>
                  <BaseButton :disabled="busy || !natfrpToken.trim()" :loading="fetchingKind === 'natfrp'"
                    @click="fetchTunnels('natfrp')">
                    {{ t('lobby.frp.fetchTunnels') }}
                  </BaseButton>
                </div>
                <p v-if="view.frp.downloading" class="page-hint">
                  {{ t('lobby.frp.frpcDownloading', { percent: view.frp.downloadPercent }) }}
                </p>
                <p v-else-if="!natfrpLoaded" class="page-hint">{{ t('lobby.frp.pending') }}</p>
                <p v-else-if="!natfrpTunnels.length" class="page-hint">{{ t('lobby.frp.noTunnels') }}</p>
                <div v-for="tunnel in natfrpTunnels" :key="tunnel.id" class="page-row">
                  <div class="flex min-w-0 flex-col gap-1">
                    <span class="min-w-0 truncate text-title">{{ tunnel.name }}</span>
                    <span class="page-hint">{{ tunnel.kind }} · {{ tunnel.remote }}</span>
                  </div>
                  <div class="flex flex-wrap items-center gap-2">
                    <BaseButton :disabled="busy || frpRunning || !natfrpToken.trim()"
                      @click="mapTunnel('natfrp', tunnel)">
                      {{ t('lobby.frp.map') }}
                    </BaseButton>
                    <BaseButton variant="danger" :disabled="busy || frpRunning || !natfrpToken.trim()"
                      @click="deletePick = { kind: 'natfrp', tunnel }">
                      {{ t('lobby.frp.delete') }}
                    </BaseButton>
                  </div>
                </div>
              </section>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.frp.createTitle') }}</h3>
                <p class="page-hint">{{ t('lobby.frp.createOnlyNode') }}</p>

                <div class="page-field">
                  <label class="text-meta text-dim" for="lobby-frp-node">{{ t('lobby.frp.createNode') }}</label>
                  <div class="flex flex-wrap items-center gap-2.5">
                    <select id="lobby-frp-node" v-model.number="createNode" class="field-select min-w-0 flex-1"
                      :disabled="creating || !nodeGroups.length">
                      <optgroup v-for="group in nodeGroups" :key="group.vip"
                        :label="group.vip === 0 ? t('lobby.frp.nodeGroupNormal') : t('lobby.frp.nodeGroupVip', { level: group.vip })">
                        <option v-for="node in group.nodes" :key="node.id" :value="node.id"
                          :disabled="!allowedFor(natfrpAccount, node)">
                          {{ nodeOptionLabel(node) }}
                        </option>
                      </optgroup>
                    </select>
                    <BaseButton size="sm" :disabled="pinging || !natfrpNodes.length" @click="pingNodes">
                      {{ t('lobby.frp.refreshLatency') }}
                    </BaseButton>
                    <BaseButton variant="accent" :disabled="!canCreate" @click="createTunnel('natfrp')">
                      {{ t('lobby.frp.createSubmit') }}
                    </BaseButton>
                  </div>
                  <span v-if="!nodeGroups.length" class="page-hint">{{ t('lobby.frp.createNoNode') }}</span>
                  <span v-else-if="!natfrpAccount" class="page-hint">{{ t('lobby.frp.accountUnknown') }}</span>
                  <span v-else class="page-hint">{{ t('lobby.frp.createHintLocal', { port: tunnelPort }) }}</span>
                </div>
              </section>
            </template>

            <template v-else-if="section === 'openfrp'">
              <header class="page-head">
                <h2 class="page-title">{{ t('lobby.frp.openfrp') }}</h2>
                <p class="page-sub">{{ t('lobby.frp.openfrpDesc') }}</p>
              </header>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.account') }}</h3>
                <div class="page-field">
                  <label class="text-meta text-dim" for="lobby-openfrp-auth">{{ t('lobby.frp.authorization') }}</label>
                  <div class="flex flex-wrap items-center gap-2.5">
                    <input id="lobby-openfrp-auth" v-model="openfrpAuth" type="password" autocomplete="off"
                      class="field-input min-w-0 flex-1" :placeholder="t('lobby.frp.authorizationPlaceholder')"
                      @blur="saveFrpKeys" />
                    <BaseButton size="sm" :disabled="busy" :loading="loggingIn" @click="loginOpenfrp">
                      {{ t('lobby.frp.login') }}
                    </BaseButton>
                    <BaseButton v-if="!openfrpTokenMode" size="sm" :disabled="busy || !openfrpAuth.trim()"
                      :loading="refreshingAccount === 'openfrp'" @click="refreshAccount('openfrp')">
                      {{ t('lobby.frp.refreshAccount') }}
                    </BaseButton>
                  </div>
                </div>
                <p class="page-hint">{{ t(loggingIn ? 'lobby.frp.loginWaiting' : 'lobby.frp.loginHint') }}</p>
                <p v-if="openfrpTokenMode" class="page-hint">{{ t('lobby.frp.tokenMode') }}</p>
                <div v-if="openfrpAccount" class="page-row">
                  <div class="flex min-w-0 flex-col gap-1">
                    <span class="min-w-0 truncate text-title font-semibold">{{ openfrpAccount.name }}</span>
                    <span class="page-hint">{{ t('lobby.frp.accountGroup', { group: openfrpAccount.group }) }} ·
                      {{ t('lobby.frp.accountTunnels', { count: openfrpAccount.maxTunnels }) }}</span>
                  </div>
                  <span class="shrink-0 text-meta text-dim">
                    {{ openfrpAccount.level > 0 ? t('lobby.frp.accountVip', { level: openfrpAccount.level }) : t('lobby.frp.accountNormal') }}
                  </span>
                </div>
              </section>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.tunnels') }}</h3>
                <div class="page-row">
                  <span class="page-hint">{{ t('lobby.frp.openfrpHint') }}</span>
                  <BaseButton :disabled="busy || !openfrpAuth.trim()" :loading="fetchingKind === 'openfrp'"
                    @click="fetchTunnels('openfrp')">
                    {{ t('lobby.frp.fetchTunnels') }}
                  </BaseButton>
                </div>
                <p v-if="view.frp.downloading" class="page-hint">
                  {{ t('lobby.frp.frpcDownloading', { percent: view.frp.downloadPercent }) }}
                </p>
                <p v-else-if="!openfrpLoaded" class="page-hint">{{ t('lobby.frp.pending') }}</p>
                <p v-else-if="!openfrpTunnels.length" class="page-hint">{{ t('lobby.frp.noTunnels') }}</p>
                <div v-for="tunnel in openfrpTunnels" :key="tunnel.id" class="page-row">
                  <div class="flex min-w-0 flex-col gap-1">
                    <span class="min-w-0 truncate text-title">{{ tunnel.name }}</span>
                    <span class="page-hint">{{ tunnel.kind }} · {{ tunnel.remote }}</span>
                  </div>
                  <div class="flex flex-wrap items-center gap-2">
                    <BaseButton :disabled="busy || frpRunning || !openfrpAuth.trim()"
                      @click="mapTunnel('openfrp', tunnel)">
                      {{ t('lobby.frp.map') }}
                    </BaseButton>
                    <BaseButton v-if="!openfrpTokenMode" variant="danger"
                      :disabled="busy || frpRunning || !openfrpAuth.trim()"
                      @click="deletePick = { kind: 'openfrp', tunnel }">
                      {{ t('lobby.frp.delete') }}
                    </BaseButton>
                  </div>
                </div>
              </section>

              <section v-if="!openfrpTokenMode" class="page-group">
                <h3 class="page-group-title">{{ t('lobby.frp.createTitle') }}</h3>
                <p class="page-hint">{{ t('lobby.frp.createOnlyNode') }}</p>
                <div class="page-field">
                  <label class="text-meta text-dim" for="lobby-openfrp-node">{{ t('lobby.frp.createNode') }}</label>
                  <div class="flex flex-wrap items-center gap-2.5">
                    <select id="lobby-openfrp-node" v-model.number="openfrpNode" class="field-select min-w-0 flex-1"
                      :disabled="creating || !openfrpNodeGroups.length">
                      <optgroup v-for="group in openfrpNodeGroups" :key="group.vip"
                        :label="group.vip === 0 ? t('lobby.frp.nodeGroupNormal') : openfrpGroupLabel(group.vip)">
                        <option v-for="node in group.nodes" :key="node.id" :value="node.id"
                          :disabled="!allowedFor(openfrpAccount, node)">
                          {{ openfrpNodeLabel(node) }}
                        </option>
                      </optgroup>
                    </select>
                    <BaseButton size="sm" :disabled="pinging || !openfrpNodes.length" @click="pingOpenfrpNodes">
                      {{ t('lobby.frp.refreshLatency') }}
                    </BaseButton>
                    <BaseButton variant="accent" :disabled="!canCreateOpenfrp" @click="createTunnel('openfrp')">
                      {{ t('lobby.frp.createSubmit') }}
                    </BaseButton>
                  </div>
                  <span v-if="!openfrpNodeGroups.length" class="page-hint">{{ t('lobby.frp.createNoNode') }}</span>
                  <span v-else-if="!openfrpAccount" class="page-hint">{{ t('lobby.frp.accountUnknown') }}</span>
                  <span v-else class="page-hint">{{ t('lobby.frp.createHintLocal', { port: tunnelPort }) }}</span>
                </div>
              </section>
            </template>

            <template v-else-if="section === 'custom'">
              <!-- 这一页只有一列内容：不套小分组标题，添加按钮挪到页面头右端 -->
              <div class="flex items-start justify-between gap-3">
                <header class="page-head">
                  <h2 class="page-title">{{ t('lobby.frp.custom') }}</h2>
                  <p class="page-sub">{{ t('lobby.frp.customDesc') }}</p>
                </header>
                <BaseButton size="sm" class="shrink-0" :disabled="busy" @click="openCustomAdd">
                  {{ t('lobby.frp.customAddTitle') }}
                </BaseButton>
              </div>
              <!-- 条目只列已有的，添加 / 编辑走弹窗 -->
              <div class="flex flex-col gap-2.5">
                <p v-if="!customEntries.length" class="page-hint">{{ t('lobby.frp.customEmpty') }}</p>
                <div v-for="entry in customEntries" :key="entry.id" class="page-row">
                  <div class="flex min-w-0 flex-col gap-1">
                    <span class="min-w-0 truncate text-title">{{ entry.name }}</span>
                    <span class="page-hint">
                      {{ t('lobby.frp.customRoute', { server: entry.server, port: entry.serverPort, remote: entry.remotePort }) }}
                    </span>
                  </div>
                  <div class="flex flex-wrap items-center gap-2">
                    <BaseButton :disabled="busy || frpRunning" @click="mapCustom(entry)">
                      {{ t('lobby.frp.map') }}
                    </BaseButton>
                    <BaseButton :disabled="busy" @click="editCustom(entry)">
                      {{ t('lobby.frp.customEdit') }}
                    </BaseButton>
                    <BaseButton variant="danger" :disabled="busy" @click="removeCustom(entry)">
                      {{ t('lobby.frp.delete') }}
                    </BaseButton>
                  </div>
                </div>
              </div>
            </template>

            <template v-else>
              <header class="page-head">
                <h2 class="page-title">{{ t('lobby.frp.process') }}</h2>
                <p class="page-sub">{{ t('lobby.frp.processDesc') }}</p>
              </header>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.status') }}</h3>
                <div class="page-row">
                  <span class="text-title font-semibold">{{ frpRunningText }}</span>
                  <BaseButton :disabled="busy || !frpRunning" @click="stopFrpc">{{ t('lobby.frp.stop') }}</BaseButton>
                </div>
              </section>

              <section v-if="view.frp.address" class="page-group">
                <h3 class="page-group-title">{{ t('lobby.frp.address') }}</h3>
                <div class="page-row selectable-text">
                  <code class="selectable-text [overflow-wrap:anywhere]">{{ view.frp.address }}</code>
                  <BaseButton @click="copy(view.frp.address)">{{ t('lobby.frp.copyAddress') }}</BaseButton>
                </div>
              </section>

              <section class="page-group">
                <div class="flex items-center gap-3">
                  <h3 class="page-group-title min-w-0 flex-1">{{ t('lobby.frp.logTitle') }}</h3>
                  <BaseButton size="sm" :disabled="!view.frp.log.length" @click="copyLog">
                    {{ t('lobby.frp.copyLog') }}
                  </BaseButton>
                </div>
                <pre class="selectable-text m-0 max-h-[320px] min-h-[160px] overflow-auto rounded-ctl border border-border bg-raised px-3 py-2 text-meta leading-[1.5] text-dim [font-family:Cascadia_Code,Consolas,monospace]">{{ view.frp.log.length ? view.frp.log.join('\n') : t('lobby.frp.noLog') }}</pre>
              </section>
            </template>
          </template>
        </div>
      </div>
    </div>

    <!-- frpc 报出外网地址后弹一次；同一地址不重复弹 -->
    <BaseModal v-if="addressOpen" :title="t('lobby.frp.addressTitle')" :width="440" below-titlebar
      @close="addressOpen = false">
      <p class="modal-text">{{ t('lobby.frp.addressHint') }}</p>
      <div class="copy-row selectable-text flex flex-wrap items-center justify-between gap-3 rounded-ctl border border-border px-3 py-2">
        <code class="selectable-text [overflow-wrap:anywhere]">{{ view?.frp.address }}</code>
      </div>
      <div class="modal-actions">
        <BaseButton @click="addressOpen = false">{{ t('actions.cancel') }}</BaseButton>
        <BaseButton variant="primary" @click="copy(view?.frp.address ?? '')">{{ t('lobby.frp.copyAddress') }}</BaseButton>
      </div>
    </BaseModal>

    <!-- 删除隧道前确认一次，平台侧删掉就回不来了 -->
    <BaseModal v-if="deletePick" :title="t('lobby.frp.deleteTitle')" :width="420" below-titlebar
      @close="deletePick = null">
      <p class="modal-text">{{ t('lobby.frp.deleteHint') }}</p>
      <p class="modal-detail">{{ deletePick.tunnel.name }}</p>
      <div class="modal-actions">
        <BaseButton @click="deletePick = null">{{ t('actions.cancel') }}</BaseButton>
        <BaseButton variant="danger" :disabled="busy" @click="removeTunnel">{{ t('lobby.frp.delete') }}</BaseButton>
      </div>
    </BaseModal>

    <!-- 自定义 FRP · 条目弹窗：顶部下拉在「传统 / 高级」之间切，表单与直接填配置共用一扇窗 -->
    <BaseModal v-if="customFormOpen" :title="customId ? t('lobby.frp.customEditTitle') : t('lobby.frp.customAddTitle')"
      :width="500" below-titlebar @close="closeCustomForm">
      <div class="flex flex-col gap-2">
        <!-- 编辑已有条目只改表单字段：输入方式锁在传统，不出现下拉 -->
        <template v-if="!customId">
          <label class="field-label" for="lobby-custom-mode">{{ t('lobby.frp.customMode') }}</label>
          <select id="lobby-custom-mode" v-model="customMode" class="field-select">
            <option value="form">{{ t('lobby.frp.customModeForm') }}</option>
            <option value="advanced">{{ t('lobby.frp.customModeCustom') }}</option>
          </select>
        </template>

        <template v-if="customMode === 'form'">
          <!-- 两项并排：弹窗加了下拉这一行后，字段竖排到底会把底部的添加 / 取消顶出 600 高的窗口 -->
          <div class="field-row-2">
            <div class="flex flex-col gap-2">
              <label class="field-label" for="lobby-custom-name">{{ t('lobby.frp.customName') }}</label>
              <input id="lobby-custom-name" v-model="customName" class="field-input"
                :placeholder="t('lobby.frp.customNamePlaceholder')" />
            </div>
            <div class="flex flex-col gap-2">
              <label class="field-label" for="lobby-custom-server">{{ t('lobby.frp.customServer') }}</label>
              <input id="lobby-custom-server" v-model="customServer" class="field-input"
                :placeholder="t('lobby.frp.customServerPlaceholder')" />
            </div>
          </div>
          <div class="field-row-2">
            <div class="flex flex-col gap-2">
              <label class="field-label" for="lobby-custom-server-port">{{ t('lobby.frp.customServerPort') }}</label>
              <input id="lobby-custom-server-port" v-model.number="customServerPort" type="number" min="1" max="65535"
                class="field-input" />
            </div>
            <div class="flex flex-col gap-2">
              <label class="field-label" for="lobby-custom-remote-port">{{ t('lobby.frp.customRemotePort') }}</label>
              <input id="lobby-custom-remote-port" v-model.number="customRemotePort" type="number" min="1" max="65535"
                class="field-input" />
            </div>
          </div>
          <label class="field-label" for="lobby-custom-token">{{ t('lobby.frp.customToken') }}</label>
          <input id="lobby-custom-token" v-model="customToken" class="field-input"
            :placeholder="t('lobby.frp.customTokenPlaceholder')" />
          <p class="field-hint">{{ t('lobby.frp.customFormHint') }}</p>
        </template>

        <template v-else>
          <p class="text-meta text-dim">{{ t('lobby.frp.customAdvancedHint') }}</p>
          <textarea v-model="customConfig" rows="10" :aria-label="t('lobby.frp.config')" class="cmd-text"
            :placeholder="t('lobby.frp.configPlaceholder')"></textarea>
          <p v-if="view?.frp.downloading" class="text-meta text-dim">
            {{ t('lobby.frp.frpcDownloading', { percent: view.frp.downloadPercent }) }}
          </p>
          <p v-else class="text-meta text-dim">
            {{ frpRunning ? t('lobby.frp.alreadyRunning') : t('lobby.frp.customHint') }}
          </p>
        </template>
      </div>
      <div class="modal-actions">
        <BaseButton @click="closeCustomForm">{{ t('actions.cancel') }}</BaseButton>
        <BaseButton v-if="customMode === 'advanced'" variant="primary"
          :disabled="busy || view?.frp.downloading || frpRunning" :loading="busy" @click="startAdvancedFrpc">
          {{ t('lobby.frp.start') }}
        </BaseButton>
        <BaseButton v-else variant="primary" :disabled="savingCustom || !canSaveCustom" :loading="savingCustom"
          @click="saveCustom">
          {{ customId ? t('lobby.frp.customUpdate') : t('lobby.frp.customSave') }}
        </BaseButton>
      </div>
    </BaseModal>

    <!-- 本机开着多个局域网游戏：映射前先选一个 -->
    <BaseModal v-if="mapPick" :title="t('lobby.frp.pickGameTitle')" :width="460" below-titlebar
      @close="mapPick = null">
      <p class="modal-text">{{ t('lobby.frp.pickGameHint') }}</p>
      <div class="flex flex-col gap-2">
        <div v-for="game in localGames" :key="game.port" class="pick-row">
          <div class="flex min-w-0 flex-col gap-1">
            <strong class="min-w-0 truncate text-title">{{ game.motd || t('lobby.localUnnamed') }}</strong>
            <span class="page-hint">{{ game.address }}</span>
          </div>
          <BaseButton @click="pickMapGame(game)">{{ t('lobby.frp.pickGameUse') }}</BaseButton>
        </div>
      </div>
      <div class="modal-actions">
        <BaseButton @click="mapPick = null">{{ t('actions.cancel') }}</BaseButton>
      </div>
    </BaseModal>
  </WindowFrame>
</template>

<style scoped>
/* 排版 / 间距 / 字号 / 颜色都在模板的工具类上（见 AGENTS.md §16 与 tailwind.css）：
   这里只留状态类、元素特例与断点 —— 它们要么依赖层叠，要么框架给的写法表达不了 */

/* 映射前选本地游戏的条目：弹窗被 Teleport 到 body，用不了 .page-scope 下的行卡片 */
.pick-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 13px 16px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--bg-side);
}

/* 当前房间的邀请码框：码 / 地址与复制、退出放在同一个框里 */
.room-box {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-side);
}

/* 地址与日志要能拖选复制：body 上统一关掉了选中（base.css），这里再显式放行一次 */
.page-scope .selectable-text,
.page-scope pre {
  -webkit-user-select: text;
  user-select: text;
  cursor: text;
}

/* 背景图会透到内容区，垫一层接近页面底色的半透明层，保证正文对比度 */
.lobby-content {
  background: color-mix(in srgb, var(--bg) 86%, transparent);
}

/* 标题栏右侧的账户胶囊：锁定说明放 tooltip，不占正文 */
.lobby-account {
  max-width: 220px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 4px 10px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12.5px;
  font-weight: 600;
}

</style>
