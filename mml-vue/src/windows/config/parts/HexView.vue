<script setup lang="ts">
// 二进制视图：一行 16 字节，左边十六进制、右边 ASCII；字节可以直接改并保存
//
// 数据来自 `config_get_bytes_slice`（后端一次最多 64 KiB），这里一页只拉 4 KiB：
// 256 行足够铺满，翻页时也只搬这一页的字节，不会把整个文件塞进内存。
// 编辑只覆盖本页已有字节、不改文件长度；保存时整页回写（没改的字节按原值重写）。
import { computed, ref, watch } from "vue";
import { t, tErr } from "../../../lib/i18n";
import { showError } from "../../../lib/errorDialog";
import { showToast } from "../../../lib/toast";
import { readConfigBytes, writeConfigBytes } from "../../../lib/api";
import BaseButton from "../../../components/ui/BaseButton.vue";

const props = defineProps<{
  /** 实例 uuid */
  uuid: string;
  /** 来源，空串为实例本身，否则是存档目录名 */
  source: string;
  /** 来源内的相对文件路径 */
  file: string;
}>();

const emit = defineEmits<{
  /** 未保存改动变化，标题栏据此显示「未保存」并点亮保存键 */
  (e: "dirty", v: boolean): void;
}>();

/** 一页的字节数：256 行 × 16 字节 */
const PAGE = 4096;

/** 本页起始偏移，单位字节 */
const offset = ref(0);
/** 文件总大小，单位字节 */
const total = ref(0);
/** 本页字节 */
const bytes = ref<Uint8Array>(new Uint8Array());
const loading = ref(false);
const saving = ref(false);
/** 本页有没有改过 */
const dirty = ref(false);
/** 选中的字节，页内下标 */
const cursor = ref(0);
/** 高半字节是否已输入：一个字节分两位十六进制输入 */
let highNibble = false;

/** 十六进制视图里的一格 */
interface HexCell {
  /** 页内下标 */
  index: number;
  /** 两位十六进制 */
  hex: string;
  /** ASCII 显示，不可打印写 `.` */
  text: string;
}

/** 十六进制视图里的一行 */
interface HexRow {
  /** 行首偏移，8 位十六进制 */
  offset: string;
  /** 这一行的字节 */
  cells: HexCell[];
}

const rows = computed<HexRow[]>(() => {
  const list: HexRow[] = [];
  for (let i = 0; i < bytes.value.length; i += 16) {
    const cells: HexCell[] = [];
    const end = Math.min(i + 16, bytes.value.length);
    for (let j = i; j < end; j += 1) {
      const b = bytes.value[j];
      cells.push({
        index: j,
        hex: b.toString(16).padStart(2, "0"),
        text: b >= 0x20 && b < 0x7f ? String.fromCharCode(b) : ".",
      });
    }
    list.push({ offset: (offset.value + i).toString(16).padStart(8, "0"), cells });
  }
  return list;
});

// Base64 解回字节：`atob` 给的是"每字符一字节"的二进制串
function decode(base64: string): Uint8Array {
  const raw = atob(base64);
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) out[i] = raw.charCodeAt(i);
  return out;
}

/** 字节 → 标准 Base64 */
function encode(data: Uint8Array): string {
  let raw = "";
  for (let i = 0; i < data.length; i += 1) raw += String.fromCharCode(data[i]);
  return btoa(raw);
}

/** 标记未保存状态并通知标题栏 */
function setDirty(v: boolean) {
  if (dirty.value === v) return;
  dirty.value = v;
  emit("dirty", v);
}

/** 拉当前这一页 */
async function load() {
  loading.value = true;
  try {
    const slice = await readConfigBytes(props.uuid, props.source, props.file, offset.value, PAGE);
    offset.value = slice.offset;
    total.value = slice.total;
    bytes.value = decode(slice.data);
    cursor.value = Math.min(cursor.value, Math.max(0, bytes.value.length - 1));
    highNibble = false;
    setDirty(false);
  } catch (e) {
    showError(tErr(e));
  } finally {
    loading.value = false;
  }
}

/**
 * 翻页
 *
 * 有未保存改动时不翻：换页会把本页的字节丢掉，先保存或撤销。
 *
 * - `step`: 1 下一页，-1 上一页
 */
function turn(step: number) {
  if (dirty.value) return;
  const last = Math.max(0, total.value - 1);
  offset.value = Math.max(0, Math.min(offset.value + step * PAGE, last));
  void load();
}

/** 选中某一格 */
function pick(index: number) {
  cursor.value = index;
  highNibble = false;
}

/** 移动选中格；越界不动 */
function step(delta: number) {
  highNibble = false;
  const next = cursor.value + delta;
  if (next >= 0 && next < bytes.value.length) cursor.value = next;
}

/** 键盘编辑：十六进制数字按"高半字节 + 低半字节"输入，方向键移动 */
function onKey(e: KeyboardEvent) {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  const key = e.key;
  if (/^[0-9a-fA-F]$/.test(key)) {
    e.preventDefault();
    const nibble = parseInt(key, 16);
    const cur = bytes.value[cursor.value] ?? 0;
    const next = highNibble ? (cur & 0xf0) | nibble : (nibble << 4) | (cur & 0x0f);
    if (next !== cur) {
      const copy = new Uint8Array(bytes.value);
      copy[cursor.value] = next;
      bytes.value = copy;
      setDirty(true);
    }
    if (highNibble) {
      highNibble = false;
      step(1);
    } else {
      highNibble = true;
    }
    return;
  }
  switch (key) {
    case "ArrowLeft":
      e.preventDefault();
      step(-1);
      break;
    case "ArrowRight":
      e.preventDefault();
      step(1);
      break;
    case "ArrowUp":
      e.preventDefault();
      step(-16);
      break;
    case "ArrowDown":
      e.preventDefault();
      step(16);
      break;
    case "Home":
      e.preventDefault();
      pick(0);
      break;
    case "End":
      e.preventDefault();
      pick(Math.max(0, bytes.value.length - 1));
      break;
    default:
      break;
  }
}

/**
 * 保存本页改动
 *
 * 整页回写：没改的字节按原值一起写，后端只覆盖这一段、不改变文件长度。
 *
 * # 返回值
 *
 * 写成功（或本来就没改动）返回 `true`
 */
async function save(): Promise<boolean> {
  if (!dirty.value || saving.value) return !dirty.value;
  saving.value = true;
  try {
    await writeConfigBytes(props.uuid, props.source, props.file, offset.value, encode(bytes.value));
    setDirty(false);
    showToast(t("config.saved"));
    return true;
  } catch (e) {
    showError(tErr(e));
    return false;
  } finally {
    saving.value = false;
  }
}

/** 标题栏的保存键走这里 */
defineExpose({ save });

// 换来源或换文件时回到开头；`immediate` 让首次打开就有内容
watch(
  () => [props.uuid, props.source, props.file],
  () => {
    offset.value = 0;
    cursor.value = 0;
    void load();
  },
  { immediate: true },
);
</script>

<template>
  <div class="hex-view flex min-h-0 h-full flex-col">
    <!-- 列头：与下面每一行的三栏同一套宽度 -->
    <div class="hex-head" aria-hidden="true">
      <span class="hex-off">{{ t("config.hexOffset") }}</span>
      <span class="hex-bytes">
        <span v-for="n in 16" :key="n" class="hex-byte hex-col" >{{ (n - 1).toString(16).padStart(2, "0") }}</span>
      </span>
      <span class="hex-text">{{ t("config.hexAscii") }}</span>
    </div>
    <div class="hex-rows flex-1 min-h-0 overflow-auto" tabindex="0" @keydown="onKey">
      <div v-for="row in rows" :key="row.offset" class="hex-row">
        <span class="hex-off text-dim">{{ row.offset }}</span>
        <span class="hex-bytes">
          <button v-for="cell in row.cells" :key="cell.index" type="button" class="hex-byte"
            :class="{ 'is-sel': cell.index === cursor }" @click="pick(cell.index)">
            {{ cell.hex }}
          </button>
        </span>
        <span class="hex-text">
          <span v-for="cell in row.cells" :key="cell.index" class="hex-ch"
            :class="{ 'is-sel': cell.index === cursor }">{{ cell.text }}</span>
        </span>
      </div>
      <p v-if="!rows.length && !loading" class="empty-tip">{{ t("config.hexEmpty") }}</p>
    </div>
    <div class="hex-bar">
      <BaseButton size="sm" :disabled="loading || dirty || offset === 0" @click="turn(-1)">
        {{ t("config.hexPrev") }}
      </BaseButton>
      <BaseButton size="sm" :disabled="loading || dirty || offset + PAGE >= total" @click="turn(1)">
        {{ t("config.hexNext") }}
      </BaseButton>
      <span class="hex-info text-dim text-meta">
        {{ t("config.hexRange", { from: offset, to: offset + bytes.length, total }) }}
      </span>
    </div>
  </div>
</template>

<style scoped>
/* 三栏宽度只在这里定一次；列头与数据行共用，靠这套 CSS 变量对齐 */
.hex-view {
  --hex-off-w: 9ch;
  --hex-cell-w: 2.6ch;
  --hex-font: 12px;
}

.hex-head,
.hex-row {
  display: flex;
  align-items: center;
  gap: 12px;
  font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
  font-size: var(--hex-font);
  line-height: 1.7;
  padding: 0 10px;
}

.hex-head {
  flex-shrink: 0;
  padding-top: 6px;
  padding-bottom: 4px;
  color: var(--text-dim);
  border-bottom: 1px solid var(--border);
}

.hex-rows {
  overflow: auto;
  padding: 4px 0;
}

.hex-rows:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.hex-off {
  flex-shrink: 0;
  width: var(--hex-off-w);
}

.hex-bytes {
  display: flex;
  flex-shrink: 0;
  gap: 2px;
}

/* 每 8 字节在视觉上分开一格：第 8 个之后多留一点 */
.hex-bytes > .hex-byte:nth-child(8) {
  margin-right: 8px;
}

.hex-byte {
  width: var(--hex-cell-w);
  padding: 0;
  border: 0;
  border-radius: 3px;
  background: transparent;
  color: var(--text);
  font: inherit;
  text-align: center;
  cursor: pointer;
}

.hex-byte:hover {
  background: var(--bg-hover);
}

.hex-byte.is-sel,
.hex-ch.is-sel {
  background: var(--accent);
  color: var(--on-accent);
}

.hex-col {
  color: var(--text-dim);
  cursor: default;
}

.hex-text {
  flex-shrink: 0;
  color: var(--text-dim);
  white-space: pre;
}

.hex-ch {
  display: inline-block;
  width: var(--hex-cell-w);
  border-radius: 3px;
  text-align: center;
  cursor: default;
}

.hex-bar {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-shrink: 0;
  padding: 8px 10px;
  border-top: 1px solid var(--border);
}

.hex-info {
  white-space: nowrap;
}

</style>
