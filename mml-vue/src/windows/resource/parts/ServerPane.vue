<script setup lang="ts">
// 服务器列表（servers.dat）：添加 / 编辑 / 删除、打开目录 + **每行的连接状态**
//
// 添加 / 编辑的表单状态属于本分类，放在这一层（草稿 + 保存中标记），弹窗排版在 ServerFormModal。
// MOTD 卡片只在主窗口主页面上方显示，这里只把结果**落进每一行**：连接状态 + 地址 + 图标 + 人数。
//
// MOTD 查询在这一层：进分类 / 刷新列表时**并发查全部服务器**；连不上的服要等到超时，串行会被它堵住。
import { computed, ref, watch } from "vue";
import { t, tErr } from "../../../lib/i18n";
import { showToast } from "../../../lib/toast";
import { showError } from "../../../lib/errorDialog";

import { addServer, deleteServer, exportServers, getMotd, importServers, updateServer } from "../../../lib/api";
import { faviconOf } from "../../../lib/motd";
import ContentHead from "./ContentHead.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import ListSkeleton from "./ListSkeleton.vue";
import EmptyState from "../../../components/ui/EmptyState.vue";
import ResourceRow from "./ResourceRow.vue";
import RowMenu, { type RowMenuItem } from "../../../components/ui/RowMenu.vue";
import ServerFormModal from "./ServerFormModal.vue";
import VirtualList from "../../../components/ui/VirtualList.vue";
import { RESOURCE_ROW_GAP } from "../../../composables/useVirtualRows";
import { useRowSelect } from "../composables/useRowSelect";
import type { useResourceData } from "../composables/useResourceData";
import type { useResourceOps } from "../composables/useResourceOps";
import type { ServerFormDraft } from "../types";
import type { MotdDto, ServerItemDto } from "../../../lib/bindings";

const props = defineProps<{
  /** 数据层，服务器列表、加载态与重拉从这里取 */
  data: ReturnType<typeof useResourceData>;
  /** 共用操作层，忙碌标记与确认弹窗从这里取 */
  ops: ReturnType<typeof useResourceOps>;
}>();

const { servers, instanceUuid, loading, listReady, switching, reloadCurrent } = props.data;
// 行的操作只剩「编辑 / 删除」：服务器行没有"打开文件夹"这一项（用户点名去掉），
// 且都搬进了右键菜单
const { busy, act, actLocal, askConfirm, askDelete } = props.ops;

/** 表单草稿，`null` 表示没开弹窗 */
const form = ref<ServerFormDraft | null>(null);
const saving = ref(false);

/** 一行的身份键：名字 + 地址；servers.dat 允许重名，地址才是真的定位 */
function keyOf(item: ServerItemDto): string {
  return `${item.name}|${item.ip}`;
}

/**
 * MOTD 查询结果：`keyOf(item)` → 结果
 *
 * 值可能是 `null`（查过但失败），而"键不存在"表示**还没回来** —— 两者在界面上不一样。
 */
const motds = ref(new Map<string, MotdDto | null>());

/** 正在查的键集合（用于"查询中…"） */
const pending = ref(new Set<string>());
/** 查询代次：连点刷新时只让最后一发写回结果与 pending */
let querySeq = 0;

/** 并发查全部服务器，进分类 / 刷新列表时跑一遍 */
async function queryAll() {
  const seq = ++querySeq;
  const list = servers.value;
  motds.value = new Map();
  if (!list.length) {
    pending.value = new Set();
    return;
  }
  pending.value = new Set(list.map(keyOf));

  await Promise.all(
    list.map(async (item) => {
      const key = keyOf(item);
      try {
        const result = await getMotd(item.ip);
        if (seq === querySeq) motds.value.set(key, result);
      } catch {
        // 失败也要落一条 null：否则这一行会永远停在"查询中…"
        if (seq === querySeq) motds.value.set(key, null);
      } finally {
        if (seq === querySeq) {
          const next = new Set(pending.value);
          next.delete(key);
          pending.value = next;
        }
      }
    }),
  );
}

/** 列表一换就重查一遍 MOTD：首次加载、点刷新、增删改之后重拉 */
watch(servers, () => void queryAll(), { immediate: true });

/** 这一行的 MOTD；没查到 / 还在查时返回 null */
function motdOf(item: ServerItemDto): MotdDto | null {
  return motds.value.get(keyOf(item)) ?? null;
}

/** 这一行是不是正在查 */
function isLoading(item: ServerItemDto): boolean {
  return pending.value.has(keyOf(item));
}

/** 查到且服务器在线 */
function isOnline(item: ServerItemDto): boolean {
  return motdOf(item)?.state === "ok";
}

/**
 * 行图标：**只用服务器查询带回来的 favicon**
 *
 * `servers.dat` 里存的那个直接跳过（用户口径）。查不到 / 还在查时为 `""`，`ResourceRow` 对空图标整块不渲染。
 */
function iconOf(item: ServerItemDto): string {
  return faviconOf(motdOf(item)) || "";
}

/** 打开表单；传 `null` 是新增，传条目是编辑 */
function openForm(item: ServerItemDto | null) {
  form.value = item
    ? {
      edit: true,
      name: item.name,
      ip: item.ip,
      acceptTextures: item.acceptTextures,
      origName: item.name,
      origIp: item.ip,
    }
    : { edit: false, name: "", ip: "", acceptTextures: false, origName: "", origIp: "" };
}

/** 提交表单：新增，或按原 name/ip 定位改那一条；成功后重拉列表 */
async function save() {
  const draft = form.value;
  if (!draft || saving.value) return;
  const name = draft.name.trim();
  const ip = draft.ip.trim();
  if (!name || !ip) {
    showError(t("err.nameIp"));
    return;
  }
  saving.value = true;
  try {
    if (draft.edit) {
      await updateServer(
        instanceUuid.value,
        draft.origName,
        draft.origIp,
        name,
        ip,
        draft.acceptTextures,
      );
    } else {
      await addServer(instanceUuid.value, name, ip);
    }
    form.value = null;
    await reloadCurrent();
  } catch (e) {
    // 失败提示后输入内容留着，用户改完再存
    showError(tErr(e));
  } finally {
    saving.value = false;
  }
}

function remove(item: ServerItemDto) {
  askDelete(item.name || item.ip, () => deleteServer(instanceUuid.value, item.name, item.ip));
}

// ---------- 多选 ----------
//
// 与其它分类同一套口径（见 useRowSelect / RowMenu），身份键就是 keyOf。
// 差别在行点击：只有多选状态下点行才是加选。

// 多选的集合改名，避免和 server 自己的 selected 混淆
const {
  selected: selection,
  anchorKey,
  count,
  isSelected,
  toggle,
  onRowClick,
  clear,
} = useRowSelect<ServerItemDto>({
  keyOf,
  order: () => servers.value,
});

/** 选中的服务器 */
const selectedItems = computed(() => servers.value.filter(isSelected));


/** 批量删除；删完选中项已不在列表里，直接清空选择 */
function batchRemove() {
  const picked = selectedItems.value;
  if (!picked.length) return;
  const names = picked.map((item) => item.name || item.ip);
  askConfirm(
    t("resource.delete"),
    picked.length === 1
      ? t("resource.batchDeleteConfirmSingle", { name: names[0] })
      : t("resource.batchDeleteConfirmMultiple", { n: picked.length }),
    async () => {
      await act(async () => {
        for (const item of picked) await deleteServer(instanceUuid.value, item.name, item.ip);
      });
      clear();
    },
    // act 内部已经重拉过列表了，这里别再拉一遍
    { reload: false, list: picked.length > 1 ? names : undefined },
  );
}

// ---------- 右键菜单 ----------

/** 打开着的菜单；`item` 为 `null` 表示批量菜单 */
const rowMenu = ref<{
  x: number;
  y: number;
  title?: string;
  items: RowMenuItem[];
  item: ServerItemDto | null;
} | null>(null);

/** 单行菜单项：服务器的动作与这一行的内容无关，所以不看 `item` */
function itemMenuItems(): RowMenuItem[] {
  return [
    { id: "edit", label: t("resource.serverEdit") },
    { id: "remove", label: t("resource.delete"), danger: true, separated: true },
  ];
}

/** 打开右键菜单 */
function openMenu(payload: { event: MouseEvent; item: ServerItemDto }) {
  const x = payload.event.clientX;
  const y = payload.event.clientY;

  // 有选中项时，右键 = **批量动作**
  const picked = selectedItems.value;
  if (picked.length) {
    rowMenu.value = {
      x,
      y,
      title: t("resource.selectedCount", { n: picked.length }),
      items: [{ id: "remove", label: t("resource.delete"), danger: true }],
      item: null,
    };
    return;
  }

  rowMenu.value = { x, y, items: itemMenuItems(), item: payload.item };
}

/**
 * 导出服务器列表
 *
 * 走系统保存框选落点，默认文件名 `servers.dat`；导出的就是实例里那份 NBT，
 * 换台机器 / 换个启动器都能直接放回去。
 */
async function exportList() {
  try {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({
      title: t("resource.serverExport"),
      defaultPath: "servers.dat",
      filters: [{ name: "servers.dat", extensions: ["dat"] }],
    });
    if (!path) return;
    await actLocal(async () => {
      await exportServers(instanceUuid.value, path);
      showToast(t("resource.serverExported"));
    });
  } catch (e) {
    showError(tErr(e));
  }
}

/**
 * 导入服务器列表
 *
 * 选中一个 `servers.dat` 替换实例里那份；后端先备份，解析不通过会自动还原，
 * 所以选错了也不会把原列表弄丢。
 */
async function importList() {
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("resource.serverImport"),
      multiple: false,
      filters: [{ name: "servers.dat", extensions: ["dat"] }],
    });
    if (typeof picked !== "string") return;
    await act(async () => {
      await importServers(instanceUuid.value, picked);
      showToast(t("resource.serverImported"));
    });
  } catch (e) {
    showError(tErr(e));
  }
}

/** 菜单动作分发 */
function onMenuPick(id: string) {
  const menu = rowMenu.value;
  if (!menu) return;

  if (!menu.item) {
    if (id === "remove") batchRemove();
    return;
  }

  const item = menu.item;
  switch (id) {
    case "edit":
      openForm(item);
      break;
    case "remove":
      remove(item);
      break;
  }
}
</script>

<template>
  <!-- 列表还是上一份快照时整组操作一起禁掉，不必每颗各写一遍"等数据就绪" -->
  <ContentHead :data="data" :busy="busy" :actions-disabled="!listReady || switching">
    <!-- 有选中项时顶栏换成批量操作条，与其它分类同一口径 -->
    <template #actions>
      <template v-if="count">
        <span class="row-selected-count">{{ t("resource.selectedCount", { n: count }) }}</span>
        <button class="mini-btn danger" :disabled="busy" @click="batchRemove">
          {{ t("resource.delete") }}
        </button>
        <button class="mini-btn" :disabled="busy" @click="clear">
          {{ t("resource.clearSelection") }}
        </button>
      </template>
      <!-- 图标 + 文本：头够宽时文字跟出来，窄了只剩图标（见 resource.css 的 .head-btn-text），
           所以每颗都带提示与无障碍名 -->
      <template v-else>
        <button class="mini-btn icon-btn head-btn" :disabled="busy" v-tip="t('resource.serverAdd')"
          :aria-label="t('resource.serverAdd')" @click="openForm(null)">
          <GlyphIcon name="plus" :size="14" />
          <span class="head-btn-text">{{ t("resource.serverAdd") }}</span>
        </button>
        <!-- 服务器列表就在 servers.dat 里：导出 / 导入都是整份换，与其它启动器互通 -->
        <!-- 一条都没有就没什么可导出的：按钮禁掉，提示也不弹（与截图那颗清空同一口径） -->
        <button class="mini-btn icon-btn head-btn" :disabled="busy || !servers.length"
          v-tip="servers.length ? t('resource.serverExport') : ''" :aria-label="t('resource.serverExport')"
          @click="exportList">
          <GlyphIcon name="export" :size="14" />
          <span class="head-btn-text">{{ t("resource.serverExport") }}</span>
        </button>
        <button class="mini-btn icon-btn head-btn" :disabled="busy" v-tip="t('resource.serverImport')"
          :aria-label="t('resource.serverImport')" @click="importList">
          <GlyphIcon name="download" :size="14" />
          <span class="head-btn-text">{{ t("resource.serverImport") }}</span>
        </button>
      </template>
    </template>
  </ContentHead>

  <div v-if="loading" class="item-list">
    <ListSkeleton />
  </div>
  <div v-else-if="!servers.length" class="cat-empty">
    <EmptyState icon="server" :title="t('resource.serversEmptyTitle')" :hint="t('resource.serversEmptyHint')" />
  </div>
  <VirtualList v-else class="item-list" :count="servers.length" :row-gap="RESOURCE_ROW_GAP">
    <template #default="{ start, end }">
      <ResourceRow v-for="item in servers.slice(start, end)" :key="keyOf(item)" class="sv-row" :class="{
        'row-selected': isSelected(item),
        'row-anchor': anchorKey === keyOf(item),
        'row-selecting': selection.size > 0,
      }" :icon="iconOf(item)" :name="item.name" @click="onRowClick({ event: $event, item })"
        @contextmenu.prevent="openMenu({ event: $event, item })">
        <template #select>
          <input type="checkbox" class="row-select" :checked="isSelected(item)" @pointerdown.stop
            @change.stop="toggle(item)" @click.stop />
        </template>
        <template #badges>
          <span v-if="item.acceptTextures" class="badge badge-dim shrink-0 rounded-[6px] bg-accent-soft px-[7px] py-px text-caption text-accent">
            {{ t("resource.acceptTextures") }}
          </span>
          <!-- 在线人数：查到了才显示；查不到时那一行下面会写连不上的原因 -->
          <span v-if="isOnline(item)" class="badge shrink-0 rounded-[6px] bg-accent-soft px-[7px] py-px text-caption text-accent">
            {{
              t("server.players", {
                now: motdOf(item)?.playersOnline ?? 0,
                max: motdOf(item)?.playersMax ?? 0,
              })
            }}
          </span>
        </template>

        <!--
          副标题：**这一行自己回答"能不能连上"** + 地址。
          MOTD 搬去上方那张卡了，这里不再铺彩色分段 —— 一行只有一句话，扫一眼就分得清。
          地址**始终留着**：它是这一行的定位信息，与连不连得上无关
        -->
        <template #sub>
          <span v-if="isLoading(item)" class="sv-state wait">{{ t("server.refreshing") }}</span>
          <span v-else-if="isOnline(item)" class="sv-state ok">{{ t("server.online") }}</span>
          <span v-else class="sv-state off">{{ motdOf(item)?.message || t("server.offline") }}</span>
          <span class="sep mx-[5px] text-dim opacity-70">·</span>
          <span>{{ item.ip }}</span>
        </template>
      </ResourceRow>
      <div v-if="!servers.length" class="empty-tip">{{ t("resource.empty") }}</div>
    </template>
  </VirtualList>

  <!-- 行右键菜单：单行与批量共用，菜单项见 itemMenuItems -->
  <RowMenu v-if="rowMenu" :x="rowMenu.x" :y="rowMenu.y" :items="rowMenu.items" :title="rowMenu.title" @pick="onMenuPick"
    @close="rowMenu = null" />

  <ServerFormModal v-if="form" v-model:form="form" :busy="saving" @submit="save" @close="form = null" />
</template>

<!-- 副标题里的分隔号：与模组行的 `·` 同一套观感；行内间距靠 CSS，不靠空格 -->
<style scoped>
/* 连接状态是三种状态类的颜色，留在 CSS（状态类按 §16.11 不拆）。 */
.sv-state.ok {
  color: var(--green);
}

.sv-state.off {
  color: var(--red);
}

.sv-state.wait {
  color: var(--text-dim);
}
</style>
