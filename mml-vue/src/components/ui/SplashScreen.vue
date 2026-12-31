<script setup lang="ts">
// 启动画面：初始化中显示 splash，初始化失败显示错误页（BootErrorPage）+ 问题反馈入口
//
// 加载期间**主窗口顶栏照常渲染**，见 MainWindow 模板，所以这里不需要自己的关闭按钮：
// 系统装饰在窗口一出现就被插件摘掉，关闭由顶栏那三个窗口按钮负责。
import { t } from "../../lib/i18n";
import appIcon from "../../assets/app-icon.svg";
import BootErrorPage from "./BootErrorPage.vue";

withDefaults(
  defineProps<{
    /** 是否显示启动画面；为 false 且 `splashError` 非空时显示错误页 */
    splashVisible: boolean;
    /** 初始化失败信息；空串表示没失败 */
    splashError: string;
    /** 下方当前阶段的 i18n 键 */
    splashStage: string;
  }>(),
  {
    splashVisible: true,
    splashError: "",
    splashStage: "init.stage.loading",
  },
);

const emit = defineEmits<{
  /** 点错误页上的"问题反馈" */
  (e: "feedback"): void;
}>();
</script>

<template>
  <!-- 启动画面：初始化中，由 closeSplash() 关闭 -->
  <div v-if="splashVisible" class="splash">
    <img class="splash-logo" :src="appIcon" :alt="t('app.name')" />
    <div class="splash-name">{{ t("app.name") }}</div>
    <div class="splash-spinner"></div>
    <div class="splash-status">
      <div class="splash-text">{{ t("init.splash") }}</div>
      <div class="splash-stage" aria-live="polite">{{ t(splashStage) }}</div>
    </div>
  </div>

  <!-- 初始化失败错误页：closeSplash(error) 后显示 -->
  <BootErrorPage v-else-if="splashError" :error="splashError" @feedback="emit('feedback')" />
</template>

<style scoped>
.splash {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 14px;
  background: linear-gradient(160deg, var(--bg-side) 0%, var(--bg) 100%);
}

.splash-logo {
  display: block;
  width: 72px;
  height: 72px;
  object-fit: contain;
}

.splash-name {
  font-size: 20px;
  font-weight: 700;
  color: var(--text);
}

.splash-spinner {
  width: 26px;
  height: 26px;
  border-radius: 50%;
  border: 3px solid var(--border);
  border-top-color: var(--accent);
  animation: splash-rotate 0.9s linear infinite;
  margin-top: 8px;
}

@keyframes splash-rotate {
  to {
    transform: rotate(360deg);
  }
}

.splash-status {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
}

.splash-text {
  font-size: 13px;
  color: var(--text-dim);
}

.splash-stage {
  font-size: 12.5px;
  color: var(--text-dim);
}
</style>
