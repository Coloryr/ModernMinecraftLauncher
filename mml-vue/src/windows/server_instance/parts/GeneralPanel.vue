<script setup lang="ts">
import { inject } from "vue";
import BaseButton from "../../../components/ui/BaseButton.vue";
import BaseSwitch from "../../../components/ui/BaseSwitch.vue";
import GlyphIcon from "../../../components/ui/GlyphIcon.vue";
import NumberStepper from "../../../components/ui/NumberStepper.vue";
import { t } from "../../../lib/i18n";
import { useRowKeys } from "../../../composables/useRowKeys";
import { ServerInstanceKey } from "../context";
const ctx = inject(ServerInstanceKey);
if (!ctx) throw new Error("server instance context missing");
const {
  busy, name, version, text, url, folder, pickFolder,
  sources, mirrors, chunkOn, chunkThreshold, chunkSize,
} = ctx;

/** 清单源与镜像都是可编辑列表，行 key 不能用索引，见 useRowKeys */
const { keys: sourceKeys, sync: syncSourceKeys, drop: dropSourceKey } = useRowKeys(sources);
const { keys: mirrorKeys, sync: syncMirrorKeys, drop: dropMirrorKey } = useRowKeys(mirrors);

/** 追加一条空白清单源 */
function addSource() {
  sources.value.push("");
  syncSourceKeys();
}

/** 删除第 i 条清单源 */
function removeSource(index: number) {
  sources.value.splice(index, 1);
  dropSourceKey(index);
}

/** 追加一条空白镜像 */
function addMirror() {
  mirrors.value.push({ from: "", to: "" });
  syncMirrorKeys();
}

/** 删除第 i 条镜像 */
function removeMirror(index: number) {
  mirrors.value.splice(index, 1);
  dropMirrorKey(index);
}

</script>

<template>
  <!-- 分组与节奏照设置窗口的设置分组排：标题条 + 16px 块距，标签贴住自己的控件 -->
  <section class="si-section flex flex-col">
    <section class="page-group">
      <h3 class="page-group-title">{{ t("serverInstance.secInfo") }}</h3>
      <div class="field-row-2">
        <div class="si-field">
          <label class="field-label" for="si-name">{{ t("serverInstance.name") }}</label>
          <input id="si-name" v-model="name" class="field-input" :disabled="busy" spellcheck="false" />
        </div>
        <div class="si-field">
          <label class="field-label" for="si-version">{{ t("serverInstance.version") }}</label>
          <input id="si-version" v-model="version" class="field-input" :disabled="busy" spellcheck="false" />
        </div>
      </div>
      <div class="si-field">
        <label class="field-label" for="si-text">{{ t("serverInstance.desc") }}</label>
        <input id="si-text" v-model="text" class="field-input" :disabled="busy" spellcheck="false"
          :placeholder="t('serverInstance.descPlaceholder')" />
      </div>
    </section>

    <!-- 发布地址：第一行是发布地址，下面逐行追加清单源；镜像与切片同属发布侧配置 -->
    <section class="page-group">
      <h3 class="page-group-title">{{ t("serverInstance.secPublish") }}</h3>
      <div class="si-field">
        <label class="field-label" for="si-url">{{ t("serverInstance.url") }}</label>
        <div class="si-address-list">
          <div class="si-row">
            <input id="si-url" v-model="url" class="field-input" :disabled="busy" spellcheck="false"
              :placeholder="t('serverInstance.urlPlaceholder')" />
          </div>
          <!-- 清单源是备用清单地址，与上面的发布地址分开标，免得两行混成一个字段 -->
          <span class="field-label">{{ t("serverInstance.sources") }}</span>
          <div v-for="(_, index) in sources" :key="sourceKeys[index]" class="si-row">
            <input v-model="sources[index]" class="field-input" spellcheck="false"
              :placeholder="t('serverInstance.sourcePlaceholder')" :disabled="busy" />
            <button class="si-remove" :disabled="busy" v-tip="t('serverInstance.remove')"
              :aria-label="t('serverInstance.remove')" @click="removeSource(index)">
              <GlyphIcon name="close" :size="14" />
            </button>
          </div>
        </div>
        <BaseButton size="sm" :disabled="busy" @click="addSource">
          {{ t("serverInstance.addSource") }}
        </BaseButton>
      </div>

      <div class="si-field">
        <span class="field-label">{{ t("serverInstance.secMirrors") }}</span>
        <p class="field-hint">{{ t("serverInstance.secMirrorsHint") }}</p>
        <div v-for="(_, index) in mirrors" :key="mirrorKeys[index]" class="si-row si-mirror-row">
          <input v-model="mirrors[index].from" class="field-input" spellcheck="false"
            :placeholder="t('serverInstance.mirrorFrom')" :disabled="busy" />
          <input v-model="mirrors[index].to" class="field-input" spellcheck="false"
            :placeholder="t('serverInstance.mirrorTo')" :disabled="busy" />
          <button class="si-remove" :disabled="busy" v-tip="t('serverInstance.remove')"
            :aria-label="t('serverInstance.remove')" @click="removeMirror(index)">
            <GlyphIcon name="close" :size="14" />
          </button>
        </div>
        <BaseButton size="sm" :disabled="busy" @click="addMirror">
          {{ t("serverInstance.addMirror") }}
        </BaseButton>
      </div>

      <div class="si-field">
        <div class="si-row">
          <span class="field-label">{{ t("serverInstance.secChunks") }}</span>
          <BaseSwitch v-model="chunkOn" :disabled="busy" />
          <span class="si-meta-label">{{ t("serverInstance.chunkEnable") }}</span>
        </div>
        <template v-if="chunkOn">
          <div class="si-row">
            <span class="field-label">{{ t("serverInstance.chunkThreshold") }}</span>
            <NumberStepper v-model="chunkThreshold" :min="1" :max="4096" :disabled="busy" />
            <span class="field-label">{{ t("serverInstance.chunkSize") }}</span>
            <NumberStepper v-model="chunkSize" :min="1" :max="8" :disabled="busy" />
          </div>
          <p class="field-hint">{{ t("serverInstance.chunkThresholdHint") }}</p>
        </template>
      </div>
    </section>

    <section class="page-group">
      <h3 class="page-group-title">{{ t("serverInstance.secFolder") }}</h3>
      <div class="si-field">
        <label class="field-label" for="si-folder">{{ t("serverInstance.folder") }}</label>
        <div class="path-row">
          <input id="si-folder" v-model="folder" class="field-input" :disabled="busy" spellcheck="false"
            :placeholder="t('serverInstance.folderPlaceholder')" />
          <BaseButton :disabled="busy" @click="pickFolder">{{ t("serverInstance.pick") }}</BaseButton>
        </div>
        <p class="field-hint">{{ t("serverInstance.folderHint") }}</p>
      </div>
    </section>

  </section>
</template>
