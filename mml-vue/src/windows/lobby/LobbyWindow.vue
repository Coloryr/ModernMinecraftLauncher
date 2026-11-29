<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onDeactivated, onMounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import BaseSwitch from "../../components/ui/BaseSwitch.vue";
import LocalGameItem from "./LocalGameItem.vue";
import TabRail from "../../components/ui/TabRail.vue";
import {
  commands,
  type LobbyFrpAccountDto,
  type LobbyFrpCreateDto,
  type LobbyFrpNodeDto,
  type LobbyTunnelDto,
  type LobbyViewDto,
} from "../../lib/bindings";
import { t, tErr } from "../../lib/i18n";
import { showToast } from "../../lib/toast";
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
const error = ref("");
/** 本机实时检测到的局域网游戏 */
const localGames = computed(() => view.value?.localGames ?? []);
/** 实时扫描是否开着 */
const scanningLocal = computed(() => view.value?.localScanning ?? false);
/** frpc 是否在跑；「FRP 进程」只在它跑起来后才出现 */
const frpRunning = computed(() => view.value?.frp.running ?? false);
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
/** 选中的节点 id */
const createNode = ref(0);
/** 正在创建隧道 */
const creating = ref(false);
/** 节点延迟，单位毫秒，0 表示超时；键是节点 id */
const nodeLatency = ref<Record<number, number>>({});
/** 正在测延迟 */
const pinging = ref(false);

/** 能建隧道的节点按 VIP 等级分组；组内保持接口给的 id 顺序 */
const nodeGroups = computed(() => {
  const groups = new Map<number, LobbyFrpNodeDto[]>();
  for (const node of natfrpNodes.value) {
    if (!node.creatable) continue;
    const list = groups.get(node.vip) ?? [];
    list.push(node);
    groups.set(node.vip, list);
  }
  return [...groups.entries()]
    .sort(([left], [right]) => left - right)
    .map(([vip, nodes]) => ({ vip, nodes }));
});

/** 创建时用的本地端口：优先用本机检测到的局域网端口，没有就按 25565 */
const createPort = computed(() => localGames.value[0]?.port ?? 25565);

/** 账户等级能不能用这个节点：等级不够的 VIP 节点在下拉里禁用 */
function nodeAllowed(node: LobbyFrpNodeDto) {
  if (!natfrpAccount.value) return true;
  return node.vip <= natfrpAccount.value.level;
}

/** 下拉里的节点文案：名称、延迟，锁住的 VIP 节点标出需要的等级 */
function nodeOptionLabel(node: LobbyFrpNodeDto) {
  const parts = [node.name];
  const latency = latencyText(node.id);
  if (latency) parts.push(latency);
  if (!nodeAllowed(node)) parts.push(t("lobby.frp.nodeVipRequired", { level: node.vip }));
  return parts.join(" · ");
}

/** 选好节点、且账户能用它就能建，其余参数由本机端口自动填 */
const canCreate = computed(() => {
  const node = natfrpNodes.value.find((item) => item.id === createNode.value);
  return (
    !busy.value &&
    !creating.value &&
    natfrpToken.value.trim() !== "" &&
    node !== undefined &&
    nodeAllowed(node)
  );
});

// 节点或账户信息换了以后，选中的节点没了 / 用不了就清掉
watch([nodeGroups, natfrpAccount], () => {
  const node = natfrpNodes.value.find((item) => item.id === createNode.value);
  if (!node || !nodeAllowed(node)) createNode.value = 0;
});

/** 检测节点延迟，按节点 id 记下来 */
async function pingNodes() {
  if (!natfrpNodes.value.length || pinging.value) return;
  pinging.value = true;
  try {
    const pings = await commands.lobby.frpPing(natfrpNodes.value.map((node) => node.host));
    const next: Record<number, number> = {};
    natfrpNodes.value.forEach((node, index) => {
      next[node.id] = pings[index] ?? 0;
    });
    nodeLatency.value = next;
  } catch {
    /* 延迟只是参考，测不到就不显示 */
  } finally {
    pinging.value = false;
  }
}

/**
 * 节点延迟文案
 *
 * - `id`: 节点 id
 *
 * # 返回值
 *
 * 形如 32 ms；超时是「超时」，还没测过是空串
 */
function latencyText(id: number) {
  const value = nodeLatency.value[id];
  if (value === undefined) return "";
  return value > 0 ? t("lobby.frp.latencyMs", { ms: value }) : t("lobby.frp.latencyTimeout");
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
    if (active && ticket === generation) { applyView(next); error.value = ""; }
  } catch (cause) {
    if (active && ticket === generation) error.value = tErr(cause);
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
  error.value = "";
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
    if (active && ticket === generation) error.value = tErr(cause);
  } finally {
    if (active && ticket === generation) loading.value = false;
  }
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
 */
async function run(operation: () => Promise<unknown>) {
  if (busy.value) return;
  const ticket = generation;
  busy.value = true;
  error.value = "";
  try {
    await operation();
    const next = await commands.lobby.status();
    if (active && ticket === generation) applyView(next);
  } catch (cause) {
    if (active && ticket === generation) error.value = tErr(cause);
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
  error.value = "";
  try {
    const [list, nodes, account] = await Promise.all([
      commands.lobby.frpTunnels(kind, credential),
      kind === "natfrp" ? commands.lobby.frpNodes(credential) : Promise.resolve([]),
      kind === "natfrp" ? commands.lobby.frpAccount(credential) : Promise.resolve(null),
    ]);
    if (kind === "natfrp") {
      natfrpAccount.value = account;
      natfrpTunnels.value = list;
      natfrpNodes.value = nodes;
      natfrpLoaded.value = true;
      void pingNodes();
    } else {
      openfrpTunnels.value = list;
      openfrpLoaded.value = true;
    }
  } catch (cause) {
    error.value = tErr(cause);
  } finally {
    busy.value = false;
  }
}

/**
 * 映射一条隧道：后端自动下载 frpc 并启动
 *
 * - `kind`: natfrp / openfrp
 * - `tunnel`: 选中的隧道
 */
function mapTunnel(kind: "natfrp" | "openfrp", tunnel: LobbyTunnelDto) {
  const credential = kind === "natfrp" ? natfrpToken.value.trim() : openfrpAuth.value.trim();
  return run(() => commands.lobby.frpMap(kind, credential, tunnel.id));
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

/** 把两个凭据写回本地文件，与账户数据库同目录 */
async function saveFrpKeys() {
  try {
    await commands.lobby.frpKeysSave(natfrpToken.value, openfrpAuth.value);
  } catch (cause) {
    showToast(tErr(cause));
  }
}

/**
 * 用当前选中的节点建一条 TCP 隧道
 *
 * 名称取本机检测到的存档名，本地端口取该存档的端口，没检测到就按 25565；
 * 建好后直接用返回的列表刷新，省一次「获取隧道」。
 */
async function createTunnel() {
  if (!canCreate.value) return;
  const game = localGames.value[0];
  const tunnel: LobbyFrpCreateDto = {
    name: (game?.motd?.trim() || t("lobby.frp.createDefaultName")).slice(0, 32),
    kind: "tcp",
    node: createNode.value,
    localIp: "127.0.0.1",
    localPort: createPort.value,
    remote: "",
    note: "",
  };
  creating.value = true;
  error.value = "";
  try {
    natfrpTunnels.value = await commands.lobby.frpCreate(natfrpToken.value.trim(), tunnel);
    natfrpLoaded.value = true;
    showToast(t("lobby.frp.created", { name: tunnel.name }));
  } catch (cause) {
    error.value = tErr(cause);
  } finally {
    creating.value = false;
  }
}

/** 用当前配置文本启动自定义 frpc，frpc 会在启动前自动下载 */
function startFrpc() {
  return run(() => commands.lobby.frpStart("custom", customConfig.value));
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
  else showToast(t("account.copyFail"));
}

onMounted(activate);
onActivated(activate);
onDeactivated(deactivate);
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
        <div class="lobby-page mx-auto flex w-full max-w-[780px] flex-col gap-3.5 px-6 py-5">
          <p v-if="loading" role="status">{{ t('lobby.verifying') }}</p>
          <p v-if="error" class="error text-red [overflow-wrap:anywhere]" role="alert">{{ error }}</p>

          <template v-if="view && !loading">
            <template v-if="section === 'local'">
              <header class="page-head">
                <h2 class="page-title">{{ t('lobby.localTitle') }}</h2>
                <p class="page-sub">{{ t('lobby.localDesc') }}</p>
              </header>

              <!-- 扫描开关单独一组，行卡片与设置窗口的设置行同一外观 -->
              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.localScanGroup') }}</h3>
                <div class="page-row">
                  <span class="text-title font-semibold">{{ t('lobby.localScanSwitch') }}</span>
                  <BaseSwitch :model-value="scanningLocal" :disabled="busy" @update:model-value="toggleLocalScan" />
                </div>
              </section>

              <!-- 检测到的游戏：一个游戏一张行卡片 -->
              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.localGamesGroup') }}</h3>
                <p v-if="!localGames.length && scanningLocal" class="page-hint" role="status">
                  {{ t('lobby.localScanning') }}
                </p>
                <p v-else-if="!localGames.length" class="page-hint">{{ t('lobby.localScanOff') }}</p>
                <LocalGameItem v-for="game in localGames" :key="game.port" :game="game" />
              </section>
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
                    <BaseButton :disabled="busy || view.downloading" @click="start">
                      {{ t(view.ready ? 'lobby.refreshNodes' : 'lobby.start') }}
                    </BaseButton>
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

                <section v-if="view.ready && !waiting" class="page-group">
                  <h3 class="page-group-title">{{ t('lobby.currentRoom') }}</h3>
                  <div v-if="view.state.room" class="page-row">
                    <div class="flex min-w-0 flex-col gap-1">
                      <span class="text-meta text-dim">{{ t('lobby.roomCode') }}</span>
                      <code class="select-text [overflow-wrap:anywhere]">{{ view.state.room }}</code>
                    </div>
                    <BaseButton @click="copy(view.state.room)">{{ t('lobby.copyCode') }}</BaseButton>
                  </div>
                  <div v-if="view.state.address" class="page-row">
                    <div class="flex min-w-0 flex-col gap-1">
                      <span class="text-meta text-dim">{{ t('lobby.address') }}</span>
                      <code class="select-text [overflow-wrap:anywhere]">{{ view.state.address }}</code>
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
                  <div class="page-row">
                    <span class="text-body">{{ t('lobby.currentRoom') }}</span>
                    <BaseButton :disabled="busy" @click="roomAction('leave')">{{ t('lobby.leave') }}</BaseButton>
                  </div>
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
                  @click="commands.main.openUrl('https://github.com/burningtnt/Terracotta').catch(cause => showToast(tErr(cause)))">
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
                  <input id="lobby-natfrp-token" v-model="natfrpToken" type="password" autocomplete="off"
                    class="field-input" :placeholder="t('lobby.frp.tokenPlaceholder')" @blur="saveFrpKeys" />
                </div>
              </section>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.tunnels') }}</h3>
                <div class="page-row">
                  <span class="page-hint">{{ t('lobby.frp.natfrpHint') }}</span>
                  <BaseButton :disabled="busy || !natfrpToken.trim()" @click="fetchTunnels('natfrp')">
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
                  <BaseButton :disabled="busy || frpRunning || !natfrpToken.trim()"
                    @click="mapTunnel('natfrp', tunnel)">
                    {{ t('lobby.frp.map') }}
                  </BaseButton>
                </div>
              </section>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.frp.createTitle') }}</h3>
                <p class="page-hint">{{ t('lobby.frp.createOnlyNode') }}</p>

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

                <div class="page-field">
                  <label class="text-meta text-dim" for="lobby-frp-node">{{ t('lobby.frp.createNode') }}</label>
                  <select id="lobby-frp-node" v-model.number="createNode" class="field-select"
                    :disabled="creating || !nodeGroups.length">
                    <optgroup v-for="group in nodeGroups" :key="group.vip"
                      :label="group.vip === 0 ? t('lobby.frp.nodeGroupNormal') : t('lobby.frp.nodeGroupVip', { level: group.vip })">
                      <option v-for="node in group.nodes" :key="node.id" :value="node.id" :disabled="!nodeAllowed(node)">
                        {{ nodeOptionLabel(node) }}
                      </option>
                    </optgroup>
                  </select>
                  <span v-if="!nodeGroups.length" class="page-hint">{{ t('lobby.frp.createNoNode') }}</span>
                  <span v-else-if="!natfrpAccount" class="page-hint">{{ t('lobby.frp.accountUnknown') }}</span>
                </div>

                <div class="page-row">
                  <div class="flex min-w-0 flex-col gap-2">
                    <span class="page-hint">{{ t('lobby.frp.createHintLocal', { port: createPort }) }}</span>
                    <BaseButton size="sm" class="self-start" :disabled="pinging || !natfrpNodes.length"
                      @click="pingNodes">{{ t('lobby.frp.refreshLatency') }}</BaseButton>
                  </div>
                  <BaseButton variant="accent" :disabled="!canCreate" @click="createTunnel">
                    {{ t('lobby.frp.createSubmit') }}
                  </BaseButton>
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
                  <input id="lobby-openfrp-auth" v-model="openfrpAuth" type="password" autocomplete="off"
                    class="field-input" :placeholder="t('lobby.frp.authorizationPlaceholder')" @blur="saveFrpKeys" />
                </div>
              </section>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.tunnels') }}</h3>
                <div class="page-row">
                  <span class="page-hint">{{ t('lobby.frp.openfrpHint') }}</span>
                  <BaseButton :disabled="busy || !openfrpAuth.trim()" @click="fetchTunnels('openfrp')">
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
                  <BaseButton :disabled="busy || frpRunning || !openfrpAuth.trim()"
                    @click="mapTunnel('openfrp', tunnel)">
                    {{ t('lobby.frp.map') }}
                  </BaseButton>
                </div>
              </section>
            </template>

            <template v-else-if="section === 'custom'">
              <header class="page-head">
                <h2 class="page-title">{{ t('lobby.frp.custom') }}</h2>
                <p class="page-sub">{{ t('lobby.frp.customDesc') }}</p>
              </header>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.frp.config') }}</h3>
                <div class="page-field">
                  <textarea v-model="customConfig" rows="10" :aria-label="t('lobby.frp.config')"
                    class="cmd-text" :placeholder="t('lobby.frp.configPlaceholder')"></textarea>
                </div>
                <div class="page-row">
                  <span class="page-hint">{{ frpRunning ? t('lobby.frp.alreadyRunning') : t('lobby.frp.customHint') }}</span>
                  <BaseButton variant="accent" :disabled="busy || view.frp.downloading || frpRunning" @click="startFrpc">
                    {{ t('lobby.frp.start') }}
                  </BaseButton>
                </div>
                <p v-if="view.frp.downloading" class="page-hint">
                  {{ t('lobby.frp.frpcDownloading', { percent: view.frp.downloadPercent }) }}
                </p>
              </section>
            </template>

            <template v-else>
              <header class="page-head">
                <h2 class="page-title">{{ t('lobby.frp.process') }}</h2>
                <p class="page-sub">{{ t('lobby.frp.processDesc') }}</p>
              </header>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.group.status') }}</h3>
                <div class="page-row">
                  <span class="text-title font-semibold">{{ frpRunning
                    ? t('lobby.frp.running', { kind: t(`lobby.frp.kind.${view.frp.kind}`) })
                    : t('lobby.frp.notRunning') }}</span>
                  <BaseButton :disabled="busy || !frpRunning" @click="stopFrpc">{{ t('lobby.frp.stop') }}</BaseButton>
                </div>
              </section>

              <section v-if="view.frp.address" class="page-group">
                <h3 class="page-group-title">{{ t('lobby.frp.address') }}</h3>
                <div class="page-row">
                  <code class="select-text [overflow-wrap:anywhere]">{{ view.frp.address }}</code>
                  <BaseButton @click="copy(view.frp.address)">{{ t('lobby.frp.copyAddress') }}</BaseButton>
                </div>
              </section>

              <section class="page-group">
                <h3 class="page-group-title">{{ t('lobby.frp.logTitle') }}</h3>
                <pre class="m-0 max-h-[320px] min-h-[160px] overflow-auto rounded-ctl border border-border bg-raised px-3 py-2 text-meta leading-[1.5] text-dim [font-family:Cascadia_Code,Consolas,monospace]">{{ view.frp.log.length ? view.frp.log.join('\n') : t('lobby.frp.noLog') }}</pre>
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
      <div class="copy-row flex flex-wrap items-center justify-between gap-3 rounded-ctl border border-border px-3 py-2">
        <code class="select-text [overflow-wrap:anywhere]">{{ view?.frp.address }}</code>
      </div>
      <div class="modal-actions">
        <BaseButton @click="addressOpen = false">{{ t('actions.cancel') }}</BaseButton>
        <BaseButton variant="accent" @click="copy(view?.frp.address ?? '')">{{ t('lobby.frp.copyAddress') }}</BaseButton>
      </div>
    </BaseModal>
  </WindowFrame>
</template>

<style scoped>
/* 排版 / 间距 / 字号 / 颜色都在模板的工具类上（见 AGENTS.md §16 与 tailwind.css）：
   这里只留状态类、元素特例与断点 —— 它们要么依赖层叠，要么框架给的写法表达不了 */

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
  padding: 3px 10px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
  font-weight: 600;
}

</style>
