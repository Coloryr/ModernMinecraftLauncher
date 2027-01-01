<script setup lang="ts">
// 设置窗口 · 本地 MCP 服务：启用开关、端口、客户端地址与 Bearer 令牌
import { onMounted, ref } from "vue";
import { t, tErr } from "../../../lib/i18n";
import { commands, type McpStatusDto } from "../../../lib/bindings";
import { showError } from "../../../lib/errorDialog";
import { showToast } from "../../../lib/toast";
import { copyText } from "../../../lib/clipboard";
import BaseButton from "../../../components/ui/BaseButton.vue";
import BaseSwitch from "../../../components/ui/BaseSwitch.vue";
import SettingsGroup from "./SettingsGroup.vue";

const props = defineProps<{
  /** 需要高亮脉冲的分组 id（搜索命中） */
  flashGroup?: string;
}>();

const status = ref<McpStatusDto | null>(null);
const portDraft = ref(0);
const busy = ref(false);
const portError = ref("");

/** 读服务当前状态 */
async function load() {
  try {
    status.value = await commands.mcp.getStatus();
    portDraft.value = status.value.port;
    portError.value = "";
  } catch (e) {
    showError(tErr(e));
  }
}

/** 启用 / 关闭并立即重启监听 */
async function toggle(enabled: boolean) {
  if (busy.value) return;
  busy.value = true;
  try {
    status.value = await commands.mcp.setEnabled(enabled);
    portDraft.value = status.value.port;
    portError.value = "";
  } catch (e) {
    showError(tErr(e));
  } finally {
    busy.value = false;
  }
}

/** 端口落在 1024..65535 才提交 */
async function applyPort() {
  const port = Math.trunc(Number(portDraft.value));
  if (!Number.isInteger(port) || port < 1024 || port > 65535) {
    portError.value = t("winSettings.mcpPortInvalid");
    return;
  }
  busy.value = true;
  portError.value = "";
  try {
    status.value = await commands.mcp.setPort(port);
    portDraft.value = status.value.port;
  } catch (e) {
    showError(tErr(e));
  } finally {
    busy.value = false;
  }
}

/** 重新生成令牌，旧令牌立即失效 */
async function resetToken() {
  if (busy.value) return;
  busy.value = true;
  try {
    status.value = await commands.mcp.resetToken();
  } catch (e) {
    showError(tErr(e));
  } finally {
    busy.value = false;
  }
}

/** 复制地址或令牌 */
async function copy(value: string) {
  if (await copyText(value)) showToast(t("winSettings.mcpCopied"));
}

/** 复制给 AI 助手的使用提示词：把当前服务地址和访问令牌一起带上 */
async function copyPrompt() {
  const info = status.value;
  if (!info?.enabled) return;
  const prompt = t("winSettings.mcpPrompt", { url: info.url, token: info.token });
  if (await copyText(prompt)) showToast(t("winSettings.mcpCopied"));
}

onMounted(load);
</script>

<template>
  <SettingsGroup id="mcp" title-key="winSettings.secMcp" :flash="props.flashGroup === 'mcp'">
    <template #action>
      <BaseButton size="sm" :disabled="!status?.enabled" @click="copyPrompt">{{ t("winSettings.mcpCopyPrompt") }}</BaseButton>
    </template>
    <p class="field-desc">{{ t("winSettings.mcpDesc") }}</p>
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.mcpEnable") }}</span>
      </div>
      <BaseSwitch :model-value="status?.enabled ?? false" :disabled="!status || busy"
        @update:model-value="toggle" />
    </div>
    <template v-if="status?.enabled">
      <label class="field-label" for="set-mcp-port">{{ t("winSettings.mcpPort") }}</label>
      <div class="path-row">
        <input id="set-mcp-port" v-model.number="portDraft" class="field-input mcp-port" type="number"
          min="1024" max="65535" :disabled="busy" @keydown.enter="applyPort" />
        <BaseButton size="sm" :disabled="busy || portDraft === status.port" @click="applyPort">
          {{ t("winSettings.mcpApplyPort") }}
        </BaseButton>
      </div>
      <p v-if="portError" class="error-text">{{ portError }}</p>
      <label class="field-label" for="set-mcp-url">{{ t("winSettings.mcpUrl") }}</label>
      <div class="path-row">
        <input id="set-mcp-url" class="field-input flex-1 min-w-0" readonly :value="status.url" />
        <BaseButton size="sm" @click="copy(status.url)">{{ t("winSettings.mcpCopy") }}</BaseButton>
      </div>
      <label class="field-label" for="set-mcp-token">{{ t("winSettings.mcpToken") }}</label>
      <div class="path-row">
        <input id="set-mcp-token" class="field-input flex-1 min-w-0" readonly :value="status.token" />
        <BaseButton size="sm" @click="copy(status.token)">{{ t("winSettings.mcpCopy") }}</BaseButton>
        <BaseButton size="sm" :disabled="busy" @click="resetToken">{{ t("winSettings.mcpResetToken") }}</BaseButton>
      </div>
      <p v-if="status.error" class="error-text">{{ status.error }}</p>
      <p class="field-desc">{{ t("winSettings.mcpHint") }}</p>
    </template>
  </SettingsGroup>
</template>

<style scoped>
.mcp-port {
  width: 120px;
  flex: 0 0 auto;
}
</style>
