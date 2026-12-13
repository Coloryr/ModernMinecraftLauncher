<script setup lang="ts">
// 添加实例 · 云同步实例：选服务器与云端实例，已在本机存在的不能再下
import { t } from "../../../lib/i18n";
import type { CloudRemoteInstanceDto, CloudServerDto } from "../../../lib/bindings";

defineProps<{
  /** 已添加的云同步服务器 */
  servers: CloudServerDto[];
  /** 当前选中的服务器 id */
  serverId: string;
  /** 该服务器上的云端实例 */
  instances: CloudRemoteInstanceDto[];
  /** 当前选中的云端实例 UUID */
  instanceId: string;
  /** 正在拉实例列表 */
  loading?: boolean;
  /** 拉列表失败的原因 */
  error?: string;
}>();

const emit = defineEmits<{
  /** 换服务器 */
  (e: "update:serverId", v: string): void;
  /** 选云端实例 */
  (e: "select", v: CloudRemoteInstanceDto): void;
}>();
</script>

<template>
  <label class="field-label" for="add-cloud-server">{{ t("add.cloudServer") }}</label>
  <select id="add-cloud-server" class="field-select" :value="serverId"
    @change="emit('update:serverId', ($event.target as HTMLSelectElement).value)">
    <option value="">{{ t("add.cloudServerPick") }}</option>
    <option v-for="server in servers" :key="server.id" :value="server.id">{{ server.name }}</option>
  </select>

  <p v-if="!servers.length" class="field-hint">{{ t("add.cloudNoServer") }}</p>
  <p v-else-if="loading" class="field-hint">{{ t("add.cloudLoading") }}</p>
  <p v-else-if="error" class="error-text" role="alert">{{ error }}</p>
  <p v-else-if="!serverId" class="field-hint">{{ t("add.cloudServerHint") }}</p>
  <p v-else-if="!instances.length" class="empty-tip">{{ t("add.cloudEmpty") }}</p>

  <!-- 下拉框和下面的实例卡片长得像同一组控件，这里给一行说明把两者分开 -->
  <template v-else>
    <p class="field-hint">{{ t("add.cloudListHint") }}</p>
    <div class="cloud-list mt-1 flex flex-col gap-2">
      <button v-for="item in instances" :key="item.uuid" type="button" class="cloud-item"
        :class="{ 'is-active': item.uuid === instanceId, 'is-taken': item.downloaded }"
        :disabled="item.downloaded" @click="emit('select', item)">
        <span class="cloud-name">{{ item.name }}</span>
        <span class="cloud-uuid">{{ item.uuid }}</span>
        <span v-if="item.downloaded" class="cloud-taken">
          {{ t("add.cloudDownloaded", { name: item.localName || item.localUuid }) }}
        </span>
      </button>
    </div>
  </template>
</template>

<style scoped>
/* 卡片第一行：标签不吃上边距，卡片上下留白一致 */
.field-label:first-child {
  margin-top: 0;
}

/* 列表吃掉卡片里剩下的高度并自己滚：条目再多也不会把底部的「下载实例」顶出窗口，
   卡片本身也不会被撑高到页面要整页滚 */
.cloud-list {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  scrollbar-gutter: stable;
}

.cloud-item {
  display: flex;
  align-items: baseline;
  gap: 10px;
  padding: 7px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-card);
  color: var(--text);
  font-family: inherit;
  text-align: left;
  cursor: pointer;
}

.cloud-item:hover:not(:disabled) {
  border-color: var(--accent-border);
}

.cloud-item.is-active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.cloud-item.is-taken {
  cursor: default;
  opacity: 0.65;
}

.cloud-name {
  flex-shrink: 0;
  font-size: 13px;
  font-weight: 600;
}

/* UUID 只做核对用：能省就省，名字长了先压它 */
.cloud-uuid {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11.5px;
  color: var(--text-dim);
}

.cloud-taken {
  margin-left: auto;
  flex-shrink: 0;
  font-size: 11.5px;
  color: var(--yellow);
  white-space: nowrap;
}
</style>
