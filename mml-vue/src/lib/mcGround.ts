// 地表：照原版「一个区块的一列」来做 —— 高度由多层噪声叠出来，起伏大小由侵蚀决定；
// 水不是单独挖的塘，而是一条水平水位线：地形低于水位的地方自然积水（原版的海平面 / 含水层）。

import { noise2 } from "./mcNoise";

/** 生成好的地表 */
export interface McGround {
  /** 每列地表块所在行：干地是草方块，水里是湖底第一格 */
  surface: number[];
  /** 每列水从第几行开始，-1 表示没有水 */
  waterFrom: number[];
  /** 每列水到第几行结束（含），-1 表示没有水 */
  waterTo: number[];
  /** 每列地表块下面的泥土厚度，单位格 */
  dirt: number[];
  /** 每列有几格沙：水边两格与湖底一格 */
  sand: number[];
}

/** 起伏幅度，单位格：平原一档，上下各 3 格 */
const AMP = 3;
/** 起伏增益：fbm 归一化后实际只跑到 ±0.18，乘 5.5 才吃满 ±1 */
const GAIN = 5.5;

/** 值噪声叠三层：低频定大形，中频给坡，高频给碎坡 */
function relief(col: number, seed: number): number {
  let sum = 0;
  let amp = 1;
  let freq = 1;
  let norm = 0;
  for (let i = 0; i < 3; i += 1) {
    sum += (noise2(col * 0.12 * freq, 0.5, seed + i * 131) - 0.5) * 2 * amp;
    norm += amp;
    amp *= 0.5;
    freq *= 2;
  }
  return sum / norm;
}

/**
 * 生成地表
 *
 * - `seed`: 种子，同一个种子地表完全一样
 * - `cols`: 列数
 * - `base`: 地表基准行号
 * - `seaRow`: 水位所在行，地形比它低就积水
 *
 * # 返回值
 *
 * 见 [`McGround`]
 */
export function generateGround(seed: number, cols: number, base: number, seaRow = base + 1): McGround {
  const surface = Array.from({ length: cols }, (_, col) => {
    // 侵蚀：这个值越小越起伏，相当于原版 erosion 低的那一档
    const erosion = noise2(col * 0.055, 0.5, seed + 23);
    const local = AMP * (0.45 + 0.9 * (1 - erosion));
    const wave = Math.max(-1, Math.min(1, relief(col, seed) * GAIN));
    // 相邻列的细节，避免整段像一块平台
    const detail = (noise2(col * 0.9, 2.2, seed) - 0.5) * 0.7;
    return base + Math.round(Math.max(-1, Math.min(1, wave)) * local + detail);
  });
  // 相邻两列最多差 2 格：取整后偶尔会掉三四格，像一堵土墙而不是坡
  for (let col = 1; col < cols; col += 1) {
    const step = surface[col] - surface[col - 1];
    if (step > 2) surface[col] = surface[col - 1] + 2;
    if (step < -2) surface[col] = surface[col - 1] - 2;
  }
  // 草皮下面的泥土 3–4 格
  const dirt = Array.from({ length: cols }, (_, col) =>
    3 + (noise2(col * 0.4, 3.3, seed) > 0.55 ? 1 : 0),
  );
  for (let col = 1; col < cols - 1; col += 1) {
    const window = [dirt[col - 1], dirt[col], dirt[col + 1]].sort((a, b) => a - b);
    dirt[col] = window[1];
  }

  // 水位线：地形低于水位的列从水位淹到地表，形成水面平整的水塘
  const waterFrom = new Array<number>(cols).fill(-1);
  const waterTo = new Array<number>(cols).fill(-1);
  const sand = new Array<number>(cols).fill(0);
  for (let col = 0; col < cols; col += 1) {
    if (surface[col] <= seaRow) continue;
    waterFrom[col] = seaRow;
    waterTo[col] = surface[col] - 1;
    sand[col] = 1;
  }
  // 水两侧各两格沙，压到水位这一行：沙把水包起来，且与草皮齐平
  for (let col = 0; col < cols; col += 1) {
    if (waterFrom[col] >= 0) continue;
    const near =
      (col > 0 && waterFrom[col - 1] >= 0) ||
      (col > 1 && waterFrom[col - 2] >= 0) ||
      (col + 1 < cols && waterFrom[col + 1] >= 0) ||
      (col + 2 < cols && waterFrom[col + 2] >= 0);
    if (!near) continue;
    // 水边那一圈压到水位，沙与草皮齐平；再往外一格保持原地面
    if (surface[col] >= seaRow - 1) {
      surface[col] = seaRow;
      sand[col] = 1;
    }
  }
  return { surface, waterFrom, waterTo, dirt, sand };
}