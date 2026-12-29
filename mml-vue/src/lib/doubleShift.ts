// 双击 Shift 快捷键判定：与界面解耦，便于单测

/** 两次单独按下 Shift 的最大间隔，单位 ms */
export const DOUBLE_SHIFT_MS = 350;

/** 双击 Shift 判定所需的按键字段 */
export interface ShiftKeyLike {
  /** 按键名称，如 Shift、KeyA */
  key: string;
  /** 是否为长按产生的自动重复 */
  repeat: boolean;
  /** 是否按着 Ctrl */
  ctrlKey: boolean;
  /** 是否按着 Meta */
  metaKey: boolean;
  /** 是否按着 Alt */
  altKey: boolean;
}

/** 双击 Shift 判定器 */
export interface DoubleShiftDetector {
  /** 处理一次按键按下
   *
   * - `event`: 键盘事件里的按键与修饰键状态
   * - `now`: 当前时刻，单位 ms，缺省为 performance.now()
   *
   * # 返回值 本次按下构成双击时为 true
   */
  keydown(event: ShiftKeyLike, now?: number): boolean;
  /** 清空已记录的第一次按下（失焦、页面隐藏、弹窗切换时调用） */
  reset(): void;
}

/** 创建双击 Shift 判定器
 *
 * 两次单独按下 Shift、间隔不超过判定间隔即触发；其间按过其它键、带 Ctrl / Alt / Meta 的 Shift 或自动重复都不计入。
 *
 * - `interval`: 判定间隔，单位 ms，缺省为 DOUBLE_SHIFT_MS
 *
 * # 返回值 判定器：keydown 喂入按键，reset 清空记录
 */
export function createDoubleShiftDetector(interval = DOUBLE_SHIFT_MS): DoubleShiftDetector {
  let lastShiftAt: number | null = null;
  return {
    keydown(event, now = performance.now()) {
      if (event.key !== "Shift") {
        lastShiftAt = null;
        return false;
      }
      if (event.repeat) return false;
      if (event.ctrlKey || event.metaKey || event.altKey) {
        lastShiftAt = null;
        return false;
      }
      if (lastShiftAt !== null && now >= lastShiftAt && now - lastShiftAt <= interval) {
        lastShiftAt = null;
        return true;
      }
      lastShiftAt = now;
      return false;
    },
    reset() {
      lastShiftAt = null;
    },
  };
}
