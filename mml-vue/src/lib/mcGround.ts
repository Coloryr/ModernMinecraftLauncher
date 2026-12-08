// 地表：草皮起伏、泥土厚薄、一处水塘与沙岸
//
// 每列定一个地表行号（噪声压出起伏），再随机挖一处水塘：水塘那几列下沉 1–3 格，
// 水面和两岸齐平，塘底与两岸铺沙，塘底再往下才是泥土。

import { mulberry32, noise2 } from "./mcNoise";

/** 生成好的地表 */
export interface McGround {
  /** 每列地表块所在行（草或沙） */
  surface: number[];
  /** 每列地表与下面各铺几格沙，0 表示不是沙地 */
  sand: number[];
  /** 每列水从第几行开始，-1 表示没有水 */
  waterFrom: number[];
  /** 每列水到第几行结束（含），-1 表示没有水 */
  waterTo: number[];
  /** 每列泥土厚度，3–5 格 */
  dirt: number[];
}

/**
 * 生成地表
 *
 * - `seed`: 种子，同一个种子地表完全一样
 * - `cols`: 列数
 * - `base`: 地表基准行号
 *
 * # 返回值
 *
 * 见 [`McGround`]
 */
export function generateGround(seed: number, cols: number, base: number): McGround {
  const rand = mulberry32(seed);
  const surface = Array.from({ length: cols }, (_, col) =>
    base + Math.round((noise2(col * 0.22, 0.7, seed) - 0.5) * 4),
  );
  // 草皮下面固定 4 格泥土，整条底边是一条平线
  const dirt = new Array<number>(cols).fill(4);
  const sand = new Array<number>(cols).fill(0);
  const waterFrom = new Array<number>(cols).fill(-1);
  const waterTo = new Array<number>(cols).fill(-1);

  // 一处水塘：宽度、水深都随机；水面取同一行，塘底整体下沉，水面才是平的
  const depth = 1 + Math.floor(rand() * 3);
  const width = 4 + Math.floor(rand() * 4);
  const start = 3 + Math.floor(rand() * Math.max(1, cols - width - 6));
  const end = Math.min(cols, start + width);
  // 水面高度取这一段最高的那一列；塘边的沙沿也压到这个高度，水才不会漫出去
  let level = surface[start];
  for (let col = start; col < end; col += 1) level = Math.max(level, surface[col]);
  for (let col = start; col < end; col += 1) {
    waterFrom[col] = level;
    waterTo[col] = level + depth - 1;
    surface[col] = level + depth;
    sand[col] = 3;
  }
  // 两岸各一格做成沙沿，高度和水面齐平
  if (start - 1 >= 0) {
    surface[start - 1] = level;
    sand[start - 1] = 1;
  }
  if (end < cols) {
    surface[end] = level;
    sand[end] = 1;
  }
  return { surface, sand, waterFrom, waterTo, dirt };
}
