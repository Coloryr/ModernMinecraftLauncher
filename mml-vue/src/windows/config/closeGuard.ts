import { ref, shallowRef } from "vue";

type CloseChoice = "cancel" | "discard" | "save";

interface ConfigEditor {
  busy(): boolean;
  hasChanges(): boolean;
  save(): Promise<boolean>;
}

let editor: ConfigEditor | null = null;
export const configClosePrompt = shallowRef<((choice: CloseChoice) => void) | null>(null);
export const savingOnClose = ref(false);

/**
 * 登记当前配置编辑器
 *
 * 返回的清理函数只在登记的仍是这一个编辑器时才清空并取消待处理的关闭询问。
 *
 * - `current`: 当前接管的配置编辑器
 *
 * # 返回值
 *
 * 取消登记的清理函数
 */
export function registerConfigEditor(current: ConfigEditor): () => void {
  editor = current;
  return () => {
    if (editor !== current) return;
    editor = null;
    configClosePrompt.value?.("cancel");
  };
}

/**
 * 关窗前确认配置改动：无改动或选择放弃直接放行，有改动时询问保存 / 放弃 / 取消
 *
 * # 返回值
 *
 * 允许关闭为 `true`；取消、保存进行中、编辑器正忙、编辑器已更换或保存未成功时为 `false`
 */
export async function allowConfigClose(): Promise<boolean> {
  const current = editor;
  if (!current) return true;
  if (configClosePrompt.value || current.busy()) return false;
  if (!current.hasChanges()) return true;

  try {
    const choice = await new Promise<CloseChoice>((resolve) => { configClosePrompt.value = resolve; });
    if (choice === "cancel" || editor !== current || current.busy()) return false;
    if (choice === "discard") return true;
    savingOnClose.value = true;
    return await current.save() && editor === current && !current.hasChanges();
  } finally {
    configClosePrompt.value = null;
    savingOnClose.value = false;
  }
}
