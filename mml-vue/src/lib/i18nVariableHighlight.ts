// 给所有 t() 代入的变量值统一上强调色：t() 用零宽标记包住替换值，这里批量找区间交给 CSS Highlight。
//
// 不改 DOM，Vue 的节点引用与响应式更新都不受影响；不支持 CSS Highlight 的环境保持原文。
import { I18N_VAR_END, I18N_VAR_START } from "./i18n";

type HighlightLike = {
  add(range: Range): void;
  clear(): void;
};
type HighlightGlobal = {
  CSS?: { highlights?: { set(name: string, value: unknown): void } };
  Highlight?: new () => HighlightLike;
};

const HIGHLIGHT_NAME = "mml-i18n-variable";

/** 收集当前文档里所有 t() 变量区间；CSS Highlight 渲染在文字上，不播 DOM */
function refreshHighlight(): void {
  const api = globalThis as unknown as HighlightGlobal;
  if (!api.CSS?.highlights || !api.Highlight) return;
  const highlight = new api.Highlight();
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.nodeValue ?? "";
    if (!text.includes(I18N_VAR_START)) continue;
    let cursor = 0;
    for (;;) {
      const start = text.indexOf(I18N_VAR_START, cursor);
      if (start < 0) break;
      const end = text.indexOf(I18N_VAR_END, start + 1);
      if (end < 0) break;
      if (end > start + 1) {
        const range = document.createRange();
        range.setStart(node, start + 1);
        range.setEnd(node, end);
        highlight.add(range);
      }
      cursor = end + 1;
    }
  }
  api.CSS.highlights.set(HIGHLIGHT_NAME, highlight);
}

/** 在挂载后启用：任何 DOM 变化后合并一帧再重算变量区间 */
export function installI18nVariableHighlight(): void {
  const api = globalThis as unknown as HighlightGlobal;
  if (!api.CSS?.highlights || !api.Highlight) return;
  let timer = 0;
  const schedule = () => {
    if (timer) return;
    timer = window.setTimeout(() => {
      timer = 0;
      refreshHighlight();
    }, 60);
  };
  new MutationObserver(schedule).observe(document.body, {
    childList: true,
    characterData: true,
    subtree: true,
  });
  refreshHighlight();
}
