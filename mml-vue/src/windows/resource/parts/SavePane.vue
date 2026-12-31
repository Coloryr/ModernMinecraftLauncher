<script setup lang="ts">
// 存档列表：编辑模式 / 难度 / 极限 / 名字 / 种子、备份、还原、打开目录、删除；数据包是同一分类下的子页
//
// 支持多选（与模组列表同一套口径）：勾选框加选、Shift + 点整段选中，有选中项时顶栏与右键菜单
// **都只有「删除」**（用户口径）。**行尾不排按钮**，单行动作全在右键菜单里，见 RowMenu。
// 批量备份与「还原」都不进批量：备份要一个一个来、还原得逐个挑备份。
import { computed, ref } from "vue";
import { t, tErr } from "../../../lib/i18n";
import { stripFormatting } from "../../../lib/formatting";
import { showToast } from "../../../lib/toast";
import { showError } from "../../../lib/errorDialog";

import { openWindow } from "../../windowManager";
import { launchGame } from "../../../lib/launch";
import {
  api,
  backupSave,
  deleteSave,
  editSave,
  listSaveBackups,
  restoreSaveBackup,
} from "../../../lib/api";
import BaseButton from "../../../components/ui/BaseButton.vue";
import BaseModal from "../../../components/ui/BaseModal.vue";
import BaseSwitch from "../../../components/ui/BaseSwitch.vue";
import FormattedText from "../../../components/ui/FormattedText.vue";
import EmptyState from "../../../components/ui/EmptyState.vue";
import ListSkeleton from "./ListSkeleton.vue";
import ResourceRow from "./ResourceRow.vue";
import SearchBox from "../../../components/ui/SearchBox.vue";
import { useListSearch } from "../composables/useListSearch";
import RowMenu, { type RowMenuItem } from "../../../components/ui/RowMenu.vue";
import VirtualList from "../../../components/ui/VirtualList.vue";
import { RESOURCE_ROW_GAP } from "../../../composables/useVirtualRows";
import { useRowSelect } from "../composables/useRowSelect";
import type { useResourceData } from "../composables/useResourceData";
import type { useResourceOps } from "../composables/useResourceOps";
import type { SaveBackupDto, SaveItemDto } from "../../../lib/bindings";
import { formatSize, formatTime } from "../../../lib/format";

const props = defineProps<{
  /** 数据层，存档列表与加载态从这里取 */
  data: ReturnType<typeof useResourceData>;
  /** 共用操作层，串行化、确认弹窗与打开目录从这里取 */
  ops: ReturnType<typeof useResourceOps>;
}>();

const { saves, instanceUuid, loading, reloadCurrent } = props.data;
const { busy, act, actLocal, askConfirm, askDelete, openFolder } = props.ops;

/** 1.20+ 才有 quick play，低版本设置了也进不去，列表上方不给这一行 */
const quickPlay = computed(() => props.data.instance.value?.quickPlay ?? false);

/** 当前配置的自动进入存档目录名；空串表示没配 */
const autoEnterDir = computed(() => saves.value.find((item) => item.autoEnter)?.dir ?? "");

/**
 * 设置 / 取消自动进入的存档
 *
 * - `dir`: 目标存档目录名；`null` 表示取消
 */
function setAutoEnter(dir: string | null) {
  actLocal(async () => {
    await api.updateInstance(instanceUuid.value, { autoSave: dir });
    // 就地改标记：重拉列表要把每个存档的 level.dat 再解析一遍，为一行标记不值得
    for (const item of saves.value) item.autoEnter = dir !== null && item.dir === dir;
  });
}

/**
 * 在列表上方选自动进入的存档
 *
 * - `event`: 下拉的 change 事件，值是存档目录名，空串表示取消
 */
function onAutoEnterChange(event: Event) {
  const dir = (event.target as HTMLSelectElement).value;
  setAutoEnter(dir || null);
}

function remove(item: SaveItemDto) {
  // 确认框里用**去掉格式码**的名字：那里是纯文本，`§a` 只会显示成乱码
  askDelete(stripFormatting(item.levelName || item.dir), () =>
    deleteSave(instanceUuid.value, item.dir),
  );
}

/** 备份前填备注的弹窗；null 表示没开 */
const backupAsk = ref<{ item: SaveItemDto; note: string } | null>(null);

/** 点击备份：先问备注，空着也可以备份 */
function backup(item: SaveItemDto) {
  backupAsk.value = { item, note: "" };
}

/** 确认备份：备注可选，与云同步的备份备注同一口径 */
async function confirmBackup() {
  const ask = backupAsk.value;
  if (!ask || busy.value) return;
  await act(async () => {
    const name = await backupSave(instanceUuid.value, ask.item.dir, ask.note.trim());
    backupAsk.value = null;
    showToast(t("resource.backupOk", { name }));
  });
}

// ---------- 搜索 ----------
//
// 只过滤**看得见的列表**，不动数据本身。搜索框由本组件 Teleport 到窗口层的子页顶栏，
// 关键词留在这里：切到「数据包」时本组件卸载，两个子页不会互相带着对方的关键词。

/** 名字与目录都参与匹配，名字先去掉 `§` 格式码再比 */
const { keyword, searching, filtered } = useListSearch(
  () => saves.value,
  (item) => `${stripFormatting(item.levelName)}\n${item.dir}`,
);

// ---------- 多选（顶栏批量操作） ----------
//
// 与模组列表同一套口径，选中逻辑见 useRowSelect。存档只有列表视图，整段顺序就是搜索后看得见的那一段。

/** 选中键用**目录名**：它就是后端认的存档身份，备份 / 删除前后都不变 */
const { selected, anchorKey, count, isSelected, toggle, onRowClick, clear } = useRowSelect<SaveItemDto>({
  keyOf: (item) => item.dir,
  order: () => filtered.value,
});

/** 选中的那些存档 */
const selectedItems = computed(() => saves.value.filter(isSelected));

/** 批量删除（进回收站）：删完选中项已经不在列表里了，直接清空选择 */
function batchRemove() {
  const picked = selectedItems.value;
  if (!picked.length) return;
  const names = picked.map((item) => item.levelName || item.dir);
  askConfirm(
    t("resource.delete"),
    picked.length === 1
      ? t("resource.batchDeleteSaveConfirmSingle", { name: names[0] })
      : t("resource.batchDeleteSaveConfirmMultiple", { n: picked.length }),
    async () => {
      await act(async () => {
        for (const item of picked) await deleteSave(instanceUuid.value, item.dir);
      });
      clear();
    },
    // act 内部已经重拉过列表了，这里别再拉一遍
    { reload: false, list: picked.length > 1 ? names : undefined },
  );
}

/**
 * 要还原的那个存档 + 它的备份列表，`null` 表示弹窗没开
 *
 * 列表在**点开弹窗时**才去后端取：备份数已随存档列表给过来（`item.backups`），有没有备份不用额外请求。
 */
const restorePick = ref<{ item: SaveItemDto; list: SaveBackupDto[] } | null>(null);

// ---------- 右键菜单 ----------
//
// 单行与批量共用 RowMenu：没有选中项时是单行菜单，动作只作用在右键那一行；
// 有选中项时是批量菜单，**只有「删除」**（用户口径）。

/** 打开着的菜单；`item` 为 `null` 表示批量菜单 */
const rowMenu = ref<{
  x: number;
  y: number;
  title?: string;
  items: RowMenuItem[];
  item: SaveItemDto | null;
} | null>(null);

/** 单行菜单项 */
function itemMenuItems(item: SaveItemDto): RowMenuItem[] {
  // 「编辑存档」放最前：改模式与难度是这个列表里唯一的"改内容"动作。
  // 损坏的存档置灰：它没有 `Data` 复合标签，后端 set_mode 必然返回 DataNotFound
  const items: RowMenuItem[] = [
    // 「进入存档」与「自动进入」都依赖 1.20+ 的 quick play，低版本没有等价参数，不给入口
    ...(quickPlay.value
      ? [
        { id: "enter-world", label: t("resource.enterWorld") },
        {
          id: "auto-enter",
          label: item.autoEnter ? t("resource.autoEnterOff") : t("resource.autoEnterOn"),
        },
      ]
      : []),
    { id: "edit", label: t("resource.saveEdit"), disabled: item.broken },
    // 「修改配置文件」开配置窗口，直接落到这个存档的文件树：
    // 编辑弹窗只管 level.dat 那几项，这个存档下其它文件在那边看与改
    { id: "config", label: t("actions.editConfig") },
    { id: "backup", label: t("resource.backup") },
  ];
  // 有备份才给还原入口：没有备份的存档点还原只会弹一句"还没有备份"
  if (item.backups) items.push({ id: "restore", label: t("resource.restore") });
  items.push({ id: "rename", label: t("resource.rename"), separated: true });
  items.push({ id: "open-folder", label: t("resource.openFolder"), separated: true });
  items.push({ id: "remove", label: t("resource.delete"), danger: true, separated: true });
  return items;
}

/** 打开右键菜单 */
function openMenu(payload: { event: MouseEvent; item: SaveItemDto }) {
  const x = payload.event.clientX;
  const y = payload.event.clientY;

  // 有选中项时，右键 = **批量动作**：只给「删除」，「备份」留在顶栏那条批量条上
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

  rowMenu.value = { x, y, items: itemMenuItems(payload.item), item: payload.item };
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
    case "enter-world":
      void enterWorld(item);
      break;
    case "auto-enter":
      toggleAutoEnter(item);
      break;
    case "edit":
      openEdit(item);
      break;
    case "config":
      // 配置文件窗口直接落到这个存档；实例取本窗口锁定的那个，两边才看的是同一个实例
      openWindow("config", { uuid: instanceUuid.value, saveDir: item.dir });
      break;
    case "backup":
      backup(item);
      break;
    case "restore":
      openRestore(item);
      break;
    case "rename":
      props.ops.askRename("saves", item.dir);
      break;
    case "open-folder":
      openFolder("saves", item.dir);
      break;
    case "remove":
      remove(item);
      break;
  }
}

/** 直接进这个存档：后端会把它拼成 `--quickPlaySingleplayer`（1.20+ 才有） */
function enterWorld(item: SaveItemDto) {
  actLocal(async () => {
    if (!(await launchGame(instanceUuid.value, item.dir))) return;
    // 启动交给后台任务，这里立刻返回：说一句，别让人以为没反应
    showToast(t("resource.enterWorldStarted"));
  });
}

/**
 * 把某个存档设为该实例的自动进入存档，已经是就取消
 *
 * - `item`: 存档条目
 */
function toggleAutoEnter(item: SaveItemDto) {
  setAutoEnter(item.autoEnter ? null : item.dir);
}

function openRestore(item: SaveItemDto) {
  actLocal(async () => {
    const list = await listSaveBackups(instanceUuid.value, item.dir);
    if (!list.length) {
      showToast(t("resource.backupNone"));
      return;
    }
    restorePick.value = { item, list };
  });
}

/** 选中某个备份：先确认（**破坏性**），再还原并重拉列表 */
function pickRestore(backupFile: string) {
  const pick = restorePick.value;
  if (!pick) return;
  restorePick.value = null;
  const name = stripFormatting(pick.item.levelName || pick.item.dir);
  askConfirm(
    t("resource.restore"),
    t("resource.restoreConfirm", { name }),
    async () => {
      await act(async () => {
        await restoreSaveBackup(instanceUuid.value, pick.item.dir, backupFile);
      });
    },
    // act 里已经重拉过列表了
    { reload: false },
  );
}

// ---------- 编辑存档 ----------
//
// 写的是存档里的 level.dat，后端 `resource_save_edit` 一次全部下发。实例运行时后端拒绝。

/**
 * 编辑弹窗的草稿；`null` 表示没开
 *
 * 初值取**列表里那一条**，不重新读盘。种子在列表里就是字符串，一路带着走。
 */
const editForm = ref<{
  item: SaveItemDto;
  levelName: string;
  gameType: number;
  difficulty: number;
  hardCore: boolean;
  seed: string;
} | null>(null);
const editBusy = ref(false);
/** 碰过输入框或点过保存才报红，弹窗刚开时不报警，与分组名弹窗同一口径 */
const editTouched = ref(false);

/**
 * 打开编辑弹窗
 *
 * 实例跑着的时候**不开**：游戏退出时会用它内存里的值覆盖 level.dat，改了也白改，所以先查运行状态并给提示。
 * 运行标记取自 `main_get_instances`，使用内核的全局运行状态。
 *
 * - `item`: 要编辑的那条存档
 */
async function openEdit(item: SaveItemDto) {
  try {
    const list = await api.getInstances();
    if (list.some((one) => one.uuid === instanceUuid.value && one.running)) {
      showError(t("err.instanceRunning"));
      return;
    }
  } catch (e) {
    showError(tErr(e));
    return;
  }

  editForm.value = {
    item,
    levelName: item.levelName,
    gameType: item.gameType,
    difficulty: item.difficulty,
    hardCore: item.hardCore,
    seed: item.seed,
  };
  editTouched.value = false;
}

/**
 * 取值能不能在下拉里摆出来，即 0–3
 *
 * 旧存档的 GameType 常见 -1，那时只画一条禁用的「未知」占位，必须重新选才能存。
 */
function isKnownValue(value: number): boolean {
  return value >= 0 && value <= 3;
}

/** 种子是否合法：十进制整数、可带负号，且落在 i64 范围内；口径与后端 `resource_save_edit` 一致 */
function seedValid(text: string): boolean {
  const trimmed = text.trim();
  if (!/^-?\d+$/.test(trimmed)) return false;
  // 用 BigInt 比范围：种子常常超出 JS 的安全整数范围，按 Number 判定会漏
  const value = BigInt(trimmed);
  return value >= -(2n ** 63n) && value <= 2n ** 63n - 1n;
}

/** 名字的校验结果，空串表示没问题 */
const editNameError = computed(() => {
  const form = editForm.value;
  if (!form) return "";
  return form.levelName.trim() ? "" : t("err.saveNameEmpty");
});

/** 种子的校验结果，空串表示没问题 */
const editSeedError = computed(() => {
  const form = editForm.value;
  if (!form) return "";
  return seedValid(form.seed) ? "" : t("err.saveSeed");
});

/**
 * 随机一个种子填进输入框
 *
 * 用 `crypto` 取 8 个随机字节按 i64 解释：level.dat 里的种子就是这个范围，`Math.random` 只有 53 位。
 */
function randomSeed() {
  const form = editForm.value;
  if (!form) return;

  const bytes = crypto.getRandomValues(new Uint8Array(8));
  let value = 0n;
  for (const byte of bytes) value = (value << 8n) | BigInt(byte);
  form.seed = BigInt.asIntN(64, value).toString();
  editTouched.value = true;
}

/** 模式或难度还是"认不出来的原值"：给一条重新选的提示 */
const editModeUnknown = computed(() => {
  const form = editForm.value;
  if (!form) return false;
  return !isKnownValue(form.gameType) || !isKnownValue(form.difficulty);
});

/** 点过保存之后才报的那几处错 */
const editInvalid = computed(
  () => editTouched.value && (editModeUnknown.value || !!editNameError.value || !!editSeedError.value),
);

/**
 * 保存：写回 level.dat，然后重拉列表
 *
 * 模式与难度只在行的悬停提示里显示，重拉一次让它们对齐；实例运行时后端回 `err.instanceRunning`，弹窗留着不关。
 */
async function saveEdit() {
  const form = editForm.value;
  if (!form || editBusy.value) return;
  editTouched.value = true;
  if (editInvalid.value) return;
  editBusy.value = true;
  try {
    await editSave(instanceUuid.value, form.item.dir, {
      gameType: form.gameType,
      difficulty: form.difficulty,
      hardCore: form.hardCore,
      levelName: form.levelName.trim(),
      seed: form.seed.trim(),
    });
    editForm.value = null;
    await reloadCurrent();
    showToast(t("resource.saveEditOk"));
  } catch (e) {
    showError(tErr(e));
  } finally {
    editBusy.value = false;
  }
}

/** 游戏模式的取值名，下标就是 level.dat 的 GameType */
const GAME_TYPES = ["survival", "creative", "adventure", "spectator"];

/** 难度的取值名，下标就是 level.dat 的 Difficulty */
const DIFFICULTIES = ["peaceful", "easy", "normal", "hard"];

/** 游戏模式：level.dat 的 GameType，取值 0–3；认不出的（旧存档常见 -1）按未知显示 */
function modeLabel(value: number): string {
  return GAME_TYPES[value]
    ? t(`resource.gameType.${GAME_TYPES[value]}`)
    : t("resource.saveValueUnknown");
}

/** 难度：level.dat 的 Difficulty，取值 0–3 */
function difficultyLabel(value: number): string {
  return DIFFICULTIES[value]
    ? t(`resource.difficulty.${DIFFICULTIES[value]}`)
    : t("resource.saveValueUnknown");
}

/**
 * 悬停提示：行里放不下的那几条信息
 *
 * 行上只有名字、目录、上次游玩与几个徽标，游戏模式与难度没有展示位，这里补上；
 * 一行一条，靠 `\n` 断行（`.app-tip` 是 `pre-line`）。
 *
 * - `item`: 存档条目
 *
 * # 返回值
 *
 * 多行提示文本
 */
function saveTip(item: SaveItemDto): string {
  return [
    t("resource.saveModeLine", { value: modeLabel(item.gameType) }),
    t("resource.saveDifficultyLine", { value: difficultyLabel(item.difficulty) }),
    t("resource.lastPlayed", { time: formatTime(item.lastPlayed) }),
    t("resource.backupCount", { n: item.backups }),
    t("resource.saveDirLine", { dir: item.dir }),
  ].join("\n");
}
</script>

<template>
  <!-- 搜索框挂到窗口层那条子页切换栏上，与「存档 / 数据包」并排；关键词归本页，
       切到数据包时本组件卸载，框也跟着走 -->
  <Teleport to="#resource-saves-search">
    <SearchBox v-model="keyword" :placeholder="t('resource.saveSearch')" :clear-label="t('resource.searchClear')"
      width="100%" />
  </Teleport>

  <!-- 操作条挂到窗口层那条子页切换栏上，切换「存档 / 数据包」时这一条不重建，见 ResourceWindow。
       有选中项时顶栏换成批量操作条，与模组列表同一口径。
       这一条与右键的批量菜单**动作一致**，都只有「删除」：批量备份用户不要 -->
  <Teleport to="#resource-saves-actions">
    <!-- 实例云同步：独立窗口，标题栏里选服务器与实例 -->
    <BaseButton size="sm" :disabled="busy" @click="openWindow('cloud', { uuid: instanceUuid })">
      {{ t("cloud.title") }}
    </BaseButton>
    <template v-if="count">
      <span class="row-selected-count">{{ t("resource.selectedCount", { n: count }) }}</span>
      <BaseButton size="sm" variant="danger" :disabled="busy" @click="batchRemove">
        {{ t("resource.delete") }}
      </BaseButton>
      <BaseButton size="sm" :disabled="busy" @click="clear">
        {{ t("resource.clearSelection") }}
      </BaseButton>
    </template>
  </Teleport>

  <div v-if="loading" class="item-list">
    <ListSkeleton />
  </div>
  <div v-else-if="!saves.length" class="cat-empty">
    <EmptyState icon="archive" :title="t('resource.savesEmptyTitle')" :hint="t('resource.savesEmptyHint')" />
  </div>
  <VirtualList v-else class="item-list" :count="filtered.length" :row-gap="RESOURCE_ROW_GAP">
    <!-- 自动进入存档：整个实例只有一个目标，列表上方直接选；对应那行有「自动进入」徽标。
         搜索时这条让位：它选的是全量里的一个目录，摆在过滤结果上方只会让人以为只对结果生效 -->
    <template v-if="quickPlay && saves.length && !searching" #header>
      <div class="auto-enter-row mb-2 flex items-center gap-2">
        <span class="auto-enter-label shrink-0 whitespace-nowrap text-body text-dim">{{ t("resource.autoEnter") }}</span>
        <select class="field-select auto-enter-select" :value="autoEnterDir" :disabled="busy"
          @change="onAutoEnterChange">
          <option value="">{{ t("resource.autoEnterNone") }}</option>
          <option v-for="item in saves" :key="item.dir" :value="item.dir">
            {{ stripFormatting(item.levelName || item.dir) }}
          </option>
        </select>
      </div>
    </template>
    <template #default="{ start, end }">
      <ResourceRow v-for="item in filtered.slice(start, end)" :key="item.dir" :icon="item.icon"
        :name="item.levelName || item.dir" v-tip="saveTip(item)" :class="{
          'row-selected': isSelected(item),
          'row-anchor': anchorKey === item.dir,
          'row-selecting': selected.size > 0,
        }" @click="onRowClick({ event: $event, item })" @contextmenu.prevent="openMenu({ event: $event, item })">
        <!-- 多选勾选框，与模组列表同一套，见 useRowSelect -->
        <template #select>
          <input type="checkbox" class="row-select" :checked="isSelected(item)" @pointerdown.stop
            @change.stop="toggle(item)" @click.stop />
        </template>
        <!-- 存档名可以带 `§` 格式码（地图作者常用来上色），过一遍显示期解析 -->
        <template #name>
          <FormattedText :text="item.levelName || item.dir" />
        </template>
        <template #badges>
          <!-- 实例配了启动后自动进入这个存档，给个标记 -->
          <span v-if="item.autoEnter" class="badge badge-on shrink-0 rounded-[6px] bg-accent-soft px-[7px] py-px text-caption text-accent">{{ t("resource.autoEnter") }}</span>
          <span v-if="item.broken" class="badge badge-red shrink-0 rounded-[6px] bg-accent-soft px-[7px] py-px text-caption text-accent">{{ t("resource.broken") }}</span>
          <!-- 极限模式：复用编辑弹窗里那条既有文案，不再写死英文 -->
          <span v-if="item.hardCore" class="badge badge-red shrink-0 rounded-[6px] bg-accent-soft px-[7px] py-px text-caption text-accent">{{ t("resource.saveHardcoreField") }}</span>
          <!-- 有备份才给还原入口：没有备份的存档点还原只会弹一句"还没有备份" -->
          <span v-if="item.backups" class="badge shrink-0 rounded-[6px] bg-accent-soft px-[7px] py-px text-caption text-accent">
            {{ t("resource.backupCount", { n: item.backups }) }}
          </span>
        </template>
        <!-- 目录名也可能带 `§` 格式码（存档文件夹是玩家自己起的名），与名字同一套解析 -->
        <template #sub>
          <FormattedText :text="item.dir" /> · {{ t("resource.lastPlayed", { time: formatTime(item.lastPlayed) }) }}
        </template>
      </ResourceRow>
      <!-- 搜不到与"确实没有存档"分开说，与模组列表同一口径 -->
      <div v-if="!filtered.length" class="empty-tip">
        {{ searching ? t("resource.saveSearchEmpty") : t("resource.empty") }}
      </div>
    </template>
  </VirtualList>

  <!-- 行右键菜单：单行与批量共用，菜单项都在本文件的 itemMenuItems / openMenu 里算 -->
  <RowMenu v-if="rowMenu" :x="rowMenu.x" :y="rowMenu.y" :items="rowMenu.items" :title="rowMenu.title" @pick="onMenuPick"
    @close="rowMenu = null" />

  <!--
    编辑存档：名字 / 游戏模式 / 难度 / 极限模式 / 地图种子，写回该存档的 level.dat

    模式与难度**只能选 0–3**：原值认不出来时（旧存档的 GameType 常见 -1）多画一条禁用的
    「未知」占位，把现状摆在眼前，逼用户重新选一个 —— 直接存会把"认不出来"悄悄写成"生存"。

    种子是**字符串**：它在 level.dat 里是 i64，超过 JS 的安全整数范围，当数字过一遍就变样了。
    名字与种子的红框与提示在碰过之后才出现，与分组名弹窗同一口径。
  -->
  <BaseModal v-if="editForm" :title="t('resource.saveEdit')" :closable="false" @close="editForm = null">
    <p class="save-edit-name m-0 mb-0.5 text-title text-fg">
      <FormattedText :text="editForm.item.levelName || editForm.item.dir" />
    </p>
    <p class="save-edit-dir m-0 overflow-hidden text-ellipsis whitespace-nowrap text-meta text-dim" :title="editForm.item.dir">{{ editForm.item.dir }}</p>

    <label class="field-label" for="resource-save-name">{{ t("resource.saveNameField") }}</label>
    <input id="resource-save-name" v-model="editForm.levelName" class="field-input"
      :class="{ 'is-invalid': editTouched && !!editNameError }" spellcheck="false" @input="editTouched = true"
      @keydown.enter="saveEdit" />
    <p v-if="editTouched && editNameError" class="error-text">{{ editNameError }}</p>

    <div class="field-row-2">
      <div>
        <label class="field-label" for="resource-save-mode">{{ t("resource.saveModeField") }}</label>
        <select id="resource-save-mode" v-model.number="editForm.gameType" class="field-select"
          :class="{ 'is-invalid': editTouched && !isKnownValue(editForm.gameType) }" @change="editTouched = true">
          <option v-if="!isKnownValue(editForm.gameType)" :value="-1" disabled>
            {{ t("resource.saveValueUnknown") }}
          </option>
          <option v-for="(name, index) in GAME_TYPES" :key="name" :value="index">
            {{ t(`resource.gameType.${name}`) }}
          </option>
        </select>
      </div>
      <div>
        <label class="field-label" for="resource-save-difficulty">{{ t("resource.saveDifficultyField") }}</label>
        <select id="resource-save-difficulty" v-model.number="editForm.difficulty" class="field-select"
          :class="{ 'is-invalid': editTouched && !isKnownValue(editForm.difficulty) }" @change="editTouched = true">
          <option v-if="!isKnownValue(editForm.difficulty)" :value="-1" disabled>
            {{ t("resource.saveValueUnknown") }}
          </option>
          <option v-for="(name, index) in DIFFICULTIES" :key="name" :value="index">
            {{ t(`resource.difficulty.${name}`) }}
          </option>
        </select>
      </div>
    </div>
    <p v-if="editTouched && editModeUnknown" class="error-text">{{ t("resource.saveEditUnknown") }}</p>

    <label class="field-label" for="resource-save-seed">{{ t("resource.saveSeedField") }}</label>
    <!-- 输入框 + 随机：`.path-row` 是"输入框 + 按钮一行"的通用写法，按钮靠它跟输入框等高 -->
    <div class="path-row">
      <input id="resource-save-seed" v-model="editForm.seed" class="field-input"
        :class="{ 'is-invalid': editTouched && !!editSeedError }" spellcheck="false" @input="editTouched = true"
        @keydown.enter="saveEdit" />
      <BaseButton size="sm" class="pick-btn" @click="randomSeed">
        {{ t("resource.saveSeedRandom") }}
      </BaseButton>
    </div>
    <p v-if="editTouched && editSeedError" class="error-text">{{ editSeedError }}</p>

    <div class="save-edit-switch mt-3.5 flex items-center justify-between gap-3">
      <span class="field-label">{{ t("resource.saveHardcoreField") }}</span>
      <BaseSwitch v-model="editForm.hardCore" />
    </div>

    <div class="modal-actions">
      <BaseButton :disabled="editBusy" @click="editForm = null">{{ t("resource.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="editBusy" @click="saveEdit">
        {{ t("resource.save") }}
      </BaseButton>
    </div>
  </BaseModal>

  <!-- 备份前填备注：与云同步的备份备注同一口径，空着也能备 -->
  <BaseModal v-if="backupAsk" :title="t('resource.backup')" :closable="false" @close="backupAsk = null">
    <p class="m-0 mb-2 overflow-hidden text-ellipsis whitespace-nowrap text-title text-fg">
      <FormattedText :text="backupAsk.item.levelName || backupAsk.item.dir" />
    </p>
    <label class="field-label" for="resource-save-backup-note">{{ t("cloud.backupNote") }}</label>
    <input id="resource-save-backup-note" v-model="backupAsk.note" class="field-input" :disabled="busy"
      maxlength="80" :aria-label="t('cloud.backupNote')" :placeholder="t('cloud.backupNotePlaceholder')"
      @keydown.enter="confirmBackup" />
    <div class="modal-actions">
      <BaseButton :disabled="busy" @click="backupAsk = null">{{ t("resource.cancel") }}</BaseButton>
      <BaseButton variant="primary" :disabled="busy" @click="confirmBackup">
        {{ t("resource.backup") }}
      </BaseButton>
    </div>
  </BaseModal>

  <!-- 选一个备份来还原（破坏性，选中后还会再确认一次） -->
  <BaseModal v-if="restorePick" :title="t('resource.restorePickTitle')" :closable="false" @close="restorePick = null">
    <div class="backup-pick-list mr-[-8px] flex max-h-[320px] flex-col gap-1 overflow-y-auto pr-2">
      <button v-for="b in restorePick.list" :key="b.file" class="backup-pick-row flex w-full cursor-pointer items-center gap-2.5 rounded-ctl border border-border bg-hover p-[8px_12px] text-left text-body text-fg transition-all duration-150 [font-family:inherit] enabled:hover:border-accent enabled:hover:bg-accent-soft enabled:hover:text-accent disabled:cursor-default disabled:opacity-50" :disabled="busy"
        @click="pickRestore(b.file)">
        <span class="backup-pick-name min-w-0 flex-1 overflow-hidden text-ellipsis whitespace-nowrap" :title="b.file">{{ b.file }}</span>
        <span class="backup-pick-meta shrink-0 text-meta text-dim">{{ formatTime(b.time) }} · {{ formatSize(b.size) }}<template v-if="b.note"> · {{ b.note }}</template></span>
      </button>
    </div>
    <div class="modal-actions">
      <BaseButton @click="restorePick = null">{{ t("resource.cancel") }}</BaseButton>
    </div>
  </BaseModal>
</template>

<!-- 编辑弹窗与备份弹窗的样式都走 scoped：BaseModal 是 Teleport 到 body 的，
     窗口级 resource.css 那套 .resource-layout 前缀够不着它（备注弹窗同理） -->
<style scoped>
/* 排版已移到模板上的工具类，这里只留两类必须留在 CSS 的规则：
   覆盖全局 .field-label / .field-select 的复合选择器（无层优先级才压得住）。 */

/* 极限模式的标签不要 .field-label 的上下外边距 */
.save-edit-switch .field-label {
  margin: 0;
}

/* 只收横向尺寸：.field-select 自带 width: 100%，用复合选择器压过它 */
.auto-enter-row .field-select.auto-enter-select {
  flex: 1;
  width: auto;
  min-width: 0;
}
</style>
