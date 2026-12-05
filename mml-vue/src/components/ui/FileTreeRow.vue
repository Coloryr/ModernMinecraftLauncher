<script setup lang="ts">
// 文件树的一行：四个窗口共用（添加实例、云同步、导出、生成服务器实例）
//
// 目录行有展开箭头、文件夹图标；文件行用同宽的占位与文档图标，名字才对得齐。
// 行高固定 26px：导出窗口按「滚动位置 / 行高」换算吸顶行，云同步按行高做虚拟滚动。
import GlyphIcon from "./GlyphIcon.vue";
import { t } from "../../lib/i18n";

const props = withDefaults(
  defineProps<{
    /** 显示名，不含路径 */
    name: string;
    /** 是否目录 */
    isDir: boolean;
    /** 缩进层级，顶层为 0 */
    depth: number;
    /** 是否勾选 */
    checked: boolean;
    /** 目录的半选态 */
    indeterminate?: boolean;
    /** 勾选框禁用；目录拉取中时也可以置灰 */
    disabled?: boolean;
    /** 必选项：勾着且点不动 */
    locked?: boolean;
    /** 目录是否展开；文件行忽略 */
    open?: boolean;
    /** 目录正在拉取子项 */
    loading?: boolean;
    /** 右侧附加文字，如体积；文件行才传 */
    size?: string;
    /** 状态标记，如「已同步」 */
    mark?: string;
    /** 吸顶的那一份：要垫不透明底，压住下面滑上来的行 */
    pinned?: boolean;
    /** 悬停提示，缺省用名字 */
    title?: string;
  }>(),
  { indeterminate: false, disabled: false, locked: false, open: false, loading: false, pinned: false },
);

const emit = defineEmits<{
  /** 勾选 / 取消；参数是勾选框的新状态 */
  (e: "toggle", checked: boolean): void;
  /** 展开 / 收起目录 */
  (e: "open"): void;
}>();

/** 勾选框变化：目录与文件都只报新状态，由调用方决定语义 */
function onCheck(event: Event) {
  emit("toggle", (event.target as HTMLInputElement).checked);
}

/** 点名字：目录展开，文件切换勾选 */
function onName() {
  if (props.isDir) {
    emit("open");
    return;
  }
  if (props.locked || props.disabled) return;
  emit("toggle", !props.checked);
}
</script>

<template>
  <div class="ft-row" :class="{ 'is-pinned': pinned }" :style="{ paddingLeft: 8 + depth * 16 + 'px' }"
    :aria-busy="open && loading">
    <span v-if="isDir" class="ft-caret" :class="{ open }" @click="emit('open')">
      <GlyphIcon name="chevron-down" :size="12" />
    </span>
    <span v-else class="ft-caret"></span>

    <input type="checkbox" class="ft-box" :checked="locked || checked"
      :indeterminate="!locked && indeterminate" :disabled="disabled || locked"
      :title="locked ? title : undefined" @change="onCheck" />

    <GlyphIcon :name="isDir ? 'folder' : 'document'" :size="14"
      :class="isDir ? 'ft-folder' : 'ft-file'" />

    <span class="ft-name" :class="{ dir: isDir, locked }" :title="title ?? name" @click="onName">
      {{ name }}
    </span>

    <!-- 子项读取中：名字右边报一句，再跟一条短的来回滚动条 -->
    <span v-if="loading" class="ft-loading">
      <span class="ft-loading-text">{{ t("fileTree.loading") }}</span>
      <span class="ft-loading-bar"><span /></span>
    </span>

    <span v-if="size" class="ft-size">{{ size }}</span>
    <span v-if="mark" class="ft-mark">{{ mark }}</span>
  </div>
</template>

<style scoped>
.ft-row {
  display: flex;
  align-items: center;
  gap: 8px;
  /* 定高：导出与云同步都按它算虚拟滚动 / 吸顶行 */
  height: 26px;
  padding-right: 8px;
  border-radius: 6px;
  color: var(--text);
  font-size: 12.5px;
  /* 点一下就是一整行的操作，别顺手选中文字 */
  user-select: none;
}

.ft-row:hover {
  background: var(--bg-hover);
}

/* 吸顶行压在滚动内容上，必须是实底；悬停色叠在这层实底上 */
.ft-row.is-pinned {
  background-color: var(--bg-solid, var(--bg-card));
}

.ft-row.is-pinned:hover {
  background-color: var(--bg-solid, var(--bg-card));
  background-image: linear-gradient(var(--bg-hover), var(--bg-hover));
}

/* 箭头占位：文件行也占同样宽度，名字才对得齐。收起朝右、展开朝下 */
.ft-caret {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  flex-shrink: 0;
  color: var(--text-dim);
  cursor: pointer;
  transform: rotate(-90deg);
  transition: transform 0.12s;
}

.ft-caret.open {
  transform: rotate(0);
}

/* 文件行没有箭头，光标不要变成手型 */
.ft-caret:empty {
  cursor: default;
}

.ft-box {
  flex-shrink: 0;
  width: 15px;
  height: 15px;
  margin: 0;
  accent-color: var(--accent);
  cursor: pointer;
}

.ft-box:disabled {
  cursor: default;
}

/* 目录图标跟主题的强调黄走，文件图标用暗色 */
.ft-folder {
  flex-shrink: 0;
  stroke: var(--yellow);
}

.ft-file {
  flex-shrink: 0;
  color: var(--text-dim);
}

.ft-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  cursor: pointer;
}

.ft-name.dir {
  font-weight: 600;
}

.ft-name.locked {
  cursor: default;
}

.ft-loading {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
  color: var(--text-dim);
  font-size: 11.5px;
  white-space: nowrap;
}

/* 不定进度：一条色块在短轨道里来回滑，表示"在跑，还算不出百分比" */
.ft-loading-bar {
  width: 48px;
  height: 3px;
  border-radius: 999px;
  overflow: hidden;
  background: var(--bg-hover);
}

.ft-loading-bar > span {
  display: block;
  width: 40%;
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
  animation: ft-loading-run 1s var(--ease-in-out) infinite;
}

@keyframes ft-loading-run {
  from {
    transform: translateX(-100%);
  }

  to {
    transform: translateX(260%);
  }
}

.ft-size {
  flex-shrink: 0;
  color: var(--text-dim);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
}

/* 「已同步」这类标记：只占很小一格，不挤占文件名 */
.ft-mark {
  flex-shrink: 0;
  padding: 0 6px;
  border: 1px solid color-mix(in srgb, var(--green) 45%, transparent);
  border-radius: 999px;
  color: var(--green);
  font-size: 10.5px;
}
</style>
