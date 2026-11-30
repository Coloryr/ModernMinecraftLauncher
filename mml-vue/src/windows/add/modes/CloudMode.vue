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

  <div v-else class="cloud-list mt-3 flex flex-col gap-2">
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

<style scoped>
.cloud-list {
  max-height: 240px;
  overflow-y: auto;
}

.cloud-item {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 10px 12px;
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
  font-size: 13px;
  font-weight: 600;
}

.cloud-uuid {
  font-size: 11.5px;
  color: var(--text-dim);
  word-break: break-all;
}

.cloud-taken {
  margin-top: 2px;
  font-size: 11.5px;
  color: var(--yellow);
}
</style>
