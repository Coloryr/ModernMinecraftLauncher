<script setup lang="ts">
// 云同步的文件树（虚拟列表版）：把展开的节点拍平成一维行，只渲染视口附近那一批
//
// 上万文件时普通递归渲染会一次建出几万个 DOM 节点，滚动直接卡死；这里每行固定高度，
// 由 VirtualList 按行高算窗口。目录的勾选态在拍平那一趟里一并算出来，滚动时不再遍历。
import { computed } from "vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import VirtualList from "../../../components/ui/VirtualList.vue";
import { collectFileKeys, type FileNode } from "../../../lib/fileTree";

const props = defineProps<{
  /** 树根节点 */
  nodes: FileNode[];
  /** 已勾选的叶子文件 key */
  checked: Set<string>;
  /** 已展开的目录 key */
  expanded: Set<string>;
  /** 叶子文件右侧的体积文字 */
  meta?: (key: string) => string;
  /** 叶子文件的标记，如「已同步」 */
  mark?: (key: string) => string;
  /** 目录的标记，如「已同步」/「部分同步」 */
  dirMark?: (node: FileNode) => string;
  /** 始终勾选、不允许取消的文件 */
  locked?: (key: string) => boolean;
  /** 不能勾选的文件 */
  disabled?: (key: string) => boolean;
}>();

const emit = defineEmits<{
  /** 切换单个叶子文件 */
  (e: "toggle-file", key: string): void;
  /** 切换目录勾选，`on` 为 true 表示整目录选中 */
  (e: "toggle-dir", node: FileNode, on: boolean): void;
  /** 展开 / 收起目录 */
  (e: "toggle-expand", key: string): void;
}>();

/** 一行：节点、缩进层级与目录勾选态 */
interface Row {
  /** 本行节点 */
  node: FileNode;
  /** 缩进层级，根为 0 */
  depth: number;
  /** 目录勾选态；文件行不用 */
  state: "on" | "off" | "ind";
}

/** 统计一棵子树里已勾选的文件数与总数 */
function countOf(nodes: FileNode[]): { total: number; on: number } {
  let total = 0;
  let on = 0;
  for (const file of collectFileKeys(nodes)) {
    total += 1;
    if (props.checked.has(file) || props.locked?.(file)) on += 1;
  }
  return { total, on };
}

const rows = computed<Row[]>(() => {
  const out: Row[] = [];
  const walk = (nodes: FileNode[], depth: number): { total: number; on: number } => {
    let total = 0;
    let on = 0;
    for (const node of nodes) {
      const index = out.length;
      out.push({ node, depth, state: "off" });
      let sub: { total: number; on: number };
      if (node.isDir) {
        sub = props.expanded.has(node.key)
          ? walk(node.children, depth + 1)
          : countOf(node.children);
      } else {
        sub = { total: 1, on: props.checked.has(node.key) || props.locked?.(node.key) ? 1 : 0 };
      }
      total += sub.total;
      on += sub.on;
      out[index].state =
        sub.total === 0 ? "off" : sub.on === sub.total ? "on" : sub.on > 0 ? "ind" : "off";
    }
    return { total, on };
  };
  walk(props.nodes, 0);
  return out;
});

/** 本行的标记文字 */
function markOf(row: Row): string {
  return row.node.isDir ? (props.dirMark?.(row.node) ?? "") : (props.mark?.(row.node.key) ?? "");
}

function onChevron(node: FileNode) {
  emit("toggle-expand", node.key);
}

function onCheck(row: Row, event: Event) {
  const on = (event.target as HTMLInputElement).checked;
  if (row.node.isDir) emit("toggle-dir", row.node, on);
  else emit("toggle-file", row.node.key);
}
</script>

<template>
  <!-- 行距给 0：每行自带 26px 高度，默认的 6px 行距会把列表撑得比原来稀 -->
  <VirtualList :count="rows.length" :row-h="26" :row-gap="0" class="cloud-tree-list">
    <template #default="{ start, end }">
      <div v-for="row in rows.slice(start, end)" :key="row.node.key" class="ct-row"
        :style="{ paddingLeft: 8 + row.depth * 16 + 'px' }">
        <span v-if="row.node.isDir" class="ct-chevron" :class="{ open: expanded.has(row.node.key) }"
          @click="onChevron(row.node)">
          <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5"
            stroke-linecap="round" stroke-linejoin="round">
            <path d="m6 9 6 6 6-6" />
          </svg>
        </span>
        <span v-else class="ct-chevron"></span>
        <input type="checkbox" :checked="row.node.isDir ? row.state === 'on' : checked.has(row.node.key)"
          :disabled="!row.node.isDir && (!!locked?.(row.node.key) || !!disabled?.(row.node.key))"
          :indeterminate="row.node.isDir && row.state === 'ind'" @change="onCheck(row, $event)" />
        <GlyphIcon :name="row.node.isDir ? 'folder' : 'document'" :size="14"
          :class="row.node.isDir ? 'ct-folder' : 'ct-file'" />
        <span class="ct-name">{{ row.node.name }}</span>
        <span v-if="!row.node.isDir && meta" class="ct-meta">{{ meta(row.node.key) }}</span>
        <span v-if="markOf(row)" class="ct-mark">{{ markOf(row) }}</span>
      </div>
    </template>
  </VirtualList>
</template>

<style scoped>
.cloud-tree-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 4px 0;
}

.ct-row {
  display: flex;
  align-items: center;
  gap: 7px;
  height: 26px;
  padding-right: 8px;
  border-radius: 6px;
  color: var(--text);
  font-size: 12.5px;
}

.ct-row:hover {
  background: var(--bg-hover);
}

.ct-chevron {
  width: 15px;
  height: 15px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 4px;
  color: var(--text-dim);
  transition: transform 0.12s;
}

.ct-chevron.open {
  transform: rotate(180deg);
}

.ct-chevron:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.ct-row input[type="checkbox"] {
  flex-shrink: 0;
  margin: 0;
  accent-color: var(--accent);
}

/* 目录图标跟主题的强调黄走，文件图标用暗色 */
.ct-folder {
  flex-shrink: 0;
  stroke: var(--yellow);
}

.ct-file {
  flex-shrink: 0;
  color: var(--text-dim);
}

.ct-name {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ct-meta {
  flex-shrink: 0;
  color: var(--text-dim);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
}

.ct-mark {
  flex-shrink: 0;
  padding: 0 6px;
  border: 1px solid color-mix(in srgb, var(--green) 45%, transparent);
  border-radius: 999px;
  color: var(--green);
  font-size: 10.5px;
}
</style>
