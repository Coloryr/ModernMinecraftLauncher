<script setup lang="ts">
// 资源下载进度条：每个下载项目（pid）一条进度，终态带标签。
// 终态条目不自动移除，由「清除已完成」手动清理；内容区底部那条只显示进行中的，
// 终态已经有进度弹窗 / 系统提示，不再重复占一列。
//
// 口径见 lib/progress.ts：同一个项目下选了多个文件时按「项目数」推进，
// 只有一个文件时用该文件自己的字节进度（单独下一个模组就是这一种）。
import { computed } from "vue";
import AsyncImage from "./ui/AsyncImage.vue";
import { api } from "../lib/api";
import { resourceGroups, resourceOverallPercent, type ResourceGroupProgress } from "../lib/progress";
import type { ResourceStatusDto } from "../lib/bindings";
import { t, tErr } from "../lib/i18n";
import { showError } from "../lib/errorDialog";


const props = withDefaults(
  defineProps<{
    /** 当前资源下载状态，含各项目的进度 */
    status: ResourceStatusDto;
    /** 弹窗形态：撑满弹窗剩余高度，任务多了由任务区自己滚（弹窗那侧锁死高度时用） */
    fillHeight?: boolean;
    /** 只显示进行中的项目；内容区底部用，终态交给进度弹窗 */
    hideFinished?: boolean;
  }>(),
  { fillHeight: false, hideFinished: false },
);

/** 按下载项目分组的进度 */
const groups = computed(() => resourceGroups(props.status.tasks));

/** 列表实际显示的项目；隐藏终态时只留还在下的 */
const visibleGroups = computed(() =>
  props.hideFinished ? groups.value.filter((group) => !group.done && !group.failed && !group.cancelled) : groups.value,
);

/** 还在下的项目；标题与总进度条都按它算，全结束了就别再报"正在下载" */
const running = computed(() =>
  groups.value.filter((group) => !group.done && !group.failed && !group.cancelled),
);

/** 标题：还有在下的说数量，全结束了改说"已结束"，否则取消完还写着"正在下载" */
const headText = computed(() =>
  running.value.length
    ? t("addResource.bar.running", { count: running.value.length })
    : t("addResource.bar.finished", { count: groups.value.length }),
);

/** 总进度，与标题栏指示器同一口径，见 lib/progress.ts */
const percent = computed(() => resourceOverallPercent(props.status.tasks));

/** 在下项目的总数都还不知道（0 / 0）：总进度条走无限滚动 */
const overallRolling = computed(
  () => running.value.length > 0 && running.value.every((group) => !group.total),
);

/** 终态标签；未结束时返回 `null` */
function stateTag(group: ResourceGroupProgress): string | null {
  if (group.done) return t("addResource.bar.done");
  if (group.failed) return t("addResource.bar.failed");
  if (group.cancelled) return t("addResource.bar.cancelled");
  return null;
}

/** 已结束的项目（完成 / 失败 / 取消），决定"清除已完成"显不显示 */
const finished = computed(() =>
  groups.value.filter((group) => group.done || group.failed || group.cancelled),
);

/** 清掉已结束的条目；终态条目不再自动移除，只能手动清 */
async function clearDone() {
  try {
    await api.clearResourceDone();
  } catch (e) {
    showError(tErr(e));
  }
}

/** 进度文案：多个文件的项目说"项目 x/y"，单文件用字节百分比 */
function progressText(group: ResourceGroupProgress): string {
  if (group.byCount) {
    return t("addResource.bar.projects", { done: group.finished, total: group.total });
  }
  return `${group.percent.toFixed(0)}%`;
}
</script>

<template>
  <div v-if="!hideFinished || visibleGroups.length" class="res-bar" :class="{ 'fill-h': props.fillHeight }">
    <div class="res-bar-head">
      <span class="res-bar-title">{{ headText }}</span>
    </div>
    <!-- 总进度条只在还有在下的时候画：全结束时它是条满格蓝杠，什么信息都没表达 -->
    <div v-if="running.length" class="progress-track">
      <div class="progress-fill" :class="{ 'is-roll': overallRolling }"
        :style="overallRolling ? undefined : { width: percent + '%' }" />
    </div>

    <!-- 每个下载项目的进度。**只有一个项目时也列**：名字是用户唯一能确认"下的是哪个"的东西；
         那种情况下总进度条就是它的进度，不再画一条重复的子条 -->
    <div v-if="visibleGroups.length" class="res-task-list">
      <div v-for="group in visibleGroups" :key="group.pid" class="res-task">
        <div class="res-task-head">
          <!-- 项目图标：一眼认出下的是哪个资源；没有就用首字母占位 -->
          <AsyncImage v-if="group.icon" class="res-task-icon" :src="group.icon" alt="" />
          <span v-else class="res-task-icon res-task-icon-fallback">{{ group.name.slice(0, 1).toUpperCase() }}</span>
          <span class="res-task-name">{{ group.name }}</span>
          <span v-if="stateTag(group)" class="res-tag"
            :class="{ done: group.done, failed: group.failed, cancelled: group.cancelled }">
            {{ stateTag(group) }}
          </span>
          <span v-else class="res-task-percent">{{ progressText(group) }}</span>
        </div>
        <div v-if="visibleGroups.length > 1" class="progress-track sub">
          <div class="progress-fill" :class="{ 'is-roll': !group.total }"
            :style="group.total ? { width: group.percent + '%' } : undefined" />
        </div>
      </div>
    </div>

    <!-- 清掉已结束的条目：放列表底部，与整合包那条进度卡同一位置口径。
         终态条目不再自动移除，不点它就一直在，方便回头看下过什么 -->
    <div v-if="!hideFinished && finished.length" class="res-footer">
      <button class="res-clear-btn" @click="clearDone">
        {{ t("addResource.bar.clearDone") }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.res-bar {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--bg-card);
  border: 1px solid var(--border);
  /* 任务栏是后插进内容区的：升起一下，别让列表底部突然多出一块 */
  animation: res-bar-in 0.18s var(--ease-out);
}

/* 新加入的下载项目：与任务栏同一套入场 */
.res-task {
  animation: res-bar-in 0.18s var(--ease-out);
}

@keyframes res-bar-in {
  from {
    opacity: 0;
    transform: translateY(8px);
  }
}

.res-bar-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.res-bar-title {
  flex: 1;
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.res-task-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 2px;
}

/* 弹窗形态：卡片撑满弹窗剩余高度，任务多了由任务列表自己滚，不再把弹窗顶高。
   高度由弹窗那侧传 fillHeight 打开 */
.res-bar.fill-h {
  flex: 1;
  min-height: 0;
}

.res-bar.fill-h .res-task-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  /* 行与滚动条之间留 8px：滚动容器向外借 8px、再用内边距收回 ——
     行的右边缘仍落在弹窗内容区里，滚动条画在这 8px 上
     （与项目列表 .res-list 同一做法，见 styles/scrollbar.css） */
  margin-right: -8px;
  padding-right: 8px;
}

.res-task {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.res-task-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.res-task-name {
  flex: 1;
  font-size: 12.5px;
  color: var(--text);
  word-break: break-all;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.res-task-percent {
  font-size: 11.5px;
  color: var(--text-dim);
  flex-shrink: 0;
}

.res-tag {
  font-size: 11.5px;
  padding: 1px 8px;
  border-radius: 999px;
  flex-shrink: 0;
}

.res-tag.done {
  color: var(--green);
  background: color-mix(in srgb, var(--green) 14%, transparent);
}

.res-tag.failed {
  color: var(--red);
  background: color-mix(in srgb, var(--red) 14%, transparent);
}

/* 取消不是失败：用弱化色，与整合包那条进度卡的 .mp-tag.cancelled 同一套 */
.res-tag.cancelled {
  color: var(--text-dim);
  background: var(--bg-hover);
}

.progress-track {
  height: 8px;
  border-radius: 4px;
  background: var(--bg-hover);
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  border-radius: 4px;
  background: var(--accent-grad);
  transition: width 0.3s;
}

.progress-track.sub {
  height: 6px;
}

/* 清除已完成：列表底部一个次级按钮，靠右放（与弹窗、表单底部的按钮同一位置口径） */
.res-footer {
  display: flex;
  justify-content: flex-end;
  margin-top: 8px;
}

/* 尺寸与外观照整合包那条进度卡的 .mp-clear-btn：32px 高、左右 14px、细描边次级按钮 */
.res-clear-btn {
  height: var(--ctl-h);
  padding: 0 14px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: transparent;
  color: var(--text-dim);
  font-size: 12.5px;
  font-family: inherit;
  cursor: pointer;
  transition: color 0.12s, border-color 0.12s;
}

.res-clear-btn:hover {
  color: var(--text);
  border-color: var(--accent);
}

/* ---------- 弹窗形态：任务排成项目列表，不再套"一个大框" ---------- */
/* 只作用于 fill-h（弹窗那侧传的）；默认形态仍保留底色与描边 */
.res-bar.fill-h {
  background: none;
  border: none;
  border-radius: 0;
  padding: 0;
}

.res-bar.fill-h .res-task-list {
  gap: 0;
  padding-top: 6px;
}

.res-bar.fill-h .res-task {
  padding: 8px 2px;
  border-bottom: 1px solid var(--border);
}

.res-bar.fill-h .res-task:last-child {
  border-bottom: none;
}

.res-task-icon {
  width: 24px;
  height: 24px;
  border-radius: 6px;
  flex-shrink: 0;
  object-fit: cover;
}

/* 没有图标时用首字母占位 */
.res-task-icon-fallback {
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--bg-hover);
  color: var(--text-dim);
  font-size: 12.5px;
  font-weight: 600;
}
</style>
