// 世界生成用得到的随机与噪声：种子出随机流、格点哈希、二维值噪声

/**
 * 线性同余随机数
 *
 * - `seed`: 种子
 *
 * # 返回值
 *
 * 每次调用返回 0 到 1 之间的数
 */
export function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * 格点哈希：同一个坐标永远同一个值
 *
 * - `x` / `y`: 格点坐标
 * - `seed`: 种子
 *
 * # 返回值
 *
 * 0 到 1 之间的小数
 */
export function hash2(x: number, y: number, seed: number): number {
  let h = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(seed, 1274126177);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

/**
 * 二维值噪声：格点取哈希，格内三次平滑插值
 *
 * - `x` / `y`: 采样坐标，单位格
 * - `seed`: 种子
 *
 * # 返回值
 *
 * 0 到 1 之间的小数
 */
export function noise2(x: number, y: number, seed: number): number {
  const xi = Math.floor(x);
  const yi = Math.floor(y);
  const xf = x - xi;
  const yf = y - yi;
  const u = xf * xf * (3 - 2 * xf);
  const v = yf * yf * (3 - 2 * yf);
  const a = hash2(xi, yi, seed);
  const b = hash2(xi + 1, yi, seed);
  const c = hash2(xi, yi + 1, seed);
  const d = hash2(xi + 1, yi + 1, seed);
  return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v;
}
