// 远景：天际线以下的一层层远山剪影
//
// 只出每列的山脊行号，颜色分层给，越远越浅（和天色混在一起）；
// 山脊由种子 + 值噪声压出来，换种子就是另一片山。

import { noise2 } from "./mcNoise";

/** 一层远山 */
export interface McHillLayer {
  /** 每列的山脊行号，0 在最上 */
  profile: number[];
  /** 剪影色 */
  color: string;
}

/**
 * 一行山脊：值噪声压出起伏，取整成格子，天然是方块状的坡
 *
 * - `seed`: 种子
 * - `cols`: 列数
 * - `base`: 基准行号
 * - `amp`: 起伏幅度，单位格
 * - `freq`: 噪声频率，越小坡越宽
 *
 * # 返回值
 *
 * 每列的山脊行号
 */
function ridge(seed: number, cols: number, base: number, amp: number, freq: number): number[] {
  return Array.from({ length: cols }, (_, col) =>
    Math.round(base - (noise2(col * freq, 0.5, seed) - 0.5) * 2 * amp),
  );
}

/**
 * 生成远景的几层山
 *
 * 从远到近三层：最远的一层最浅、几乎和天色融在一起，最近的一层最深；
 * 三层用不同的种子、幅度与频率，山脊不会重样。
 *
 * - `seed`: 种子
 * - `cols`: 列数
 * - `base`: 山脚基准行号，天际线就在这一行附近
 *
 * # 返回值
 *
 * 从远到近的几层，见 [`McHillLayer`]
 */
export function generateFarHills(seed: number, cols: number, base: number): McHillLayer[] {
  return [
    { color: "#bcd4e4", profile: ridge(seed + 1, cols, base - 1, 1.8, 0.075) },
    { color: "#a2c0cb", profile: ridge(seed + 2, cols, base + 1, 1.5, 0.11) },
    { color: "#84a9a4", profile: ridge(seed + 3, cols, base + 3, 1.2, 0.16) },
  ];
}
