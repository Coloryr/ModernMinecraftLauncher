<script setup lang="ts">
// 本地游戏条目：扫描到一个游戏就一张行卡片，扫描开关在窗口层
import type { LobbyLocalGameDto } from "../../lib/bindings";
import { t } from "../../lib/i18n";

defineProps<{
  /** 扫描到的一个局域网游戏 */
  game: LobbyLocalGameDto;
}>();
</script>

<template>
  <div class="page-row">
    <strong class="min-w-0 truncate text-title">{{ game.motd || t('lobby.localUnnamed') }}</strong>
    <code class="shrink-0 selectable-text text-body text-dim">{{ game.address }}</code>
  </div>
</template>