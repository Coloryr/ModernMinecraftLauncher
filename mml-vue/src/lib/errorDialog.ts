// 全局错误弹窗（所有窗口统一使用）
// 用法：import { showError } from "./errorDialog"; showError(tErr(e));
//
// 错误提示一律走弹窗：用户必须看到、也必须点一下确认，不能像轻提示那样两秒后自己消失。
// 同一时间只显示一条，关掉当前那条，队列里的下一条再顶上来。
import { ref } from "vue";

export interface ErrorItem {
  /** 自增 id，用于关闭 */
  id: number;
  /** 已翻译的文案 */
  msg: string;
}

/** 待显示的错误，第一条就是当前弹窗 */
export const errorDialogs = ref<ErrorItem[]>([]);

let nextId = 1;

/**
 * 弹出一个错误对话框
 *
 * - `msg`: 已翻译的错误文案；同一条已经在队列里时不再重复入队
 */
export function showError(msg: string) {
  if (errorDialogs.value.some((item) => item.msg === msg)) return;
  errorDialogs.value.push({ id: nextId++, msg });
}

/**
 * 关掉一条错误弹窗
 *
 * - `id`: [`showError`] 分配的 id；关掉当前这条后，队列里的下一条自动顶上来
 */
export function dismissError(id: number) {
  errorDialogs.value = errorDialogs.value.filter((item) => item.id !== id);
}
