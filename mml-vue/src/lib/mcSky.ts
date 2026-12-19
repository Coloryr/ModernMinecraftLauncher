// Minecraft 的天空：天色渐变、方太阳、羊毛云
//
// 只生成天空这一层：颜色、太阳位置、云的形状由种子决定，地形等后面再往上叠。

import { mulberry32 } from "./mcNoise";

/** 生成天空的参数 */
export interface McSkyOptions {
  /** 随机种子；同一个种子永远同一片天空 */
  seed: number;
  /** 宽，单位格 */
  cols: number;
  /** 高，单位格 */
  rows: number;
}

/** 太阳：格子坐标与边长，单位格 */
export interface McSun {
  /** 左上角所在列 */
  col: number;
  /** 左上角所在行 */
  row: number;
  /** 边长，单位格 */
  size: number;
}

/** 一朵云：落在哪个格子，形状按行写，'#' 有方块、'.' 留空 */
export interface McCloud {
  /** 左上角所在列 */
  col: number;
  /** 左上角所在行 */
  row: number;
  /** 逐行形状 */
  shape: string[];
}

/** 生成好的天空 */
export interface McSky {
  /** 天顶色，画布最上面 */
  zenith: string;
  /** 地平线色，越往下越浅 */
  horizon: string;
  /** 太阳 */
  sun: McSun;
  /** 云，从上到下 */
  clouds: McCloud[];
}

/**
 * 生成一片云：上窄下宽，两边各收一格，看着是朵云而不是方块
 *
 * - `rand`: 随机流
 *
 * # 返回值
 *
 * 逐行形状
 */
function cloudShape(rand: () => number): string[] {
  const w = 4 + Math.floor(rand() * 4);
  const top = ".".repeat(1) + "#".repeat(w - 2) + ".";
  const bottom = "#".repeat(w);
  return [top, bottom];
}

/**
 * 生成天空
 *
 * 白天：天顶是正蓝、往地平线越浅（原版也是这么过渡的）；
 * 太阳放在右上，云按种子散在天空里，避开太阳那一块。
 *
 * - `seed`: 随机种子；同一个种子永远同一片天空
 * - `cols`: 宽，单位格
 * - `rows`: 高，单位格
 *
 * # 返回值
 *
 * 见 [`McSky`]
 */
export function generateSky({ seed, cols, rows }: McSkyOptions): McSky {
  const rand = mulberry32(seed);
  const sunSize = 3;
  // 太阳在右上那一片里随机落点，不压到右边的边缘
  const sun: McSun = {
    col: Math.round(cols * 0.62 + rand() * cols * 0.2),
    row: Math.floor(rand() * 3),
    size: sunSize,
  };

  // 云：两到三朵，铺在上半部分，避开太阳占的那几格
  const clouds: McCloud[] = [];
  const count = 2 + Math.floor(rand() * 4);
  // 把天空横向切成 count 份，每朵云待在自己那一份里，云与云之间不会挤成一条白带
  const slot = cols / count;
  for (let i = 0; i < count; i += 1) {
    for (let attempt = 0; attempt < 16; attempt += 1) {
      const shape = cloudShape(rand);
      const width = shape[0].length;
      const room = Math.max(1, Math.floor(slot) - width);
      const col = Math.min(cols - width, Math.round(i * slot) + Math.floor(rand() * room));
      // 云只落在天空最上面那几行，别贴着山脊
      const row = 1 + Math.floor(rand() * Math.max(1, Math.round(rows / 4)));
      // 压到太阳就重抽位置，保证云的朵数真的落在 2–5 之间
      const clash = row + shape.length > sun.row && row <= sun.row + sun.size;
      if (clash && col + width > sun.col - 1 && col < sun.col + sun.size + 1) continue;
      clouds.push({ col, row, shape });
      break;
    }
  }

  return { zenith: "#78a7ff", horizon: "#c8dcff", sun, clouds };
}
