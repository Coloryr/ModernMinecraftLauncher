<script setup lang="ts">
import { computed, provide, ref, watch } from "vue";
import WindowFrame from "../../components/ui/WindowFrame.vue";
import BaseButton from "../../components/ui/BaseButton.vue";
import GlyphIcon from "../../components/ui/GlyphIcon.vue";
import InstanceSelect from "../../components/InstanceSelect.vue";
import TabRail from "../../components/ui/TabRail.vue";
import { t } from "../../lib/i18n";
import GeneralPanel from "./parts/GeneralPanel.vue";
import BasePanel from "./parts/BasePanel.vue";
import ModsPanel from "./parts/ModsPanel.vue";
import PacksPanel from "./parts/PacksPanel.vue";
import ConfigsPanel from "./parts/ConfigsPanel.vue";
import OncePanel from "./parts/OncePanel.vue";
import StartPanel from "./parts/StartPanel.vue";
import { useServerInstance } from "./useServerInstance";
import { useStaggerEnter } from "../../composables/useStaggerEnter";
import { ServerInstanceKey } from "./context";

/** 关闭窗口 */
const emit = defineEmits<{ (e: "close"): void }>();

const instance = useServerInstance();
provide(ServerInstanceKey, instance);

const { instances, currentUuid, busy, loading, section, sections, pickInstance, openGuide } = instance;

/** 当前页右上角摘要：已选数量与增减统计
 *
 * 只有模组 / 资源包两页有；其他页返回 null，摘要区不占位。没生成过且没有快照时只显示数量。
 */
const pageMeta = computed(() => {
  if (section.value !== "mods" && section.value !== "packs") return null;
  const isMods = section.value === "mods";
  const changes = isMods ? instance.modChanges.value : instance.packChanges.value;
  const count = isMods
    ? `${instance.pickedMods.value.size} / ${instance.mods.value.length}`
    : `${instance.pickedPacks.value.size} / ${instance.packs.value.length}`;
  if (!changes) return { count, changes: [] };
  const added = isMods ? instance.addedMods.value.size : instance.addedPacks.value.size;
  const removed = isMods ? instance.removedMods.value.size : instance.removedPacks.value.size;
  const modified = isMods ? instance.modifiedMods.value.size : instance.modifiedPacks.value.size;
  return {
    count,
    changes: [
      { key: "add", sign: "+", count: added, title: changes.added.join("\n") },
      { key: "del", sign: "-", count: removed, title: changes.removed.join("\n") },
      { key: "mod", sign: "·", count: modified, title: changes.modified.join("\n") },
    ],
  };
});

/** 左侧分页条目：文案由本窗口翻译好再交给标签栏 */
const railItems = computed(() =>
  sections.value.map((item) => ({
    id: item.id,
    icon: item.icon,
    label: t(item.labelKey),
    desc: t(`serverInstance.tabDesc.${item.id}`),
    // 生成中不让切走：进度与结果都落在这一页
    disabled: busy.value && item.id === "start",
  })),
);

/** 整屏高的分页：表 / 列表自己滚，页面本身不滚，大标题因此固定在顶部 */
const STRETCH_SECTIONS = new Set(["base", "mods", "packs", "configs", "once"]);
const stretchPage = computed(() => STRETCH_SECTIONS.has(section.value));

/** 内容区滚动容器：换页回到顶部，否则从长页切到整屏高的表格页会停在半截 */
const contentEl = ref<HTMLElement | null>(null);
watch(section, () => {
  if (contentEl.value) contentEl.value.scrollTop = 0;
});

/** 右侧分页：标题只渐变、不位移；面板里的字段按顺序落下 */
const { enter: enterPage, leave: leavePage } = useStaggerEnter(".si-section > *", {
  fade: ".page-head",
});
</script>
<template>
  <WindowFrame enter=":scope > *" glass-head :title="t('winTitle.serverInstance')" body-fill body-flush @close="emit('close')">
    <!-- 实例放标题栏：换实例不用回到总体设定 -->
    <template #head-right>
      <div class="si-head-actions">
        <BaseButton variant="ghost" size="sm" class="icon-btn-head" :disabled="loading"
          v-tip="t('serverInstance.guide')" :aria-label="t('serverInstance.guide')" @click="openGuide">
          <GlyphIcon name="document" :size="15" />
        </BaseButton>
        <InstanceSelect class="head-select" :instances="instances" :model-value="currentUuid"
          :placeholder="t('winExport.instance')" :disabled="busy || loading" :menu-min-width="260"
          @update:model-value="pickInstance" />
      </div>
    </template>

    <div class="si-layout flex min-h-0 flex-1">
      <!-- 左侧分页：与设置窗口、联机大厅共用同一个标签栏 -->
      <TabRail v-model="section" :items="railItems" />

      <div class="si-content relative flex min-h-0 min-w-0 flex-1 flex-col" :inert="loading">
        <div ref="contentEl" class="si-scroll min-h-0 flex-1">
          <Transition :css="false" mode="out-in" @enter="enterPage" @leave="leavePage">
            <div v-if="!instances.length" key="__empty" class="page-scope si-page flex flex-col">
              <header class="page-head si-page-head mb-2.5">
                <div class="si-page-head-text">
                  <h2 class="page-title">{{ t(`serverInstance.tab.${section}`) }}</h2>
                  <p class="page-sub">{{ t(`serverInstance.tabDesc.${section}`) }}</p>
                </div>
                <!-- 页面头右侧摘要区：模组 / 资源包页给已选数量与增减统计 -->
                <div v-if="pageMeta" class="si-page-meta">
                  <span class="si-page-count">{{ pageMeta.count }}</span>
                  <span v-if="pageMeta.changes.length" class="si-head-changes">
                    <span v-for="item in pageMeta.changes" :key="item.key" class="si-change" :class="item.key"
                      :title="item.title">{{ item.sign }}{{ item.count }}</span>
                  </span>
                </div>
              </header>
              <p class="empty-tip">{{ t("serverInstance.noInstance") }}</p>
            </div>
            <div v-else :key="section" class="page-scope si-page flex flex-col"
              :class="{ stretch: stretchPage }">
              <header class="page-head si-page-head mb-2.5">
                <div class="si-page-head-text">
                  <h2 class="page-title">{{ t(`serverInstance.tab.${section}`) }}</h2>
                  <p class="page-sub">{{ t(`serverInstance.tabDesc.${section}`) }}</p>
                </div>
                <div v-if="pageMeta" class="si-page-meta">
                  <span class="si-page-count">{{ pageMeta.count }}</span>
                  <span v-if="pageMeta.changes.length" class="si-head-changes">
                    <span v-for="item in pageMeta.changes" :key="item.key" class="si-change" :class="item.key"
                      :title="item.title">{{ item.sign }}{{ item.count }}</span>
                  </span>
                </div>
              </header>
              <GeneralPanel v-if="section === 'general'" />
              <BasePanel v-else-if="section === 'base'" />
              <ModsPanel v-else-if="section === 'mods'" />
              <PacksPanel v-else-if="section === 'packs'" />
              <ConfigsPanel v-else-if="section === 'configs'" />
              <OncePanel v-else-if="section === 'once'" />
              <StartPanel v-else />
            </div>
          </Transition>
        </div>

        <div v-if="loading" class="si-loading">
          <span class="si-spinner" />
          <span>{{ t("serverInstance.loading") }}</span>
        </div>
      </div>
    </div>
  </WindowFrame>
</template>
<style src="./server-instance.css"></style>

<style scoped>
/* 实例下拉比标题栏标准的 170–280 宽一档：实例名长，要留够显示宽度 */
.head-select {
  min-width: 200px;
  max-width: 300px;
}

.si-head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
</style>
