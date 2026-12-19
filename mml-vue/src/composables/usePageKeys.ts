// 鼠标侧键拦截
//
// 鼠标的"后退 / 前进"侧键在 Chromium 里是 XBUTTON1 / XBUTTON2，DOM 上表现为
// `mouseup` 且 `button` 为 3 是后退，为 4 是前进。列表分页的窗口把它们接到上一页 / 下一页上，
// 这里只拦掉默认行为 —— 不拦的话 WebView 会自己回退历史，界面直接跳走。
//
// 多个页面同时挂载时各自都会注册，重复 preventDefault 没有副作用。
import { onMounted, onUnmounted } from "vue";

/** 鼠标后退键的 button 值 */
const BUTTON_BACK = 3;
/** 鼠标前进键的 button 值 */
const BUTTON_FORWARD = 4;

/** 旧翻页选项，字段保留只为兼容现有调用点，当前都不读取 */
type PageKeyOptions = {
  /** 旧的上一页回调，当前不调用 */
  prev?: () => void;
  /** 旧的下一页回调，当前不调用 */
  next?: () => void;
  /** 旧的启用判断，当前不调用；侧键一律拦截 */
  enabled?: () => boolean;
};

/**
 * 拦掉鼠标侧键的默认历史回退，不翻页
 *
 * - `_options`: 旧翻页选项，现已不使用，仅为兼容现有调用点保留签名
 */
export function usePageKeys(_options: PageKeyOptions) {
  /** 侧键只拦掉 WebView 的历史回退，不再翻页 */
  function onMouseUp(e: MouseEvent) {
    if (e.button === BUTTON_BACK || e.button === BUTTON_FORWARD) e.preventDefault();
  }

  onMounted(() => window.addEventListener("mouseup", onMouseUp));
  onUnmounted(() => window.removeEventListener("mouseup", onMouseUp));
}
