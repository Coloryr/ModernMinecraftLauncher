<script setup lang="ts">
// 实例启动参数面板：
//   启动参数：窗口大小可选跟随全局 / 分辨率预设 / 全屏 / 自定义，内存走最小 / 最大预设下拉，
//            数值框可改，改出下拉里没有的值会自动落到「自定义」；
//            选「使用全局设定」时数值框禁用，显示的是全局那份生效值；内存行带本机总量与可用量；
//            Java 选「自定义」时显示路径 + 选择文件
//   扩展参数：GC / 自定义主类 / 附加 JVM 参数 / 附加游戏参数 / 附加 classpath / 附加环境变量
import { computed, ref, watch } from "vue";
import { t } from "../lib/i18n";
import { COMMON_MEMORY, COMMON_MIN_MEMORY, COMMON_RESOLUTIONS } from "../lib/resolutions";
import { commands } from "../lib/bindings";
import type { InstanceArgsDto, JavaInfoDto } from "../lib/bindings";
import BaseButton from "./ui/BaseButton.vue";
import BaseSwitch from "./ui/BaseSwitch.vue";
import GlyphIcon from "./ui/GlyphIcon.vue";
import MemoryHint from "./MemoryHint.vue";
import NumberStepper from "./ui/NumberStepper.vue";
import CollapsePanel from "./ui/CollapsePanel.vue";
import { memoryLabel } from "../lib/format";
import { useLineKeys } from "../composables/useLineKeys";
import { useRowFocus } from "../composables/useRowFocus";

const props = defineProps<{
  /** 当前实例的启动参数 */
  args: InstanceArgsDto;
  /** 可选的 Java 列表 */
  javas: JavaInfoDto[];
  /** 实例锁定生效：只留内存 / 窗口大小 / Java，扩展参数整块隐藏 */
  locked?: boolean;
}>();

const emit = defineEmits<{
  /** 回传改动后的整份启动参数 */
  (e: "update:args", v: InstanceArgsDto): void;
}>();

const advancedOpen = ref(false);

// 预设下拉与手输是同一件事的两种口径：**下拉**的手输态由「用户刚选过自定义」或「当前值不在预设里」
// 决定。选了自定义但值恰好等于某档预设时（如从 1920×1080 起手微调），必须靠前者才停得住
const resManual = ref(false);
const memManual = ref(false);
const minMemManual = ref(false);

/** 窗口大小下拉的当前项：跟随全局 / 全屏 / 预设的 `宽x高` / `custom`，四者互斥 */
const resPick = computed(() => {
  if (props.args.windowInherit) return "global";
  if (props.args.fullscreen) return "fullscreen";
  const hit = COMMON_RESOLUTIONS.find((r) => r.w === props.args.width && r.h === props.args.height);
  return !resManual.value && hit ? `${hit.w}x${hit.h}` : "custom";
});

/** 是否展开宽 / 高手输：非全屏一直可改（照着预设微调就不必先点一次「自定义」），全屏时尺寸无效 */
const resInputs = computed(() => !props.args.fullscreen);

/** 最大内存下拉的当前项：跟随全局 / 预设的 MB 字符串 / 手输 */
const memPick = computed(() => {
  if (props.args.memoryInherit) return "global";
  return !memManual.value && COMMON_MEMORY.includes(props.args.memory) ? String(props.args.memory) : "custom";
});

/** 最小内存下拉的当前项：口径与最大内存相同，预设表多出 256 / 512 两档 */
const minMemPick = computed(() => {
  if (props.args.memoryInherit) return "global";
  return !minMemManual.value && COMMON_MIN_MEMORY.includes(props.args.minMemory)
    ? String(props.args.minMemory)
    : "custom";
});

/** 当前选的 Java 不在候选列表里（被删了 / 还没扫到）：下拉要补一条同名的，否则显示成空白 */
const missingJava = computed(
  () =>
    !!props.args.javaName &&
    props.args.javaName !== "custom" &&
    !props.javas.some((j) => j.name === props.args.javaName),
);

// 只在值真的变了时退出手输态：切实例 / 重置同样落回预设显示，
// 而改别的字段（GC、扩展参数）会把整份 args 换新对象，那时不能把正在手输的框收走
watch(() => `${props.args.width}x${props.args.height}`, () => {
  resManual.value = false;
});
watch(() => props.args.memory, () => {
  memManual.value = false;
});
watch(() => props.args.minMemory, () => {
  minMemManual.value = false;
});

/** 应用一个内存预设：填最大内存；最小内存高于它时一并顶上去 */
function applyMemory(mib: number) {
  update({ memory: mib, minMemory: Math.min(props.args.minMemory, mib), memoryInherit: false });
}

/**
 * 切到「使用全局设定」：把全局的生效值填进来
 *
 * 后端保存时会把实例这一层的值清掉，启动时回落到全局那份；这里顺手把全局值填上，
 * 那几个禁用框里显示的就是真正会用的数字，不会停在实例原来的值上。
 */
async function useGlobalMemory() {
  // 取全局值要过一次 IPC，这期间可能已经切了实例：切走就别把值写到别人身上
  const snapshot = props.args;
  const launch = await commands.settings.getLaunch().catch(() => null);
  if (props.args !== snapshot) return;
  update({
    memoryInherit: true,
    memory: launch?.run.maxMemory ?? props.args.memory,
    minMemory: launch?.run.minMemory ?? props.args.minMemory,
  });
}

/** 同上，窗口大小：全屏 / 宽 / 高一起回落到全局 */
async function useGlobalWindow() {
  const snapshot = props.args;
  const launch = await commands.settings.getLaunch().catch(() => null);
  if (props.args !== snapshot) return;
  update({
    windowInherit: true,
    fullscreen: launch?.window.fullScreen ?? props.args.fullscreen,
    width: launch?.window.width ?? props.args.width,
    height: launch?.window.height ?? props.args.height,
  });
}

/** 分辨率下拉：全屏 / 预设 / 自定义 三选一；后两者都要退出全屏，否则选项与状态对不上 */
function onResPick(e: Event) {
  const v = (e.target as HTMLSelectElement).value;
  if (v === "global") {
    resManual.value = false;
    void useGlobalWindow();
    return;
  }
  if (v === "fullscreen") {
    resManual.value = false;
    update({ fullscreen: true, windowInherit: false });
    return;
  }
  if (v === "custom") {
    resManual.value = true;
    update({ fullscreen: false, windowInherit: false });
    return;
  }
  const [w, h] = v.split("x").map(Number);
  resManual.value = false;
  update({ width: w, height: h, fullscreen: false, windowInherit: false });
}

/** 最小内存下拉：选预设就填最小内存；预设高于当前上限时压到上限，与上限侧的夹取对称 */
function onMinMemPick(e: Event) {
  const v = (e.target as HTMLSelectElement).value;
  if (v === "global") {
    minMemManual.value = false;
    void useGlobalMemory();
    return;
  }
  if (v === "custom") {
    minMemManual.value = true;
    update({ memoryInherit: false });
    return;
  }
  minMemManual.value = false;
  update({ minMemory: Math.min(Number(v), props.args.memory), memoryInherit: false });
}

/** 内存下拉：与上面同一口径，选预设就是应用一个最大内存预设 */
function onMemPick(e: Event) {
  const v = (e.target as HTMLSelectElement).value;
  if (v === "global") {
    memManual.value = false;
    void useGlobalMemory();
    return;
  }
  if (v === "custom") {
    memManual.value = true;
    update({ memoryInherit: false });
    return;
  }
  memManual.value = false;
  applyMemory(Number(v));
}

function update(patch: Partial<InstanceArgsDto>) {
  emit("update:args", { ...props.args, ...patch });
}

/**
 * 选自定义 Java 的可执行文件
 *
 * 必须走 Tauri 对话框：浏览器 `<input type="file">` 拿不到完整路径，
 * 后端拼启动命令时只拿到一个文件名，等于不可用。
 */
async function pickJava() {
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({
      title: t("args.customJava"),
      multiple: false,
      directory: false,
    });
    if (typeof picked === "string" && picked) {
      update({ javaPath: picked });
    }
  } catch {
    // 浏览器预览没有对话框：保留手动输入路径
  }
}

// ---- 多行字符串参数 ----
type LineKey = "jvmArgs" | "gameArgs" | "classPath";

/** 点"添加"后新行自动聚焦；组名与模板里的 ref 回调一致 */
const { focusNew, setRowRef } = useRowFocus();

const jvmKeys = useLineKeys(() => props.args.jvmArgs.length);
const gameKeys = useLineKeys(() => props.args.gameArgs.length);
const classKeys = useLineKeys(() => props.args.classPath.length);
const envKeys = useLineKeys(() => props.args.envVars.length);

function setLine(key: LineKey, idx: number, value: string) {
  const arr = [...props.args[key]];
  arr[idx] = value;
  update({ [key]: arr } as Partial<InstanceArgsDto>);
}

function removeLine(key: LineKey, idx: number) {
  const arr = [...props.args[key]];
  arr.splice(idx, 1);
  update({ [key]: arr } as Partial<InstanceArgsDto>);
  if (key === "jvmArgs") jvmKeys.drop(idx);
  else if (key === "gameArgs") gameKeys.drop(idx);
  else classKeys.drop(idx);
}

function addLine(key: LineKey) {
  update({ [key]: [...props.args[key], ""] } as Partial<InstanceArgsDto>);
  focusNew(key, props.args[key].length);
}

/**
 * 失去焦点时删掉没填内容的行
 *
 * 「添加」先插一行空行再让人填；没填就离开的留着只是占地方，还会把空串写进实例配置。
 *
 * - `key`: 哪一组参数
 * - `idx`: 第几行
 */
function dropEmptyLine(key: LineKey, idx: number) {
  if (props.args[key][idx]?.trim()) return;
  removeLine(key, idx);
}

/**
 * 环境变量行：键为空就整行删掉
 *
 * 只填了值的行没有意义 —— 启动时拼不出 `KEY=VALUE`。
 *
 * - `idx`: 第几行
 */
function dropEmptyEnv(idx: number) {
  if (props.args.envVars[idx]?.key.trim()) return;
  removeEnv(idx);
}

// ---- 环境变量（键值对） ----
function setEnvKey(idx: number, value: string) {
  const arr = props.args.envVars.map((l, i) => (i === idx ? { ...l, key: value } : l));
  update({ envVars: arr });
}

function setEnvValue(idx: number, value: string) {
  const arr = props.args.envVars.map((l, i) => (i === idx ? { ...l, value } : l));
  update({ envVars: arr });
}

function removeEnv(idx: number) {
  const arr = [...props.args.envVars];
  arr.splice(idx, 1);
  update({ envVars: arr });
  envKeys.drop(idx);
}

function addEnv() {
  update({ envVars: [...props.args.envVars, { key: "", value: "" }] });
  focusNew("env", props.args.envVars.length);
}

// 放进 computed：切换语言时下拉文案要跟着变，setup 里取一次会停在旧语言
const gcOptions = computed(() => [
  { value: "auto", label: t("args.gcAuto") },
  { value: "g1gc", label: t("args.gcG1") },
  { value: "zgc", label: t("args.gcZ") },
  { value: "none", label: t("args.gcNone") },
  { value: "custom", label: t("args.gcCustom") },
]);
</script>

<template>
  <div class="args-panel">
    <!-- 启动参数 -->
    <div class="args-block">
      <!-- 窗口大小：与内存行同一套两列（标签固定第一列）—— 下拉一行、宽 / 高一行，
           标签在这两行控件之间垂直居中；改成下拉里没有的值会自动落到「自定义」 -->
      <div id="inst-setting-window-size" class="args-row size-row">
        <span class="args-label">{{ t("args.windowSize") }}</span>
        <div class="size-controls">
          <select class="field-select pick-select res-pick" :value="resPick" @change="onResPick">
            <option value="global">{{ t("args.useGlobal") }}</option>
            <option v-for="r in COMMON_RESOLUTIONS" :key="`${r.w}x${r.h}`" :value="`${r.w}x${r.h}`">
              {{ r.w }}×{{ r.h }}
            </option>
            <option value="fullscreen">{{ t("args.fullscreen") }}</option>
            <option value="custom">{{ t("args.custom") }}</option>
          </select>
          <div v-if="resInputs" class="size-sub">
            <span class="sub-tag">{{ t("args.width") }}</span>
            <NumberStepper :model-value="args.width" :min="0" :max="9999" :step="10" :disabled="args.windowInherit"
              @update:model-value="(v: number) => update({ width: v })" />
            <span class="sub-tag">{{ t("args.height") }}</span>
            <NumberStepper :model-value="args.height" :min="0" :max="9999" :step="10" :disabled="args.windowInherit"
              @update:model-value="(v: number) => update({ height: v })" />
          </div>
        </div>
      </div>

      <!-- 内存：最小与最大并在一行，各自预设下拉 + 数值框；窄面板里自动换行 -->
      <div id="inst-setting-memory" class="args-row mem-row">
        <span class="args-label">{{ t("args.memory") }}</span>
        <div class="mem-groups">
          <div class="mem-group">
            <span class="sub-tag">{{ t("args.minMemory") }}</span>
            <select class="field-select pick-select" :value="minMemPick" @change="onMinMemPick">
              <option value="global">{{ t("args.useGlobal") }}</option>
              <option v-for="m in COMMON_MIN_MEMORY" :key="m" :value="String(m)">{{ memoryLabel(m) }}</option>
              <option value="custom">{{ t("args.custom") }}</option>
            </select>
            <NumberStepper :model-value="args.minMemory" :min="256" :max="args.memory" :step="256"
              :disabled="args.memoryInherit" @update:model-value="(v: number) => update({ minMemory: v })" />
            <span class="mem-unit">MB</span>
          </div>
          <div class="mem-group">
            <span class="sub-tag">{{ t("args.maxMemory") }}</span>
            <select class="field-select pick-select" :value="memPick" @change="onMemPick">
              <option value="global">{{ t("args.useGlobal") }}</option>
              <option v-for="m in COMMON_MEMORY" :key="m" :value="String(m)">{{ memoryLabel(m) }}</option>
              <option value="custom">{{ t("args.custom") }}</option>
            </select>
            <NumberStepper :model-value="args.memory" :min="args.minMemory" :max="16384" :step="256"
              :disabled="args.memoryInherit" @update:model-value="(v: number) => update({ memory: v })" />
            <span class="mem-unit">MB</span>
          </div>
        </div>
      </div>
      <!-- 本机内存参考值：给设最大内存一个依据（已用 / 共 · 剩余 + 左占用右剩余的条，拿不到会写明原因） -->
      <MemoryHint class="mem-line" />

      <div id="inst-setting-java" class="args-row">
        <span class="args-label">{{ t("args.java") }}</span>
        <!-- 自动 = jvm_name 留空，启动时按版本要求的 Java 主版本挑（见 core 的取 Java 逻辑） -->
        <select class="field-select field-grow" :value="args.javaName"
          @change="update({ javaName: ($event.target as HTMLSelectElement).value })">
          <option value="">{{ t("args.javaAuto") }}</option>
          <option v-for="j in javas" :key="j.name" :value="j.name">
            {{ t("args.javaEntry", { name: j.name, major: j.major }) }}
          </option>
          <!-- 选中的 Java 已不在列表里（删了 / 还没扫到）：补一条同名的，免得下拉一片空白 -->
          <option v-if="missingJava" :value="args.javaName">{{ args.javaName }}</option>
          <option value="custom">{{ t("args.customJava") }}</option>
        </select>
      </div>

      <!-- 自定义 Java 路径 -->
      <div v-if="args.javaName === 'custom'" class="args-row">
        <span class="args-label">{{ t("args.javaPath") }}</span>
        <input class="field-input field-grow" :value="args.javaPath" placeholder="C:\Program Files\Java\jdk-21\bin\java.exe"
          spellcheck="false" @input="update({ javaPath: ($event.target as HTMLInputElement).value })" />
        <BaseButton size="sm" @click="pickJava">{{ t("args.browse") }}</BaseButton>
      </div>
    </div>

    <!-- 扩展参数：实例锁定时整块隐藏（含标题行与分隔线），只留上面的三项 -->
    <div v-if="!locked" class="args-block advanced">
      <button id="inst-setting-advanced" class="advanced-toggle" @click="advancedOpen = !advancedOpen">
        <span>{{ t("args.advanced") }}</span>
        <svg class="args-chevron" :class="{ flip: advancedOpen }" viewBox="0 0 24 24" width="13" height="13" fill="none"
          stroke="currentColor" stroke-width="1.5">
          <path d="m6 9 6 6 6-6" />
        </svg>
      </button>

      <CollapsePanel :open="advancedOpen">
        <div class="advanced-body">
          <!-- 三个开关并排放在最上面：隔离用户目录 / MML 环境变量 / ColorASM，标签不折行 -->
          <div class="args-row args-switch-row">
            <div class="args-switch">
              <span class="args-label" v-tip="t('args.isolateHomeDesc')">{{ t("args.isolateHome") }}</span>
              <BaseSwitch :model-value="args.isolateHome" @update:model-value="update({ isolateHome: $event })" />
            </div>
            <div class="args-switch">
              <span class="args-label" v-tip="t('args.mmlEnvDesc')">{{ t("args.mmlEnv") }}</span>
              <BaseSwitch :model-value="args.mmlEnv" @update:model-value="update({ mmlEnv: $event })" />
            </div>
            <div class="args-switch">
              <span class="args-label" v-tip="t('args.colorasmDesc')">{{ t("args.colorasm") }}</span>
              <BaseSwitch :model-value="args.colorasm" @update:model-value="update({ colorasm: $event })" />
            </div>
          </div>

          <div id="inst-setting-gc" class="args-row">
            <span class="args-label">{{ t("args.gc") }}</span>
            <select class="field-select field-grow" :value="args.gc"
              @change="update({ gc: ($event.target as HTMLSelectElement).value })">
              <option v-for="g in gcOptions" :key="g.value" :value="g.value">{{ g.label }}</option>
            </select>
          </div>

          <!-- 自定义 GC 参数 -->
          <div v-if="args.gc === 'custom'" class="args-row">
            <span class="args-label">{{ t("args.gcCustom") }}</span>
            <input class="field-input field-grow" :value="args.gcCustom" placeholder="-XX:+UseZGC -XX:ZCollectionInterval=30"
              spellcheck="false" @input="update({ gcCustom: ($event.target as HTMLInputElement).value })" />
          </div>

          <div id="inst-setting-main-class" class="args-row">
            <span class="args-label">{{ t("args.mainClass") }}</span>
            <input class="field-input field-grow" :value="args.mainClass" placeholder="net.minecraft.client.main.Main"
              spellcheck="false" @input="update({ mainClass: ($event.target as HTMLInputElement).value })" />
          </div>

          <!-- 附加 JVM 参数 -->
          <label id="inst-setting-jvm-extra" class="args-label">{{ t("args.jvmExtra") }}</label>
          <div v-for="(line, i) in args.jvmArgs" :key="jvmKeys.keys[i]" class="line-row"
            :ref="(el) => setRowRef('jvmArgs', i, el)">
            <input class="field-input field-grow" :value="line" placeholder="-XX:+UseG1GC" spellcheck="false"
              @input="setLine('jvmArgs', i, ($event.target as HTMLInputElement).value)"
              @blur="dropEmptyLine('jvmArgs', i)" />
            <button class="line-del" v-tip="t('args.removeLine')" @click="removeLine('jvmArgs', i)">
              <GlyphIcon name="close" :size="13" />
            </button>
          </div>
          <button class="line-add" @click="addLine('jvmArgs')">
            <GlyphIcon name="plus" :size="13" /> {{ t("args.addLine") }}
          </button>

          <!-- 附加游戏参数 -->
          <label class="args-label">{{ t("args.gameExtra") }}</label>
          <div v-for="(line, i) in args.gameArgs" :key="gameKeys.keys[i]" class="line-row"
            :ref="(el) => setRowRef('gameArgs', i, el)">
            <input class="field-input field-grow" :value="line" placeholder="--server 127.0.0.1:25565" spellcheck="false"
              @input="setLine('gameArgs', i, ($event.target as HTMLInputElement).value)"
              @blur="dropEmptyLine('gameArgs', i)" />
            <button class="line-del" v-tip="t('args.removeLine')" @click="removeLine('gameArgs', i)">
              <GlyphIcon name="close" :size="13" />
            </button>
          </div>
          <button class="line-add" @click="addLine('gameArgs')">
            <GlyphIcon name="plus" :size="13" /> {{ t("args.addLine") }}
          </button>

          <!-- 附加 classpath -->
          <label class="args-label">{{ t("args.classPath") }}</label>
          <div v-for="(line, i) in args.classPath" :key="classKeys.keys[i]" class="line-row"
            :ref="(el) => setRowRef('classPath', i, el)">
            <input class="field-input field-grow" :value="line" placeholder="libraries/xxx.jar" spellcheck="false"
              @input="setLine('classPath', i, ($event.target as HTMLInputElement).value)"
              @blur="dropEmptyLine('classPath', i)" />
            <button class="line-del" v-tip="t('args.removeLine')" @click="removeLine('classPath', i)">
              <GlyphIcon name="close" :size="13" />
            </button>
          </div>
          <button class="line-add" @click="addLine('classPath')">
            <GlyphIcon name="plus" :size="13" /> {{ t("args.addLine") }}
          </button>

          <!-- 附加环境变量（键值对） -->
          <label class="args-label">{{ t("args.env") }}</label>
          <div v-for="(line, i) in args.envVars" :key="envKeys.keys[i]" class="line-row"
            :ref="(el) => setRowRef('env', i, el)">
            <input class="field-input env-key" :value="line.key" :placeholder="t('args.envKey')" spellcheck="false"
              @input="setEnvKey(i, ($event.target as HTMLInputElement).value)"
              @blur="dropEmptyEnv(i)" />
            <input class="field-input field-grow" :value="line.value" :placeholder="t('args.envValue')" spellcheck="false"
              @input="setEnvValue(i, ($event.target as HTMLInputElement).value)" />
            <button class="line-del" v-tip="t('args.removeLine')" @click="removeEnv(i)">
              <GlyphIcon name="close" :size="13" />
            </button>
          </div>
          <button class="line-add" @click="addEnv">
            <GlyphIcon name="plus" :size="13" /> {{ t("args.addLine") }}
          </button>
        </div>
      </CollapsePanel>
    </div>
  </div>
</template>

<style scoped>
.args-panel {
  display: flex;
  flex-direction: column;
  gap: 12px;
  background: var(--bg-card);
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 14px 16px;
}

.args-block {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.advanced {
  /* 这块只有「折叠标题 + 面板」两个子项，间距不能走 gap：
     收起时 CollapsePanel 高度为 0，gap 照样占 10px，标题下面就多出一截空白。
     改成展开时才给上边距（与主窗口那三块折叠区同一个坑） */
  gap: 0;
  border-top: 1px solid var(--border);
  padding-top: 10px;
}

.advanced :deep(.collapse-panel.open) {
  margin-top: 10px;
}

/* 扩展参数区内的独立标题（列布局）：flex-basis 会作用到高度，需重置，避免 84px 大空白 */
.advanced-body>.args-label {
  flex: none;
}

/* 占满剩余宽度的表单项。不能叫 .grow：Tailwind 有 flex-grow 工具类同名 */
.field-grow {
  flex: 1;
  min-width: 120px;
}

.advanced-toggle {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  border: none;
  background: transparent;
  color: var(--text-dim);
  font-size: 13px;
  font-weight: 600;
  font-family: inherit;
  cursor: pointer;
  padding: 4px 0;
}

.advanced-toggle:hover {
  color: var(--text);
}

.advanced-body {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.args-chevron {
  transition: transform 0.15s;
}

.args-chevron.flip {
  transform: rotate(180deg);
}

/* 多行参数 */
.line-row {
  display: flex;
  align-items: center;
  /* 与 .args-row 同一档：同一个卡片里不该有两种行内间距 */
  gap: 12px;
}

.env-key {
  flex: 0 0 140px;
}

.line-del {
  width: var(--ctl-h);
  height: var(--ctl-h);
  /* 图标是 SVG，用 flex 精确居中 */
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: var(--ctl-radius);
  border: 1px solid var(--border);
  background: var(--bg-raised);
  color: var(--text-dim);
  cursor: pointer;
  flex-shrink: 0;
  transition: all 0.12s;
}

.line-del:hover {
  color: var(--red);
  border-color: var(--red);
  background: color-mix(in srgb, var(--red) 10%, transparent);
}

/* 添加按钮铺满整行：与上面的输入框同宽，四组看起来是同一列 */
.line-add {
  display: flex;
  align-items: center;
  justify-content: center;
  /* 图标是 SVG，与文字用 gap 隔开 */
  gap: 6px;
  height: var(--ctl-h);
  padding: 0 22px;
  border-radius: var(--ctl-radius);
  border: 1px dashed var(--border);
  background: var(--bg-raised);
  color: var(--text-dim);
  font-size: var(--ctl-font);
  font-weight: 600;
  font-family: inherit;
  cursor: pointer;
  transition: all 0.12s;
}

.line-add:hover {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}
</style>

<!-- 参数行的行 / 标签 / 子标签 / 预设下拉：与设置窗口的「游戏启动」共用这一份 -->
<style scoped src="../styles/parts/args-row.css"></style>
