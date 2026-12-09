// 游玩报告（年度总结）：仿 Steam Replay 的竖版海报
//
// 版式是"一叠彩色大卡片"：深色底 + 纯色块 + 大号白字，月柱与列表放在深色卡里。
// 预览与导出是同一张 canvas，看到什么就导出什么。
//
// 颜色只从主题的强调色取色相（派生四档），其余是海报自己的深色底与白字 —— 分享图不跟着
// 窗口的明暗走，浅色主题下也是这张深色海报。

import { drawIsoBlock, type BlockTextures, type WorldTextures } from "../../lib/blockRender";
import { INSTANCE_ART, pixelArtBlocks } from "../../lib/instancePixelArt";
import { generateFarHills, type McHillLayer } from "../../lib/mcHills";
import { generateGround, type McGround } from "../../lib/mcGround";
import { generateSky, type McSky } from "../../lib/mcSky";
import { cellKey, deepslateAt, generateStrata, type McStrata } from "../../lib/mcStrata";
import { canopyOf, generateTrees, type McTree } from "../../lib/mcTrees";

/** 顶部的一个高亮数字 */
export interface ReportStat {
  /** 数值，如 1665 / 32 分钟 / 14 天 */
  value: string;
  /** 说明，如 启动次数 */
  label: string;
}

/** 分布里的一行 */
export interface ReportRow {
  /** 名称，如实例名 / 版本号 / 加载器 */
  name: string;
  /** 右侧数值，如 12.3h · 8 次 */
  value: string;
  /** 条形长度占比，0 到 1；按组内最大值取 */
  ratio: number;
}

/** 每月游玩里的一根柱子 */
export interface ReportBar {
  /** 横轴标签，如 1 到 12 */
  label: string;
  /** 柱高占比，0 到 1 */
  ratio: number;
  /** 柱顶数值，如 72.4h */
  value: string;
}

/** 榜单里的一条实例：额外带 uuid（取图标）、占全年百分比与启动次数 */
export interface ReportInstanceRow extends ReportRow {
  /** 实例 uuid，用来在 images.instances 里找图标 */
  uuid: string;
  /** 占全年时长的百分比，整数 */
  percent: number;
  /** 这一年在这个实例上的启动次数 */
  launches: number;
}

/** 一张年度报告的全部内容，字符串都已格式化好 */
export interface ReportModel {
  /** 启动器名字，如 M²L 启动器 */
  appName: string;
  /** 报告标题，如 年度游玩报告 */
  kicker: string;
  /** 玩家账户名，没有登录时为空串 */
  account: string;
  /** 年份，如 2026 */
  year: string;
  /** 封面第一行：谁的报告，如 Color_yr 的 */
  coverOwner: string;
  /** 封面第二行：大标题，如 2026 年的 M²L 回顾 */
  coverTitle: string;
  /** 封面第三行：全年时长那句 */
  coverLine: string;
  /** 封面第四行：引导语 */
  coverHint: string;
  /** 统计范围，如 全部实例 */
  scope: string;
  /** 全年时长，如 904 小时 */
  total: string;
  /** 换算，如 相当于 37.7 天 */
  equivalent: string;
  /** 头图下面那行小字，如 11 个实例 · 6 个版本 · 4 种加载器 */
  summary: string;
  /** 四个高亮块 */
  stats: ReportStat[];
  /** 最活跃的一天；这一年没有记录时为 null */
  bestDay: ReportStat | null;
  /** 每月游玩，固定 12 根 */
  months: ReportBar[];
  /** 玩得最多的实例，最多 3 条；这一年没有记录时为空数组 */
  topInstances: ReportInstanceRow[];
  /** 游戏版本分布 */
  versions: ReportRow[];
  /** 加载器分布 */
  loaders: ReportRow[];
  /** 加载器版本分布 */
  loaderVersions: ReportRow[];
  /** 各块小标题 */
  labels: {
    /** 每月游玩 */
    months: string;
    /** 玩得最多的实例 */
    topInstance: string;
    /** 游戏版本 */
    versions: string;
    /** 加载器 */
    loaders: string;
    /** 加载器版本 */
    loaderVersions: string;
    /** 占全年 */
    share: string;
    /** 启动次数 */
    launches: string;
    /** 全年时长 */
    total: string;
    /** 排名说明，如 按占全年时长排名 */
    rank: string;
  };
  /** 统计期间（到小时），如 2024-03-02 14:00 – 2026-12-08 21:30；没有记录时为空串 */
  period: string;
  /** 图片生成时间，如 生成于 2026-12-08 21:30 */
  generated: string;
  /** 这一年没有记录时的说明 */
  emptyText: string;
  /** 页脚 */
  footer: string;
}

/** 画布逻辑宽度，单位 px；导出时按 2 倍取样 */
export const REPORT_W = 1080;
/** 画布逻辑高度，单位 px */
export const REPORT_H = 2060;

/** 次要文字色 */
const MUTED = "#8b94a3";
/** 卡片上的正文色 */
const TEXT = "#f4f6fa";
/** 取样倍数：导出的图是逻辑尺寸的 2 倍，缩略看与放大看都清楚 */
const SCALE = 2;

/** 读主题里跟海报有关的两个值
 *
 * # 返回值
 *
 * 强调色（拿来派生四档色相）与正文字体
 */
function readTheme(): { accent: string; font: string } {
  const root = getComputedStyle(document.documentElement);
  const body = getComputedStyle(document.body);
  const accent = root.getPropertyValue("--accent").trim() || "#2f6fe4";
  return { accent, font: body.fontFamily || "sans-serif" };
}

/**
 * 解析 #rgb / #rrggbb
 *
 * - `value`: 颜色文本
 *
 * # 返回值
 *
 * 三个 0-255 的分量；不是十六进制颜色时返回 null
 */
function parseColor(value: string): [number, number, number] | null {
  const hex = value.trim().replace("#", "");
  const full = hex.length === 3 ? hex[0] + hex[0] + hex[1] + hex[1] + hex[2] + hex[2] : hex;
  if (full.length !== 6 || !/^[0-9a-f]{6}$/i.test(full)) return null;
  return [
    parseInt(full.slice(0, 2), 16),
    parseInt(full.slice(2, 4), 16),
    parseInt(full.slice(4, 6), 16),
  ];
}

/**
 * rgb 转 hsl
 *
 * - `rgb`: 三个 0-255 的分量
 *
 * # 返回值
 *
 * 色相 0-360、饱和度与亮度 0-1
 */
function toHsl(rgb: [number, number, number]): [number, number, number] {
  const r = rgb[0] / 255;
  const g = rgb[1] / 255;
  const b = rgb[2] / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h: number;
  if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) / 6;
  else if (max === g) h = ((b - r) / d + 2) / 6;
  else h = ((r - g) / d + 4) / 6;
  return [h * 360, s, l];
}

/**
 * 拼一条 hsl 颜色
 *
 * - `h`: 色相，单位度，自动折回 0-360
 * - `s`: 饱和度 0-1
 * - `l`: 亮度 0-1
 *
 * # 返回值
 *
 * 可直接赋给 fillStyle 的 css 颜色
 */
function hsl(h: number, s: number, l: number): string {
  const hue = ((h % 360) + 360) % 360;
  const sat = Math.round(Math.min(1, Math.max(0, s)) * 100);
  const light = Math.round(Math.min(1, Math.max(0, l)) * 100);
  return "hsl(" + hue.toFixed(0) + ", " + sat + "%, " + light + "%)";
}

/**
 * 由强调色派生四个色相
 *
 * 只取色相、饱和与亮度按深底上的白字重新定（比主题色更饱和、稍暗），
 * 换主题时整张海报跟着换色系，但始终是"深底 + 白字"的分享图口径。
 *
 * - `accent`: 主题强调色
 *
 * # 返回值
 *
 * 四个纯色：主色、偏冷、偏暖、再远一档
 */
function paletteOf(accent: string): string[] {
  const rgb = parseColor(accent) ?? [47, 111, 228];
  const [h] = toHsl(rgb);
  return [
    hsl(h, 0.78, 0.5),
    hsl(h + 34, 0.72, 0.5),
    hsl(h - 36, 0.7, 0.52),
    hsl(h + 66, 0.66, 0.48),
  ];
}

/** 圆角矩形路径；老内核没有 roundRect，自己拼 */
function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  const radius = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
}

/** 文字样式 */
interface TextStyle {
  /** 字号，单位 px */
  size: number;
  /** 字重 */
  weight?: number;
  /** 颜色 */
  color: string;
  /** 水平对齐，默认左对齐 */
  align?: CanvasTextAlign;
  /** 不透明度，默认 1 */
  alpha?: number;
}

/** 当前字体：drawReport 开头写进缓存，省得每行文字都去读一遍变量 */
let fontCache = "sans-serif";

/**
 * 画一段文字
 *
 * - `ctx`: 画布上下文
 * - `value`: 文本
 * - `x`: 起点横坐标，按 `align` 对齐
 * - `y`: 基线纵坐标
 * - `style`: 见 [`TextStyle`]
 *
 * # 返回值
 *
 * 这段文字按同样字号量出来的宽度，单位 px；后面要紧接着排别的文字时用它
 */
function drawText(
  ctx: CanvasRenderingContext2D,
  value: string,
  x: number,
  y: number,
  style: TextStyle,
): number {
  ctx.save();
  ctx.globalAlpha = style.alpha ?? 1;
  ctx.font = (style.weight ?? 400) + " " + style.size + "px " + fontCache;
  ctx.fillStyle = style.color;
  ctx.textAlign = style.align ?? "left";
  ctx.textBaseline = "alphabetic";
  ctx.fillText(value, x, y);
  const width = ctx.measureText(value).width;
  ctx.restore();
  return width;
}

/** 画一块填色卡片（可选描边） */
function drawCard(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  fill: string,
  radius = 28,
) {
  roundRect(ctx, x, y, w, h, radius);
  ctx.fillStyle = fill;
  ctx.fill();
}

/**
 * 画一条进度条：先铺轨道，再按占比压实心
 *
 * - `track` / `fill`: 轨道与实心的颜色
 */
function drawTrack(
  ctx: CanvasRenderingContext2D,
  track: string,
  fill: string,
  x: number,
  y: number,
  w: number,
  ratio: number,
  h = 6,
) {
  ctx.fillStyle = track;
  roundRect(ctx, x, y, w, h, h / 2);
  ctx.fill();
  if (ratio > 0) {
    ctx.fillStyle = fill;
    roundRect(ctx, x, y, Math.max(h, w * Math.min(1, ratio)), h, h / 2);
    ctx.fill();
  }
}

/**
 * 画一张圆角方图（启动器图标），没有图时用色块 + 首字兜底
 */
function drawRoundedImage(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement | null,
  x: number,
  y: number,
  size: number,
  fallback: string,
  letter: string,
) {
  ctx.save();
  roundRect(ctx, x, y, size, size, size * 0.28);
  ctx.clip();
  if (img) {
    ctx.drawImage(img, x, y, size, size);
  } else {
    ctx.fillStyle = fallback;
    ctx.fillRect(x, y, size, size);
    drawText(ctx, letter.slice(0, 1), x + size / 2, y + size / 2 + size * 0.18, {
      size: size * 0.5,
      weight: 700,
      color: TEXT,
      align: "center",
    });
  }
  ctx.restore();
}

/**
 * 画头像：方角，跟游戏里的头像一样不带圆；没有图时用色块 + 首字兜底
 */
function drawSquareImage(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement | null,
  x: number,
  y: number,
  size: number,
  fallback: string,
  label: string,
) {
  if (img) {
    ctx.drawImage(img, x, y, size, size);
  } else {
    ctx.fillStyle = fallback;
    ctx.fillRect(x, y, size, size);
    const letter = (label || "?").slice(0, 1).toUpperCase();
    drawText(ctx, letter, x + size / 2, y + size / 2 + size * 0.18, {
      size: size * 0.45,
      weight: 700,
      color: TEXT,
      align: "center",
    });
  }
  // 描一圈浅边，压在深底上不至于糊在一起
  ctx.save();
  ctx.globalAlpha = 0.3;
  ctx.strokeStyle = TEXT;
  ctx.lineWidth = 2;
  ctx.strokeRect(x + 1, y + 1, size - 2, size - 2);
  ctx.restore();
}

/**
 * 画一行可能过长的文字：超出宽度就截断并补省略号
 *
 * - `value`: 文本
 * - `x` / `y`: 起点与基线
 * - `maxW`: 允许的最大宽度，单位 px
 * - `style`: 见 [`TextStyle`]
 */
function fitText(
  ctx: CanvasRenderingContext2D,
  value: string,
  x: number,
  y: number,
  maxW: number,
  style: TextStyle,
) {
  ctx.save();
  ctx.font = (style.weight ?? 400) + " " + style.size + "px " + fontCache;
  let text = value;
  if (ctx.measureText(text).width > maxW) {
    while (text.length > 1 && ctx.measureText(text + "…").width > maxW) {
      text = text.slice(0, -1);
    }
    text += "…";
  }
  ctx.restore();
  drawText(ctx, text, x, y, style);
}

/** 占位图取实例列表那枚像素画的草方块，色块只合并一次 */
const PLACEHOLDER = INSTANCE_ART.normal;
const PLACEHOLDER_BLOCKS = pixelArtBlocks(PLACEHOLDER);

/**
 * 画实例占位图：有方块贴图就渲染成立体方块，没有才退回实例列表那枚像素画
 *
 * 像素画那层每块向外扩 0.3px：相邻色块互相压住，缩放时缝里不透出底色。
 *
 * - `x` / `y` / `size`: 图标方框
 * - `faces`: 方块贴图，可为 null
 */
function drawPlaceholder(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  faces: BlockTextures | null,
) {
  if (faces) {
    drawIsoBlock(ctx, x, y, size, faces);
    return;
  }
  const cellX = size / PLACEHOLDER.rows[0].length;
  const cellY = size / PLACEHOLDER.rows.length;
  ctx.save();
  roundRect(ctx, x, y, size, size, size * 0.22);
  ctx.clip();
  PLACEHOLDER_BLOCKS.forEach((b) => {
    ctx.fillStyle = b.fill;
    ctx.fillRect(x + b.x * cellX - 0.3, y + b.y * cellY - 0.3, b.w * cellX + 0.6, cellY + 0.6);
  });
  ctx.restore();
}

/**
 * 画一颗钻石：菱形切面、上亮下暗，前三名用它计数
 *
 * - `cx` / `cy`: 中心
 * - `size`: 高度，单位 px
 */
function drawDiamond(ctx: CanvasRenderingContext2D, cx: number, cy: number, size: number) {
  const h = size / 2;
  const w = h * 0.72;
  // 左上与右上两个切面
  ctx.fillStyle = "#9ceee5";
  ctx.beginPath();
  ctx.moveTo(cx, cy - h);
  ctx.lineTo(cx - w, cy);
  ctx.lineTo(cx, cy);
  ctx.closePath();
  ctx.fill();
  ctx.fillStyle = "#4fd8cd";
  ctx.beginPath();
  ctx.moveTo(cx, cy - h);
  ctx.lineTo(cx + w, cy);
  ctx.lineTo(cx, cy);
  ctx.closePath();
  ctx.fill();
  // 下半面
  ctx.fillStyle = "#1f9c95";
  ctx.beginPath();
  ctx.moveTo(cx - w, cy);
  ctx.lineTo(cx, cy + h);
  ctx.lineTo(cx + w, cy);
  ctx.closePath();
  ctx.fill();
}

/** 报告要贴的图，没加载出来时用色块 / 像素画兜底 */
export interface ReportImages {
  /** 启动器图标 */
  launcher?: HTMLImageElement | null;
  /** 玩家头像 */
  avatar?: HTMLImageElement | null;
  /** 榜单里那几个实例的图标，键为实例 uuid */
  instances?: Record<string, HTMLImageElement | null>;
  /** 占位方块（原版草方块）的贴图，拿不到时退回像素画 */
  block?: BlockTextures | null;
  /** 底图世界的方块贴图；缺图就是纯色底 */
  world?: WorldTextures;
}

/** 天空一格的边长，单位 px；宽 1080 正好 36 格 */
const SKY_CELL = 30;
/** 天空占顶部几行：只占上面一小条，再往下是远山与地表 */
const SKY_ROWS = 12;
/** 天空的高度，单位 px */
const SKY_H = SKY_ROWS * SKY_CELL;
/** 远山铺到哪一行：再往下交给地表 */
const HILL_BOTTOM_ROW = SKY_ROWS + 10;
/** 地表所在的行：这一行是草方块侧面 */
const GROUND_ROW = HILL_BOTTOM_ROW;
/** 远山铺到哪一行：比最低的地表还低几格，地表凹下去时山脚不会露出天色 */
const HILL_FILL_ROW = GROUND_ROW + 4;
/** 地表的种子：固定，地表起伏与泥土深浅每次一样 */
const GROUND_SEED = 20261209;
/** 水位行：比地表基准低一行，地形凹下去的地方自然积水 */
const SEA_ROW = GROUND_ROW + 1;
/** 画布总行数：底图一直铺到画布底 */
const WORLD_ROWS = Math.ceil(REPORT_H / SKY_CELL);
/** 地下分层的种子 */
const STRATA_SEED = 20261210;
/** 树的种子 */
const TREE_SEED = 20261211;
/** 生成好的地表：只算一次，重画直接用 */
let groundCache: McGround | null = null;
/** 生成好的地下分层 */
let strataCache: McStrata | null = null;
/** 生成好的树 */
let treeCache: McTree[] | null = null;
/** 云的底色：原版的云是一层白，不贴方块贴图 */
const CLOUD = "#f6f8fc";
/** 云的底面，稍暗一档 */
const CLOUD_SHADE = "#eef2f9";
/** 水贴图还没渲染出来时的兜底色，就是原版水的固有色 */
const WATER_FALLBACK = "#3f76e4";
/** 水的浅处色：水面附近偏亮，但不至于发白 */
const WATER_SHALLOW = "#7aa8ef";
/** 水的深处色：就是原版水的固有色，往下乘成这个色 */
const WATER_DEEP = "#3f76e4";
/** 洞穴里的暗色：洞壁没有光照，比深板岩还暗一档 */
const CAVE_FILL = "#141821";
/** 底图上的暗罩浓度：报告内容都压在世界上面，白字要透得出来 */
const SCRIM_ALPHA = 0.55;
/** 太阳本体 */
const SUN = "#fff3b8";
/** 太阳中间那格 */
const SUN_CORE = "#fffdf0";
/** 天空的种子：固定，每次重画都是同一片天 */
const SKY_SEED = 20261208;
/** 生成好的天空：只算一次，重画直接用 */
let skyCache: McSky | null = null;
/** 生成好的远山：只算一次，重画直接用 */
let hillCache: McHillLayer[] | null = null;
/**
 * 取天空，第一次用到时按种子生成
 *
 * - `cols` / `rows`: 需要的格子数
 *
 * # 返回值
 *
 * 见 [`McSky`]
 */
function backdropSky(cols: number, rows: number): McSky {
  skyCache ??= generateSky({ seed: SKY_SEED, cols, rows });
  return skyCache;
}

/**
 * 取远山，第一次用到时按种子生成
 *
 * - `cols`: 列数
 *
 * # 返回值
 *
 * 从远到近的几层，见 [`McHillLayer`]
 */
function backdropHills(cols: number): McHillLayer[] {
  hillCache ??= generateFarHills(SKY_SEED, cols, HILL_BOTTOM_ROW - 3);
  return hillCache;
}

/**
 * 取地表，第一次用到时按种子生成
 *
 * - `cols`: 列数
 *
 * # 返回值
 *
 * 见 [`McGround`]
 */
function backdropGround(cols: number): McGround {
  groundCache ??= generateGround(GROUND_SEED, cols, GROUND_ROW, SEA_ROW);
  return groundCache;
}

/** 每列泥土在地表块（草皮或湖底）下面占几格 */
function dirtRowsOf(ground: McGround, col: number): number {
  return Math.max(0, ground.dirt[col]);
}

/** 每列石头从第几行开始：地表块加下面的泥土 */
function stoneStartOf(ground: McGround, col: number): number {
  return ground.surface[col] + 1 + dirtRowsOf(ground, col);
}

/** 取地下分层，第一次用到时按种子生成 */
function backdropStrata(cols: number): McStrata {
  strataCache ??= generateStrata(STRATA_SEED, cols, GROUND_ROW, WORLD_ROWS, backdropGround(cols).surface);
  return strataCache;
}

/** 取地表的树 */
function backdropTrees(cols: number): McTree[] {
  const ground = backdropGround(cols);
  treeCache ??= generateTrees(
    TREE_SEED,
    cols,
    ground.surface,
    (col) => ground.waterFrom[col] < 0 && !ground.sand[col],
  );
  return treeCache;
}

/**
 * 铺一格方块贴图
 *
 * - `col` / `row`: 格子坐标
 * - `img`: 方块侧面贴图
 */
function tile(ctx: CanvasRenderingContext2D, col: number, row: number, img: HTMLImageElement) {
  ctx.drawImage(img, col * SKY_CELL, row * SKY_CELL, SKY_CELL, SKY_CELL);
}

/**
 * 画天空：天色渐变 + 方太阳 + 白云
 *
 * 天色从顶上的正蓝过渡到地平线的浅蓝，原版也是这么过渡的；
 * 云按格子铺平色（不用方块贴图），最下面一行压暗一档。
 */
function drawSky(ctx: CanvasRenderingContext2D) {
  const cols = Math.ceil(REPORT_W / SKY_CELL);
  const sky = backdropSky(cols, SKY_ROWS);
  // 天色铺到远山脚下：山脊比天空条低时，缝里露出来的也是天色而不是底色
  const bottom = HILL_FILL_ROW * SKY_CELL;
  const grad = ctx.createLinearGradient(0, 0, 0, bottom);
  grad.addColorStop(0, sky.zenith);
  grad.addColorStop(SKY_H / bottom, sky.horizon);
  grad.addColorStop(1, sky.horizon);
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, REPORT_W, bottom);
  // 太阳：方块本体 + 中间一格亮心
  const sx = sky.sun.col * SKY_CELL;
  const sy = sky.sun.row * SKY_CELL;
  const size = sky.sun.size * SKY_CELL;
  // 外面一圈光晕，方块太阳压在天色上不至于是一块硬边黄
  const halo = ctx.createRadialGradient(sx + size / 2, sy + size / 2, size * 0.3, sx + size / 2, sy + size / 2, size * 1.9);
  halo.addColorStop(0, "rgba(255, 246, 205, 0.5)");
  halo.addColorStop(1, "rgba(255, 246, 205, 0)");
  ctx.fillStyle = halo;
  ctx.fillRect(sx - size, sy - size, size * 3, size * 3);
  ctx.fillStyle = SUN;
  ctx.fillRect(sx, sy, size, size);
  ctx.fillStyle = SUN_CORE;
  ctx.fillRect(sx + SKY_CELL, sy + SKY_CELL, SKY_CELL, SKY_CELL);
  // 云：一格一块平色，最下面一行压暗一档，不做方块贴图
  sky.clouds.forEach((item) => {
    const bottomRow = item.shape.length - 1;
    item.shape.forEach((line, dy) => {
      ctx.fillStyle = dy === bottomRow ? CLOUD_SHADE : CLOUD;
      for (let dx = 0; dx < line.length; dx += 1) {
        if (line[dx] !== "#") continue;
        ctx.fillRect((item.col + dx) * SKY_CELL, (item.row + dy) * SKY_CELL, SKY_CELL, SKY_CELL);
      }
    });
  });
}

/**
 * 画远景：三层远山，每层从自己的山脊铺到下一层的山脊
 *
 * 越远越浅，和天色融在一起；最后一层铺到 `HILL_BOTTOM_ROW`，再往下交给地表。
 */
function drawFarHills(ctx: CanvasRenderingContext2D) {
  const cols = Math.ceil(REPORT_W / SKY_CELL);
  const layers = backdropHills(cols);
  layers.forEach((layer, index) => {
    const next = layers[index + 1];
    ctx.fillStyle = layer.color;
    layer.profile.forEach((row, col) => {
      const end = next ? next.profile[col] : HILL_FILL_ROW;
      const height = (end - row + 1) * SKY_CELL;
      if (height > 0) ctx.fillRect(col * SKY_CELL, row * SKY_CELL, SKY_CELL, height);
    });
  });
}

/**
 * 画一列水
 *
 * 按原版流体的观感分三层：贴图打底 → 乘一层从水面到池底的蓝（光是会被水吸收的）→
 * 水面一道亮线、水与沙的交界一道暗线。只铺一张平色板的话，水看不出深浅。
 *
 * - `col`: 列号
 * - `from` / `to`: 水的首行与末行（含）
 * - `img`: 水的侧面贴图，缺图时用固有色兜底
 * - `grad`: 整个水塘共用的一条深度渐变，按列各算会一块块深浅不匀
 */
function drawWaterColumn(
  ctx: CanvasRenderingContext2D,
  col: number,
  from: number,
  to: number,
  img: HTMLImageElement | undefined,
  grad: CanvasGradient,
) {
  const x = col * SKY_CELL;
  const y = from * SKY_CELL;
  const height = (to - from + 1) * SKY_CELL;
  ctx.save();
  if (img) {
    for (let row = from; row <= to; row += 1) tile(ctx, col, row, img);
  } else {
    ctx.fillStyle = WATER_FALLBACK;
    ctx.fillRect(x, y, SKY_CELL, height);
  }
  // 灰度贴图乘一层从浅到深的蓝：浅水发亮、深水发暗
  ctx.globalCompositeOperation = "multiply";
  ctx.fillStyle = grad;
  ctx.fillRect(x, y, SKY_CELL, height);
  ctx.globalCompositeOperation = "source-over";
  // 水面一道细亮线；水与沙交界压一道暗线
  ctx.fillStyle = "rgba(236, 246, 255, 0.35)";
  ctx.fillRect(x, y, SKY_CELL, 1);
  ctx.fillStyle = "rgba(8, 32, 72, 0.22)";
  ctx.fillRect(x, y + height - 1, SKY_CELL, 1);
  ctx.restore();
}

/**
 * 画地表：一行草方块侧面，下面全部填泥土
 *
 * 贴图都用 block2d 的方块侧面，按格子铺满；缺哪张就少画哪一层。
 *
 * - `world`: 方块贴图
 */
function drawGround(ctx: CanvasRenderingContext2D, world: WorldTextures) {
  const cols = Math.ceil(REPORT_W / SKY_CELL);
  const ground = backdropGround(cols);
  const { grass, dirt, sand, water } = world;
  ctx.save();
  ctx.imageSmoothingEnabled = false;
  // 整个水塘共用一条深度渐变：按水面到池底算，按列各算会一块块深浅不匀。
  // 没有水塘时不建渐变 —— 空数组取 Math.min 是 Infinity，会拿到一条非法的渐变
  const wet = ground.waterFrom.filter((row) => row >= 0);
  const grad =
    wet.length > 0
      ? (() => {
          const top = Math.min(...wet);
          const bottom = Math.max(...ground.waterTo);
          const edge = ctx.createLinearGradient(0, top * SKY_CELL, 0, (bottom + 1) * SKY_CELL);
          edge.addColorStop(0, WATER_SHALLOW);
          edge.addColorStop(1, WATER_DEEP);
          return edge;
        })()
      : null;
  for (let col = 0; col < cols; col += 1) {
    const top = ground.surface[col];
    // 水面那一行到湖底之间全是水；湖底那一格是沙，不铺草皮
    const from = ground.waterFrom[col];
    if (from >= 0 && grad) drawWaterColumn(ctx, col, from, ground.waterTo[col], water, grad);
    // 地表块：沙滩与湖底铺沙，其余干地是草皮；水塘里的地表块是湖底，被水盖着
    const sandRows = ground.sand[col];
    if (sandRows > 0) {
      if (sand) for (let i = 0; i < sandRows; i += 1) tile(ctx, col, top + i, sand);
    } else if (from < 0 && grass) {
      tile(ctx, col, top, grass);
    }
    if (!dirt) continue;
    // 泥土从地表块下面一行开始，格数由 dirtRowsOf 统一算
    for (let i = 0; i < dirtRowsOf(ground, col); i += 1) tile(ctx, col, top + 1 + i, dirt);
  }
  ctx.restore();
}

/**
 * 画地下：泥土下面是石头 → 深板岩（8 格过渡）→ 参差的基岩，中间掏洞穴、撒矿脉与异色岩
 *
 * 洞穴格直接不画，露出后面的天色 / 洞壁；矿与异色岩都跳过洞穴格。
 * 贴图缺哪种就少画哪几格。
 *
 * - `world`: 方块贴图
 */
function drawStrata(ctx: CanvasRenderingContext2D, world: WorldTextures) {
  const cols = Math.ceil(REPORT_W / SKY_CELL);
  const ground = backdropGround(cols);
  const strata = backdropStrata(cols);
  const { stone, deepslate, bedrock } = world;
  ctx.save();
  ctx.imageSmoothingEnabled = false;
  for (let col = 0; col < cols; col += 1) {
    const start = stoneStartOf(ground, col);
    for (let row = start; row < WORLD_ROWS; row += 1) {
      // 洞穴：不铺方块，填一层暗色当洞里的阴影 —— 直接留空会露出海报底色，像缺了一块
      if (strata.caves.has(cellKey(col, row))) {
        ctx.fillStyle = CAVE_FILL;
        ctx.fillRect(col * SKY_CELL, row * SKY_CELL, SKY_CELL, SKY_CELL);
        continue;
      }
      const key = cellKey(col, row);
      // 基岩：最底下一层整片，上面四层有零星缺口
      const isBedrock = row >= strata.bedrock && !strata.bedrockHoles.has(key);
      const img = isBedrock ? bedrock : deepslateAt(strata, col, row) ? deepslate : stone;
      if (img) tile(ctx, col, row, img);
    }
  }
  // 异色岩只落在纯石头段：过渡带的格已经混了深板岩，不再盖
  const inStone = (col: number, row: number) =>
    row >= stoneStartOf(ground, col) && row < strata.deepslate[col] - strata.band;
  const drawn = new Set<string>();
  const put = (col: number, row: number, img: HTMLImageElement | undefined) => {
    if (!img) return;
    const key = cellKey(col, row);
    if (drawn.has(key)) return;
    drawn.add(key);
    tile(ctx, col, row, img);
  };
  // 矿脉压在异色岩下面：两种都落在石头里，矿更多更碎
  strata.ores.forEach((ore) => put(ore.col, ore.row, world[ore.kind]));
  strata.rocks.forEach((rock) => {
    if (!inStone(rock.col, rock.row)) return;
    put(rock.col, rock.row, world[rock.kind]);
  });
  ctx.restore();
}

/**
 * 画地表的树：先立树干，再按原版的树冠层铺叶子
 *
 * 橡木与白桦的树冠都是四层，从顶到下半宽 1 / 1 / 2 / 2（见 `CANOPY_HALF`）；
 * 最下面那层与树干顶同行，中间那格留着树干。缺哪种贴图就少画哪几格。
 *
 * - `world`: 方块贴图
 */
function drawTrees(ctx: CanvasRenderingContext2D, world: WorldTextures) {
  const cols = Math.ceil(REPORT_W / SKY_CELL);
  const trees = backdropTrees(cols);
  ctx.save();
  ctx.imageSmoothingEnabled = false;
  trees.forEach((tree) => {
    const birch = tree.kind === "birch";
    const log = birch ? world.birchLog : world.log;
    const leaves = birch ? world.birchLeaves : world.leaves;
    // 树干顶那一行，树冠最下面一层压在它上面
    const top = tree.base - tree.trunk;
    if (log) {
      for (let row = tree.base - 1; row >= top; row -= 1) tile(ctx, tree.col, row, log);
    }
    if (!leaves) return;
    // 树冠层数随干高变，短树的冠不能照四层铺，不然盖成一顶大帽子
    const canopy = canopyOf(tree.trunk);
    const crownTop = top - (canopy.length - 1);
    canopy.forEach((half, index) => {
      const row = crownTop + index;
      if (row < 0) return;
      for (let dx = -half; dx <= half; dx += 1) {
        const col = tree.col + dx;
        if (col < 0 || col >= cols) continue;
        // 树干顶那一行的中间是树干，叶子不盖它
        if (index === canopy.length - 1 && dx === 0) continue;
        tile(ctx, col, row, leaves);
      }
    });
  });
  ctx.restore();
}

/**
 * 铺底图：天空、远山、地表、地下分层与树，从远到近一层层叠上去
 *
 * - `world`: 方块贴图，缺图就只铺底色
 * - `hue`: 主题强调色的色相，底图缺图时的兜底色按它压暗
 * - `scrim`: 是否压暗罩；只画底图的预览不压
 */
function paintBackdrop(
  ctx: CanvasRenderingContext2D,
  world: WorldTextures | undefined,
  hue: number,
  scrim = true,
) {
  const bg = hsl(hue, 0.42, 0.16);
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, REPORT_W, REPORT_H);
  if (!world || Object.keys(world).length === 0) return;
  drawSky(ctx);
  drawFarHills(ctx);
  drawGround(ctx, world);
  drawStrata(ctx, world);
  drawTrees(ctx, world);
  if (!scrim) return;
  // 同色相的暗罩：方块世界仍透得出来，白字与暗卡压在它上面才立得住
  ctx.save();
  ctx.globalAlpha = SCRIM_ALPHA;
  ctx.fillStyle = hsl(hue, 0.5, 0.1);
  ctx.fillRect(0, 0, REPORT_W, REPORT_H);
  ctx.restore();
}

// TEMP: 只画底图，给底图预览用；底图定稿后删掉
/**
 * 只画底图，不画任何报告内容
 *
 * - `canvas`: 目标画布
 * - `world`: 方块贴图
 */
export function drawBackdropPreview(canvas: HTMLCanvasElement, world: WorldTextures) {
  canvas.width = REPORT_W * SCALE;
  canvas.height = REPORT_H * SCALE;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(SCALE, 0, 0, SCALE, 0, 0);
  const theme = readTheme();
  const rgb = parseColor(theme.accent) ?? [47, 111, 228];
  paintBackdrop(ctx, world, toHsl(rgb)[0], false);
}


/**
 * 把年度报告画到画布上
 *
 * - `canvas`: 目标画布；宽高由这里设置（逻辑尺寸 × 2）
 * - `model`: 见 [`ReportModel`]
 * - `images`: 启动器图标与玩家头像，可缺省
 */
export function drawReport(
  canvas: HTMLCanvasElement,
  model: ReportModel,
  images?: ReportImages,
): void {
  canvas.width = REPORT_W * SCALE;
  canvas.height = REPORT_H * SCALE;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;

  const theme = readTheme();
  const palette = paletteOf(theme.accent);
  fontCache = theme.font;
  ctx.setTransform(SCALE, 0, 0, SCALE, 0, 0);

  // 底色与暗卡都按强调色的色相压暗：整张是深色底，卡片再亮一档，不用纯黑
  const hue = (() => {
    const rgb = parseColor(theme.accent) ?? [47, 111, 228];
    return toHsl(rgb)[0];
  })();
  // 底图：2D 方块世界 + 底色暗罩，分享图不跟着窗口明暗走
  paintBackdrop(ctx, images?.world, hue);
  // 所有卡片同一档底色，只有强调色相在换，不各配一套
  const cardFill = hsl(hue, 0.32, 0.24);

  const pad = 56;
  const left = pad;
  const right = REPORT_W - pad;
  const innerW = right - left;

  // ---------- 页头：启动器 + 用户 ----------
  const markSize = 44;
  drawRoundedImage(ctx, images?.launcher ?? null, left, 40, markSize, palette[2], "M");
  drawText(ctx, model.appName, left + markSize + 14, 70, { size: 22, weight: 700, color: TEXT });
  drawText(ctx, model.kicker, left + markSize + 14, 96, { size: 14, color: MUTED });

  // ---------- 封面：仿 Steam 回顾的居中标题块 ----------
  // 第一行：头像 +「某某 的」，头像压在文字左边
  const avatarSize = 40;
  ctx.save();
  ctx.font = `700 26px ${fontCache}`;
  const ownerW = ctx.measureText(model.coverOwner).width;
  ctx.restore();
  const ownerX = (REPORT_W - (avatarSize + 12 + ownerW)) / 2;
  drawSquareImage(ctx, images?.avatar ?? null, ownerX, 176, avatarSize, palette[3], model.account);
  drawText(ctx, model.coverOwner, ownerX + avatarSize + 12, 204, {
    size: 26,
    weight: 700,
    color: palette[2],
  });
  // 第二行：大标题（年份 + 回顾）
  drawText(ctx, model.coverTitle, REPORT_W / 2, 300, {
    size: 64,
    weight: 800,
    color: TEXT,
    align: "center",
  });
  // 第三、四行：本年度时长与引导语
  drawText(ctx, model.coverLine, REPORT_W / 2, 352, {
    size: 18,
    color: TEXT,
    alpha: 0.9,
    align: "center",
  });
  drawText(ctx, model.coverHint, REPORT_W / 2, 386, {
    size: 14,
    color: MUTED,
    align: "center",
  });
  drawText(ctx, model.scope + " · " + model.summary, REPORT_W / 2, 412, {
    size: 13,
    color: MUTED,
    align: "center",
  });

  // ---------- 一行三个小卡片：统一暗底，数字用白字 ----------
  const smallTop = 440;
  const smallH = 160;
  const smallGap = 20;
  const smallW = (innerW - smallGap * 2) / 3;
  const cards = [
    { value: model.total, label: model.labels.total, sub: model.equivalent },
    {
      value: model.stats[0]?.value ?? "",
      label: model.stats[0]?.label ?? "",
      sub: model.stats[2] ? model.stats[2].value + " " + model.stats[2].label : "",
    },
    {
      value: model.stats[1]?.value ?? "",
      label: model.stats[1]?.label ?? "",
      sub: model.stats[3] ? model.stats[3].value + " " + model.stats[3].label : "",
    },
  ];
  cards.forEach((card, index) => {
    const x = left + index * (smallW + smallGap);
    drawCard(ctx, x, smallTop, smallW, smallH, cardFill, 24);
    drawText(ctx, card.value, x + 24, smallTop + 78, { size: 34, weight: 800, color: TEXT });
    drawText(ctx, card.label, x + 24, smallTop + 112, { size: 14, color: TEXT, alpha: 0.8 });
    drawText(ctx, card.sub, x + 24, smallTop + 144, { size: 13, color: MUTED });
  });

  // ---------- 排名前十的实例：直接排在底色上，不套卡片 ----------
  const rankTitleY = smallTop + smallH + 44;
  drawText(ctx, model.labels.topInstance, left, rankTitleY, { size: 18, weight: 700, color: TEXT });
  drawText(ctx, model.labels.rank, right, rankTitleY, { size: 13, color: MUTED, align: "right" });

  const rowH = 58;
  const rowsTop = rankTitleY + 22;
  const rankX = left + 8;
  const iconX = left + 92;
  const nameX = left + 144;
  const rows = model.topInstances.slice(0, 10);
  // 第一名的行更高一档：名次、图标、名字、百分比都再大一号
  let rowY = rowsTop;
  rows.forEach((row, index) => {
    const first = index === 0;
    const top = index < 3;
    const h = first ? 68 : rowH;
    const mid = rowY + h / 2;
    // 名次：前三名放大，数字后面跟 3 / 2 / 1 颗钻石，头部一眼能认出来
    const rankSize = first ? 30 : top ? 22 : 14;
    const rankW = drawText(ctx, String(index + 1), rankX, mid + rankSize * 0.36, {
      size: rankSize,
      weight: 800,
      color: top ? TEXT : MUTED,
    });
    if (top) {
      for (let i = 0; i < 3 - index; i += 1) {
        drawDiamond(ctx, rankX + rankW + 10 + i * (first ? 22 : 20), mid, first ? 20 : 18);
      }
    }
    const iconSize = first ? 48 : 40;
    drawIcon(
      ctx,
      images?.instances?.[row.uuid] ?? null,
      iconX,
      mid - iconSize / 2,
      iconSize,
      images?.block,
    );
    fitText(ctx, row.name, nameX, first ? rowY + 33 : rowY + 27, innerW - (nameX - left) - 300, {
      size: first ? 20 : top ? 16 : 15,
      weight: top ? 700 : 600,
      color: TEXT,
    });
    drawText(ctx, row.value, nameX, first ? rowY + 54 : rowY + 45, { size: 12, color: MUTED });
    drawText(ctx, String(row.launches) + " 次", right - 96, mid + 5, {
      size: 13,
      color: MUTED,
      align: "right",
    });
    drawText(ctx, row.percent + "%", right, mid + 5, {
      size: first ? 26 : top ? 19 : 17,
      weight: 800,
      color: TEXT,
      align: "right",
    });
    drawTrack(
      ctx,
      "rgba(255, 255, 255, 0.12)",
      top ? palette[index] : "rgba(255, 255, 255, 0.4)",
      nameX,
      rowY + h - 8,
      innerW - (nameX - left),
      row.ratio,
      3,
    );
    // 行间的分隔线：最后一行不画
    if (index < rows.length - 1) {
      ctx.strokeStyle = "rgba(255, 255, 255, 0.06)";
      ctx.beginPath();
      ctx.moveTo(left, rowY + h - 1);
      ctx.lineTo(right, rowY + h - 1);
      ctx.stroke();
    }
    rowY += h;
  });

  // ---------- 每月游玩 ----------
  const monthTop = rowY + 26;
  const monthH = 340;
  drawCard(ctx, left, monthTop, innerW, monthH, cardFill, 28);
  drawText(ctx, model.labels.months, left + 32, monthTop + 48, {
    size: 18,
    weight: 700,
    color: TEXT,
  });
  // 卡片右上角写统计期间，精确到小时
  if (model.period) {
    drawText(ctx, model.period, right - 32, monthTop + 46, { size: 12, color: MUTED, align: "right" });
  }
  // 最活跃的一天放在标题下面一行
  if (model.bestDay) {
    drawText(ctx, model.bestDay.label + "  " + model.bestDay.value, left + 32, monthTop + 74, {
      size: 13,
      color: TEXT,
      alpha: 0.72,
    });
  }
  const barsLeft = left + 32;
  const barsW = innerW - 64;
  const barsTop = monthTop + 100;
  const barsH = 190;
  const slot = (barsW - 11 * 6) / 12;
  if (model.months.some((bar) => bar.ratio > 0)) {
    model.months.forEach((bar, index) => {
      const bx = barsLeft + index * (slot + 6);
      const h = Math.max(5, bar.ratio * barsH);
      // 三个月一组换一个颜色，四组正好对应四个季度
      ctx.fillStyle = palette[Math.floor(index / 3) % palette.length];
      roundRect(ctx, bx, barsTop + barsH - h, slot, h, 6);
      ctx.fill();
      // 柱顶标这一根的时长，一眼能读出具体数字
      drawText(ctx, bar.value, bx + slot / 2, barsTop + barsH - h - 8, {
        size: 11,
        color: TEXT,
        alpha: 0.72,
        align: "center",
      });
      drawText(ctx, bar.label, bx + slot / 2, barsTop + barsH + 26, {
        size: 12,
        color: MUTED,
        align: "center",
      });
    });
  } else {
    drawText(ctx, model.emptyText, left + innerW / 2, barsTop + barsH / 2, {
      size: 15,
      color: MUTED,
      align: "center",
    });
  }

  // ---------- 版本 / 加载器 / 加载器版本 ----------
  const listTop = monthTop + monthH + 24;
  const listH = 360;
  drawCard(ctx, left, listTop, innerW, listH, cardFill, 28);
  const colGap = 24;
  const colW = (innerW - 64 - colGap * 2) / 3;
  const lists = [
    { title: model.labels.versions, rows: model.versions, color: palette[0] },
    { title: model.labels.loaders, rows: model.loaders, color: palette[2] },
    { title: model.labels.loaderVersions, rows: model.loaderVersions, color: palette[3] },
  ];
  lists.forEach((list, index) => {
    const lx = left + 32 + index * (colW + colGap);
    drawText(ctx, list.title, lx, listTop + 48, { size: 15, weight: 700, color: TEXT });
    list.rows.forEach((row, rowIndex) => {
      const rowTop = listTop + 82 + rowIndex * 46;
      // 先量右侧数值的宽度，名字按剩下的宽度截断
      ctx.save();
      ctx.font = "400 11.5px " + fontCache;
      const valueW = ctx.measureText(row.value).width;
      ctx.restore();
      fitText(ctx, row.name, lx, rowTop + 14, colW - valueW - 10, { size: 13, color: TEXT });
      drawText(ctx, row.value, lx + colW, rowTop + 14, {
        size: 11.5,
        color: MUTED,
        align: "right",
      });
      drawTrack(ctx, "rgba(255, 255, 255, 0.14)", list.color, lx, rowTop + 22, colW, row.ratio, 4);
    });
  });
  // 这块也标一次统计期间，方便只看这一块的人
  if (model.period) {
    drawText(ctx, model.period, right - 32, listTop + listH - 22, {
      size: 12,
      color: MUTED,
      align: "right",
    });
  }

  // ---------- 页脚：左边生成时间，右边统计期间 ----------
  drawText(ctx, model.generated, left, REPORT_H - 34, { size: 13, color: MUTED });
  if (model.period) {
    drawText(ctx, model.period, right, REPORT_H - 34, { size: 13, color: MUTED, align: "right" });
  }
}

/**
 * 画实例图标：圆角方块；没有图标时渲染占位方块，贴图也拿不到才铺像素画
 */
function drawIcon(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement | null,
  x: number,
  y: number,
  size: number,
  block: BlockTextures | null | undefined,
) {
  if (!img) {
    drawPlaceholder(ctx, x, y, size, block ?? null);
    return;
  }
  ctx.save();
  roundRect(ctx, x, y, size, size, size * 0.22);
  ctx.clip();
  ctx.drawImage(img, x, y, size, size);
  ctx.restore();
}
