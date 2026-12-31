<script setup lang="ts">
// 资源管理窗口：左侧分类导航 + 右侧内容区（存档分类下另有「数据包」子页）
// 数据来自 resource_* 命令；删除进回收站，操作后重拉当前分类。
//
// **一个实例一个窗口**：实例是窗口身份的一部分，打开时就锁定、窗口内不再选择实例。
//
// 这个文件只做编排：
// - 数据与加载 → useResourceData（分类 / 子页选择也在那儿）；共用操作 → useResourceOps
// - 各分类的列表 → parts/*Pane.vue；窗口级样式 → resource.css（非 scoped）
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import GlobalSearchBar from "../../components/GlobalSearchBar.vue";
import { t, tErr } from "../../lib/i18n";
import type { GlobalSearchCommand } from "../../lib/globalSearch";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";

import { commands, type ModImportCandidateDto, type ModItemDto } from "../../lib/bindings";
import { useFileDrop } from "../../composables/useFileDrop";
import type { FileDropPayload } from "../../composables/useFileDrop";
import { useWindowRefresh } from "../../composables/useWindowRefresh";
import { useStaggerEnter } from "../../composables/useStaggerEnter";
import { useResourceStatus } from "../../lib/resourceTasks";
import { clearTargetCategory, openWindow, targetCategory } from "../windowManager";
import { useModDeps } from "./composables/useModDeps";
import { useResourceData } from "./composables/useResourceData";
import { useResourceOps } from "./composables/useResourceOps";
import { useResourceView } from "./composables/useResourceView";
import CategoryRail from "../../components/CategoryRail.vue";
import ConfirmModal from "./parts/ConfirmModal.vue";
import ContentHead from "./parts/ContentHead.vue";
import RenameModal from "./parts/RenameModal.vue";
import SaveTabs from "./parts/SaveTabs.vue";
import DatapackPane from "./parts/DatapackPane.vue";
import DropConflictModal from "./parts/DropConflictModal.vue";
import ModImportModal from "./parts/mod/ModImportModal.vue";
import { buildGlobalSearchCommands } from "../main/globalSearchCommands";
import DropOverlay from "../../components/ui/DropOverlay.vue";
import InstanceChip from "../../components/ui/InstanceChip.vue";
import ModPane from "./parts/ModPane.vue";
import ModDepsPage from "./parts/mod/ModDepsPage.vue";
import PackPane from "./parts/PackPane.vue";
import SavePane from "./parts/SavePane.vue";
import SchematicPane from "./parts/SchematicPane.vue";
import ScreenshotPane from "./parts/ScreenshotPane.vue";
import ServerPane from "./parts/ServerPane.vue";
import ShaderPane from "./parts/ShaderPane.vue";
import { dropKindOf, RESOURCE_CATEGORIES, type CategoryId } from "./types";
import "./resource.css";

// 必须显式声明 close：不声明的话 Vue 会把父级的 @close 当 attrs 透传到根组件（WindowFrame），
// 与模板里的 @close="$emit('close')" 合并成两个处理器 —— 一次"返回"会调两遍 closeWindow()，
// 第二遍时 currentKind 已经回到 main，于是"返回"变成退出应用
defineEmits<{
  /** 窗口要关掉，由外壳真正执行 */
  (e: "close"): void;
}>();

/**
 * 切换分类：内容标题只渐变、不位移；列表里的块按顺序落下
 *
 * 模组页的"块"是分组：分组全收起时里面没有行，只认 `.item-row` 等于切回来没动画，所以两层都写在这里。
 */
const { enter: enterPane, leave: leavePane } = useStaggerEnter(".mod-group, .item-row", {
  fade: ".content-head",
});

/**
 * 视图偏好：分类顺序 / 上次打开的类别 / 模组展示方式
 *
 * 存在**实例**的 `gui_setting.json` 里，所以要先有实例才能读；挂成数据层的实例就绪回调，
 * 在它拉列表**之前**跑，第一次就按记住的顺序与类别显示。
 */
const data = useResourceData();
const view = useResourceView(data);
const ops = useResourceOps(data);
const { category, saveTab, instance, instanceUuid, dpSave, sync, mods, categoryCounts } = data;
const { confirmBox, renameAsk } = ops;
const { load: loadView } = view;

/**
 * 依赖关系：依赖图与"要和哪几个一起改"都在后端算，见 useModDeps
 *
 * 放在窗口层是因为依赖图是**整页子页面**：标题栏换成模组名、带返回键，内容区整块换成画布。
 */
const deps = useModDeps(mods, instanceUuid);

/** 正在看依赖图的模组；null 表示不在子页面 */
const depItem = ref<ModItemDto | null>(null);

/** 依赖图子页面：重置视图的按钮在标题栏，方法从这里调 */
const depPage = ref<{ resetView: () => void; showAll: () => void } | null>(null);

/** 子页面标题：有名字用名字，没有用文件名 */
const depTitle = computed(() =>
  depItem.value
    ? t("resource.depTreeTitle", { name: depItem.value.name || depItem.value.file })
    : t("resource.title"),
);

/**
 * 依赖图里双击节点：把这张图换成以它为目标
 *
 * - `key`: 被双击节点的 modid（小写）
 */
function rerootDep(key: string) {
  const item = deps.itemOf(key);
  if (item) depItem.value = item;
}

data.setInstanceReadyHook(async () => {
  await loadView();
  // 本次打开指定了类别（「右键实例 → 查看模组」）就按它来，否则回到上次打开的那一类；
  // 单窗口模式的参数用完即清，多窗口时它是这个窗口 URL 身份的一部分
  const wanted = targetCategory();
  const wantedCategory = RESOURCE_CATEGORIES.find((c) => c.id === wanted)?.id;
  category.value = wantedCategory ?? view.initialCategory.value;
  // 用完即清：之后在窗口里切分类不会被这一个参数拽回来
  if (wanted) clearTargetCategory();
});

// 记住这次看的是哪一类：下次打开直接停在这儿
watch(category, (id) => view.rememberCategory(id));

/**
 * 资源下载任务的订阅
 *
 * 本窗口不显示进度条，只借 lib/resourceTasks 里那条"有资源下载完成"的标记：切回来时据此决定是否重读列表。
 */
const { init: initResourceStatus } = useResourceStatus(false);

/** 订阅的解绑函数；它异步挂上，挂好之前窗口可能已经关了 */
let unlistenStatus: (() => void) | null = null;
let gone = false;

onMounted(async () => {
  const unlisten = await initResourceStatus();
  if (gone) {
    unlisten();
    return;
  }
  unlistenStatus = unlisten;
  await sync();
});

onUnmounted(() => {
  gone = true;
  modScanSeq += 1;
  unlistenStatus?.();
  unlistenStatus = null;
});

// 兼容旧的切回刷新入口（现为空实现）；每次进入页面由 onMounted 调用 sync。实例可能已被主窗口
// 切走、模组列表可能刚被下载改过，两种都靠 sync 自己判断；都没变就不重读
useWindowRefresh(sync);

/** 切分类：只改选择，加载由 useResourceData 里的 watch 负责 */
function selectCategory(id: CategoryId) {
  category.value = id;
}

/** 共用分类栏选中一项：只认已知分类 id，空串等其它值忽略 */
function onPickCategory(id: string) {
  if (RESOURCE_CATEGORIES.some((item) => item.id === id)) selectCategory(id as CategoryId);
}

/** 共用分类栏拖完顺序：过滤掉不认识的值后写回该实例的偏好 */
function onReorderCategory(order: string[]) {
  view.setOrder(order.filter((id): id is CategoryId => RESOURCE_CATEGORIES.some((item) => item.id === id)));
}

/**
 * 左侧分类栏的条目：顺序取该实例的偏好，文案跟着语言，条目数来自数据层（未加载的由后台计数预取补上）。
 */
const railItems = computed(() => {
  const counts = categoryCounts.value;
  return view.order.value.flatMap((id) => {
    const item = RESOURCE_CATEGORIES.find((c) => c.id === id);
    if (!item) return [];
    const count = counts[id];
    return [{ id, label: t(item.labelKey), ...(count === undefined ? {} : { count }) }];
  });
});

/**
 * 内容区切换动画的 key，见模板里的 `<Transition name="pane-swap">`
 *
 * 分类变了才换 key。**存档那一类的两个子页共用一个分类 id**，所以子页也要进 key，否则切子页不触发动画。
 */
const paneKey = computed(() =>
  category.value === "saves" ? `saves:${saveTab.value}` : category.value,
);

/** 「下载资源」：开「添加资源」窗口，与主窗口侧边栏那个入口同一个去处 */
function openDownload() {
  // 带上本窗口锁定的实例：添加资源窗口是固定窗口，不带就按主窗口当前选中的实例走，
  // 与本窗口看的可能不是同一个。实例已被删掉时留空，由那边自己兜底
  openWindow("add_resource", { uuid: instanceUuid.value || undefined });
}

// ================= 拖拽导入（落点 = 当前面板对应的目录） =================

/** 待处理的拖入：已经预检出同名冲突，等用户在弹窗里选处理方式 */
const dropPending = ref<{
  kind: string;
  parent: string | null;
  paths: string[];
  conflicts: string[];
} | null>(null);
/** 有导入在跑：弹窗按钮置灰 */
const dropBusy = ref(false);

/** 拖入模组后扫描出的候选，等用户在弹窗里勾选 */
const modImport = ref<{ candidates: ModImportCandidateDto[] } | null>(null);
/** 正在简单扫描拖入的模组：显示扫描中弹窗 */
const modScanning = ref(false);
/** 勾选导入查到同名冲突，等用户在冲突弹窗里选处理方式 */
const modConflict = ref<{ keys: string[]; conflicts: string[] } | null>(null);
/** 模组扫描 / 导入在跑：相关弹窗按钮置灰 */
const modImportBusy = ref(false);
/** 扫描序号：关掉弹窗或再次拖入时让旧扫描结果作废 */
let modScanSeq = 0;

/** 当前面板对应的后端 kind */
const dropKind = computed(() => dropKindOf(category.value, saveTab.value));

/** 能整目录拖入的分类：资源包 / 光影包 / 数据包 / 存档本身就是目录资源；模组的目录走扫描 */
const DIRECTORY_DROP_KINDS = new Set(["mods", "saves", "resourcepacks", "shaderpacks", "datapacks"]);

/**
 * 当前面板的显示名（遮罩文案里报"落到哪一类"）
 *
 * **数据包子页**要用子页的名字：两者落点不同，分别是 `saves/` 与 `saves/<存档>/datapacks`。
 */
const dropLabel = computed(() => {
  if (category.value === "saves" && saveTab.value === "datapacks") {
    return t("resource.datapacks");
  }
  const item = RESOURCE_CATEGORIES.find((c) => c.id === category.value);
  return item ? t(item.labelKey) : "";
});

/**
 * 数据包那一页的 parent（存档目录名）
 *
 * 数据包挂在某个存档下，落点 `saves/<存档目录名>/datapacks`，必须连它一起传；其它分类传 null。
 */
const dropParent = computed(() => (dropKind.value === "datapacks" ? dpSave.value : null));

/** 全局搜索指令：文件夹与导航之外，再补本窗口的刷新与打开当前分类文件夹 */
const globalSearchCommands = computed<GlobalSearchCommand[]>(() => {
  const owner = instanceUuid.value
    ? {
        uuid: instanceUuid.value,
        name: instance.value?.name ?? instanceUuid.value,
        modpackType: instance.value?.modpackType,
      }
    : null;
  const list = buildGlobalSearchCommands({
    instance: owner,
    openResource: (id) => selectCategory(id),
  });
  if (!owner) return list;

  const kind = dropKindOf(category.value, saveTab.value);
  const parent = dropParent.value;
  const group = t("globalSearch.groupResource");
  const extra: GlobalSearchCommand[] = [
    {
      id: "resource:refreshCurrent",
      title: t("globalSearch.refreshCurrent"),
      subtitle: owner.name,
      group,
      icon: "refresh",
      keywords: [t("globalSearch.aliasAction"), "refresh", "reload", "刷新", "重新加载"],
      enabled: true,
      run: async () => {
        try {
          await data.reloadCurrent();
        } catch (e) {
          showError(tErr(e));
        }
      },
    },
    {
      id: "resource:openCurrentFolder",
      title: t("globalSearch.openCurrentFolder", { name: dropLabel.value }),
      subtitle: owner.name,
      group,
      icon: "folder",
      keywords: [
        t("globalSearch.aliasOpenFolder"),
        t("resource.openFolder"),
        "folder",
        "open folder",
        "打开文件夹",
        dropLabel.value,
        kind,
      ],
      enabled: !(kind === "datapacks" && !parent),
      run: async () => {
        try {
          await commands.resource.openFolder(owner.uuid, kind, null, parent);
        } catch (e) {
          showError(tErr(e));
        }
      },
    },
  ];
  return [...list, ...extra];
});

/** 拖入遮罩的标题：模组页先扫描再选择导入，其它分类直接导入 */
const dropTitle = computed(() =>
  dropKind.value === "mods"
    ? t("resource.modImportDropTitle")
    : t("resource.dropTitleTo", { name: dropLabel.value }),
);

/**
 * 这次拖入接不接，**只在悬停阶段问一次**，见 useFileDrop 的 accept 说明
 *
 * 不接的内容**连拖都拖不进来**：`dragover` 不放行 → 系统画"禁止"光标、松手也不会有 drop。
 * 悬停阶段 DOM 只给 `types` 与能认出来时的 `isDirectory`：资源包 / 光影包 / 数据包 / 存档按目录导入，
 * 模组的目录会扫描里面的 jar；其余分类不收目录。没带文件（文本 / 网页卡片）一律不接。
 * 登录快捷方式松手后由 onFilesDropped 再过滤。
 *
 * 数据包页还得先选中一个存档，否则无处可放。
 */
async function canAcceptDrop(payload: FileDropPayload) {
  if (!dropKind.value || !instanceUuid.value) return false;
  if (dropKind.value === "datapacks" && !dpSave.value) return false;
  if (dropKind.value === "mods") {
    if (modScanning.value || modImport.value || modConflict.value || modImportBusy.value) {
      return false;
    }
  }
  if (payload.isDirectory === true && !DIRECTORY_DROP_KINDS.has(dropKind.value)) return false;
  return payload.types.includes("Files");
}

/** 松手：模组页先简单扫描再弹选择框；其它分类滤掉不收的目录 / 快捷方式，预检同名冲突后直接导入 */
async function onFilesDropped(payload: FileDropPayload) {
  const kind = dropKind.value;
  const uuid = instanceUuid.value;
  const parent = dropParent.value;
  if (!kind || !uuid) return;
  if (kind === "datapacks" && !parent) return;

  if (kind === "mods") {
    if (!payload.paths.length) return;
    const seq = ++modScanSeq;
    modImport.value = null;
    modConflict.value = null;
    modScanning.value = true;
    try {
      const candidates = await commands.resource.scanMods(uuid, payload.paths);
      if (seq !== modScanSeq) return;
      if (!candidates.length) {
        showError(t("resource.modImportEmpty"));
        return;
      }
      modImport.value = { candidates };
    } catch (e) {
      if (seq === modScanSeq) showError(tErr(e));
    } finally {
      if (seq === modScanSeq) modScanning.value = false;
    }
    return;
  }

  // 登录快捷方式一律跳过；目录只在不收文件夹的分类里跳过（材质包 / 光影包等收目录）
  const paths: string[] = [];
  const acceptsFolder = DIRECTORY_DROP_KINDS.has(kind);
  try {
    for (const path of payload.paths) {
      const probe = await commands.windows.probeDrop(path);
      if (probe.kind === "shortcut") continue;
      if (probe.kind === "folder" && !acceptsFolder) continue;
      paths.push(path);
    }
  } catch (e) {
    showError(tErr(e));
    return;
  }
  // 悬停时没认出目录、松手才滤空的，或只剩快捷方式 / 不收的目录：直接跳过
  if (!paths.length) return;

  try {
    const check = await commands.resource.importFiles(uuid, kind, paths, "check", parent);
    if (check.conflicts.length) {
      dropPending.value = { kind, parent, paths, conflicts: check.conflicts };
      return;
    }
    await runImport(kind, parent, paths, "overwrite");
  } catch (e) {
    showError(tErr(e));
  }
}

/** 真正落盘并重拉当前列表 */
async function runImport(kind: string, parent: string | null, paths: string[], mode: string) {
  if (dropBusy.value) return;
  dropBusy.value = true;
  try {
    const result = await commands.resource.importFiles(instanceUuid.value, kind, paths, mode, parent);
    if (result.imported.length) {
      showToast(t("resource.dropImported", { count: result.imported.length }));
    } else if (result.skipped.length) {
      showToast(t("resource.dropSkipped", { count: result.skipped.length }));
    }
    // 磁盘上多/换了文件：重拉当前分类；模组会重解析 jar，但这是导入后必须付的代价
    await data.reloadCurrent();
  } catch (e) {
    showError(tErr(e));
  } finally {
    dropBusy.value = false;
  }
}

/** 冲突弹窗里选完 */
async function answerDrop(mode: string) {
  const pending = dropPending.value;
  dropPending.value = null;
  if (!pending) return;
  await runImport(pending.kind, pending.parent, pending.paths, mode);
}

/** 真正导入勾选的模组并重拉当前列表，调用方负责把忙状态置位 */
async function finishModImport(keys: string[], mode: string) {
  try {
    const result = await commands.resource.importMods(instanceUuid.value, keys, mode);
    if (result.imported.length) {
      showToast(t("resource.modImportImported", { count: result.imported.length }));
    } else if (result.skipped.length) {
      showToast(t("resource.modImportSkipped", { count: result.skipped.length }));
    }
    modImport.value = null;
    modConflict.value = null;
    // 落盘后重拉模组列表；此时才做完整解析
    await data.reloadCurrent();
  } catch (e) {
    showError(tErr(e));
  }
}

/** 选择弹窗里确认：先预检同名冲突，有冲突先问；没有冲突直接导入 */
async function confirmModImport(keys: string[]) {
  if (modImportBusy.value || !keys.length) return;
  modImportBusy.value = true;
  try {
    const check = await commands.resource.importMods(instanceUuid.value, keys, "check");
    if (check.conflicts.length) {
      // 冲突弹窗接替选择弹窗，选完处理方式再真正落盘
      modImport.value = null;
      modConflict.value = { keys, conflicts: check.conflicts };
      return;
    }
    await finishModImport(keys, "overwrite");
  } catch (e) {
    showError(tErr(e));
  } finally {
    modImportBusy.value = false;
  }
}

/** 冲突弹窗里选完：覆盖 / 跳过 / 重命名 后落盘 */
async function answerModConflict(mode: string) {
  const pending = modConflict.value;
  modConflict.value = null;
  if (!pending || modImportBusy.value) return;
  modImportBusy.value = true;
  try {
    await finishModImport(pending.keys, mode);
  } finally {
    modImportBusy.value = false;
  }
}

/** 关掉模组选择弹窗并丢弃这次扫描结果 */
function closeModImport() {
  modScanSeq += 1;
  modImport.value = null;
}

const { fileDragOver } = useFileDrop(onFilesDropped, { accept: canAcceptDrop });
</script>

<template>
  <WindowFrame enter=":scope > *" glass-head :title="depTitle" :back="depItem ? t('actions.back') : ''"
    @back="depItem = null" @close="$emit('close')">
    <!-- 标题栏：当前实例 + 下载资源入口；子页面不显示 -->
    <template #head-right>
      <!-- 子页面：两个视图按钮放标题栏，画布就能铺满整个内容区；只留图标，文字进提示 -->
      <template v-if="depItem">
        <BaseButton size="sm" variant="ghost" class="icon-btn-head" v-tip="t('resource.depGraphReset')"
          :aria-label="t('resource.depGraphReset')" @click="depPage?.resetView()">
          <GlyphIcon name="refresh" :size="15" />
        </BaseButton>
        <BaseButton size="sm" variant="ghost" class="icon-btn-head" v-tip="t('resource.depGraphFit')"
          :aria-label="t('resource.depGraphFit')" @click="depPage?.showAll()">
          <GlyphIcon name="maximize" :size="15" />
        </BaseButton>
      </template>
      <InstanceChip v-else :instance="instance" />
      <!-- 搜索与其他窗口统一放标题栏最右侧，窗口控制按钮之前 -->
      <GlobalSearchBar :commands="globalSearchCommands" :instance-name="instance?.name ?? ''" />
    </template>

    <div class="resource-layout flex h-full gap-4">
      <CategoryRail :all-label="''" :all-count="0" :items="railItems" :active="category" sortable
        :new-label="t('winTitle.addResource')" :new-disabled="!instanceUuid" @pick="onPickCategory"
        @reorder="onReorderCategory" @new-group="openDownload" />

      <section class="cat-content mr-[-26px] flex min-w-0 flex-1 flex-col gap-3">
        <!--
          存档类的两个子页共用这一条顶栏：子页切换栏挂在**窗口层**，子页之间来回切时不重建，
          分段控件的滑块才能从「存档」滑到「数据包」（放在子页里的话是两份控件，滑块只会跳）。

          子页自己的操作条 —— 存档的云同步 / 批量删除、数据包的批量启用禁用 ——
          由子页 Teleport 进 #resource-saves-actions，所以这一条在子页切换时也不用挪位置。
        -->
        <ContentHead v-if="instance && category === 'saves'" :data="data">
          <SaveTabs :data="data" />
          <!-- 子页的搜索框由 SavePane 传送进来：关键词归那一页，切子页时跟着卸载；
               存档子页才显示，空槽留在原地给 Teleport 当落点，但不占顶栏位置 -->
          <div id="resource-saves-search" class="head-search-wrap" v-show="saveTab === 'saves'"></div>
          <!-- 数据包子页的存档选择由 DatapackPane 传送进来，与子页切换同一行 -->
          <div id="resource-datapacks-save" class="head-dp-save" v-show="saveTab === 'datapacks'"></div>
          <template #actions>
            <div id="resource-saves-actions" class="head-pane-actions flex items-center gap-1.5"></div>
          </template>
        </ContentHead>

        <!--
          切分类加一段淡入淡出，与主窗口的 view-swap 同一套观感。
          `<Transition>` 不产生 DOM，所以 .cat-content 的 flex 布局不受影响；
          但里面的 `.pane-swap` 要**复刻**「顶栏 + 列表」之间的纵向间距（gap 12px），
          否则包一层后间距会丢；主窗口的 .detail-instance 也是这么处理的。

          存档类的顶栏在上面那一层，不在这个 Transition 里：间距由 .cat-content 的 gap 给，
          子页之间切换只换下面的列表，顶栏与滑块原地不动。
        -->
        <Transition :css="false" mode="out-in" @enter="enterPane" @leave="leavePane"
          @after-enter="data.settleSwitch">
          <!-- 没有选中实例：只给这一条引导 -->
          <div v-if="!instance" key="__no-instance" class="empty-tip">
            {{ t("resource.notSelected") }}
          </div>
          <div v-else :key="paneKey" class="pane-swap flex min-h-0 flex-1 flex-col gap-3">
            <ScreenshotPane v-if="category === 'screenshots'" :data="data" :ops="ops" />
            <ServerPane v-else-if="category === 'servers'" :data="data" :ops="ops" />
            <ModPane v-else-if="category === 'mods'" :data="data" :ops="ops" :view="view" :deps="deps"
              @open-deps="depItem = $event" />
            <PackPane v-else-if="category === 'resourcepacks'" :data="data" :ops="ops" />
            <ShaderPane v-else-if="category === 'shaders'" :data="data" :ops="ops" />
            <SchematicPane v-else-if="category === 'schematics'" :data="data" :ops="ops" />
            <SavePane v-else-if="saveTab === 'saves'" :data="data" :ops="ops" />
            <DatapackPane v-else :data="data" :ops="ops" />
          </div>
        </Transition>
      </section>

      <!-- 删除 / 清空确认；全窗口共用一份，内容来自 ops -->
      <ConfirmModal v-if="confirmBox" :ops="ops" @close="confirmBox = null" />
      <!-- 重命名：六个分类共用同一份弹窗，见 useResourceOps 的 askRename -->
      <RenameModal v-if="renameAsk" :name="renameAsk.name" @rename="ops.doRename" @close="renameAsk = null" />

      <!-- 拖拽导入：同名冲突问一次（覆盖 / 跳过 / 重命名），选完才落盘 -->
      <DropConflictModal v-if="dropPending" :conflicts="dropPending.conflicts" :busy="dropBusy"
        @close="dropPending = null" @pick="answerDrop" />

      <!-- 模组拖入：先简单扫描列出候选，勾选后预检同名冲突，再按选择的方式落盘 -->
      <ModImportModal v-if="modImport" :candidates="modImport.candidates" :busy="modImportBusy"
        @close="closeModImport" @import="confirmModImport" />
      <DropConflictModal v-if="modConflict" :conflicts="modConflict.conflicts" :busy="modImportBusy"
        @close="modConflict = null" @pick="answerModConflict" />
      <BaseModal v-if="modScanning" :title="t('resource.modImportScanning')" :width="380" :closable="false">
        <p class="modal-text mb-0">{{ t("resource.modImportScanningHint") }}</p>
        <div class="mt-3 flex justify-center" role="status">
          <span class="loading-bar" aria-hidden="true" />
        </div>
      </BaseModal>
    </div>

    <!--
      依赖图：铺满窗口的覆盖层，Teleport 到 body、进出场动画与「项目详情」同一套
      （见 ModDepsPage 里的 .dep-page / .detail-page-*）。
      底下的列表**不卸载**，关掉后滚动位置与分组展开状态都还在。
    -->
    <Teleport to="body">
      <transition name="detail-page">
        <ModDepsPage v-if="depItem" ref="depPage" :item="depItem" :load-tree="deps.depTreeOf"
          @target="rerootDep" @close="depItem = null" />
      </transition>
    </Teleport>

    <!-- 拖入文件时的遮罩：模组页提示先扫描；其它分类报出落到哪一类。目录 / 卡片不接，见 canAcceptDrop -->
    <DropOverlay v-if="fileDragOver" :title="dropTitle" />
  </WindowFrame>
</template>
