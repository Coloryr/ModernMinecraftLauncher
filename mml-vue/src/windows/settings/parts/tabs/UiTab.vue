<script setup lang="ts">
// 设置窗口 · 界面标签（含窗口设置）
//
// 状态与保存逻辑在 composables/useSettingsUi；窗口外观那组属于 gui_config.client（useSettingsClient），
// 只是显示在这一页。这里只负责排版与分组（SettingsGroup）。
import { computed, onMounted } from "vue";
import { t } from "../../../../lib/i18n";
import {
  BASE_COLORS,
  bgMode,
  setBgMode,
  terrainBgLoading,
} from "../../../../lib/appearance";
import type { BgMode } from "../../../../lib/guiConfig";
import { detectOs } from "../../../../lib/titlebar";
import { fontStack } from "../../../../lib/fonts";
import BaseButton from "../../../../components/ui/BaseButton.vue";
import BaseModal from "../../../../components/ui/BaseModal.vue";
import BaseSwitch from "../../../../components/ui/BaseSwitch.vue";
import GlyphIcon from "../../../../components/ui/GlyphIcon.vue";
import NumberStepper from "../../../../components/ui/NumberStepper.vue";
import SegmentedTabs from "../../../../components/ui/SegmentedTabs.vue";
import SettingsGroup from "../SettingsGroup.vue";
import type { useSettingsUi } from "../../composables/useSettingsUi";
import type { useSettingsClient } from "../../composables/useSettingsClient";

const props = defineProps<{
  /** 界面标签的状态与保存方法，来自 useSettingsUi */
  settings: ReturnType<typeof useSettingsUi>;
  /** 窗口外观、自定义 CSS 与整页包的状态与保存方法，来自 useSettingsClient */
  look: ReturnType<typeof useSettingsClient>;
  /** 锁定时隐藏服主定制与外观分组 */
  locked?: boolean;
  /** 需要高亮脉冲的分组 id（搜索命中 / 刚恢复默认） */
  flashGroup?: string;
}>();

const {
  inTauri,
  locale,
  onLangChange,
  windowMode,
  onModeChange,
  side,
  onSideChange,
  startup,
  onStartupChange,
  view,
  onViewModeChange,
  themeValue,
  onThemeChange,
  fonts,
  fontsLoading,
  loadFonts,
  fontPick,
  setFontFamily,
  animations,
  setAnimations,
  accent,
  setAccent,
  customAccent,
  setCustomAccent,
  gradientMode,
  setGradientMode,
  ACCENTS,
  bgImage,
  setBgImage,
  bgCopyAsk,
  answerBgCopy,
  bgLoading,
  bgFileInput,
  bgSourceInput,
  loadBgSource,
  pickBgImage,
  onBgFile,
  bgSizeDraft,
  applyBgSize,
  bgNativeSize,
  bgOpacity,
  setBgOpacity,
  bgBlur,
  setBgBlur,
  bgBaseOpacity,
  setBgBaseOpacity,
  bgBaseColor,
  setBgBaseColor,
  bgFrosted,
  setBgFrosted,
} = props.settings;

/** 窗口材质（云母 / 亚克力）只有 Windows 提供；macOS / Linux 没有对应实现，整块藏掉 */
const supportsMaterial = detectOs() === "windows";

/** 当前窗口底色是不是自定义色：非空且不在三个预设里 */
const baseColorCustom = computed(
  () => !!bgBaseColor.value && !BASE_COLORS.some((c) => c.color === bgBaseColor.value),
);

/** 背景来源的三个选项：无 / 地形背景图 / 自定义背景图 */
const bgModeOptions = computed(() => [
  { value: "None", label: t("winSettings.bgModeNone") },
  { value: "Terrain", label: t("winSettings.bgModeTerrain") },
  { value: "Custom", label: t("winSettings.bgModeCustom") },
]);

/** 切换窗口背景来源：由 appearance 落盘并通知各窗口切换显示 */
function onBgModeChange(v: string) {
  setBgMode(v as BgMode);
}

/**
 * 点预设色块：选中即生效，点已选中的不重复写配置
 *
 * - `color`: 预设的 `#rrggbb`
 */
function pickBaseColor(color: string) {
  if (bgBaseColor.value !== color) setBgBaseColor(color);
}

// 窗口外观与自定义界面都属于 gui_config.client，由 useSettingsClient 持有
const {
  client,
  applyClient,
  applyWindowEffect,
  applyWindowOpacity,
  customUi,
  importingCustomPage,
  customPageState,
  refreshCustomUi,
  addCustomCss,
  setCustomCssEnabled,
  removeCustomCss,
  moveCustomCss,
  importCustomPage,
  selectCustomPage,
  removeCustomPage,
  openCustomUiDir,
} = props.look;

// 系统字体枚举是重活：进这个标签时才拉；整页包的导入状态也在这时重拉
onMounted(() => {
  void loadFonts();
  void refreshCustomUi();
});

/** 自定义 CSS 总开关即改即存，各窗口靠 client-config-change 重新挂样式 */
function toggleCustomCss(on: boolean) {
  client.value.customCssOn = on;
  void applyClient();
}

/** 完全自定义界面总开关同上；关掉后主窗口回内置界面，主题包保留 */
function toggleCustomPage(on: boolean) {
  client.value.customPageOn = on;
  void applyClient();
}

/** 某个主题包的文件数；状态里还没有这一条时按 0 显示 */
function pageFileCount(id: string): number {
  return customUi.value?.pages.find((page) => page.id === id)?.fileCount ?? 0;
}
</script>

<template>
  <SettingsGroup id="general" title-key="winSettings.secGeneral" :flash="flashGroup === 'general'">
    <!-- 语言 / 字体：两个下拉并排一行 -->
    <div class="general-row flex gap-3.5">
      <div class="general-col flex-1 min-w-0">
        <label class="field-label" for="set-language">{{ t("winSettings.language") }}</label>
        <select id="set-language" class="field-select lang-select" :value="locale"
          @change="onLangChange(($event.target as HTMLSelectElement).value)">
          <option value="zh_cn">{{ t("winSettings.langZhCn") }}</option>
          <option value="en_us">{{ t("winSettings.langEnUs") }}</option>
        </select>
      </div>
      <div class="general-col flex-1 min-w-0">
        <label class="field-label" for="set-font">{{ t("winSettings.font") }}</label>
        <div class="font-row flex items-center gap-2.5">
          <select id="set-font" v-model="fontPick" class="field-select font-select flex-1"
            @change="setFontFamily(fontPick)">
            <option value="">{{ t("winSettings.fontDefault") }}</option>
            <!-- 每个名字用它自己的字体渲染：挑字体时直接看字形，不用先选中再试 -->
            <option v-for="f in fonts" :key="f" :value="f" :style="{ fontFamily: fontStack(f) }">{{ f }}</option>
          </select>
        </div>
      </div>
    </div>
    <p v-if="fontsLoading" class="hint">{{ t("winSettings.fontLoading") }}</p>
  </SettingsGroup>

  <SettingsGroup v-if="!locked" id="theme" title-key="winSettings.secTheme" :flash="flashGroup === 'theme'">
    <!-- 主题：跟随系统 / 浅色 / 深色 -->
    <span class="field-label">{{ t("winSettings.theme") }}</span>
    <SegmentedTabs :model-value="themeValue" :options="[
      { value: 'System', label: t('winSettings.themeSystem') },
      { value: 'Light', label: t('winSettings.themeLight') },
      { value: 'Dark', label: t('winSettings.themeDark') },
    ]" @update:model-value="onThemeChange" />

    <!-- 强调色 -->
    <span class="field-label">{{ t("winSettings.accent") }}</span>
    <p class="field-desc">{{ t("winSettings.accentDesc") }}</p>
    <div class="accent-list flex flex-wrap gap-3">
      <button v-for="a in ACCENTS" :key="a.id"
        class="accent-swatch w-ctl h-ctl rounded-full border-2 border-border cursor-pointer flex items-center justify-center p-0"
        :class="{ active: accent === a.id }"
        :style="{ background: a.color }" :aria-label="t(`winSettings.accent.${a.id}`)"
        v-tip="t(`winSettings.accent.${a.id}`)" @click="setAccent(a.id)">
        <svg v-if="accent === a.id" viewBox="0 0 24 24" width="16" height="16" fill="none" :stroke="a.check"
          stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <path d="m5 13 4 4L19 7" />
        </svg>
      </button>

      <!-- 自定义：彩虹色块，点击弹出系统取色器 -->
      <label class="accent-swatch accent-custom w-ctl h-ctl rounded-full border-2 border-border cursor-pointer flex items-center justify-center p-0"
        :class="{ active: accent === 'custom' }"
        v-tip="t('winSettings.accent.custom')">
        <svg v-if="accent === 'custom'" viewBox="0 0 24 24" width="16" height="16" fill="none"
          class="accent-icon accent-check" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
          <path d="m5 13 4 4L19 7" />
        </svg>
        <input class="absolute inset-0 opacity-0 cursor-pointer" type="color" :value="customAccent"
          :aria-label="t('winSettings.accent.custom')"
          @input="setCustomAccent(($event.target as HTMLInputElement).value)" />
      </label>
    </div>

    <!-- 窗口底色：内容区垫在背景图上的那层底。颜色只有亮灰 / 暗灰 / 黑 / 白与自定义，
         亮灰 / 暗灰随主题自动切换；不透明度在同一块里调。未选任何背景来源时不渲染 -->
    <template v-if="bgMode !== 'None'">
      <span class="field-label">{{ t("winSettings.bgBaseColor") }}</span>
      <p class="field-desc">{{ t("winSettings.bgBaseColorHint") }}</p>
      <div class="accent-list flex flex-wrap gap-3">
        <button v-for="c in BASE_COLORS" :key="c.id"
          class="accent-swatch w-ctl h-ctl rounded-full border-2 border-border cursor-pointer flex items-center justify-center p-0"
          :class="{ active: bgBaseColor === c.color }"
          :style="{ background: c.color }"
          :aria-label="t(`winSettings.bgBaseColor.${c.id}`)"
          v-tip="t(`winSettings.bgBaseColor.${c.id}`)"
          @click="pickBaseColor(c.color)">
          <svg v-if="bgBaseColor === c.color" viewBox="0 0 24 24" width="16" height="16" fill="none"
            :stroke="c.check" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <path d="m5 13 4 4L19 7" />
          </svg>
        </button>

        <!-- 自定义：彩虹色块，点击弹出系统取色器 -->
        <label class="accent-swatch accent-custom w-ctl h-ctl rounded-full border-2 border-border cursor-pointer flex items-center justify-center p-0"
          :class="{ active: baseColorCustom }"
          v-tip="t('winSettings.bgBaseColor.custom')">
          <svg v-if="baseColorCustom" viewBox="0 0 24 24" width="16" height="16" fill="none"
            class="accent-icon accent-check" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <path d="m5 13 4 4L19 7" />
          </svg>
          <input class="absolute inset-0 opacity-0 cursor-pointer" type="color" :value="bgBaseColor"
            :aria-label="t('winSettings.bgBaseColor.custom')"
            @input="setBgBaseColor(($event.target as HTMLInputElement).value)" />
        </label>
      </div>
      <div class="range-row row-card is-plain flex items-center gap-3">
        <span class="range-label w-[72px] shrink-0 text-body text-dim"
          v-tip="t('winSettings.bgBaseOpacityHint')">{{ t("winSettings.bgBaseOpacity") }}</span>
        <input class="range" type="range" min="0" max="100" :value="bgBaseOpacity"
          :aria-label="t('winSettings.bgBaseOpacity')"
          @input="setBgBaseOpacity(Number(($event.target as HTMLInputElement).value))" />
        <span class="range-value w-[52px] shrink-0 text-right text-[12px] [font-variant-numeric:tabular-nums] text-dim">{{ bgBaseOpacity }}%</span>
      </div>
    </template>
  </SettingsGroup>

  <SettingsGroup v-if="!locked" id="bgImage" title-key="winSettings.bgImage" :flash="flashGroup === 'bgImage'">
    <p class="field-desc">{{ t("winSettings.bgImageDesc") }}</p>
    <span class="field-label">{{ t("winSettings.bgMode") }}</span>
    <SegmentedTabs :model-value="bgMode" :options="bgModeOptions" @update:model-value="onBgModeChange" />
    <p v-if="bgMode === 'Terrain'" class="field-desc">
      {{ terrainBgLoading ? t("winSettings.terrainBgPreparing") : t("winSettings.terrainBgDesc") }}
    </p>

    <!-- 自定义背景图：来源输入、选择 / 清除图片；选「无」或地形时保留已导入的图，切回来直接恢复 -->
    <template v-if="bgMode === 'Custom'">
      <div class="bg-buttons flex items-stretch gap-2.5">
        <!-- 图片地址：本地文件路径或网址 -->
        <input v-model="bgSourceInput" class="field-input bg-url-input flex-1 min-w-0"
          :placeholder="t('winSettings.bgUrlPlaceholder')" :aria-label="t('winSettings.bgImage')"
          spellcheck="false" autocomplete="off" @keydown.enter="loadBgSource" />
        <BaseButton size="sm" variant="accent" :disabled="bgLoading" @click="loadBgSource">
          {{ bgLoading ? t("winSettings.bgLoading") : t("winSettings.bgLoad") }}
        </BaseButton>
        <BaseButton v-if="bgImage" size="sm" variant="danger" :disabled="bgLoading" @click="setBgImage('')">
          {{ t("winSettings.bgClear") }}
        </BaseButton>
        <BaseButton size="sm" variant="accent" :disabled="bgLoading" @click="pickBgImage">{{ t("winSettings.bgPick") }}
        </BaseButton>
      </div>
      <input :ref="(el) => (bgFileInput = el as HTMLInputElement | null)" class="bg-file hidden" type="file"
        accept="image/*"
        @change="onBgFile" />
    </template>

    <template v-if="bgMode === 'Terrain' || (bgMode === 'Custom' && bgImage)">
      <div class="range-row row-card is-plain flex items-center gap-3">
        <span class="range-label w-[72px] shrink-0 text-body text-dim">{{ t("winSettings.bgOpacity") }}</span>
        <input class="range" type="range" min="5" max="100" :value="bgOpacity"
          :aria-label="t('winSettings.bgOpacity')"
          @input="setBgOpacity(Number(($event.target as HTMLInputElement).value))" />
        <span class="range-value w-[52px] shrink-0 text-right text-[12px] [font-variant-numeric:tabular-nums] text-dim">{{ bgOpacity }}%</span>
      </div>
      <div class="range-row row-card is-plain flex items-center gap-3">
        <span class="range-label w-[72px] shrink-0 text-body text-dim">{{ t("winSettings.bgBlur") }}</span>
        <input class="range" type="range" min="0" max="40" step="0.01" :value="bgBlur"
          :aria-label="t('winSettings.bgBlur')"
          @input="setBgBlur(Number(($event.target as HTMLInputElement).value))" />
        <span class="range-value w-[52px] shrink-0 text-right text-[12px] [font-variant-numeric:tabular-nums] text-dim">{{ bgBlur.toFixed(2) }}px</span>
      </div>
      <template v-if="bgMode === 'Custom' && bgImage">
        <!-- 原始大小：后端把图片分辨率缩放到原图的百分之多少；点「应用」才生效，
             且只改分辨率，不改变图在窗口里的显示大小 -->
        <div class="range-row row-card is-plain flex items-center gap-3">
          <span class="range-label w-[72px] shrink-0 text-body text-dim">{{ t("winSettings.bgNativeSize") }}</span>
          <input class="range" type="range" min="10" max="100" :value="bgSizeDraft"
            :aria-label="t('winSettings.bgNativeSize')"
            @input="bgSizeDraft = Number(($event.target as HTMLInputElement).value)" />
          <span class="range-value w-[52px] shrink-0 text-right text-[12px] [font-variant-numeric:tabular-nums] text-dim">{{ bgSizeDraft }}%</span>
          <!-- 行内文字按钮：标准按钮 32px 会把这一行撑高，三条滑杆的 4px 行距就乱了 -->
          <button type="button"
            class="range-apply shrink-0 h-5 px-0.5 border-0 bg-transparent text-accent text-body [font-family:inherit] cursor-pointer transition-[color] duration-[120ms]"
            :disabled="bgLoading || bgSizeDraft === bgNativeSize"
            @click="applyBgSize">{{ bgLoading ? t("winSettings.bgLoading") : t("winSettings.bgApply") }}</button>
        </div>
      </template>
    </template>
  </SettingsGroup>

  <SettingsGroup v-if="!locked" id="customUi" title-key="winSettings.secCustomUi"
    :flash="flashGroup === 'customUi'">
    <!-- 主题包在前：整页替换主窗口；启用开关放在标题行右侧 -->
    <div class="custom-ui-head">
      <h4 class="custom-ui-title">{{ t("winSettings.secCustomPage") }}</h4>
      <BaseSwitch :model-value="client.customPageOn" :aria-label="t('winSettings.customPageOn')"
        v-tip="t('winSettings.customPageOnDesc')" @update:model-value="toggleCustomPage" />
    </div>
    <p class="field-desc">{{ t("winSettings.customPageDesc") }}</p>

    <!-- 主题包可以装多份，但同一时间只选中一份；选中即启用 -->
    <ul v-if="client.customPages.length" class="custom-page-list mt-2 p-0 list-none flex flex-col gap-1.5">
      <li v-for="item in client.customPages" :key="item.id" class="custom-page-item flex items-center gap-2.5">
        <label class="custom-page-pick flex flex-1 min-w-0 items-center gap-2.5 cursor-pointer">
          <input type="radio" name="mml-custom-page" :checked="client.customPageId === item.id"
            @change="selectCustomPage(item.id)" />
          <span class="custom-page-name flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap text-body"
            :title="item.name">{{ item.name }}</span>
          <span class="custom-page-count text-meta text-dim">
            {{ t("winSettings.customPageFileCount", { count: pageFileCount(item.id) }) }}
          </span>
        </label>
        <BaseButton size="sm" variant="danger" @click="removeCustomPage(item.id)">
          {{ t("winSettings.customPageRemove") }}
        </BaseButton>
      </li>
    </ul>
    <p v-else class="field-desc">{{ t("winSettings.customPageEmpty") }}</p>

    <div class="custom-ui-actions flex items-center gap-2 mt-2.5 flex-wrap">
      <BaseButton size="sm" variant="accent" :disabled="importingCustomPage" @click="importCustomPage">
        {{ importingCustomPage ? t("winSettings.customUiImporting") : t("winSettings.customPageImport") }}
      </BaseButton>
      <BaseButton size="sm" @click="openCustomUiDir">{{ t("winSettings.customUiOpenDir") }}</BaseButton>
      <span class="custom-ui-state text-meta text-dim">{{ customPageState }}</span>
    </div>

    <div class="custom-ui-sep" />

    <!-- 样式包在后：只作用于内置界面，同样把启用开关放到标题行 -->
    <div class="custom-ui-head">
      <h4 class="custom-ui-title">{{ t("winSettings.secCustomCss") }}</h4>
      <BaseSwitch :model-value="client.customCssOn" :aria-label="t('winSettings.customCssOn')"
        v-tip="t('winSettings.customCssOnDesc')" @update:model-value="toggleCustomCss" />
    </div>
    <p class="field-desc">{{ t("winSettings.customCssDesc") }}</p>

    <!-- 已安装的样式：一行一条，开关 / 文件名 / 上移下移 / 删除；列表顺序即注入顺序 -->
    <ul v-if="client.customCss.length" class="custom-css-list mt-2 p-0 list-none flex flex-col gap-1.5">
      <li v-for="(item, index) in client.customCss" :key="item.id" class="custom-css-item flex items-center gap-2.5">
        <BaseSwitch :model-value="item.enabled" :aria-label="item.name"
          @update:model-value="(v) => setCustomCssEnabled(item.id, v)" />
        <span class="custom-css-name flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap text-body" :title="item.name">{{ item.name }}</span>
        <!-- 上移 / 下移：排在第一个 / 最后一个时对应的按钮禁用 -->
        <button class="ui-btn-icon" :disabled="index === 0" v-tip="t('winSettings.customCssMoveUp')"
          :aria-label="t('winSettings.customCssMoveUp')" @click="moveCustomCss(item.id, -1)">
          <GlyphIcon name="arrow-up" :size="14" />
        </button>
        <button class="ui-btn-icon" :disabled="index === client.customCss.length - 1"
          v-tip="t('winSettings.customCssMoveDown')" :aria-label="t('winSettings.customCssMoveDown')"
          @click="moveCustomCss(item.id, 1)">
          <GlyphIcon name="arrow-down" :size="14" />
        </button>
        <BaseButton size="sm" variant="danger" @click="removeCustomCss(item.id)">
          {{ t("winSettings.customCssRemove") }}
        </BaseButton>
      </li>
    </ul>
    <p v-else class="field-desc">{{ t("winSettings.customCssEmpty") }}</p>

    <div class="custom-ui-actions flex items-center gap-2 mt-2.5 flex-wrap">
      <BaseButton size="sm" variant="accent" @click="addCustomCss">
        {{ t("winSettings.customCssImport") }}
      </BaseButton>
      <BaseButton size="sm" @click="openCustomUiDir">{{ t("winSettings.customUiOpenDir") }}</BaseButton>
    </div>
  </SettingsGroup>

  <SettingsGroup id="window" title-key="winSettings.secWindow" :flash="flashGroup === 'window'">
    <!-- 窗口模式：与主窗口启动页同一套两态分段选择 -->
    <span class="field-label">{{ t("winSettings.windowMode") }}</span>
    <SegmentedTabs :model-value="windowMode" :options="[
      { value: 'Single', label: t('winSettings.single') },
      { value: 'Multi', label: t('winSettings.multi') },
    ]" @update:model-value="onModeChange" />
    <p v-if="inTauri" class="hint">{{ t("winSettings.windowModeRestart") }}</p>

    <!-- 材质下拉与窗口不透明度并排一行；材质由系统在窗口背后合成（Rust 侧 windows/effects.rs），
         落 gui_config.client.windowEffect -->
    <div v-if="!locked" class="look-row">
      <div v-if="supportsMaterial" class="look-item">
        <span class="look-label">{{ t("winSettings.windowEffect") }}</span>
        <select v-model="client.windowEffect" class="field-select look-select"
          :aria-label="t('winSettings.windowEffect')" @change="applyWindowEffect">
          <option value="none">{{ t("winSettings.windowEffectNone") }}</option>
          <option value="mica">{{ t("winSettings.windowEffectMica") }}</option>
          <option value="acrylic">{{ t("winSettings.windowEffectAcrylic") }}</option>
        </select>
      </div>
      <div class="look-item">
        <span class="look-label">{{ t("winSettings.windowOpacity") }}</span>
        <NumberStepper v-model="client.windowOpacity" :min="0" :max="100" :step="5"
          @update:model-value="applyWindowOpacity" />
      </div>
    </div>
    <!-- 窗口透明在建窗时定，切换材质要重开窗口才看得到 -->
    <p v-if="!locked && supportsMaterial" class="field-desc">{{ t("winSettings.windowEffectRestart") }}</p>

    <!-- 透明高斯模糊：叠在背景图上的表面改用背景模糊。
         开关始终可点：没设背景图时只是没有可糊的表面，状态先记着，设上背景图立刻生效 -->
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.bgFrosted") }}</span>
        <span class="switch-state">{{ t("winSettings.bgFrostedDesc") }}</span>
      </div>
      <BaseSwitch :model-value="bgFrosted" @update:model-value="setBgFrosted" />
    </div>

    <!-- 界面动画开关 -->
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.animations") }}</span>
        <span class="switch-state">{{ t("winSettings.animationsDesc") }}</span>
      </div>
      <BaseSwitch :model-value="animations" @update:model-value="setAnimations" />
    </div>

    <!-- 渐变色模式：关掉后强调色与实例图标改用纯色 -->
    <div class="switch-row">
      <div class="switch-text">
        <span class="switch-label">{{ t("winSettings.gradient") }}</span>
        <span class="switch-state">{{ t("winSettings.gradientDesc") }}</span>
      </div>
      <BaseSwitch :model-value="gradientMode" @update:model-value="setGradientMode" />
    </div>
  </SettingsGroup>

  <SettingsGroup id="mainWindow" title-key="winSettings.secMainWindow" :flash="flashGroup === 'mainWindow'">
    <!-- 启动页：启动器启动后主窗口先落到哪一屏 -->
    <span class="field-label">{{ t("winSettings.startupPage") }}</span>
    <SegmentedTabs :model-value="startup" :options="[
      { value: 'Home', label: t('winSettings.startupHome') },
      { value: 'List', label: t('winSettings.startupList') },
    ]" @update:model-value="onStartupChange" />

    <!-- 实例列表显示模式 + 侧栏：并排一行。列表模式没有侧栏，那一列整块不显示 -->
    <div class="pair-row">
      <div class="pair-item">
        <span class="field-label">{{ t("winSettings.viewMode") }}</span>
        <SegmentedTabs :model-value="view" :options="[
          { value: 'group', label: t('mode.group') },
          { value: 'list', label: t('mode.list') },
        ]" @update:model-value="onViewModeChange" />
      </div>
      <div v-if="view === 'group'" class="pair-item">
        <span class="field-label">{{ t("winSettings.sidebar") }}</span>
        <SegmentedTabs :model-value="side" :options="[
          { value: 'Left', label: t('winSettings.sidebarLeft') },
          { value: 'Right', label: t('winSettings.sidebarRight') },
        ]" @update:model-value="onSideChange" />
      </div>
    </div>
  </SettingsGroup>

  <!-- 选完本地图问一句：复制进启动器目录后来源改成相对路径，原图删掉、整个目录搬走都不影响 -->
  <BaseModal v-if="bgCopyAsk" :title="t('winSettings.bgCopyAskTitle')" @close="answerBgCopy(false)">
    <p class="modal-text">{{ t("winSettings.bgCopyAskText") }}</p>
    <div class="modal-actions">
      <BaseButton @click="answerBgCopy(false)">{{ t("winSettings.bgCopyAskNo") }}</BaseButton>
      <BaseButton variant="primary" :disabled="bgLoading" @click="answerBgCopy(true)">
        {{ t("winSettings.bgCopyAskYes") }}
      </BaseButton>
    </div>
  </BaseModal>
</template>

<style scoped>
/* 排版都在模板的工具类上，这里只留状态与两处非 token 的装饰 */

.range-apply:hover:not(:disabled) {
  text-decoration: underline;
}

.range-apply:disabled {
  color: var(--text-dim);
  cursor: default;
  opacity: 0.6;
}

/* 自定义强调色色块上的对勾：描边取深色块上的白 */
.accent-icon {
  stroke: var(--on-accent);
}

/* 合并后的自定义界面分组：两小节之间用一条细线分开 */
/* 小节标题 + 右侧启用开关同一行 */
.custom-ui-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 6px;
}

.custom-ui-title {
  margin: 0;
  font-size: 13px;
  font-weight: 600;
}

/* 显示模式与侧栏并排：两列等宽，列内是"标签 / 控件 / 说明" */
.pair-row {
  display: flex;
  align-items: flex-start;
  gap: 24px;
  flex-wrap: wrap;
}

.pair-item {
  flex: 1 1 200px;
  min-width: 0;
}

.pair-item>.field-label {
  margin: 0;
}

.pair-item>.field-label+* {
  margin-top: 8px;
}

/* 窗口透明度与窗口毛玻璃并排一行 */
.look-row {
  display: flex;
  align-items: center;
  gap: 24px;
  flex-wrap: wrap;
}

.look-item {
  display: flex;
  align-items: center;
  gap: 8px;
}

.look-label {
  font-size: 12.5px;
  color: var(--text-dim);
  white-space: nowrap;
}

/* 并排时下拉按内容定宽，别把整行撑满（.field-select 默认 width: 100%）；
   最小宽度要放得下最长那项「亚克力（Windows 10 1809+）」，否则切换材质时整行会跟着跳 */
.look-select {
  width: auto;
  min-width: 220px;
}

.custom-ui-sep {
  margin: 16px 0;
  border-top: 1px solid var(--border);
}

.custom-page-pick input[type="radio"] {
  accent-color: var(--accent);
}
</style>
