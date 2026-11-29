<script setup lang="ts">
// 账户操作：查看皮肤 / 刷新皮肤 / 刷新 Token / 重新登录 / 编辑 / 删除
// 按钮显隐由后端给的能力标志决定 —— 哪些账户类型有什么操作是业务规则，不由前端硬编码
import { t } from "../lib/i18n";
import GlyphIcon from "./ui/GlyphIcon.vue";

defineProps<{
  /** 是否有可刷新的令牌，对应 AccountStoreDto.canRefresh */
  canRefresh?: boolean;
  /** 是否支持重新登录，对应 AccountStoreDto.canRelogin */
  canRelogin?: boolean;
  /** 是否可编辑，对应 AccountStoreDto.canEdit */
  canEdit?: boolean;
  /** 当前账户被联机会话锁定时禁用删除 */
  locked?: boolean;
  /** 该账户是否有皮肤：false 时隐藏「查看皮肤 / 刷新皮肤」两个按钮 */
  hasSkin?: boolean;
}>();

defineEmits<{
  /** 刷新账户令牌 */
  (e: "refresh"): void;
  /** 打开皮肤查看弹窗 */
  (e: "viewSkin"): void;
  /** 重新拉取皮肤渲染图 */
  (e: "refreshSkin"): void;
  /** 重新登录该账户 */
  (e: "relogin"): void;
  /** 编辑离线账户信息 */
  (e: "edit"): void;
  /** 删除该账户 */
  (e: "delete"): void;
}>();
</script>

<template>
  <div class="acc-actions">
    <button v-if="canEdit" class="icon-btn" v-tip="t('account.editOffline')" :aria-label="t('account.editOffline')" @click="$emit('edit')">
            <GlyphIcon name="pencil" :size="15" />
    </button>
    <!-- 眼睛图标表示"看一眼"，与刷新用的循环箭头区分 -->
    <button v-if="hasSkin" class="icon-btn" v-tip="t('account.viewSkin')" :aria-label="t('account.viewSkin')" @click="$emit('viewSkin')">
      <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.5"
        stroke-linecap="round" stroke-linejoin="round">
        <path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z" />
        <circle cx="12" cy="12" r="2.6" />
      </svg>
    </button>
    <!-- 刷新皮肤：一件短袖（皮肤）+ 右上角一圈刷新箭头，与「刷新 Token」的纯循环箭头区分开 -->
    <button v-if="hasSkin" class="icon-btn" v-tip="t('account.refreshSkin')" :aria-label="t('account.refreshSkin')" @click="$emit('refreshSkin')">
      <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.5"
        stroke-linecap="round" stroke-linejoin="round">
        <!-- 短袖缩到左下给刷新让位：缩放会把线宽一起缩，所以按缩放比补回来 -->
        <g transform="translate(0.3 4.4) scale(0.66)" stroke-width="2.27">
          <path d="M20.38 3.46 16 2a4 4 0 0 1-8 0L3.62 3.46a2 2 0 0 0-1.34 2.23l.58 3.47a1 1 0 0 0 .99.84H6v10c0 1.1.9 2 2 2h8a2 2 0 0 0 2-2V10h2.15a1 1 0 0 0 .99-.84l.58-3.47a2 2 0 0 0-1.34-2.23z" />
        </g>
        <!-- 刷新箭头：与图标表的 refresh 同一圈画法，缩到右上角，线宽比自己那档细一点 -->
        <g transform="translate(13.8 0.6) scale(0.4)" stroke-width="3.75">
          <path d="M20.5 12a8.5 8.5 0 1 1-2.5-6" />
          <path d="M20.5 4v5h-5" />
        </g>
      </svg>
    </button>
    <button v-if="canRefresh" class="icon-btn" v-tip="t('account.refresh')" :aria-label="t('account.refresh')" @click="$emit('refresh')">
            <GlyphIcon name="refresh" :size="15" />
    </button>
    <button v-if="canRelogin" class="icon-btn" v-tip="t('account.relogin')" :aria-label="t('account.relogin')" @click="$emit('relogin')">
      <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.5"
        stroke-linecap="round" stroke-linejoin="round">
        <path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4" />
        <path d="M10 17l5-5-5-5M15 12H3" />
      </svg>
    </button>
    <button class="icon-btn danger" :disabled="locked" v-tip="t(locked ? 'err.lobbyAccountLocked' : 'account.delete')" :aria-label="t(locked ? 'err.lobbyAccountLocked' : 'account.delete')"
      @click="$emit('delete')">
            <GlyphIcon name="trash" :size="15" />
    </button>
  </div>
</template>

<style scoped>
.acc-actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.icon-btn {
  width: var(--ctl-h);
  height: var(--ctl-h);
  border-radius: var(--ctl-radius);
  border: 1px solid var(--border);
  background: var(--bg-card);
  color: var(--text-dim);
  cursor: pointer;
  display: flex;
  align-items: center;
  justify-content: center;
  transition: all 0.15s;
  flex-shrink: 0;
}

.icon-btn:hover {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}

.icon-btn.danger:hover {
  border-color: var(--red);
  color: var(--red);
  background: color-mix(in srgb, var(--red) 10%, transparent);
}
</style>
