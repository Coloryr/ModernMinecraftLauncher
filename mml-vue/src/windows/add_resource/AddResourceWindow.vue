<script setup lang="ts">
// 添加资源窗口：模组 / 材质包 / 光影包 / 存档 / 数据包 在线搜索 + 下载
//
// 从主界面「添加资源」按钮打开，目标实例取 gui_config.json 里主窗口当前选中的实例。
// 数据包下载前必须先选存档；下载走全局下载器，命令立即返回，进度在下载窗口里看。
// 项目详情与下载整合包窗口共用 components/ProjectDetailPage.vue。
import { computed, nextTick, onMounted, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import InstanceChip from "../../components/ui/InstanceChip.vue";
import InstanceSelect from "../../components/InstanceSelect.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import SegmentedTabs from "../../components/ui/SegmentedTabs.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import AsyncImage from "../../components/ui/AsyncImage.vue";
import ProjectCard from "../../components/ProjectCard.vue";
import ProjectDetailPage from "../../components/ProjectDetailPage.vue";
import ResourceDownloadBar from "../../components/ResourceDownloadBar.vue";
import { api, getAddResourceSource, setAddResourceSource } from "../../lib/api";
import { loadGuiConfig } from "../../lib/guiConfig";
import { pickSource, sourceOptions } from "../../lib/projectSources";
import { useDownloadBadges } from "../../lib/downloadBadges";
import { t, tErr } from "../../lib/i18n";
import { toggleStar } from "../../lib/projectCollect";
import { useCollectStars } from "../../lib/useCollectStars";
import { showToast } from "../../lib/toast";
import { showError } from "../../lib/errorDialog";

import { useResourceStatus } from "../../lib/resourceTasks";
import {
  clearTargetAddType,
  familyInstanceFromLabel,
  multiWindow,
  projectParamToItem,
  targetAddType,
  targetProject,
  targetUuid,
  type WindowProjectParam,
} from "../windowManager";
import { useInstanceChange } from "../../composables/useInstanceChange";
import { useRefreshKey } from "../../composables/useRefreshKey";
import { usePageKeys } from "../../composables/usePageKeys";
import { useStaggerEnter } from "../../composables/useStaggerEnter";
import { useModalKeys } from "../../composables/useModalKeys";
import { usePageActive } from "../../lib/pageActive";
import { useUnlisteners } from "../../composables/useUnlisteners";
import { scrollToContentTop } from "../../lib/scrollTop";
import type {
  FileListItemDto,
  InstanceInfoDto,
  McmodDto,
  ProjectItemDto,
  ResourceDependencyDto,
  ResourceDependencyFileDto,
  ResourceSaveDto,
} from "../../lib/bindings";

defineEmits<{
  /** 请求关闭本窗口 */
  (e: "close"): void;
}>();

/** 下载任务状态（本窗口是"负责显示"的窗口） */
const { status: resourceStatus, init: initResourceStatus } = useResourceStatus(true);

/** 事件订阅卸载时统一注销：onMounted 里的 await 之后登记 onUnmounted 是无效写法 */
const { track } = useUnlisteners();

/** 后端列表每页 20 个项目 */
const PAGE_SIZE = 20;

/** 资源类型，取值是后端 FileType 线串，显示标签走 i18n */
const TYPES = computed(() => [
  { value: "mod", label: t("addResource.mods") },
  { value: "resourcepack", label: t("addResource.resourcepacks") },
  { value: "shaderpack", label: t("addResource.shaders") },
  { value: "save", label: t("addResource.saves") },
  { value: "dataPacks", label: t("addResource.datapacks") },
]);
/** 模组可按加载器过滤（normal = 全部）；实际选项按目标实例的版本收窄，见 `loaderChoices` */
const LOADERS = ["normal", "forge", "fabric", "quilt", "neoforge", "cleanroom"];

/** 目标实例（uuid + 显示名），空 = 未选择 */
const instanceUuid = ref("");
const instanceName = ref("");
const instanceVersion = ref("");
/** 目标实例的加载器 ID，如 fabric / forge；原版、自定义加载器或没有实例时是 normal */
const instanceLoader = ref("normal");

/** 详情是否展开：详情铺满窗口后，返回键放到标题栏 */
const detailOpen = ref(false);

/** 标题栏 chip 的数据；锁定了实例才显示，没锁定时标题栏换成下拉 */
const instanceChip = computed(() =>
  instanceUuid.value
    ? { name: instanceName.value || instanceUuid.value, version: instanceVersion.value }
    : null,
);

/** 下载时那一下的候选实例：窗口可以不带实例打开，点下载才选 */
const pickableInstances = ref<InstanceInfoDto[]>([]);

const type = ref("mod");
/** 存档类型：只有 CurseForge 支持，源会被强制过去 */
const isSaveType = computed(() => type.value === "save");
const sources = ref<Array<{ value: string; label: string }>>([]);
/** 上次选的源还没读回来之前不要写回，否则会用空串把它覆盖掉 */
let sourceReady = false;
/** 用户上次选的源；存档类型会把源强制成 CurseForge，那个值不算偏好 */
const savedSource = ref("");
/** 当前下载源；偏好由后端落 gui_config.json，见 AddResourceSource */
const source = ref("");
watch(source, (value) => {
  if (!sourceReady || isSaveType.value) {
    return;
  }
  savedSource.value = value;
  void setAddResourceSource(value).catch(() => { });
});

/**
 * 当前类型可用的下载源值
 *
 * source 的恢复早于 shownSources 的声明，先抽成函数，避免在 setup 里踩 TDZ。
 */
function allowedSourceValues(): string[] {
  if (type.value === "save") {
    return sources.value.filter((s) => s.value === "curseforge").map((s) => s.value);
  }
  if (type.value !== "mod") {
    return sources.value.filter((s) => s.value !== "mcmod").map((s) => s.value);
  }
  return sources.value.map((s) => s.value);
}

// 读上次选的源：失败就当没选过
(async () => {
  try {
    const saved = await getAddResourceSource();
    if (saved) {
      savedSource.value = saved;
      // 列表已经拉回来过（存档类型下会被强制成 CurseForge，这里别再动）
      if (!isSaveType.value) {
        source.value = pickSource(allowedSourceValues(), saved);
      }
    }
  } catch {
    // 读不到就用空串，由下面的 watcher 落回默认源
  } finally {
    sourceReady = true;
  }
})();

// 上次存的源可能已经不在列表里（后端改了支持的平台）：落回默认源，免得筛出空列表
watch(sources, (list) => {
  if (list.length) {
    source.value = pickSource(allowedSourceValues(), source.value);
  }
});

const sorts = ref<string[]>([]);
const sort = ref("");
const versions = ref<string[]>([]);
const version = ref("");
/** 分类，"" = 全部。键 = 传给后端的分类值，值 = 显示名 */
const categories = ref<Array<{ value: string; label: string }>>([]);
const category = ref("");
/** 加载器，仅模组类型有意义；normal 表示全部 */
const loader = ref("normal");
const filter = ref("");
/** 目标实例版本支持的加载器 ID；null = 还没查到（或没选实例），按全量显示 */
const supportedLoaders = ref<string[] | null>(null);
/** 筛选下拉的选项：按实例版本收窄，给 1.12.2 列 Fabric / NeoForge 只是噪音 */
const loaderChoices = computed(() => {
  const supported = supportedLoaders.value;
  return supported ? LOADERS.filter((item) => supported.includes(item)) : LOADERS;
});

/**
 * 模组加载器筛选的默认值：跟着目标实例走
 *
 * 从实例进来时用户就是给这个实例装东西，默认落在实例自己的加载器上；
 * 浏览模式、原版实例、自定义加载器，或该加载器不在本版本候选里，都还是「全部」。
 *
 * # 返回值
 *
 * LOADERS 里的取值之一
 */
function instanceLoaderChoice(): string {
  return loaderChoices.value.includes(instanceLoader.value) ? instanceLoader.value : "normal";
}

// 换实例（版本跟着变）就重查一次：内核按版本缓存，同一版本只查一趟
watch(
  instanceVersion,
  async (mc) => {
    supportedLoaders.value = null;
    if (!mc) return;
    try {
      const list = await api.addGetSupportLoaders(mc);
      if (instanceVersion.value !== mc) return;
      supportedLoaders.value = list;
      // 原先选的加载器不在新列表里就退回「全部」，否则下拉会显示一个不存在的值
      if (!loaderChoices.value.includes(loader.value)) loader.value = "normal";
    } catch {
      // 查询失败就按全量显示，筛选器不该因此罢工
    }
  },
  { immediate: true },
);

const items = ref<ProjectItemDto[]>([]);
const total = ref(0);
const page = ref(0);
const searching = ref(false);
/** mcmod 卡片正在补在线信息：列表先显示名字与占位图，补完再换图标 / 简介 */
const mcmodLoading = ref(false);
const error = ref("");

/** 结果区内容序号：换成另一批结果时 +1，列表整块重挂，卡片才能重新进场 */
const listView = ref(0);

/** 结果区换页 / 换筛选的入场：卡片按顺序落下；没有卡片时（骨架、空、失败）整块淡入 */
const { enter: enterList, leave: leaveList } = useStaggerEnter(".pack-item", {
  duration: 260,
  step: 26,
  max: 12,
});

/** 详情页展示的项目；null = 收起。详情与版本列表的状态都在共用组件里 */
const detailItem = ref<ProjectItemDto | null>(null);

/** mcmod 条目在两个源都有：等用户选打开哪一个；null = 没有弹窗 */
const projectPickItem = ref<ProjectItemDto | null>(null);

// 收藏在别处被改（收藏窗口删掉一条）时，这里的星标跟着重算
useCollectStars(() => (detailItem.value ? [...items.value, detailItem.value] : items.value));

/** 存档选择弹窗，数据包下载前用：待装的文件 + 存档列表 */
const savePickFile = ref<FileListItemDto | null>(null);
const saves = ref<ResourceSaveDto[]>([]);
const savesLoading = ref(false);
const savesError = ref("");

/** 拉目标实例的存档列表；失败时保留错误，不伪装成“暂无存档” */
async function loadSaves() {
  savesLoading.value = true;
  savesError.value = "";
  saves.value = [];
  try {
    saves.value = await api.getResourceSaves(instanceUuid.value);
  } catch (e) {
    savesError.value = tErr(e);
  } finally {
    savesLoading.value = false;
  }
}
const pickedSave = ref("");

/** 前置勾选弹窗：正在下载的主文件 + 解析出的前置（已剔除实例里装了的） */
const depFile = ref<FileListItemDto | null>(null);
const deps = ref<ResourceDependencyDto[]>([]);
/** 勾上的前置：pid → 要下载的文件 ID；不在表里就是没勾，默认填自动选中的版本 */
const depsPick = ref(new Map<string, string>());
const depsLoading = ref(false);
/** 「不下载前置」的二次确认 */
const depSkipAsk = ref(false);

/** 本页是否在前台：单窗口模式下页面被缓存，别在别的页面上抢 Esc */
const pageActive = usePageActive();

// 弹窗打开时 Esc 先收弹窗，别让底下的项目详情被关掉
useModalKeys((e) => {
  if (e.key !== "Escape" || !pageActive.value) return;
  if (!depSkipAsk.value && !depFile.value && !savePickFile.value && !pendingFile.value && !projectPickItem.value) {
    return;
  }
  // 文档上的监听先于 window 上的详情监听，拦住它，本次 Esc 只关弹窗
  e.stopPropagation();
  if (projectPickItem.value) {
    projectPickItem.value = null;
    return;
  }
  if (depSkipAsk.value) {
    depSkipAsk.value = false;
    return;
  }
  if (depFile.value) {
    closeDeps();
    return;
  }
  if (savePickFile.value) {
    savePickFile.value = null;
    return;
  }
  if (pendingFile.value) pendingFile.value = null;
});

/** 内容区根节点，翻页时用它把窗口滚回顶部 */
const bodyRef = ref<HTMLElement | null>(null);

const maxPage = computed(() => Math.max(0, Math.ceil(total.value / PAGE_SIZE) - 1));

/** 当前类型下要列出来的下载源：存档只有 CurseForge；mcmod 只支持模组 */
const shownSources = computed(() => {
  const allowed = new Set(allowedSourceValues());
  return sources.value.filter((s) => allowed.has(s.value));
});

/** 拉取下载源列表；没存过已选源时默认 CurseForge */
async function loadSources() {
  try {
    const list = sourceOptions(await api.getModpackSources());
    // mcmod 不在后端的通用源列表里：项目浏览窗口各自补一个页签
    if (!list.some((item) => item.value === "mcmod")) {
      list.push({ value: "mcmod", label: t("resource.source.mcmod") });
    }
    sources.value = list;
  } catch (e) {
    error.value = tErr(e);
    showError(error.value);
    return;
  }
  if (sources.value.length === 0) {
    error.value = t("modpack.sourceFail");
    return;
  }
  // 已选源（上次保存的那个）还在当前类型可用的源里就留着，别被默认值盖掉
  source.value = pickSource(
    shownSources.value.map((item) => item.value),
    source.value || savedSource.value,
  );
}

/**
 * 重载代次：换源 / 换类型会连着跑几发 loadSource，旧的一发**后回来**会把新的排序表覆盖掉 ——
 * 后续搜索就会带着上一个源的排序名发出去，后端报 err.sortTypeNotFound。回来时不是最新就丢掉。
 */
let sourceSeq = 0;

/** 切换类型 / 下载源：清空搜索词与结果，重新拉排序 / 版本 / 分类，然后搜第一页 */
async function loadSource() {
  const mine = ++sourceSeq;
  items.value = [];
  total.value = 0;
  page.value = 0;
  error.value = "";
  listView.value += 1;
  closeDetail();
  filter.value = "";
  version.value = "";
  category.value = "";
  loader.value = instanceLoaderChoice();
  sort.value = "";
  sorts.value = [];
  versions.value = [];
  categories.value = [];

  searching.value = true;
  try {
    const [sortList, versionList, categoryMap] = await Promise.all([
      api.getResourceSorts(source.value),
      api.getResourceVersions(source.value),
      api.getResourceCategories(source.value, type.value),
    ]);

    // 已经换源 / 换类型了：这一发的排序 / 版本 / 分类都是上一个的，丢
    if (mine !== sourceSeq) return;

    sorts.value = sortList;
    sort.value = sortList[0] ?? "";
    versions.value = versionList.filter((item) => item !== "");
    // 游戏版本默认落在实例自己的版本上：本窗口是"装进哪个实例"的上下文，默认「全部版本」
    // 会把不兼容的资源一起列出来。实例版本不在候选里（比如快照对不上）才退回全部
    version.value = versions.value.includes(instanceVersion.value) ? instanceVersion.value : "";
    categories.value = Object.entries(categoryMap)
      .map(([value, label]) => ({ value, label }))
      .sort((a, b) => a.label.localeCompare(b.label));
  } catch (e) {
    if (mine !== sourceSeq) return;
    // mcmod 的排序 / 版本 / 分类也是附加信息：拿不到就不搜这一页，但不报错
    error.value = source.value === "mcmod" ? "" : tErr(e);
    if (error.value) showError(error.value);
    searching.value = false;
    return;
  }

  if (mine !== sourceSeq) return;
  searching.value = false;

  await search();
}

/** 搜索代次：新的一发开始后，旧一发的返回全部丢弃 */
let searchSeq = 0;
/** mcmod 在线信息补全代次：换搜索 / 换页后旧结果丢弃 */
let mcmodSeq = 0;

async function search() {
  // 没有实例也照搜：那是"先逛、下载时再选实例"的模式，后端按空实例处理（没有已装标记）。
  // 排序列表还没拉回来时别发请求：它是**异步**拉回来的，这中间发出去必然带上非法排序
  // （空串后端也不认，报 err.sortTypeNotFound）；那次 loadSource 拉完会自己再搜一次。
  if (sorts.value.length === 0) {
    return;
  }
  if (!sorts.value.includes(sort.value)) {
    sort.value = sorts.value[0];
  }
  const mine = ++searchSeq;
  mcmodSeq += 1;
  mcmodLoading.value = false;
  searching.value = true;
  try {
    const res = await api.searchResources(
      instanceUuid.value,
      source.value,
      type.value,
      page.value,
      sort.value,
      category.value || null,
      filter.value.trim() || null,
      version.value || null,
      type.value === "mod" && LOADERS.includes(loader.value) ? loader.value : null,
    );
    if (mine !== searchSeq) return;
    items.value = res.items;
    total.value = res.count;
    error.value = "";
    listView.value += 1;
    // 百科列表已经能看了：在线信息慢慢补，别让搜索等一页网络请求
    if (source.value === "mcmod" && type.value === "mod") {
      void loadMcmodInfo(mine);
    }
  } catch (e) {
    if (mine !== searchSeq) return;
    // 后端不认排序 → 换成该类型的第一个可用排序重试一次
    if (String(e).includes("err.sortTypeNotFound")) {
      // 只在**真的换成了别的值**时重试一次，否则同一个值会来回刷成死循环
      const fallback = sorts.value[0];
      if (fallback && fallback !== sort.value) {
        sort.value = fallback;
        searching.value = false;
        await search();
        return;
      }
    }
    items.value = [];
    total.value = 0;
    // mcmod 是附加的百科源：接口不可用时静默跳过，别拿整段 HTML 报文占住列表
    error.value = source.value === "mcmod" ? "" : tErr(e);
    if (error.value) showError(error.value);
    listView.value += 1;
  } finally {
    if (mine === searchSeq) searching.value = false;
  }
}

/**
 * 给当前这页 mcmod 卡片补在线信息
 *
 * 列表已经渲染出来了；这里只补图标 / 简介 / 下载量，失败就保留名字与占位图。
 *
 * - `seq`: 发起时的搜索代次，换了一页就丢弃结果
 */
async function loadMcmodInfo(seq: number) {
  const entries = items.value
    .map((item) => item.mcmod)
    .filter((entry): entry is McmodDto => !!entry && !!(entry.modrinthId || entry.curseforgeId));
  if (!entries.length) {
    mcmodLoading.value = false;
    return;
  }

  const mine = ++mcmodSeq;
  mcmodLoading.value = true;
  try {
    const list = await api.getMcmodInfo(instanceUuid.value, JSON.stringify(entries));
    if (mine !== mcmodSeq || seq !== searchSeq) return;
    applyMcmodInfo(list);
  } catch {
    // 补不上就保留占位，别把已经显示出来的列表清掉
  } finally {
    if (mine === mcmodSeq) mcmodLoading.value = false;
  }
}

/**
 * 把补好的条目按百科 ID 合并回列表
 *
 * - `list`: 后端返回的条目，`mcmod.mcmodId` 是合并键
 */
function applyMcmodInfo(list: ProjectItemDto[]) {
  const byId = new Map<string, ProjectItemDto>();
  for (const item of list) {
    if (item.mcmod) byId.set(item.mcmod.mcmodId, item);
  }
  if (!byId.size) return;

  items.value = items.value.map((item) => {
    const info = item.mcmod ? byId.get(item.mcmod.mcmodId) : undefined;
    if (!info) return item;
    // 名字以百科中文名为准；其余字段用补好的
    return { ...info, name: item.name };
  });
}

// F5 重跑当前搜索；详情页打开时 F5 交给详情页自己的版本列表
useRefreshKey(() => {
  if (detailOpen.value) return;
  submitSearch();
});

// 鼠标侧键：后退 = 上一页，前进 = 下一页（详情页打开时由详情页自己接）
usePageKeys({
  prev: () => turnPage(-1),
  next: () => turnPage(1),
  enabled: () => !detailOpen.value,
});

function submitSearch() {
  page.value = 0;
  void search();
}

/** 清空搜索词并立即按空词重搜，别让列表停在旧结果上 */
function clearSearch() {
  filter.value = "";
  submitSearch();
}

function turnPage(delta: number) {
  const next = page.value + delta;
  if (next < 0 || next > maxPage.value) return;
  page.value = next;
  // 翻页先回到列表开头：整页滚动的窗口里，用户此刻停在列表底部，不拉回去就看不到
  // 新一页的头几条。已经在顶部时不滚，见 scrollToContentTop
  scrollToContentTop(bodyRef.value);
  void search();
}

/** 列表卡片上的「已下载 / 下载中」角标，与整合包窗口、详情页共用一份判定 */
const { projectInstalled, projectRunning } = useDownloadBadges(resourceStatus);

/** 打开详情页；条目本身已带完整信息 */
function showProject(item: ProjectItemDto) {
  detailItem.value = item;
  detailOpen.value = true;
}

/**
 * 点开列表项
 *
 * mcmod 页签的条目先看两个源：都有时让用户选，只有一个直接进；都没有就打开百科页面。
 * 其他页签的项目已经确定了源，百科 ID 只用来在详情页加入口。
 */
function openDetail(item: ProjectItemDto) {
  if (item.source.source === "mcmod") {
    if (item.url) void api.openUrl(item.url).catch(() => { });
    return;
  }
  // 反查到的 mcmod 不代表这条结果来自 mcmod 页签，别把两个百科 ID 当成"要选源"
  if (source.value !== "mcmod") {
    showProject(item);
    return;
  }
  const modrinth = item.mcmod?.modrinthId ?? "";
  const curseforge = item.mcmod?.curseforgeId ?? "";
  if (modrinth && curseforge) {
    projectPickItem.value = item;
    return;
  }
  const only = modrinth ? "modrinth" : curseforge ? "curseforge" : "";
  if (only && item.source.source !== only) {
    void pickProjectItem(only, item);
    return;
  }
  showProject(item);
}

/**
 * 进入指定的项目源
 *
 * 选中的源与条目现有的源不同时，按源 + 项目 ID 现取一份：详情页头部要的图标、下载量、
 * 更新时间跟着换，不能拿另一个源的数据凑。
 *
 * - `source`: 要进入的源
 * - `item`: 待打开的条目；缺省取弹窗里那一条
 */
async function pickProjectItem(
  source: "modrinth" | "curseforge",
  item: ProjectItemDto | null = projectPickItem.value,
) {
  if (!item?.mcmod) return;
  projectPickItem.value = null;
  const pid = source === "modrinth" ? item.mcmod.modrinthId : item.mcmod.curseforgeId;
  if (!pid) return;
  if (item.source.source === source && item.source.pid === pid) {
    showProject(item);
    return;
  }
  try {
    const real = await api.collectProjectItem(source, pid, type.value);
    if (!real) {
      showError(t("addResource.projectUnavailable"));
      return;
    }
    // 名字仍用百科的中文名；详情与下载走选中的源
    real.name = item.name;
    real.mcmod = item.mcmod;
    real.download = item.download;
    real.downloadNow = item.downloadNow;
    showProject(real);
  } catch (e) {
    showError(tErr(e));
  }
}

/** 收起详情；标题栏上的返回键与 Esc 都走这里 */
function closeDetail() {
  detailItem.value = null;
  detailOpen.value = false;
}

/**
 * 详情 / 文件 / 下载实际使用的源
 *
 * mcmod 条目在打开详情前已经落到用户选中的 CurseForge 或 Modrinth，这里直接用条目自己的源。
 */
function activeSource(): string {
  return detailItem.value?.source.source || source.value;
}

/** 详情页取数：资源接口按实例取，加载器过滤留给列表页 */
function loadDetail(pid: string) {
  return api.getResourceDetail(activeSource(), pid);
}

/**
 * 详情页取版本列表；资源接口按实例取数
 *
 * 加载器跟列表页同一份：模组只列当前加载器（默认跟着目标实例）的版本，否则详情里会混着别的加载器。
 */
function loadFiles(pid: string, pageNo: number, fileVersion: string | null) {
  return api.getResourceFiles(
    instanceUuid.value,
    activeSource(),
    pid,
    type.value,
    pageNo,
    fileVersion,
    type.value === "mod" ? loader.value : null,
  );
}

/**
 * 详情页点下载
 *
 * 实例是**在这时候**才定的：窗口可以不带实例打开（先逛），点下载才问装进哪个实例；带过 uuid 的直接用。
 * 定了实例之后：数据包先选存档，模组先解析前置，其余类型直接下载。
 */
async function download(file: FileListItemDto) {
  if (!detailItem.value) return;
  if (!instanceUuid.value) {
    askInstance(file);
    return;
  }
  const pid = detailItem.value.source.pid;

  if (type.value === "dataPacks") {
    savePickFile.value = file;
    pickedSave.value = "";
    await loadSaves();
    return;
}

  // 前置只有模组才有：其余类型直接下载，不为一张空表白跑一次解析
  if (type.value !== "mod") {
  const ok = await doDownload(pid, file);
  // 主文件没排上队就不要继续下载前置，避免留下一堆无主前置
  if (!ok) return;
    return;
  }

  await openDeps(pid, file);
}

/** 待下载的文件：实例还没选时先存着，选完再接着走 download */
const pendingFile = ref<FileListItemDto | null>(null);
/** 选择框里选中的实例 uuid */
const pickInstanceUuid = ref("");

/** 点下载时还没选实例：弹选择框；列表里一个实例都没有就只提示 */
async function askInstance(file: FileListItemDto) {
  if (!pickableInstances.value.length) {
    try {
      pickableInstances.value = await api.getInstances();
    } catch {
      pickableInstances.value = [];
    }
  }
  if (!pickableInstances.value.length) {
    showError(t("addResource.noInstance"));
    return;
  }
  pendingFile.value = file;
  pickInstanceUuid.value = pickableInstances.value[0].uuid;
}

/** 选择框里定了实例：把它作为本窗口的目标实例，然后接着下载 */
async function confirmInstance() {
  const file = pendingFile.value;
  pendingFile.value = null;
  if (!file || !pickInstanceUuid.value) return;
  instanceUuid.value = pickInstanceUuid.value;
  await download(file);
}

/** 收起选择框：什么都不下 */
function cancelInstance() {
  pendingFile.value = null;
}

/** 前置解析代次：关掉弹窗或换一个前置时，旧一发的返回丢掉 */
let depsSeq = 0;

/**
 * 打开前置勾选弹窗
 *
 * 解析在后端做（递归拉前置的前置，并剔除实例里已经装了的），这里只负责列出来：
 * 必选默认勾上、可选默认不勾，版本默认用后端挑的那个、可以改选。一个前置都没有时直接下主文件。
 *
 * - `pid`: 主文件的项目 ID
 * - `file`: 主文件
 */
async function openDeps(pid: string, file: FileListItemDto) {
  const mine = ++depsSeq;
  depFile.value = file;
  deps.value = [];
  depsPick.value = new Map();
  depsLoading.value = true;

  try {
    const list = await api.getResourceDependencies(
      instanceUuid.value,
      activeSource(),
      pid,
      file.source.fid,
      type.value,
    );
    if (mine !== depsSeq) return;
    deps.value = list;
    // 必选的默认勾上，版本用后端自动挑的那个（files 的第一个）；可选的默认不勾
    depsPick.value = new Map(
      list.filter((dep) => dep.fid && !dep.optional).map((dep) => [dep.pid, dep.fid]),
    );
  } catch (e) {
    if (mine !== depsSeq) return;
    showError(tErr(e));
    // 解析失败不能当成"没有前置"：直接放弃这次下载，避免静默漏装必装前置。
    // 弹窗已经在请求前打开，这里连它一起收起，否则留下一个空白的前置列表
    closeDeps();
    return;
  } finally {
    if (mine === depsSeq) depsLoading.value = false;
  }

  if (!deps.value.length) {
    closeDeps();
    await doDownload(pid, file);
  }
}

/** 勾选 / 取消一个前置；勾上时用它自动选中的版本 */
function toggleDep(pid: string, on: boolean, fid: string) {
  const map = new Map(depsPick.value);
  if (on) {
    map.set(pid, fid);
  } else {
    map.delete(pid);
  }
  depsPick.value = map;
}

/** 改选某个前置的版本；选了版本就顺手把它勾上（必选本来就在表里） */
function pickDepFile(pid: string, fid: string) {
  const map = new Map(depsPick.value);
  map.set(pid, fid);
  depsPick.value = map;
}

/** 版本下拉里的一行文案：版本名 + 日期 */
function depFileLabel(file: ResourceDependencyFileDto): string {
  return file.time ? `${file.name} · ${file.time.slice(0, 10)}` : file.name;
}

/** 有可选前置时才有「下载所选」这一档：全是必选时它跟「全部下载」是同一件事 */
const hasOptional = computed(() => deps.value.some((dep) => dep.optional));

/** 收起前置弹窗：没点确认就什么都不下 */
function closeDeps() {
  // 代次 +1：在途的那次解析回来时丢掉，免得把状态写回已关掉的弹窗
  depsSeq++;
  depFile.value = null;
  deps.value = [];
  depsPick.value = new Map();
  depsLoading.value = false;
  depSkipAsk.value = false;
}

/**
 * 收起弹窗并把主文件与给定前置一起排队
 *
 * - `picked`: 要一起下的前置；空表就是"不下载前置"
 */
async function startDownloads(picked: { pid: string; fid: string }[]) {
  const file = depFile.value;
  const pid = detailItem.value?.source.pid;
  if (!file || !pid || !instanceUuid.value) {
    closeDeps();
    return;
  }
  closeDeps();

  const ok = await doDownload(pid, file);
  // 主文件没排上队就不要继续下载前置，避免留下一堆无主前置
  if (!ok) return;

  let queued = 0;
  for (const dep of picked) {
    try {
      await api.downloadResource(
        instanceUuid.value,
        activeSource(),
        dep.pid,
        dep.fid,
        type.value,
        null,
      );
      queued += 1;
    } catch (e) {
      showError(tErr(e));
    }
  }
  if (queued) {
    showToast(t("addResource.depsQueued", { n: queued }));
  }
}

/** 全部下载：主文件 + 列表里每一个前置，各自用下拉里显示的那个版本 */
async function confirmAllDeps() {
  const picked = deps.value
    .filter((dep) => dep.fid)
    .map((dep) => ({ pid: dep.pid, fid: depsPick.value.get(dep.pid) ?? dep.fid }));
  await startDownloads(picked);
}

/** 下载所选：只下勾上的那些（必选一定在勾选表里，取消不了） */
async function confirmSelectedDeps() {
  const picked = deps.value
    .filter((dep) => dep.fid && depsPick.value.has(dep.pid))
    .map((dep) => ({ pid: dep.pid, fid: depsPick.value.get(dep.pid) ?? dep.fid }));
  await startDownloads(picked);
}

/** 点「不下载前置」：先弹一句确认，免得误点把前置漏掉 */
function askSkipDeps() {
  depSkipAsk.value = true;
}

/** 确认跳过：只下主文件 */
async function skipDeps() {
  depSkipAsk.value = false;
  await startDownloads([]);
}

/** 存档选择确认：真正发起数据包下载 */
async function confirmSave() {
  if (!savePickFile.value || !detailItem.value || !pickedSave.value) return;
  const pid = detailItem.value.source.pid;
  const file = savePickFile.value;
  savePickFile.value = null;
  await doDownload(pid, file, pickedSave.value);
}

/**
 * 发起资源下载
 *
 * - `pid`: 项目 ID
 * - `file`: 选中的文件
 * - `world`: 目标存档目录名，数据包才用；其余类型传 null
 */
async function doDownload(
  pid: string,
  file: FileListItemDto,
  world: string | null = null,
): Promise<boolean> {
  try {
    await api.downloadResource(
      instanceUuid.value,
      activeSource(),
      pid,
      file.source.fid,
      type.value,
      world,
    );
    showToast(t("addResource.downloadOk", { name: file.name }));
    closeDetail();
    return true;
  } catch (e) {
    showError(tErr(e));
    return false;
  }
}

/** 类型 / 下载源变化：换源重载；存档类型强制 CurseForge */
watch([source, type], () => {
  if (source.value) void loadSource();
});

watch(type, () => {
  // Modrinth 没有存档类型，切到存档时把源换到 CurseForge（这个强制值不写回偏好）
  if (isSaveType.value) {
    if (source.value !== "curseforge") {
      source.value = "curseforge";
    }
    return;
  }
  // 离开存档类型：回到用户上次选的源；当前类型不支持 mcmod 时会被过滤掉
  source.value = pickSource(
    shownSources.value.map((item) => item.value),
    savedSource.value,
  );
});

onMounted(async () => {
  track(initResourceStatus());

  await refreshInstance();
  await loadSources();
  consumeTargetAddType();
  consumeTargetProject();
});

// 实例在别的窗口里被增删改：待选列表作废（下次点下载时重拉），标题栏的名字跟着刷新
useInstanceChange(() => {
  pickableInstances.value = [];
  return refreshInstance();
});

/**
 * 读本窗口该锁定的实例，更新 uuid 与标题栏 chip 用的名字 / 版本
 *
 * 多窗口模式按窗口标签，单窗口 / 浏览器按本次跳转参数（收藏窗口会先让用户选好实例再跳）。
 * 都没有就是浏览模式，不锁定实例，等点下载时再让用户选。
 */
async function refreshInstance() {
  let locked = familyInstanceFromLabel("add_resource") ?? targetUuid() ?? "";
  // 单窗口模式返回本页时 goTo 已清空跳转参数，回落到主窗口当前实例
  if (!locked && !multiWindow.value) {
    locked = (await loadGuiConfig())?.mainWindow.selectedInstance ?? "";
  }
  // 只认"传进来的"实例：没传就是浏览模式，实例等点下载时再选
  instanceUuid.value = locked;

  if (!instanceUuid.value) {
    instanceName.value = "";
    instanceVersion.value = "";
    instanceLoader.value = "normal";
    return;
  }
  try {
    const list = await api.getInstances();
    const found = list.find((i) => i.uuid === instanceUuid.value);
    if (!found) {
      instanceUuid.value = "";
      instanceName.value = "";
      instanceVersion.value = "";
      instanceLoader.value = "normal";
      return;
    }
    instanceName.value = found.name;
    instanceVersion.value = found?.version ?? "";
    instanceLoader.value = found?.loader || "normal";
  } catch {
    instanceName.value = "";
    instanceVersion.value = "";
    instanceLoader.value = "normal";
  }
}

/**
 * 收藏窗口点「下载」跳进来的项目
 *
 * 本窗口按实例取数（没实例拉不出版本列表），所以参数先存着：实例已选就直接打开详情，
 * 没选就等用户选好实例再打开。进去之前**先清掉上一次的视图状态**，避免带着旧项目的版本列表 /
 * 搜索词跳转；清完还要等一轮 —— 改 type / source 会触发各自的 watch 刷新，紧接着开详情可能被盖掉。
 */
const pendingProject = ref<WindowProjectParam | null>(null);

/** 全局搜索「添加模组 / 添加材质包」等带进来的预选类型，读到就消费掉 */
function consumeTargetAddType() {
  const wanted = targetAddType();
  if (!wanted) return;
  clearTargetAddType();
  if (!TYPES.value.some((item) => item.value === wanted)) return;
  type.value = wanted;
  if (wanted === "mod") loader.value = instanceLoaderChoice();
}

async function consumeTargetProject() {
  const p = targetProject();
  if (!p || p.fileType === "modpack") {
    return;
  }
  closeDetail();
  filter.value = "";
  // 换源会让排序表作废：**同步**清掉，否则中间那几发搜索会带着上一个源的排序名
  sorts.value = [];
  sort.value = "";
  type.value = p.fileType;
  source.value = p.source;

  await nextTick();

  // 精简条目只够定位项目（下载次数等是空的）→ 现取一次真的，取不到就退回精简条目
  let item = projectParamToItem(p);
  try {
    const real = await api.collectProjectItem(p.source, p.pid, p.fileType);
    if (real) {
      item = real;
    }
  } catch {
    // 用精简条目兜底
  }

  if (instanceUuid.value) {
    openDetail(item);
  } else {
    pendingProject.value = p;
  }
}

watch(instanceUuid, async () => {
  // 标题栏下拉换了一个实例：版本号变了，游戏版本默认值跟着重选
  const found = pickableInstances.value.find((inst) => inst.uuid === instanceUuid.value);
  if (found) {
    instanceName.value = found.name;
    instanceVersion.value = found.version;
    instanceLoader.value = found.loader || "normal";
    // 模组筛选跟着换到新实例的加载器上；原版 / 自定义回「全部」
    if (type.value === "mod") loader.value = instanceLoaderChoice();
    // 游戏版本跟着落到实例的版本上，与进来时定默认值的口径一致；候选里没有就留着「全部版本」
    if (versions.value.includes(found.version)) {
      version.value = found.version;
    }
  }

  if (instanceUuid.value && pendingProject.value) {
    const p = pendingProject.value;
    pendingProject.value = null;
    await nextTick();
    openDetail(projectParamToItem(p));
    return;
  }

  // 刚在标题栏选好实例：立刻搜一次，否则列表还停在「未选择实例」那行提示上
  if (instanceUuid.value) {
    await nextTick();
    void search();
  }
});

</script>

<template>
  <WindowFrame enter=":scope > *" glass-head :title="t('winTitle.addResource')" :back="detailOpen ? t('winCommon.back') : ''" body-gutter
    @close="$emit('close')" @back="closeDetail()">
    <!-- 标题栏：目标实例。本窗口是"装进哪个实例"的上下文，没实例就直说 -->
    <template #head-right>
      <InstanceChip v-if="instanceChip" :instance="instanceChip" />
    </template>

    <div class="res-mode flex flex-col gap-2.5" ref="bodyRef">

      <!-- 资源类型 + 下载源 + 版本 -->
      <div class="res-top flex flex-col gap-2.5 rounded-panel border border-border bg-card px-[18px] py-2.5">
        <div class="res-filters flex flex-wrap items-center gap-2.5">
          <SegmentedTabs v-model="type" :options="TYPES" :disabled="searching" />
          <!-- 存档只有 CurseForge 有：锁定源，不显示页签 -->
          <SegmentedTabs v-if="!isSaveType" v-model="source" :options="shownSources" :disabled="searching" />
          <div v-else class="res-source-lock flex h-ctl items-center gap-2 rounded-card border border-border px-3 text-title">
            <span class="res-source-name font-semibold text-fg">{{ t("modpack.curseforge") }}</span>
            <span class="res-source-hint text-meta text-dim">{{ t("addResource.saveSourceLimit") }}</span>
          </div>
          <select v-model="version" class="field-select sel-version flex-[1_1_110px]" :disabled="searching"
            @change="submitSearch">
            <option value="">{{ t("modpack.allVersions") }}</option>
            <option v-for="v in versions" :key="v" :value="v">{{ v }}</option>
          </select>
        </div>

        <!-- 过滤条件 + 搜索同一行：加载期间整条锁死，避免半途改条件与在途请求打架 -->
        <div class="res-filters flex flex-wrap items-center gap-2.5">
          <select v-model="sort" class="field-select sel-filter min-w-[150px] flex-[0_1_150px]" :disabled="searching" @change="submitSearch">
            <option v-for="s in sorts" :key="s" :value="s">{{ t(`modpack.sort.${s}`) }}</option>
          </select>
          <select v-if="categories.length" v-model="category" class="field-select sel-filter min-w-[150px] flex-[0_1_150px]" :disabled="searching"
            @change="submitSearch">
            <option value="">{{ t("modpack.allCategories") }}</option>
            <option v-for="c in categories" :key="c.value" :value="c.value">{{ c.label }}</option>
          </select>
          <select v-if="type === 'mod'" v-model="loader" class="field-select sel-filter min-w-[150px] flex-[0_1_150px]" :disabled="searching"
            @change="submitSearch">
            <option v-for="l in loaderChoices" :key="l" :value="l">
              {{ l === "normal" ? t("addResource.loader.normal") : l }}
            </option>
          </select>

          <div class="res-search flex min-w-[220px] flex-1 gap-2">
            <div class="search-wrap">
              <input v-model="filter" class="field-input search-input" :placeholder="t('addResource.searchHint')"
                spellcheck="false" :disabled="searching" @keydown.enter="submitSearch" />
              <button v-if="filter" class="input-clear search-clear" :aria-label="t('common.clearSearch')"
                @mousedown.prevent @click="clearSearch">
                <GlyphIcon name="close" :size="12" />
              </button>
            </div>
            <button class="search-btn" :disabled="searching || !sorts.length" @click="submitSearch">
              <span v-if="searching" class="btn-spinner"></span>
              {{ t("modpack.search") }}
            </button>
          </div>
        </div>
      </div>

      <!-- 列表加载指示：翻页 / 换筛选只在结果区上方走一条细进度，不再全窗口遮罩 -->
      <div class="list-bar" :class="{ on: searching }" aria-hidden="true"><span /></div>

      <!-- 结果列表：加载状态内联在本区，旧内容保留并压暗。
           换一批结果时整块重挂（key 跟数据走），卡片按顺序落下，见 useStaggerEnter -->
      <div class="res-list -mx-2 flex min-h-[120px] flex-1 flex-col gap-2 overflow-y-auto px-2 pb-2"
        :class="{ 'is-loading-dim': searching }">
        <Transition :css="false" mode="out-in" @enter="enterList" @leave="leaveList">
          <!-- 首次加载（还没有内容）：骨架行 -->
          <div v-if="searching && items.length === 0" key="sk" class="flex shrink-0 flex-col gap-2">
            <div v-for="n in 6" :key="n" class="sk-row">
              <div class="sk sk-icon"></div>
              <div class="sk-lines">
                <div class="sk sk-line w60"></div>
                <div class="sk sk-line w90"></div>
                <div class="sk sk-line w40"></div>
              </div>
            </div>
          </div>
          <div v-else-if="error" key="err" class="empty-tip load-error s-lg" role="alert">{{ error }}</div>
          <div v-else-if="items.length === 0" key="empty" class="empty-tip s-lg">{{ t("addResource.empty") }}</div>
          <div v-else :key="`items-${listView}`" class="flex shrink-0 flex-col gap-2">
            <ProjectCard v-for="item in items" :key="item.mcmod?.mcmodId ?? item.source.pid" :item="item" :filter="filter"
              :installed="projectInstalled(item)" :running="projectRunning(item)"
              :loading="mcmodLoading && !!item.mcmod && item.source.source !== 'mcmod'"
              @star="toggleStar" @open="openDetail" />
          </div>
        </Transition>
      </div>

      <!-- 下载任务：只在列表下方显示还在下的项目；终态由进度弹窗 / 系统提示承担 -->
      <ResourceDownloadBar v-if="resourceStatus && resourceStatus.tasks.length" :status="resourceStatus"
        hide-finished />

      <!-- 分页 -->
      <div v-if="maxPage > 0" class="res-page flex items-center justify-center gap-3">
        <button class="page-btn" :disabled="page === 0 || searching" @click="turnPage(-1)">
          {{ t("modpack.prevPage") }}
        </button>
        <span class="page-num">{{ page + 1 }} / {{ maxPage + 1 }} · {{ t("modpack.totalItems", { n: total }) }}</span>
        <button class="page-btn" :disabled="page >= maxPage || searching" @click="turnPage(1)">
          {{ t("modpack.nextPage") }}
        </button>
      </div>

      <!-- 存档选择弹窗（数据包下载前）：标题、提示、按钮栏都用全仓那套
           BaseModal + .modal-text + 全局 .modal-actions + BaseButton，与下面两个弹窗一致 -->
      <BaseModal v-if="savePickFile" :title="t('addResource.chooseSave')" :width="420" below-titlebar :closable="false"
        @close="savePickFile = null">
        <p class="modal-text">{{ t("addResource.chooseSaveHint") }}</p>
        <div class="save-list">
          <div v-if="savesLoading" class="empty-tip s-lg flex flex-col items-center gap-2.5" role="status">
            {{ t("resource.loading") }}
            <span class="loading-bar" aria-hidden="true" />
          </div>
          <div v-else-if="savesError" class="empty-tip s-lg">
            <p>{{ savesError }}</p>
            <BaseButton variant="primary" size="sm" @click="loadSaves">{{ t("modpack.retry") }}</BaseButton>
          </div>
          <div v-else-if="saves.length === 0" class="empty-tip s-lg">{{ t("resource.empty") }}</div>
          <label v-for="save in saves" :key="save.dir" class="save-row" :class="{ on: pickedSave === save.dir }">
            <input v-model="pickedSave" type="radio" name="save-pick" :value="save.dir" />
                        <GlyphIcon name="folder" :size="16" class="save-icon" />
            <span class="save-text">
              <span class="save-name">{{ save.name }}</span>
              <span class="save-dir">{{ save.dir }}</span>
            </span>
          </label>
        </div>
        <div class="modal-actions">
          <BaseButton @click="savePickFile = null">{{ t("actions.cancel") }}</BaseButton>
          <BaseButton variant="primary" :disabled="!pickedSave || savesLoading" @click="confirmSave">
            {{ t("addResource.download") }}
          </BaseButton>
        </div>
      </BaseModal>

      <!-- 实例选择弹窗（点下载时还没选实例）：窗口可以不带实例打开先逛，装进哪个实例在这儿定 -->
      <BaseModal v-if="pendingFile" :title="t('addResource.chooseInstance')" :width="420" below-titlebar
        :closable="false" @close="cancelInstance">
        <p class="modal-text">{{ t("addResource.chooseInstanceHint") }}</p>
        <InstanceSelect :instances="pickableInstances" :model-value="pickInstanceUuid" :menu-min-width="360"
          @update:model-value="pickInstanceUuid = $event" />
        <div class="modal-actions">
          <BaseButton @click="cancelInstance">{{ t("actions.cancel") }}</BaseButton>
          <BaseButton variant="primary" :disabled="!pickInstanceUuid" @click="confirmInstance">
            {{ t("addResource.download") }}
          </BaseButton>
        </div>
      </BaseModal>

      <!-- 前置勾选弹窗（下载模组前）：必选默认勾上且取消不了，可选的自己挑；页脚「取消」直接关掉不下载 -->
      <BaseModal v-if="depFile" :title="t('addResource.depsTitle')" :width="640" fixed-height="520px" below-titlebar
        @close="closeDeps">
        <div class="deps-hint">{{ t("addResource.depsHint") }}</div>
        <div class="deps-list">
          <div v-if="depsLoading" class="deps-loading">
            <span class="deps-spinner"></span>
            {{ t("addResource.depsLoading") }}
          </div>
          <template v-else>
            <div v-for="dep in deps" :key="dep.pid" class="dep-row"
              :class="{ off: !dep.fid, picked: depsPick.has(dep.pid) }">
              <!-- 必选取消不了：勾上且禁用，要跳过前置只能走下面那个「不下载前置」。
                   勾选框挂在整行上（不放进第一行），这样它按整行高度上下居中 -->
              <input :id="`dep-${dep.pid}`" class="dep-check" type="checkbox" :checked="depsPick.has(dep.pid)"
                :disabled="!dep.fid || !dep.optional"
                @change="toggleDep(dep.pid, ($event.target as HTMLInputElement).checked, dep.fid)" />
              <div class="dep-body">
                <label class="dep-main" :for="`dep-${dep.pid}`">
                  <AsyncImage v-if="dep.icon" class="dep-icon" :src="dep.icon" alt="" />
                  <span v-else class="dep-icon dep-icon-fallback">{{ (dep.name || dep.pid).slice(0, 1).toUpperCase()
                    }}</span>
                  <!-- 名字是这一行唯一的身份：少了它只剩图标与可选/必选标签，看不出是哪个前置 -->
                  <span class="dep-name" :title="dep.name || dep.pid">{{ dep.name || dep.pid }}</span>
                  <span class="dep-tag">
                    {{ dep.optional ? t("addResource.depsOptional") : t("addResource.depsRequired") }}
                  </span>
                </label>
                <!-- 版本：默认是自动挑的那个，可以改选 -->
                <div v-if="dep.files.length" class="dep-files">
                  <span class="dep-files-label">{{ t("addResource.depsVersion") }}</span>
                  <select class="field-select dep-select" :value="depsPick.get(dep.pid) ?? dep.fid"
                    @change="pickDepFile(dep.pid, ($event.target as HTMLSelectElement).value)">
                    <option v-for="file in dep.files" :key="file.fid" :value="file.fid">
                      {{ depFileLabel(file) }}
                    </option>
                  </select>
                </div>
                <span v-else class="dep-none">{{ t("addResource.depsNoFile") }}</span>
              </div>
            </div>
          </template>
        </div>
        <div class="modal-actions">
          <BaseButton @click="closeDeps">{{ t("actions.cancel") }}</BaseButton>
          <BaseButton :disabled="depsLoading" @click="askSkipDeps">
            {{ t("addResource.depsSkip") }}
          </BaseButton>
          <BaseButton variant="accent" :disabled="depsLoading" @click="confirmAllDeps">
            {{ t("addResource.depsAll") }}
          </BaseButton>
          <!-- 全是必选时它跟「全部下载」是同一件事，不显示 -->
          <BaseButton v-if="hasOptional" variant="accent" :disabled="depsLoading" @click="confirmSelectedDeps">
            {{ t("addResource.depsSelected") }}
          </BaseButton>
        </div>
      </BaseModal>

      <!-- 跳过前置的二次确认 -->
      <BaseModal v-if="depSkipAsk" :title="t('addResource.depsSkipTitle')" :width="380" below-titlebar :closable="false"
        @close="depSkipAsk = false">
        <p class="deps-hint">{{ t("addResource.depsSkipHint") }}</p>
        <div class="modal-actions">
          <BaseButton @click="depSkipAsk = false">{{ t("actions.cancel") }}</BaseButton>
          <BaseButton variant="primary" @click="skipDeps">{{ t("addResource.depsSkipConfirm") }}</BaseButton>
        </div>
      </BaseModal>

      <!-- mcmod 项目在两个源都有条目：让用户选打开哪一个 -->
      <BaseModal v-if="projectPickItem" :title="t('addResource.chooseProject')" :width="420" below-titlebar
        :closable="false" @close="projectPickItem = null">
        <p class="modal-text">{{ t("addResource.chooseProjectHint") }}</p>
        <p class="modal-detail">{{ projectPickItem.name }}</p>
        <div class="modal-actions">
          <BaseButton @click="projectPickItem = null">{{ t("actions.cancel") }}</BaseButton>
          <BaseButton variant="accent" @click="pickProjectItem('curseforge')">{{ t("modpack.curseforge") }}</BaseButton>
          <BaseButton variant="accent" @click="pickProjectItem('modrinth')">{{ t("modpack.modrinth") }}</BaseButton>
        </div>
      </BaseModal>

      <!-- 项目详情：与下载整合包窗口共用同一份实现 -->
      <ProjectDetailPage :item="detailItem" :versions="versions" :initial-version="version"
        :action-label="t('addResource.download')" :status="resourceStatus" :load-detail="loadDetail"
        :load-files="loadFiles"
        :shortcuts-disabled="!!depFile || depSkipAsk || !!savePickFile || !!pendingFile || !!projectPickItem"
        @close="closeDetail" @download="download" />
    </div>
  </WindowFrame>
</template>

<style scoped src="./add-resource-window.css"></style>
