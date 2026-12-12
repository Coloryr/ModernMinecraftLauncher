// 可编辑列表的行 key
//
// 按索引做 key 时删掉中间一行，下面的行会顶上来复用同一批 DOM 节点：焦点、输入法
// 组词状态、光标位置就落到了别的行上。这里给每行维护一份稳定 key。
//
// 只按长度对齐：切实例 / 导入配置这类「整份换掉数组」的情况补齐或截断即可，
// 用户正在输入的内容不会让 key 重建（那一样会丢焦点）。
import { ref, watch, type Ref } from "vue";

let seq = 0;
/** 新的行 key；同一会话内唯一即可 */
const newKey = () => "row-" + ++seq;

/**
 * 给一份可编辑数组维护稳定 key
 *
 * - `list`: 要渲染的数组，增删都在调用方做
 *
 * # 返回值
 *
 * `keys` 与 `list` 等长的 key 数组；`sync` 在手动追加后补齐；
 * `drop` 删除某一行时同步把它的 key 去掉
 */
export function useRowKeys<T>(list: Ref<T[]>) {
  const keys = ref<string[]>([]);

  /** 把 key 数量对齐到数组长度 */
  function sync() {
    while (keys.value.length < list.value.length) keys.value.push(newKey());
    if (keys.value.length > list.value.length) keys.value.length = list.value.length;
  }

  // 长度变化就够了：内容变化（打字）不该重建 key
  watch(() => list.value.length, sync, { immediate: true });

  /** 丢掉第 `index` 个 key，与调用方的 splice 配合使用 */
  function drop(index: number) {
    keys.value.splice(index, 1);
  }

  return { keys, sync, drop };
}
