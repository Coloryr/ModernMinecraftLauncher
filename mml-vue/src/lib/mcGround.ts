// 地表：草皮起伏、泥土厚薄、一处水塘与沙岸
//
// 每列定一个地表行号（噪声压出起伏），再随机挖一处水塘：塘底比水面低 1–3 格，
// 水面和两岸齐平；塘边浅、中间深，塘底铺一格沙。
//
// 这是海报的美术处理，不是照搬游戏生成：1.18 起水塘已不是独立地物，而是地形低于
// 局部水位的地方被水填满，形状随地形走，没有固定的碗形或沙底。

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
 * - `pondSeed`: 水塘的种子，缺省跟 `seed` 一样；换个值只挪水塘，地表不动
 *
 * # 返回值
 *
 * 见 [`McGround`]
 */
export function generateGround(seed: number, cols: number, base: number, pondSeed = seed): McGround {
  // 水塘单独一条随机流：位置、宽度与水深可以跟地表分开取值
  const pond = mulberry32(pondSeed);
  const surface = Array.from({ length: cols }, (_, col) =>
    base + Math.round((noise2(col * 0.22, 0.7, seed) - 0.5) * 4),
  );
  // 草皮下面的泥土 3–5 格，按噪声起伏，剖面不会是一条等厚的带子
  const dirt = Array.from({ length: cols }, (_, col) =>
    3 + Math.round(noise2(col * 0.5, 3.3, seed) * 2),
  );
  const sand = new Array<number>(cols).fill(0);
  const waterFrom = new Array<number>(cols).fill(-1);
  const waterTo = new Array<number>(cols).fill(-1);

  // 一处水塘：宽度、水深都随机；水面取同一行，塘底整体下沉，水面才是平的
  const depth = 2 + Math.floor(pond() * 2);
  const width = 5 + Math.floor(pond() * 4);
  // 左右各留 2 列，水塘可以落在任意一段，不会总是同一个位置
  const start = 2 + Math.floor(pond() * Math.max(1, cols - width - 4));
  const end = Math.min(cols, start + width);
  // 水面取这一段最低的那一列，水塘不会浮在比两岸还高的地方；两岸的沙沿也压到这个高度
  let level = surface[start];
  for (let col = start; col < end; col += 1) level = Math.min(level, surface[col]);
  for (let col = start; col < end; col += 1) {
    // 岸边只深一格，越往中间越深：剖面是台阶状的洼地，不是方槽
    const edge = Math.min(col - start, end - 1 - col);
    // 再叠一点噪声，池底不会是一条对称的斜坡，看着像自然生成的水洼
    const wobble = noise2(col * 0.9, 5.5, pondSeed) > 0.62 ? 1 : 0;
    const deep = Math.max(1, Math.min(depth, 1 + edge + wobble));
    const floor = level + deep;
    surface[col] = floor;
    waterFrom[col] = level;
    waterTo[col] = floor - 1;
    // 塘底铺一格沙，下面是泥土；再往下是石头
    sand[col] = 1;
    // 泥土按挖掉的那几格变薄：石头线保持平，水塘底下不会坠着一坨土
    dirt[col] = Math.max(0, dirt[col] - deep);
  }
  // 岸边向外两列压成缓坡：一格一格升上去，别在水边立一道垂直土墙
  for (let k = 1; k <= 2; k += 1) {
    const left = start - k;
    if (left >= 0) surface[left] = Math.min(surface[left], level + k - 1);
    const right = end + k - 1;
    if (right < cols) surface[right] = Math.min(surface[right], level + k - 1);
  }
  return { surface, sand, waterFrom, waterTo, dirt };
}
