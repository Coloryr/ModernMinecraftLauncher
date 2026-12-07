// 方块列表窗口的共享类型与网格尺寸档
//
// 尺寸档里的 `cell` 是**固定单元格高度**：虚拟滚动按「cell + gap」算行高，
// 所以这里改了数值必须与 BlockGrid 里的实际渲染高度一致（模板用 CSS 变量注入）。

/** 图标尺寸档；`custom` 另按用户给的像素边长算 */
export type BlockSize = "xs" | "sm" | "md" | "lg" | "xl";

/** 网格实际使用的尺寸：五档预设，或自定义 */
export type BlockGridSize = BlockSize | "custom";

export interface BlockSizeMetrics {
  /** 网格列最小宽度（自适应列数） */
  minCol: number;
  /** 图标边长 */
  img: number;
  /** 单元格固定高度 */
  cell: number;
  /** 单元格间距 */
  gap: number;
  /** 单元格内边距 */
  pad: number;
  /** 方块名字号 */
  font: number;
}

export const BLOCK_SIZES: Record<BlockSize, BlockSizeMetrics> = {
  xs: { minCol: 64, img: 30, cell: 64, gap: 6, pad: 6, font: 10.5 },
  sm: { minCol: 78, img: 40, cell: 84, gap: 8, pad: 8, font: 10.5 },
  md: { minCol: 96, img: 56, cell: 100, gap: 10, pad: 10, font: 11.5 },
  lg: { minCol: 136, img: 88, cell: 136, gap: 12, pad: 12, font: 12.5 },
  xl: { minCol: 176, img: 120, cell: 176, gap: 12, pad: 12, font: 13 },
};

/** 尺寸档顺序（右下角滑杆用），小 → 大 */
export const BLOCK_SIZE_ORDER: readonly BlockSize[] = ["xs", "sm", "md", "lg", "xl"];

/** 自定义图标边长的取值范围，单位 px */
export const BLOCK_IMG_MIN = 24;
export const BLOCK_IMG_MAX = 160;

/**
 * 自定义尺寸档的度量：格高、列宽、内边距都跟着图标边长走
 *
 * 口径与五档预设一致 —— 格高 = 图标 + 上下内边距 + 24，列最小宽再小一点，
 * 字号固定用 body 那一档的小号。
 *
 * - `img`: 图标边长，单位 px，超出 24–160 会被夹到边界
 *
 * # 返回值
 *
 * 可直接交给网格的度量
 */
export function customBlockMetrics(img: number): BlockSizeMetrics {
  const side = Math.min(Math.max(Math.round(img), BLOCK_IMG_MIN), BLOCK_IMG_MAX);
  const pad = Math.min(Math.max(Math.round(side * 0.18), 6), 16);
  return {
    minCol: side + pad * 2 + 16,
    img: side,
    cell: side + pad * 2 + 24,
    gap: 10,
    pad,
    font: 11.5,
  };
}

/**
 * 判断任意值是不是合法的尺寸档
 *
 * - `v`: 待判断的值，来自本地存储等不可信来源
 *
 * # 返回值
 *
 * 命中三档之一时为 `true`
 */
export function isBlockSize(v: unknown): v is BlockSize {
  return v === "xs" || v === "sm" || v === "md" || v === "lg" || v === "xl";
}

/**
 * 玩家皮肤分组的原始 id
 *
 * 值沿用 crate 里的 `playerSkin`，`block/skin.rs` 已把它写进 `block.json` 的渲染结果，
 * 改名会让旧数据对不上，**只改显示文案**为「玩家皮肤」。
 */
export const SKIN_CAT = "playerSkin";
