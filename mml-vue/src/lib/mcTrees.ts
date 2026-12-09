// 地表的树：橡木与白桦，树干高度与数量按这套底图的口径定
//
// 树干 2–5 格随机；一幅图里长 2–6 棵，每棵按一条随机出来的白桦占比决定是橡木还是白桦，
// 所以「几棵、几种、各几棵」每次都不同。树冠沿用原版 BlobFoliagePlacer 的四层（半宽 1/1/2/2）。

import { hash2 } from "./mcNoise";

/** 树种 */
export type McTreeKind = "oak" | "birch";

/** 一棵树 */
export interface McTree {
  /** 树干所在列 */
  col: number;
  /** 树根行，即地表草方块那一行 */
  base: number;
  /** 树干高度，单位格，不含树冠 */
  trunk: number;
  /** 树种 */
  kind: McTreeKind;
}

/** 树干高度区间，两端都取得到：2–5 格 */
export const TRUNK_HEIGHT: [number, number] = [2, 5];

/**
 * 一棵树的树冠每层半宽，从树冠顶往下
 *
 * 干高 4 以上用原版 BlobFoliagePlacer 的四层（1/1/2/2，顶上两层 3 格、下面两层 5 格）；
 * 干只有 2–3 格时全给四层会盖成一顶大帽子，按干高减层，看着才是小树。
 *
 * - `trunk`: 树干高度，单位格
 *
 * # 返回值
 *
 * 从树冠顶到树冠底的半宽
 */
export function canopyOf(trunk: number): number[] {
  if (trunk >= 4) return [1, 1, 2, 2];
  if (trunk === 3) return [1, 1, 2];
  // 干只有 2 格时冠也收到 3 格宽，不然就是一根短杆顶着一顶大帽子
  return [1, 1];
}

/** 一幅底图上最少长几棵树 */
const TREE_MIN = 2;
/** 一幅底图上最多长几棵树 */
const TREE_MAX = 6;
/** 白桦占比的取值范围：每个世界在这段里随机取一个，两种树的数量配比就不同 */
const BIRCH_MIN = 0.15;
const BIRCH_MAX = 0.85;
/** 两棵树之间至少隔几列：树冠最宽 5 格，隔 4 列还会碰上，隔 5 列才各长各的 */
const TREE_GAP = 5;

/**
 * 生成地表的树
 *
 * 先把整幅宽度均分成 `count` 段，每段里随机落一棵，落在干地上才保留；
 * 树种按这个世界的白桦占比取，树干高度在 2–5 格之间取。
 *
 * - `seed`: 种子
 * - `cols`: 列数
 * - `surface`: 每列地表行号，见 `generateGround`
 * - `dry`: 判断某列是不是干地（没水、没沙）
 *
 * # 返回值
 *
 * 按列排好的树，见 [`McTree`]
 */
export function generateTrees(
  seed: number,
  cols: number,
  surface: number[],
  dry: (col: number) => boolean,
): McTree[] {
  const count = TREE_MIN + Math.floor(hash2(1, 0, seed) * (TREE_MAX - TREE_MIN + 1));
  const birch = BIRCH_MIN + hash2(2, 0, seed) * (BIRCH_MAX - BIRCH_MIN);
  const trees: McTree[] = [];
  const slot = cols / count;
  for (let index = 0; index < count; index += 1) {
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const col = Math.round(index * slot + 1 + hash2(index, attempt + 3, seed) * (slot - 2));
      if (col < 3 || col >= cols - 3) continue;
      if (!dry(col)) continue;
      if (trees.some((tree) => Math.abs(tree.col - col) < TREE_GAP)) continue;
      const kind: McTreeKind = hash2(col, 1, seed) < birch ? "birch" : "oak";
      const [min, max] = TRUNK_HEIGHT;
      const trunk = min + Math.floor(hash2(col, 2, seed) * (max - min + 1));
      trees.push({ col, base: surface[col], trunk, kind });
      break;
    }
  }
  return trees;
}