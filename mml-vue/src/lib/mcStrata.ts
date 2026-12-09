// 地下分层：泥土下面的石头、深板岩、矿脉与最底下的基岩
//
// 只出每列的深板岩起始行、基岩起始行与矿脉格子；贴图怎么铺交给绘制方。

import { mulberry32, noise2 } from "./mcNoise";

/** 矿脉种类，取值为底图用到的那几种矿 */
export type McOreKind = "coal" | "iron" | "gold" | "redstone" | "diamond";

/** 一格矿 */
export interface McOre {
  /** 所在列 */
  col: number;
  /** 所在行 */
  row: number;
  /** 矿种 */
  kind: McOreKind;
}

/** 石头里夹杂的一团别的东西 */
export interface McPocket {
  /** 所在列 */
  col: number;
  /** 所在行 */
  row: number;
  /** 团块种类：泥土团或砾石团 */
  kind: "dirt" | "gravel";
}

/** 生成好的地下分层 */
export interface McStrata {
  /** 每列深板岩从第几行开始，往下到基岩 */
  deepslate: number[];
  /** 基岩从第几行开始，一直到画布底 */
  bedrock: number;
  /** 矿脉格子，按生成顺序排 */
  ores: McOre[];
  /** 泥土团与砾石团，压在石头里让整片灰不那么单调 */
  pockets: McPocket[];
}

/** 各矿种的深度区间：按「石头顶到基岩顶」的比例取，越往下越贵 */
const ORE_DEPTH: Record<McOreKind, [number, number]> = {
  coal: [0.02, 0.62],
  iron: [0.08, 0.72],
  gold: [0.42, 0.92],
  redstone: [0.5, 0.98],
  diamond: [0.62, 1],
};

/** 每种矿的脉数：整张底图够看就行，铺太满像贴图测试 */
const ORE_VEINS: Record<McOreKind, number> = {
  coal: 7,
  iron: 6,
  gold: 3,
  redstone: 3,
  diamond: 2,
};

/**
 * 生成地下分层
 *
 * 深板岩的起始行用噪声压出起伏，与地表一样不是一条直线；
 * 矿脉按深度区间随机落点，每脉 1 到 3 格。
 *
 * - `seed`: 种子
 * - `cols`: 列数
 * - `top`: 石头从第几行开始，即泥土下面第一行
 * - `rows`: 画布总行数
 *
 * # 返回值
 *
 * 见 [`McStrata`]
 */
export function generateStrata(seed: number, cols: number, top: number, rows: number): McStrata {
  const rand = mulberry32(seed);
  // 最下两行留给基岩
  const bottom = rows - 2;
  const deepslate = Array.from({ length: cols }, (_, col) => {
    const noise = (noise2(col * 0.32, 1.7, seed) - 0.5) * 8;
    const row = Math.round(top + (bottom - top) * 0.62 + noise);
    return Math.min(bottom - 1, Math.max(top + 5, row));
  });
  const ores: McOre[] = [];
  (Object.keys(ORE_VEINS) as McOreKind[]).forEach((kind) => {
    const [from, to] = ORE_DEPTH[kind];
    for (let vein = 0; vein < ORE_VEINS[kind]; vein += 1) {
      const col = 1 + Math.floor(rand() * Math.max(1, cols - 3));
      const row = Math.round(top + (bottom - top) * (from + rand() * (to - from)));
      const cells = 1 + Math.floor(rand() * 3);
      for (let i = 0; i < cells; i += 1) {
        ores.push({
          col: Math.min(cols - 1, Math.max(0, col + Math.round((rand() - 0.5) * 2))),
          row: Math.min(bottom - 1, Math.max(top, row + Math.round((rand() - 0.5) * 2))),
          kind,
        });
      }
    }
  });
  const pockets: McPocket[] = [];
  const addPockets = (kind: McPocket["kind"], count: number) => {
    for (let vein = 0; vein < count; vein += 1) {
      const col = 1 + Math.floor(rand() * Math.max(1, cols - 3));
      const row = top + 4 + Math.floor(rand() * Math.max(1, bottom - top - 10));
      const cells = 3 + Math.floor(rand() * 4);
      for (let i = 0; i < cells; i += 1) {
        pockets.push({
          col: Math.min(cols - 1, Math.max(0, col + Math.round((rand() - 0.5) * 2))),
          row: Math.min(bottom - 1, Math.max(top, row + Math.round((rand() - 0.5) * 2))),
          kind,
        });
      }
    }
  };
  addPockets("dirt", 3);
  addPockets("gravel", 3);
  return { deepslate, bedrock: rows - 2, ores, pockets };
}
