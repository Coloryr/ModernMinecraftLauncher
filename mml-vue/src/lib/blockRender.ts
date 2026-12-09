// 方块渲染：拿方块贴图在 canvas 上画等距立方体
//
// 三面各贴一次图，再按面压一层黑当明暗（顶最亮、右最暗），观感与启动器里 /block 的渲染图一致。
// 贴图走 mml-image 的 block2d（顶面 / 侧面），最近邻缩放，放大后仍是像素块。

import { loadCanvasImage } from "./canvasImage";

/** 一个方块要用的两份贴图 */
export interface BlockTextures {
  /** 顶面贴图 */
  top: HTMLImageElement;
  /** 侧面贴图 */
  side: HTMLImageElement;
}

/** 占位用的方块：原版草方块，与实例列表的占位图同一块 */
export const PLACEHOLDER_BLOCK_ID = "minecraft:grass_block";

/** 年度报告底图用的方块：草方块做地表、石头与深板岩做剖面、原木与树叶做树 */
export const WORLD_BLOCK_IDS = {
  /** 地表草方块 */
  grass: "minecraft:grass_block",
  /** 地表下第一层 */
  dirt: "minecraft:dirt",
  /** 更深处的整片石头 */
  stone: "minecraft:stone",
  /** 石头里的闪长岩团 */
  diorite: "minecraft:diorite",
  /** 石头里的花岗岩团 */
  granite: "minecraft:granite",
  /** 石头里的安山岩团 */
  andesite: "minecraft:andesite",
  /** 石头下面的深板岩 */
  deepslate: "minecraft:deepslate",
  /** 橡木树干 */
  log: "minecraft:oak_log",
  /** 橡木树冠 */
  leaves: "minecraft:oak_leaves",
  /** 白桦树干 */
  birchLog: "minecraft:birch_log",
  /** 白桦树冠 */
  birchLeaves: "minecraft:birch_leaves",
  /** 湖底与水边的沙滩 */
  sand: "minecraft:sand",
  /** 水 */
  water: "minecraft:water",
  /** 煤 */
  coal: "minecraft:coal_ore",
  /** 铜 */
  copper: "minecraft:copper_ore",
  /** 铁 */
  iron: "minecraft:iron_ore",
  /** 金 */
  gold: "minecraft:gold_ore",
  /** 红石 */
  redstone: "minecraft:redstone_ore",
  /** 青金石 */
  lapis: "minecraft:lapis_ore",
  /** 钻石 */
  diamond: "minecraft:diamond_ore",
  /** 最底下几行基岩 */
  bedrock: "minecraft:bedrock",
} as const;

/** 底图世界的一张贴图；缺哪张就少画哪块 */
export type WorldTextures = Partial<Record<keyof typeof WORLD_BLOCK_IDS, HTMLImageElement>>;
/** 三面压黑的浓度：顶面不压、左侧、右侧 */
const SHADE = { top: 0, left: 0.22, right: 0.42 };

/**
 * 拉一个方块某个面的贴图
 *
 * - `id`: 方块 ID，带 `minecraft:` 前缀，如 `minecraft:grass_block`
 * - `face`: `top` / `side` / `bottom`
 * - `base`: mml-image 协议前缀，见 `cachedImageBase()`
 * - `version`: 渲染版本号，拼成 `?v=` 破浏览器缓存；空串不带
 *
 * # 返回值
 *
 * 解码好的贴图；没渲染过该方块、协议不可用或解码失败时返回 null
 */
export async function loadBlockFace(
  id: string,
  face: string,
  base: string,
  version = "",
): Promise<HTMLImageElement | null> {
  if (!id || !base) return null;
  // 重渲染后文件变了、地址没变，不带版本参数会一直拿浏览器里的旧图
  const query = version ? "?v=" + encodeURIComponent(version) : "";
  return loadCanvasImage(base + "/block2d/" + face + "/" + id + query);
}

/**
 * 拉一个方块的顶面与侧面贴图
 *
 * - `id` / `base` / `version`: 见 [`loadBlockFace`]
 *
 * # 返回值
 *
 * 两张图都拿到时返回 [`BlockTextures`]；缺一张时返回 null
 */
export async function loadBlockTextures(
  id: string,
  base: string,
  version = "",
): Promise<BlockTextures | null> {
  const [top, side] = await Promise.all([
    loadBlockFace(id, "top", base, version),
    loadBlockFace(id, "side", base, version),
  ]);
  return top && side ? { top, side } : null;
}

/**
 * 拉底图世界要用的整组侧面贴图
 *
 * 缺的方块直接跳过，不至于少一张就整张底图没有。
 *
 * - `base` / `version`: 见 [`loadBlockFace`]
 *
 * # 返回值
 *
 * 拿到的贴图；一张都没有时是空对象，底图退回纯色
 */
export async function loadWorldTextures(base: string, version = ""): Promise<WorldTextures> {
  const keys = Object.keys(WORLD_BLOCK_IDS) as (keyof typeof WORLD_BLOCK_IDS)[];
  const list = await Promise.all(
    keys.map((key) => loadBlockFace(WORLD_BLOCK_IDS[key], "side", base, version)),
  );
  const out: WorldTextures = {};
  keys.forEach((key, i) => {
    const img = list[i];
    if (img) out[key] = img;
  });
  return out;
}

/**
 * 画一个等距方块
 *
 * 方块铺满 `size` × `size` 的方框：顶面菱形占上一半，左右两面各半宽、占下一半。
 *
 * - `ctx`: 画布上下文
 * - `x` / `y`: 方框左上角
 * - `size`: 方框边长，单位 px
 * - `faces`: 见 [`BlockTextures`]
 * - `alpha`: 整体不透明度，默认 1
 */
export function drawIsoBlock(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  faces: BlockTextures,
  alpha = 1,
): void {
  const half = size / 2;
  const quarter = size / 4;
  const cx = x + half;
  const cy = y + quarter;
  ctx.save();
  ctx.globalAlpha = alpha;
  // 贴图按像素放大，与游戏里一致
  ctx.imageSmoothingEnabled = false;
  // 顶面：从菱形左顶点起，u 向右下、v 向右上
  drawFace(ctx, faces.top, cx - half, cy, half, quarter, half, -quarter, SHADE.top);
  // 左面：同一左顶点起，u 向右下、v 垂直向下
  drawFace(ctx, faces.side, cx - half, cy, half, quarter, 0, size / 2, SHADE.left);
  // 右面：从菱形下顶点起，u 向右上、v 垂直向下
  drawFace(ctx, faces.side, cx, cy + quarter, half, -quarter, 0, size / 2, SHADE.right);
  ctx.restore();
}

/**
 * 把一张贴图铺到一条平行四边形上，再压一层黑做明暗
 *
 * - `ox` / `oy`: 平行四边形原点，贴图左上角对应的屏幕点
 * - `ux` / `uy`: u 方向向量，整张贴图铺满一格
 * - `vx` / `vy`: v 方向向量
 * - `shade`: 压黑浓度 0 到 1
 */
function drawFace(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  ox: number,
  oy: number,
  ux: number,
  uy: number,
  vx: number,
  vy: number,
  shade: number,
): void {
  ctx.save();
  // 单位方框 → 平行四边形，正好铺满整张贴图
  ctx.transform(ux, uy, vx, vy, ox, oy);
  ctx.drawImage(img, 0, 0, 1, 1);
  if (shade > 0) {
    ctx.fillStyle = "rgba(0, 0, 0, " + shade + ")";
    ctx.fillRect(0, 0, 1, 1);
  }
  ctx.restore();
}
