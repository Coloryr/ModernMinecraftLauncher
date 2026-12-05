<script setup lang="ts">
// 导出文件树的一行：把 ExportEntryDto 映射成通用的 FileTreeRow
//
// 行高固定 26px（FilePicker 按「滚动位置 / 行高」换算吸顶行时要靠它），名字单行截断。
import type { ExportEntryDto } from "../../../lib/bindings";
import FileTreeRowBase from "../../../components/ui/FileTreeRow.vue";

defineProps<{
  /** 这一行的条目 */
  entry: ExportEntryDto;
  /** 缩进层级，根目录的子项为 0 */
  depth: number;
  /** 目录是否展开；文件行忽略 */
  open: boolean;
  loading?: boolean;
  /** 是否勾选 */
  checked: boolean;
  indeterminate?: boolean;
  /** 必选项：勾着但点不动 */
  locked: boolean;
  /** 是不是吸顶的那一份：要自己垫一层不透明底，压住下面滑上来的行 */
  pinned?: boolean;
}>();

const emit = defineEmits<{
  /** 勾选 / 取消勾选一个条目 */
  (e: "toggle", entry: ExportEntryDto): void;
  /** 展开 / 收起一个目录，父组件负责拉数据 */
  (e: "open", path: string): void;
}>();

/** 文件大小，按档显示 */
function sizeText(size: number): string {
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / 1024 / 1024).toFixed(1)} MB`;
}

/** 文件名：路径最后一段 */
function nameOf(path: string): string {
  const parts = path.split("/");
  return parts[parts.length - 1] || path;
}
</script>

<template>
  <FileTreeRowBase :name="nameOf(entry.path)" :is-dir="entry.dir" :depth="depth"
    :checked="locked || checked" :indeterminate="!locked && !!indeterminate"
    :disabled="locked" :locked="locked" :open="open" :loading="!!loading"
    :size="entry.dir ? undefined : sizeText(entry.size)" :pinned="!!pinned"
    :title="entry.path"
    @toggle="emit('toggle', entry)" @open="entry.dir && emit('open', entry.path)" />
</template>
