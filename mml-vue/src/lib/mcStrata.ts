// 地下：石头、深板岩、矿脉、洞穴与基岩，按原版的参数排布
//
// 矿物照原版 ore feature 的表：每种矿有自己的团数、格数与深度区间，
// 洞穴用两套噪声：低频的掏成洞室，两条噪声同时接近中值的连成隧道。

import { hash2, mulberry32, noise2, perlin1 } from "./mcNoise";

/** 石头里的一处异色岩种类 */
export type McRockKind = "diorite" | "granite" | "andesite";

/** 一格异色岩 */
export interface McRock {
  /** 所在列 */
  col: number;
  /** 所在行 */
  row: number;
  /** 岩种 */
  kind: McRockKind;
}

/** 矿种 */
export type McOreKind = "coal" | "copper" | "iron" | "gold" | "redstone" | "diamond" | "lapis";

/** 一格矿 */
export interface McOre {
  /** 所在列 */
  col: number;
  /** 所在行 */
  row: number;
  /** 矿种 */
  kind: McOreKind;
}

/** 生成好的地下分层 */
export interface McStrata {
  /** 每列深板岩从第几行开始，往下到基岩 */
  deepslate: number[];
  /** 石到深板岩过渡带的半高，单位格 */
  band: number;
  /** 基岩层从第几行开始：原版是最底下的 5 层 */
  bedrock: number;
  /** 基岩里的缺口：上面四层偶尔缺一格，最底下一层是整片 */
  bedrockHoles: Set<string>;
  /** 矿脉格子 */
  ores: McOre[];
  /** 洞穴格子，键为 `列:行`，绘制时跳过 */
  caves: Set<string>;
  /** 异色岩格子 */
  rocks: McRock[];
}

/** 三种异色岩 */
const ROCK_KINDS: McRockKind[] = ["diorite", "granite", "andesite"];
/** 石与深板岩的过渡带高度，单位格；原版是 Y=8 到 Y=0 这 8 格 */
const TRANSITION = 8;

/**
 * 矿脉配方：每种矿一团几格、整幅放几次、占地下多深的那一段
 *
 * 次数按原版「每区块尝试次数」折算：这幅图约 2.25 个区块宽。
 */
const ORES: { kind: McOreKind; tries: number; min: number; max: number; from: number; to: number }[] = [
  { kind: "coal", tries: 14, min: 3, max: 5, from: 0.05, to: 0.9 },
  { kind: "copper", tries: 10, min: 3, max: 5, from: 0.15, to: 0.8 },
  { kind: "iron", tries: 8, min: 2, max: 4, from: 0.3, to: 0.95 },
  { kind: "gold", tries: 3, min: 2, max: 3, from: 0.55, to: 0.95 },
  { kind: "redstone", tries: 4, min: 2, max: 4, from: 0.75, to: 1 },
  { kind: "lapis", tries: 3, min: 2, max: 3, from: 0.6, to: 0.95 },
  { kind: "diamond", tries: 2, min: 2, max: 3, from: 0.8, to: 1 },
];

/**
 * 这一格算不算深板岩
 *
 * 每列只有一个分界行：上面是石头、下面是深板岩，交界是连着起伏的一片。
 *
 * - `strata`: 见 [`McStrata`]
 * - `col`: 格子所在列
 * - `row`: 格子所在行
 *
 * # 返回值
 *
 * true 表示这一格铺深板岩
 */
export function deepslateAt(strata: McStrata, col: number, row: number): boolean {
  return row >= strata.deepslate[col];
}

/**
 * 洞穴的键
 *
 * - `col`: 格子所在列
 * - `row`: 格子所在行
 *
 * # 返回值
 *
 * `列:行` 形式的字符串键
 */
export function cellKey(col: number, row: number): string {
  return col + ":" + row;
}

/**
 * 生成地下分层
 *
 * - `seed`: 种子
 * - `cols`: 列数
 * - `top`: 石头从第几行开始，即泥土下面第一行
 * - `rows`: 画布总行数
 * - `surface`: 每列地表行号，洞穴不会挖穿地表
 *
 * # 返回值
 *
 * 见 [`McStrata`]
 */
export function generateStrata(
  seed: number,
  cols: number,
  top: number,
  rows: number,
  surface: number[],
): McStrata {
  const rand = mulberry32(seed);
  const bottom = rows - 1;
  // 深板岩的基准行：整幅同一条水平线，相当于原版的 Y=0
  const baseline = Math.round(top + (bottom - top) * 0.62);
  const deepslate = Array.from({ length: cols }, (_, col) => {
    const wave = perlin1(col * 0.12, seed + 77) * 8;
    const jitter = (hash2(col, 0, seed) - 0.5) * 0.8;
    const half = TRANSITION / 2;
    const row = Math.round(baseline + Math.max(-half, Math.min(half, wave)) + jitter);
    return Math.min(bottom - 1, Math.max(top + TRANSITION + 4, row));
  });
  // 基岩：原版是最底下的 5 层，最底下一层整片，上面四层大致平、只有零星缺口
  const bedrock = Math.max(top + 2, rows - 5);
  const bedrockHoles = new Set<string>();
  for (let col = 0; col < cols; col += 1) {
    for (let row = bedrock; row < rows - 1; row += 1) {
      if (hash2(col, row, seed + 9) < 0.12) bedrockHoles.add(cellKey(col, row));
    }
  }

  // 洞穴：低频噪声掏洞室，两条噪声同时贴中值时连成隧道
  const caves = new Set<string>();
  for (let col = 0; col < cols; col += 1) {
    // 离地表 7 格起才挖：泥土层和草皮底下不该被洞直接掏穿
    const start = Math.max(surface[col] + 7, top);
    for (let row = start; row < bedrock; row += 1) {
      // 洞室：低频噪声的「白」部分挖空，洞是一大片一大片的
      const room = noise2(col * 0.26, row * 0.26, seed + 301);
      // 隧道：两条噪声同时贴在中值附近（也就是黑白交界处）才挖，像一根细长的管子
      const tubeA = noise2(col * 0.4, row * 0.18, seed + 401);
      const tubeB = noise2(col * 0.4, row * 0.18, seed + 402);
      const tube = Math.abs(tubeA - 0.5) < 0.022 && Math.abs(tubeB - 0.5) < 0.022;
      if (room > 0.8 || tube) caves.add(cellKey(col, row));
    }
  }

  // 去掉孤立的一格洞：单独一格看着像漏画的方块，洞穴都该是连着的一片
  const lone: string[] = [];
  caves.forEach((key) => {
    const [c, r] = key.split(":").map(Number);
    const joined =
      caves.has(cellKey(c + 1, r)) ||
      caves.has(cellKey(c - 1, r)) ||
      caves.has(cellKey(c, r + 1)) ||
      caves.has(cellKey(c, r - 1));
    if (!joined) lone.push(key);
  });
  lone.forEach((key) => caves.delete(key));

  // 矿脉：按配方撒团，团内用八邻域随机连成一小坨
  const ores: McOre[] = [];
  ORES.forEach((ore) => {
    for (let i = 0; i < ore.tries; i += 1) {
      const col = 1 + Math.floor(rand() * Math.max(1, cols - 3));
      const start = Math.max(surface[col] + 2, top);
      const span = Math.max(1, bedrock - start);
      const row = start + Math.floor(span * (ore.from + rand() * (ore.to - ore.from)));
      const cells = ore.min + Math.floor(rand() * (ore.max - ore.min + 1));
      let c = col;
      let r = row;
      for (let n = 0; n < cells; n += 1) {
        if (c >= 0 && c < cols && r >= start && r < bedrock && !caves.has(cellKey(c, r))) {
          ores.push({ col: c, row: r, kind: ore.kind });
        }
        // 随机走一格：团是连着的
        if (rand() < 0.5) c = Math.max(0, Math.min(cols - 1, c + (rand() < 0.5 ? -1 : 1)));
        else r += rand() < 0.5 ? -1 : 1;
      }
    }
  });

  // 异色岩：原版 ore blob，切面上是椭圆
  const rocks: McRock[] = [];
  const growRock = (kind: McRockKind, size: number) => {
    const startCol = 4 + Math.floor(rand() * Math.max(1, cols - 8));
    const startRow = top + 8 + Math.floor(rand() * Math.max(1, (bottom - top) * 0.42));
    const rx = 1.8 + rand() * 1.6;
    const ry = Math.min(3.8, Math.max(1.4, size / (Math.PI * rx)));
    const reach = Math.ceil(Math.max(rx, ry)) + 1;
    for (let dy = -reach; dy <= reach; dy += 1) {
      for (let dx = -reach; dx <= reach; dx += 1) {
        const col = startCol + dx;
        const row = startRow + dy;
        if (col < 0 || col >= cols || row < top || row >= bedrock) continue;
        const rr = (dx * dx) / (rx * rx) + (dy * dy) / (ry * ry);
        if (rr + (hash2(col, row, seed + 41) - 0.5) * 0.18 > 1) continue;
        if (caves.has(cellKey(col, row))) continue;
        rocks.push({ col, row, kind });
      }
    }
  };
  ROCK_KINDS.forEach((kind) => {
    const count = 2 + Math.floor(rand() * 2);
    for (let index = 0; index < count; index += 1) {
      growRock(kind, 20 + Math.floor(rand() * 26));
    }
  });

  return { deepslate, band: TRANSITION, bedrock, bedrockHoles, ores, caves, rocks };
}