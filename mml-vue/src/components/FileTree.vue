<script setup lang="ts">
// 文件树（递归组件）：目录可展开 / 收起，节点带勾选框
// checked 保存叶子文件的 key 集合；目录勾选态由后代文件推导：全选 / 半选 / 未选
// 行外观统一由 components/ui/FileTreeRow.vue 提供
import { collectFileKeys, type FileNode } from "../lib/fileTree";
import FileTreeRow from "./ui/FileTreeRow.vue";
import FileTree from "./FileTree.vue";

withDefaults(
  defineProps<{
    /** 本层的节点；目录节点带 children */
    nodes: FileNode[];
    /** 已勾选的叶子文件 key 集合；目录的勾选态由后代推导 */
    checked: Set<string>;
    /** 已展开的目录 key 集合 */
    expanded: Set<string>;
    /** 叶子文件右侧的附加文字，如体积；不传就不显示 */
    meta?: (key: string) => string;
    /** 叶子文件后面的状态标记，如「已同步」；返回空串就不显示 */
    mark?: (key: string) => string;
    /** 始终勾选、不允许取消的文件；返回 true 的叶子勾选框置灰 */
    locked?: (key: string) => boolean;
    /** 不能勾选的文件，如没有在线信息的模组；勾选框置灰且不勾 */
    disabled?: (key: string) => boolean;
    /** 目录后面的状态标记，如「部分同步」；返回空串就不显示 */
    dirMark?: (node: FileNode) => string;
    /** 缩进层级，根为 0 */
    depth?: number;
    /** 正在读取子节点的目录 key，展开的目录据此先显示骨架行 */
    loading?: Set<string>;
  }>(),
  { depth: 0 },
);

const emit = defineEmits<{
  /** 切换单个叶子文件的勾选 */
  (e: "toggle-file", key: string): void;
  /** 切换目录勾选；`on` 为 true 表示整目录选中 */
  (e: "toggle-dir", node: FileNode, on: boolean): void;
  /** 展开 / 收起目录 */
  (e: "toggle-expand", key: string): void;
  /** 首次展开懒加载目录时请求子节点 */
  (e: "lazy-load", node: FileNode): void;
}>();

/** 目录的勾选态：全选 on、部分选 ind、未选 off；锁定文件永远算选中 */
function dirState(
  node: FileNode,
  checked: Set<string>,
  locked?: (key: string) => boolean,
): "on" | "off" | "ind" {
  const files = collectFileKeys(node.children);
  if (!files.length) return "off";
  const on = files.filter((f) => checked.has(f) || locked?.(f)).length;
  if (on === files.length) return "on";
  if (on > 0) return "ind";
  return "off";
}

/** 行勾选：目录报整目录状态，文件只报自己 */
function onToggle(node: FileNode, on: boolean) {
  if (node.isDir) {
    emit("toggle-dir", node, on);
    return;
  }
  emit("toggle-file", node.key);
}

function onChevronClick(node: FileNode) {
  emit("toggle-expand", node.key);
  // 懒加载目录：首次展开时请求子节点
  if (node.lazy) emit("lazy-load", node);
}
</script>

<template>
  <div class="ftree">
    <template v-for="node in nodes" :key="node.key">
      <FileTreeRow :name="node.name" :is-dir="node.isDir" :depth="depth"
        :checked="node.isDir
          ? dirState(node, checked, locked) === 'on'
          : checked.has(node.key) || !!locked?.(node.key)"
        :indeterminate="node.isDir && dirState(node, checked, locked) === 'ind'"
        :disabled="!node.isDir && !!disabled?.(node.key)"
        :locked="!node.isDir && !!locked?.(node.key)"
        :open="expanded.has(node.key)" :loading="loading?.has(node.key)" :title="node.key"
        :size="!node.isDir && meta ? meta(node.key) : undefined"
        :mark="node.isDir ? dirMark?.(node) || undefined : mark?.(node.key) || undefined"
        @toggle="(on: boolean) => onToggle(node, on)" @open="onChevronClick(node)" />

      <!-- 子节点（有内容才渲染，避免空白；读取中的提示在文件夹行上） -->
      <FileTree v-if="node.isDir && expanded.has(node.key) && node.children.length > 0"
        :nodes="node.children" :checked="checked" :expanded="expanded" :meta="meta" :mark="mark"
        :locked="locked" :disabled="disabled" :dir-mark="dirMark" :depth="depth + 1" :loading="loading"
        @toggle-file="emit('toggle-file', $event)"
        @toggle-dir="(n: FileNode, on: boolean) => emit('toggle-dir', n, on)"
        @toggle-expand="emit('toggle-expand', $event)" @lazy-load="emit('lazy-load', $event)" />
    </template>
  </div>
</template>
