<script setup lang="ts">
// 主窗口全局搜索面板：顶栏搜索按钮打开，输入筛选指令，点击或回车执行
//
// 这里只负责筛选、键盘导航和展示；每条指令的标题 / 可用性 / 执行动作由主窗口构建。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { t } from "../../lib/i18n";
import { filterGlobalCommands, matchedKeywordOf, type GlobalSearchCommand } from "../../lib/globalSearch";
import BaseButton from "../../components/ui/BaseButton.vue";
import BaseModal from "../../components/ui/BaseModal.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import HighlightText from "../../components/ui/HighlightText.vue";
import SearchBox from "../../components/ui/SearchBox.vue";

const props = defineProps<{
  /** 当前选中实例的名称；没有选中实例时为空串 */
  instanceName: string;
  /** 全部可搜索指令，按当前实例构建并已本地化 */
  commands: GlobalSearchCommand[];
  /** 打开时预填的搜索词；从标题栏下拉切到弹窗搜索时带上当前输入 */
  initialQuery?: string;
}>();

const emit = defineEmits<{
  /** 关闭搜索面板 */
  (e: "close"): void;
}>();

/** 输入框里的原始搜索词 */
const query = ref(props.initialQuery ?? "");
/** 键盘 / 悬停高亮的指令下标，指向筛选后的列表 */
const active = ref(0);
/** 用来在打开后把焦点交给输入框 */
const searchRef = ref<InstanceType<typeof SearchBox> | null>(null);
/** 结果列表容器，键盘移动时把高亮行滚进视口 */
const listRef = ref<HTMLElement | null>(null);

/** 当前输入命中的指令，保持原有顺序 */
const filtered = computed(() => filterGlobalCommands(props.commands, query.value));

/** 渲染行：命中的指令与只命中别名时要补显示的别名 */
const rows = computed(() =>
  filtered.value.map((command) => ({
    command,
    keyword: matchedKeywordOf(command, query.value),
  })),
);

/** 第一条可执行的指令下标，找不到时回 0 */
function firstEnabledIndex(list: GlobalSearchCommand[]): number {
  const index = list.findIndex((item) => item.enabled);
  return index < 0 ? 0 : index;
}

/** 输入变化时回到第一条结果 */
function onInput(value: string) {
  query.value = value;
  active.value = firstEnabledIndex(filterGlobalCommands(props.commands, value));
}

/** 上下移动高亮，跳过不可执行的指令 */
function move(step: number) {
  const list = filtered.value;
  if (!list.length) return;
  let index = active.value;
  for (let count = 0; count < list.length; count += 1) {
    index = (index + step + list.length) % list.length;
    if (list[index].enabled) {
      active.value = index;
      return;
    }
  }
}

/** 鼠标移到某一行：只有可执行的才更新高亮 */
function hover(index: number, command: GlobalSearchCommand) {
  if (command.enabled) active.value = index;
}

/** 把当前高亮行滚进列表视口（长列表键盘移动时不让选中项跑出屏幕） */
async function scrollActiveIntoView() {
  await nextTick();
  const el = listRef.value?.querySelector<HTMLElement>(`[data-index="${active.value}"]`);
  el?.scrollIntoView({ block: "nearest" });
}

/** 执行指令：先收起面板，再交给指令自己处理错误 */
function execute(command: GlobalSearchCommand | undefined) {
  if (!command || !command.enabled) return;
  emit("close");
  void command.run();
}

/** 面板打开期间捕获键盘：输入焦点在搜索框或结果按钮上都一样操作 */
function onKeydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape") {
    event.preventDefault();
    emit("close");
    return;
  }
  if (event.key === "ArrowDown") {
    event.preventDefault();
    move(1);
    return;
  }
  if (event.key === "ArrowUp") {
    event.preventDefault();
    move(-1);
    return;
  }
  if (event.key === "Enter") {
    event.preventDefault();
    execute(rows.value[active.value]?.command);
  }
}

onMounted(async () => {
  await nextTick();
  searchRef.value?.focus();
  window.addEventListener("keydown", onKeydown, true);
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKeydown, true);
});

// 指令列表被外部替换后，高亮下标不能越界
watch(
  () => props.commands,
  () => {
    if (active.value >= filtered.value.length || !filtered.value[active.value]?.enabled) {
      active.value = firstEnabledIndex(filtered.value);
    }
  },
);

// 查询结果变化后，高亮不能停在不可执行的条目上
watch(
  filtered,
  (list) => {
    if (!list.length) {
      active.value = 0;
      return;
    }
    if (active.value >= list.length || !list[active.value]?.enabled) {
      active.value = firstEnabledIndex(list);
    }
  },
  { immediate: true },
);

watch([active, rows], () => {
  void scrollActiveIntoView();
});
</script>

<template>
  <BaseModal :width="640" :closable="false" @close="emit('close')">
    <SearchBox ref="searchRef" :model-value="query" :placeholder="t('globalSearch.placeholder')" width="100%"
      :clear-label="t('common.clearSearch')" @update:model-value="onInput" />
    <p class="gs-context m-0 mt-2 text-meta text-dim">
      {{ props.instanceName ? t("globalSearch.currentInstance", { name: props.instanceName }) : t("globalSearch.needInstance") }}
    </p>

    <p v-if="!filtered.length" class="empty-tip s-lg py-4">{{ t("globalSearch.empty", { query: query.trim() }) }}</p>
    <div v-else ref="listRef" class="gs-list mt-2.5 flex max-h-[52vh] flex-col gap-1 overflow-y-auto" role="listbox"
      :aria-label="t('globalSearch.open')">
      <button v-for="(row, index) in rows" :key="row.command.id" type="button" role="option" :data-index="index"
        class="gs-row flex items-center gap-2.5" :class="{ 'is-active': index === active, 'is-disabled': !row.command.enabled }"
        :disabled="!row.command.enabled" :aria-selected="index === active" @mouseenter="hover(index, row.command)"
        @click="execute(row.command)">
        <span class="gs-icon flex shrink-0 items-center justify-center">
          <GlyphIcon :name="row.command.icon" :size="16" />
        </span>
        <span class="flex min-w-0 flex-1 flex-col">
          <span class="gs-title break-all text-body font-semibold">
            <HighlightText :text="row.command.title" :query="query" />
          </span>
          <span v-if="row.command.subtitle" class="gs-sub break-all text-meta text-dim">
            <HighlightText :text="row.command.subtitle" :query="query" />
          </span>
          <span v-if="row.keyword" class="gs-hit mt-1 break-all text-meta text-dim">
            <span>{{ t("globalSearch.matchedKeyword") }}</span>
            <HighlightText :text="row.keyword" :query="query" />
          </span>
        </span>
        <span class="gs-group shrink-0 text-meta text-dim">{{ row.command.group }}</span>
      </button>
    </div>

    <div class="gs-foot mt-2.5 flex items-center justify-between gap-2.5">
      <span class="text-meta text-dim">{{ t("globalSearch.hint") }}</span>
      <BaseButton size="sm" @click="emit('close')">{{ t("actions.close") }}</BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
/* 指令行：悬停 / 键盘高亮统一底色与描边；不可执行的置灰 */
.gs-row {
  width: 100%;
  border: 1px solid transparent;
  border-radius: var(--ctl-radius);
  background: transparent;
  color: var(--text);
  padding: 8px 10px;
  text-align: left;
  cursor: pointer;
  transition: background-color 0.12s var(--ease-out), border-color 0.12s var(--ease-out);
}

.gs-row:hover:not(:disabled),
.gs-row.is-active {
  background: var(--accent-soft);
  border-color: var(--accent-border);
}

.gs-row.is-disabled {
  opacity: 0.55;
  cursor: default;
}

.gs-icon {
  color: var(--text-dim);
}

.gs-row.is-active .gs-icon,
.gs-row.is-active .gs-title {
  color: var(--accent);
}

.gs-foot {
  border-top: 1px solid var(--border);
  padding-top: 10px;
}
</style>
