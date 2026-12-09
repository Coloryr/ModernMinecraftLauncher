// 地表的橡树：只出树干所在的列、树根行与高度，树冠形状由绘制方按固定规则长
//
// 树按列分段撒，段内随机；互相之间留出至少 5 列，树冠不会连成一片。

import { mulberry32 } from "./mcNoise";

/** 一棵树 */
export interface McTree {
  /** 树干所在列 */
  col: number;
  /** 树根行，即地表草方块那一行 */
  base: number;
  /** 树干高度，单位格，不含树冠 */
  trunk: number;
}

/**
 * 生成地表的树
 *
 * - `seed`: 种子
 * - `cols`: 列数
 * - `surface`: 每列地表行号，见 `generateGround`
 * - `wet`: 判断某列是不是水面，水塘里不长树
 *
 * # 返回值
 *
 * 树根从低到高排好，见 [`McTree`]
 */
export function generateTrees(
  seed: number,
  cols: number,
  surface: number[],
  wet: (col: number) => boolean,
): McTree[] {
  const rand = mulberry32(seed);
  const trees: McTree[] = [];
  const count = 3 + Math.floor(rand() * 3);
  const slot = cols / count;
  for (let i = 0; i < count; i += 1) {
    for (let attempt = 0; attempt < 12; attempt += 1) {
      const col = Math.round(i * slot + rand() * slot);
      if (col < 2 || col > cols - 3) continue;
      if (wet(col)) continue;
      if (trees.some((tree) => Math.abs(tree.col - col) < 5)) continue;
      trees.push({ col, base: surface[col], trunk: 4 + Math.floor(rand() * 3) });
      break;
    }
  }
  return trees;
}
