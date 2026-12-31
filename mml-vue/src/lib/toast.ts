// 全局轻提示（所有窗口统一使用）
// 用法：import { showToast } from "./toast"; showToast("xxx");
import { ref } from "vue";

export interface ToastItem {
  /** 自增 id，用于手动关闭 */
  id: number;
  /** 已翻译的文案 */
  msg: string;
}

export const toasts = ref<ToastItem[]>([]);

let nextId = 1;

/** 同一件事的去重窗口，单位 ms
 *
 * 装完一个整合包时有多份订阅在监听状态：根组件管右下角入口、主窗口接管新实例、
 * 下载整合包那一页自己显示进度。各份"该不该由我提示"的判定独立求值，稍有偏差就会弹
 * 两条；与其维护它们之间的互斥，不如在这里兜住。去重键由整条提示文案的哈希算出来，
 * 同一段文本一秒内只弹一条。
 */
const DEDUP_MS = 1000;

/** FNV-1a 32 位，对整条提示文案取哈希，避免把长文本直接拿来当 Map 键 */
function hashToastText(text: string): string {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    hash ^= text.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(36);
}

/** 最近弹过的文案哈希 → 时间戳 */
const recent = new Map<string, number>();

/** 弹出轻提示，duration 毫秒后自动消失（默认 2200）
 *
 * - `msg`: 提示文案，调用方已 `t()` 好的成品，整条文本参与去重哈希
 * - `duration`: 显示时长，单位毫秒，缺省 2200
 */
export function showToast(msg: string, duration = 2200) {
  const dedupKey = hashToastText(msg);
  const now = Date.now();
  const last = recent.get(dedupKey);
  if (last !== undefined && now - last < DEDUP_MS) {
    return;
  }
  recent.set(dedupKey, now);
  // 顺手清掉过期的，免得这张表随着事件越攒越多
  for (const [k, time] of recent) {
    if (now - time >= DEDUP_MS) recent.delete(k);
  }

  const id = nextId++;
  toasts.value.push({ id, msg });
  setTimeout(() => dismissToast(id), duration);
}

/** 手动关闭某条提示
 *
 * - `id`: 提示 id，由 `showToast` 分配
 */
export function dismissToast(id: number) {
  toasts.value = toasts.value.filter((t) => t.id !== id);
}
