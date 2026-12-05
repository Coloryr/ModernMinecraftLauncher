<script setup lang="ts">
// 文件树里「目录正在读取子项」的骨架行：与 FileTreeRow 同高，缩进对上一层
withDefaults(
  defineProps<{
    /** 缩进层级：加载目录的下一层 */
    depth: number;
    /** 占位行数 */
    count?: number;
  }>(),
  { count: 2 },
);
</script>

<template>
  <div v-for="i in count" :key="i" class="ft-skel" :style="{ paddingLeft: 8 + depth * 16 + 'px' }"
    aria-hidden="true">
    <span class="sk ft-skel-dot" />
    <span class="sk sk-line" :class="i % 2 ? 'w40' : 'w60'" />
  </div>
</template>

<style scoped>
.ft-skel {
  display: flex;
  align-items: center;
  gap: 8px;
  /* 与 FileTreeRow 同高，加载完换真行时不跳 */
  height: 26px;
  padding-right: 8px;
}

.ft-skel-dot {
  width: 14px;
  height: 14px;
  border-radius: 4px;
  flex-shrink: 0;
}
</style>
