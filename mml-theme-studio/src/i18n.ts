import { ref } from 'vue';
import { messages, text } from '../lib/messages.mjs';
import type { Locale } from './api';

export const locale = ref<Locale>('zh-CN');
export type MessageKey = keyof typeof messages['zh-CN'];
/**
 * 取当前语言的文案并填入占位符
 *
 * - `key`: 文案键
 * - `values`: 占位符替换表，按名称替换 `{name}`；缺省的占位符替换为空串
 *
 * # 返回值
 *
 * 替换后的文案；当前语言缺该键时用英文文案，英文也没有时返回键本身
 */
export const t = (key: MessageKey, values: Record<string, string> = {}) => text(locale.value, key, values);
