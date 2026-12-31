<script setup lang="ts">
// 设置窗口 · 皮肤与头像标签
//
// 结构与其它标签一致：分组标题（强调色竖条 + 分隔线）→ 内容。
// 两件互不相干的事才分组：显示模式（头像 / 皮肤 / 披风三份配置）与样例预览。
import { ref, watch } from "vue";
import { t } from "../../../../lib/i18n";
import NumberStepper from "../../../../components/ui/NumberStepper.vue";
import SegmentedTabs from "../../../../components/ui/SegmentedTabs.vue";
import SettingsGroup from "../SettingsGroup.vue";
import type { useSettingsSkin } from "../../composables/useSettingsSkin";

const props = defineProps<{
  /** 皮肤与头像标签的状态与选项，来自 useSettingsSkin */
  settings: ReturnType<typeof useSettingsSkin>;
  /** 需要高亮脉冲的分组 id（搜索命中） */
  flashGroup?: string;
}>();

const {
  imageBase,
  headPreviewUrl,
  skinPreviewUrl,
  capePreviewUrl,
  headType,
  headX,
  headY,
  setHeadConfig,
  headTypeOptions,
  onHeadTypeChange,
  skinDisplay,
  skinPitch,
  skinYaw,
  setSkinConfig,
  skinDisplayOptions,
  onSkinDisplayChange,
  skinAngleAdjustable,
  capeDisplay,
  capePitch,
  capeYaw,
  setCapeConfig,
  capeDisplayOptions,
  onCapeDisplayChange,
  capeAngleAdjustable,
  offsetAdjustable,
} = props.settings;

/** 当前样例披风是否已经加载成功；下载完成前显示加载动画，切换模式或角度后重新等待 */
const capeLoaded = ref(false);
watch(capePreviewUrl, () => {
  capeLoaded.value = false;
});
</script>

<template>
  <SettingsGroup id="skin" title-key="winSettings.secSkinDisplay" :flash="flashGroup === 'skin'">
    <!-- 头像 / 皮肤 / 披风三份显示模式合在一组：标签 → 分段控件 →（可选）角度 -->
    <span class="field-label">{{ t("winSettings.headDisplay") }}</span>
    <SegmentedTabs :model-value="headType" :options="headTypeOptions" @update:model-value="onHeadTypeChange" />
    <div v-if="offsetAdjustable" class="grid-2">
      <div data-setting="headRotX">
        <span class="field-label">{{ t("winSettings.rotX") }}</span>
        <NumberStepper v-model="headX" :min="-90" :max="90"
          @update:model-value="(v) => setHeadConfig(headType, v, headY)" />
      </div>
      <div data-setting="headRotY">
        <span class="field-label">{{ t("winSettings.rotY") }}</span>
        <NumberStepper v-model="headY" :min="-180" :max="180"
          @update:model-value="(v) => setHeadConfig(headType, headX, v)" />
      </div>
    </div>

    <span class="field-label">{{ t("winSettings.skinDisplay") }}</span>
    <SegmentedTabs :model-value="skinDisplay" :options="skinDisplayOptions" @update:model-value="onSkinDisplayChange" />
    <div v-if="skinAngleAdjustable" class="grid-2">
      <div data-setting="skinRotX">
        <span class="field-label">{{ t("winSettings.rotX") }}</span>
        <NumberStepper v-model="skinPitch" :min="-90" :max="90"
          @update:model-value="(v) => setSkinConfig(skinDisplay, v, skinYaw)" />
      </div>
      <div data-setting="skinRotY">
        <span class="field-label">{{ t("winSettings.rotY") }}</span>
        <NumberStepper v-model="skinYaw" :min="-180" :max="180"
          @update:model-value="(v) => setSkinConfig(skinDisplay, skinPitch, v)" />
      </div>
    </div>

    <span class="field-label">{{ t("winSettings.capeDisplay") }}</span>
    <SegmentedTabs :model-value="capeDisplay" :options="capeDisplayOptions" @update:model-value="onCapeDisplayChange" />
    <div v-if="capeAngleAdjustable" class="grid-2">
      <div data-setting="capeRotX">
        <span class="field-label">{{ t("winSettings.rotX") }}</span>
        <NumberStepper v-model="capePitch" :min="-90" :max="90"
          @update:model-value="(v) => setCapeConfig(capeDisplay, v, capeYaw)" />
      </div>
      <div data-setting="capeRotY">
        <span class="field-label">{{ t("winSettings.rotY") }}</span>
        <NumberStepper v-model="capeYaw" :min="-180" :max="180"
          @update:model-value="(v) => setCapeConfig(capeDisplay, capePitch, v)" />
      </div>
    </div>
  </SettingsGroup>

  <SettingsGroup id="preview" title-key="winSettings.secPreview">
    <!-- 样例预览：内置纤细皮肤按当前头像 / 皮肤配置实时渲染，配置变化经 URL 版本号重取 -->
    <div class="sample-row flex items-stretch gap-3 flex-wrap">
      <div class="sample-box flex flex-col items-center justify-center gap-3 px-3.5 py-2.5 bg-side border border-border rounded-card">
        <img v-if="imageBase" class="sample-img h-[130px] w-auto [image-rendering:revert]" :src="headPreviewUrl" alt="" />
        <span class="sample-label text-meta text-dim">{{ t("winSettings.headSample") }}</span>
      </div>
      <div class="sample-box flex flex-col items-center justify-center gap-3 px-3.5 py-2.5 bg-side border border-border rounded-card">
        <img v-if="imageBase" class="sample-img h-[220px] w-auto [image-rendering:revert]" :src="skinPreviewUrl" alt="" />
        <span class="sample-label text-meta text-dim">{{ t("winSettings.skinSample") }}</span>
      </div>
      <div class="sample-box flex flex-col items-center justify-center gap-3 px-3.5 py-2.5 bg-side border border-border rounded-card"
        :aria-busy="!capeLoaded">
        <div v-if="!capeLoaded" class="flex h-[200px] w-[200px] items-center justify-center">
          <span class="loading-spin"></span>
        </div>
        <img v-if="imageBase" v-show="capeLoaded" class="sample-img h-[200px] w-auto [image-rendering:revert]"
          :src="capePreviewUrl" alt="" @load="capeLoaded = true" @error="capeLoaded = false" />
        <span class="sample-label text-meta text-dim">{{ t("winSettings.capeSample") }}</span>
      </div>
    </div>
  </SettingsGroup>
</template>
