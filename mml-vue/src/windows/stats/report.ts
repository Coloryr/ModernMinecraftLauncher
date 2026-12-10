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
    /** 年度亮点 */
    highlights: string;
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

/** 次要文字色：drawReport 开头按亮 / 暗模式重写 */
let MUTED = "#8b94a3";
/** 卡片上的正文色：同上 */
let TEXT = "#f4f6fa";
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
  /** 描边颜色，缺省不描边 */
  outline?: string;
  /** 描边粗细，默认 4 */
  outlineWidth?: number;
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
  ctx.textAlign = style.align ?? "left";
  ctx.textBaseline = "alphabetic";
  if (style.outline) {
    ctx.lineJoin = "round";
    ctx.lineWidth = style.outlineWidth ?? 4;
    ctx.strokeStyle = style.outline;
    ctx.strokeText(value, x, y);
  }
  ctx.fillStyle = style.color;
  ctx.fillText(value, x, y);
  const width = ctx.measureText(value).width;
  ctx.restore();
  return width;
}

/** 装饰方块的边长候选：16 的整数倍，等距投影下贴图仍是整数倍放大 */
const BLOCK_SIZES = [48, 64, 80];

/** 取 [0, 1) 的随机数，装饰位置与大小用 */
function random01() {
  return Math.random();
}

/**
 * 在卡片里点立体方块当装饰
 *
 * `maxBlocks > 0` 时随机：每张卡随机 1..maxBlocks 块、随机挑方块、随机大小与位置；
 * `maxBlocks = 0` 时固定一块，大小与位置写死（小卡片用，每次生成都一样）。
 * 方块都画在卡片底色之上、正文之前，文字与图表始终压在上面。
 *
 * - picks: 可用的立体方块；固定模式下只用第一块
 * - maxBlocks: 随机模式下的上限，0 表示固定位置
 */
function drawCardBlocks(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  radius: number,
  picks: BlockTextures[],
  maxBlocks: number,
) {
  ctx.save();
  roundRect(ctx, x, y, w, h, radius);
  ctx.clip();
  if (maxBlocks === 0) {
    // 位置固定：压在右下角、只露一部分（与 2D 装饰同一处）；方块本身每次随机
    const size = 96;
    const faces = picks[Math.floor(random01() * picks.length)];
    if (faces) {
      drawIsoBlock(ctx, x + w - size * 0.62, y + h - size * 0.72, size, faces, 0.9);
    }
    ctx.restore();
    return;
  }
  const count = 1 + Math.floor(random01() * maxBlocks);
  const minX = x + w * 0.52;
  const maxX = x + w - 12;
  for (let i = 0; i < count; i += 1) {
    const faces = picks[Math.floor(random01() * picks.length)];
    if (!faces) continue;
    // 边长取 16 的整数倍（4~6 格像素），等距方块才是 1:1 的贴图比例
    const size = BLOCK_SIZES[Math.floor(random01() * BLOCK_SIZES.length)];
    const px = minX + random01() * Math.max(0, maxX - minX - size);
    // 让开卡片顶部那一条（标题与统计期间压在那儿）
    const top = y + Math.min(48, h * 0.28);
    const py = top + random01() * Math.max(0, y + h - size - 12 - top);
    drawIsoBlock(ctx, px, py, size, faces, 0.85);
  }
  ctx.restore();
}

/**
 * 画一块填色卡片（可选描边与方块装饰）
 *
 * - picks / maxBlocks: 装饰用的立体方块与每张卡最多几块；只点一块的用默认值
 */
function drawCard(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  fill: string,
  radius = 28,
  picks?: BlockTextures[],
  maxBlocks = 1,
) {
  // 底色带一层柔和投影：卡片看着是浮在底图上的
  ctx.save();
  ctx.shadowColor = CARD_SHADOW;
  ctx.shadowBlur = 26;
  ctx.shadowOffsetY = 12;
  roundRect(ctx, x, y, w, h, radius);
  ctx.fillStyle = fill;
  ctx.fill();
  ctx.restore();
  if (CARD_STROKE) {
    ctx.strokeStyle = CARD_STROKE;
    ctx.lineWidth = 1;
    roundRect(ctx, x, y, w, h, radius);
    ctx.stroke();
  }
  if (picks && picks.length > 0) {
    drawCardBlocks(ctx, x, y, w, h, radius, picks, maxBlocks);
  }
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
 *
 * 头像本身是像素画，放大按最近邻取样，不插值也不描边。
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
    ctx.save();
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(img, x, y, size, size);
    ctx.restore();
    return;
  }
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


/**
 * 居中的省略文字：超宽时截断并补省略号
 *
 * - `cx`: 中线横坐标
 * - `maxW`: 允许的最大宽度
 */
function fitTextCenter(
  ctx: CanvasRenderingContext2D,
  value: string,
  cx: number,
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
  drawText(ctx, text, cx, y, { ...style, align: "center" });
}

/**
 * 画一圈向外辐射的光爆
 *
 * 在离屏画布上铺一圈扇形再原样贴回来：射线是实心的，不做渐变也不做模糊。
 *
 * - `cx` / `cy`: 圆心
 * - `inner` / `outer`: 扇形起点与半径，单位 px
 * - `tint`: 光的颜色
 */
function drawLightBurst(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  inner: number,
  outer: number,
  tint: string,
) {
  const size = Math.ceil(outer * 2) + 8;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const layer = canvas.getContext("2d");
  if (!layer) return;
  layer.translate(size / 2, size / 2);
  // 条数、角度、长度、张角都随机：每次画出来都不一样，不会是一圈均匀的齿轮
  const rays = 16 + Math.floor(Math.random() * 12);
  const step = (Math.PI * 2) / rays;
  layer.fillStyle = tint;
  for (let i = 0; i < rays; i += 1) {
    // 少数位置直接空过去，缺口也是随机的
    if (Math.random() < 0.12) continue;
    const angle = i * step + (Math.random() - 0.5) * step * 0.8;
    const len = outer * (0.42 + Math.random() * 0.58);
    const half = step * (0.16 + Math.random() * 0.26);
    layer.beginPath();
    layer.moveTo(Math.cos(angle - half) * inner, Math.sin(angle - half) * inner);
    layer.lineTo(Math.cos(angle) * len, Math.sin(angle) * len);
    layer.lineTo(Math.cos(angle + half) * inner, Math.sin(angle + half) * inner);
    layer.closePath();
    layer.fill();
  }
  // 不叠径向遮罩、也不虚化：射线整根实心，边缘只吃 canvas 自身的抗锯齿
  ctx.save();
  ctx.drawImage(canvas, cx - size / 2, cy - size / 2);
  ctx.restore();
}

/**
 * 画一块领奖台方块：一张方块贴图撑满整个正方形
 *
 * 贴图按最近邻放大，保留像素块；四边描一圈深色边，压在底图上不糊。
 *
 * - `x` / `y`: 方块左上角
 * - `size`: 边长，单位 px
 * - `faces`: 方块贴图，用顶面那张
 */
function drawPodiumBlock(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  faces: BlockTextures,
) {
  ctx.save();
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(faces.top, x, y, size, size);
  ctx.strokeStyle = "rgba(8, 12, 20, 0.5)";
  ctx.lineWidth = 2;
  ctx.strokeRect(x + 1, y + 1, size - 2, size - 2);
  ctx.restore();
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
  /** 预算好的地形底图（Rust 的切片）；有它就贴图，没有才画程序化那张 */
  backdrop?: HTMLImageElement | null;
  /** 卡片装饰用的立体方块，每张卡随机挑几块点到右上到下右的位置 */
  decor?: BlockTextures[];
  /** 颁奖台的方块，按冠军 / 亚军 / 季军排 */
  podium?: BlockTextures[];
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
/** 底图上的罩浓度：暗色压暗、亮色提亮 */
let SCRIM_ALPHA = 0.55;
/** 罩的颜色 */
let SCRIM_COLOR = "hsl(220, 50%, 10%)";
/** 底图缺图时铺的底色 */
let BACKDROP_BASE = "hsl(220, 42%, 16%)";
/** 卡片描边：只有亮色模式需要，暗色卡片本身就比底图亮 */
let CARD_STROKE: string | null = null;
/** 卡片底下的投影：让卡片看起来浮在底图上 */
let CARD_SHADOW = "rgba(0, 0, 0, 0.45)";
/** 进度条轨道色 */
let TRACK_BG = "rgba(255, 255, 255, 0.12)";
/** 榜单行之间的分隔线 */
let DIVIDER = "rgba(255, 255, 255, 0.06)";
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
 * - `scrim`: 是否压罩；只画底图的预览不压
 */
function paintBackdrop(
  ctx: CanvasRenderingContext2D,
  world: WorldTextures | undefined,
  scrim = true,
  backdrop?: HTMLImageElement | null,
) {
  ctx.fillStyle = BACKDROP_BASE;
  ctx.fillRect(0, 0, REPORT_W, REPORT_H);
  if (backdrop) {
    // 预算好的底图按铺满画，比例不一致时裁掉多出来的边
    const scale = Math.max(REPORT_W / backdrop.width, REPORT_H / backdrop.height);
    const w = backdrop.width * scale;
    const h = backdrop.height * scale;
    ctx.drawImage(backdrop, (REPORT_W - w) / 2, (REPORT_H - h) / 2, w, h);
  } else if (world && Object.keys(world).length > 0) {
    drawSky(ctx);
    drawFarHills(ctx);
    drawGround(ctx, world);
    drawStrata(ctx, world);
    drawTrees(ctx, world);
  }
  if (!scrim) return;
  // 同色相的罩：暗色压暗、亮色提亮，方块世界仍透得出来，字与卡片压在上面才立得住
  ctx.save();
  ctx.globalAlpha = SCRIM_ALPHA;
  ctx.fillStyle = SCRIM_COLOR;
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
  paintBackdrop(ctx, world, false);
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
  // 亮色 / 暗色两套海报，跟随窗口主题：底色、罩、字与卡片一起换
  const lightMode = document.documentElement.dataset.theme === "Light";
  if (lightMode) {
    BACKDROP_BASE = hsl(hue, 0.45, 0.93);
    SCRIM_COLOR = hsl(hue, 0.55, 0.97);
    SCRIM_ALPHA = 0.56;
    TEXT = "#1b2330";
    MUTED = "#5a6577";
    CARD_STROKE = hsl(hue, 0.3, 0.87);
    CARD_SHADOW = "rgba(38, 62, 110, 0.18)";
    TRACK_BG = "rgba(20, 26, 40, 0.1)";
    DIVIDER = "rgba(20, 26, 40, 0.08)";
  } else {
    BACKDROP_BASE = hsl(hue, 0.42, 0.16);
    SCRIM_COLOR = hsl(hue, 0.5, 0.1);
    SCRIM_ALPHA = 0.55;
    TEXT = "#f4f6fa";
    MUTED = "#8b94a3";
    CARD_STROKE = null;
    CARD_SHADOW = "rgba(0, 0, 0, 0.45)";
    TRACK_BG = "rgba(255, 255, 255, 0.12)";
    DIVIDER = "rgba(255, 255, 255, 0.06)";
  }
  // 底图：2D 方块世界 + 底色罩
  paintBackdrop(ctx, images?.world, true, images?.backdrop);
  // 所有卡片同一档底色，只有强调色相在换，不各配一套
  const cardFill = lightMode ? hsl(hue, 0.4, 0.96) : hsl(hue, 0.32, 0.24);

  const pad = 56;
  const left = pad;
  const right = REPORT_W - pad;
  const innerW = right - left;

  // ---------- 页头：启动器 + 用户 ----------
  // 图标与右侧两行文字按中线对齐：图标 48..92，两行文字 52..92
  const markSize = 44;
  drawRoundedImage(ctx, images?.launcher ?? null, left, 48, markSize, palette[2], "M");
  drawText(ctx, model.appName, left + markSize + 14, 68, { size: 22, weight: 700, color: TEXT });
  drawText(ctx, model.kicker, left + markSize + 14, 92, { size: 14, color: MUTED });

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
    color: TEXT,
  });
  // 第二行：大标题（年份 + 回顾）；字太长就整体缩一档，别顶到画布边
  const coverMaxW = innerW;
  let coverSize = 64;
  ctx.save();
  ctx.font = "800 " + coverSize + "px " + fontCache;
  while (coverSize > 44 && ctx.measureText(model.coverTitle).width > coverMaxW) {
    coverSize -= 2;
    ctx.font = "800 " + coverSize + "px " + fontCache;
  }
  ctx.restore();
  drawText(ctx, model.coverTitle, REPORT_W / 2, 300, {
    size: coverSize,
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
  const decor = images?.decor ?? [];
  // 三张卡的数字用强调色系三档：亮色模式压暗一档，近白卡上才看得清
  const statColors = [0, 34, -36].map((offset) =>
    hsl(hue + offset, 0.76, lightMode ? 0.42 : 0.62),
  );
  cards.forEach((card, index) => {
    const x = left + index * (smallW + smallGap);
    // 小卡位置固定、方块随机
    drawCard(ctx, x, smallTop, smallW, smallH, cardFill, 24, decor, 0);
    // 三行整体在卡片里居中：上下各留约 30 px，相邻两行间距也和卡高成比例
    drawText(ctx, card.value, x + 24, smallTop + 60, {
      size: 34,
      weight: 800,
      color: statColors[index],
    });
    drawText(ctx, card.label, x + 24, smallTop + 94, { size: 14, color: TEXT, alpha: 0.8 });
    drawText(ctx, card.sub, x + 24, smallTop + 126, { size: 13, color: MUTED });
  });

  // ---------- 排名前十的实例：直接排在底色上，不套卡片 ----------
  const rankTitleY = smallTop + smallH + 44;
  drawText(ctx, model.labels.topInstance, left, rankTitleY, { size: 18, weight: 700, color: TEXT });
  drawText(ctx, model.labels.rank, right, rankTitleY, { size: 13, color: MUTED, align: "right" });

  // 冠亚季军：三块方块叠成台阶 —— 亚军在左、季军再往右下，冠军压在亚军上面
  const top3 = model.topInstances.slice(0, 3);
  const podium = images?.podium ?? [];
  const mainSize = 200;
  const blockBottom = rankTitleY + 230 + mainSize;
  const centerX = REPORT_W / 2;

  /** 名次 → 光晕与光爆的颜色（冠军金、亚军银、季军铜） */
  const lightOf = (rank: number): { glow: [string, string, string]; burst: string } => {
    if (rank === 2) {
      return {
        glow: [
          "rgba(238, 248, 255, 0.9)",
          "rgba(196, 220, 244, 0.5)",
          "rgba(176, 204, 236, 0.2)",
        ],
        burst: "rgba(214, 234, 255, 1)",
      };
    }
    if (rank === 3) {
      return {
        glow: [
          "rgba(255, 226, 196, 0.9)",
          "rgba(238, 176, 124, 0.5)",
          "rgba(226, 158, 104, 0.2)",
        ],
        burst: "rgba(240, 176, 118, 1)",
      };
    }
    return {
      glow: ["rgba(255, 240, 170, 0.9)", "rgba(255, 208, 96, 0.5)", "rgba(255, 196, 70, 0.2)"],
      burst: "rgba(255, 208, 78, 1)",
    };
  };

  /**
   * 画一位获奖实例的标签：图标、图标上面的名字、图标下面的时长与占比
   *
   * 抽出来是为了能在所有人画完之后再补一遍，免得被压住的方块挡掉。
   */
  const drawLabels = (
    row: ReportInstanceRow,
    rank: number,
    wx: number,
    iconSize: number,
    iconTop: number,
    statsY: number,
    size: number,
    main: boolean,
  ) => {
    drawIcon(
      ctx,
      images?.instances?.[row.uuid] ?? null,
      wx - iconSize / 2,
      iconTop,
      iconSize,
      images?.block,
    );
    fitTextCenter(ctx, row.name, wx, iconTop - 12, size + 70, {
      size: main ? 15 : 12,
      weight: 700,
      color: "#ffffff",
      outline: "rgba(18, 28, 44, 0.8)",
      outlineWidth: 4,
    });
    // 时长与占比压在图标下面、方块上面；两侧方块有一截会被冠军压住，往外挪一点
    const statsX = wx + (rank === 2 ? -14 : rank === 3 ? 14 : 0);
    drawText(ctx, row.value + " · " + row.percent + "%", statsX, statsY, {
      size: main ? 14 : 12,
      weight: 700,
      color: "#ffffff",
      align: "center",
      outline: "rgba(18, 28, 44, 0.85)",
      outlineWidth: 4,
    });
  };

  /**
   * 画一位获奖实例：名字 → 图标 → 时长数据 → 方块（名次写在方块里）
   *
   * - `index`: 在 top3 里的下标
   * - `rank`: 名次，从 1 起，决定方块材质、光色与字号
   * - `blockX` / `size`: 方块左边缘与边长
   * - `iconSize`: 图标边长
   * - `bottom`: 方块底边
   */
  const placeWinner = (
    index: number,
    rank: number,
    blockX: number,
    size: number,
    iconSize: number,
    bottom: number,
    labelsOnly = false,
  ) => {
    const row = top3[index];
    if (!row) return;
    const wx = blockX + size / 2;
    const top = bottom - size;
    const faces = podium[rank - 1] ?? podium[0] ?? null;
    const main = rank === 1;
    const light = lightOf(rank);
    const statsY = top - 12;
    const iconTop = statsY - 24 - iconSize;
    const iconCenterY = iconTop + iconSize / 2;
    if (labelsOnly) {
      drawLabels(row, rank, wx, iconSize, iconTop, statsY, size, main);
      return;
    }
    // 光先铺：光晕与光爆都在方块下面，方块会把下半圈挡住
    const glowR = iconSize * (main ? 1 : 0.9);
    const glow = ctx.createRadialGradient(
      wx,
      iconCenterY,
      iconSize * 0.3,
      wx,
      iconCenterY,
      glowR,
    );
    glow.addColorStop(0, light.glow[0]);
    glow.addColorStop(0.3, light.glow[1]);
    glow.addColorStop(0.65, light.glow[2]);
    glow.addColorStop(1, "rgba(255, 255, 255, 0)");
    ctx.save();
    ctx.fillStyle = glow;
    ctx.fillRect(wx - glowR, iconCenterY - glowR, glowR * 2, glowR * 2);
    ctx.restore();
    drawLightBurst(
      ctx,
      wx,
      iconCenterY,
      iconSize * 0.42,
      glowR * (main ? 1.62 : 1.35),
      light.burst,
    );
    // 方块压住射线：射线只出现在方块上方
    if (faces) {
      drawPodiumBlock(ctx, blockX, top, size, faces);
    }
    ctx.save();
    ctx.shadowColor = "rgba(6, 10, 18, 0.6)";
    ctx.shadowBlur = 10;
    drawText(ctx, String(rank), wx, top + size * 0.62, {
      size: Math.round(size * 0.46),
      weight: 800,
      color: "#ffffff",
      align: "center",
      outline: "rgba(18, 28, 44, 0.85)",
      outlineWidth: main ? 6 : 5,
    });
    ctx.restore();
    drawLabels(row, rank, wx, iconSize, iconTop, statsY, size, main);
  };

  // 亚军打底，季军压在中段右下，冠军最后压在最上面
  const sideSize = 160;
  const thirdSize = 140;
  const sideBottom = blockBottom + 50;
  const thirdBottom = sideBottom + 50;
  const overlap = 32;
  placeWinner(1, 2, centerX - mainSize / 2 - sideSize + overlap, sideSize, 64, sideBottom);
  placeWinner(2, 3, centerX + mainSize / 2 - overlap, thirdSize, 56, thirdBottom);
  placeWinner(0, 1, centerX - mainSize / 2, mainSize, 88, blockBottom);
  // 再把两侧的标签补一遍：冠军方块会盖掉它们一截
  placeWinner(1, 2, centerX - mainSize / 2 - sideSize + overlap, sideSize, 64, sideBottom, true);
  placeWinner(2, 3, centerX + mainSize / 2 - overlap, thirdSize, 56, thirdBottom, true);

  // 第 4 名往后：填进领奖台两侧的空白，左边 4~7、右边 8~10
  const rest = model.topInstances.slice(3);
  const sideW = 250;
  const restRowH = 42;
  const restTop = rankTitleY + 150;
  rest.forEach((row, index) => {
    const onLeft = index < 4;
    const line = onLeft ? index : index - 4;
    const x0 = onLeft ? left : right - sideW;
    const y0 = restTop + line * restRowH;
    const mid = y0 + restRowH / 2;
    drawText(ctx, String(index + 4), x0 + 2, mid + 5, { size: 13, weight: 700, color: MUTED });
    drawIcon(ctx, images?.instances?.[row.uuid] ?? null, x0 + 28, mid - 14, 28, images?.block);
    fitText(ctx, row.name, x0 + 64, mid + 5, sideW - 150, { size: 14, weight: 600, color: TEXT });
    drawText(ctx, row.percent + "%", x0 + sideW, mid + 5, {
      size: 15,
      weight: 800,
      color: TEXT,
      align: "right",
    });
    ctx.strokeStyle = DIVIDER;
    ctx.beginPath();
    ctx.moveTo(x0, y0 + restRowH - 1);
    ctx.lineTo(x0 + sideW, y0 + restRowH - 1);
    ctx.stroke();
  });
  const rowY = thirdBottom + 40;

  // ---------- 每月游玩 ----------
  const monthTop = rowY + 22;
  const monthH = 262;
  drawCard(ctx, left, monthTop, innerW, monthH, cardFill, 28, decor, 1);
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
  const barsTop = monthTop + 96;
  const barsH = 150;
  const slot = (barsW - 11 * 6) / 12;
  if (model.months.some((bar) => bar.ratio > 0)) {
    model.months.forEach((bar, index) => {
      const bx = barsLeft + index * (slot + 6);
      const h = Math.max(5, bar.ratio * barsH);
      // 三个月一组换一个颜色，四组正好对应四个季度
      ctx.fillStyle = palette[Math.floor(index / 3) % palette.length];
      roundRect(ctx, bx, barsTop + barsH - h, slot, h, 6);
      ctx.fill();
      // 柱顶压一块方块当装饰，方块上面再标这一根的时长
      const barTop = barsTop + barsH - h;
      const barBlock = decor.length > 0 ? decor[index % decor.length] : null;
      const blockSize = 26;
      if (barBlock) {
        drawIsoBlock(ctx, bx + slot / 2 - blockSize / 2, barTop - blockSize, blockSize, barBlock);
        drawText(ctx, bar.value, bx + slot / 2, barTop - blockSize - 6, {
          size: 11,
          color: TEXT,
          alpha: 0.72,
          align: "center",
        });
      } else {
        drawText(ctx, bar.value, bx + slot / 2, barTop - 8, {
          size: 11,
          color: TEXT,
          alpha: 0.72,
          align: "center",
        });
      }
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
  const listTop = monthTop + monthH + 22;
  const listH = 282;
  // 这张卡不铺背景方块：沿上边框摆一排小方块当装饰
  drawCard(ctx, left, listTop, innerW, listH, cardFill, 28);
  const edgeSize = 22;
  for (let i = 0, ex = left + 34; ex + edgeSize < right - 34; i += 1, ex += 52) {
    const faces = decor.length > 0 ? decor[i % decor.length] : null;
    if (faces) drawIsoBlock(ctx, ex, listTop - edgeSize * 0.55, edgeSize, faces, 0.95);
  }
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
      drawTrack(ctx, TRACK_BG, list.color, lx, rowTop + 22, colW, row.ratio, 4);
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

  // ---------- 年度亮点：日均、最忙的月份、最活跃的一天 ----------
  const hiTop = listTop + listH + 22;
  const hiH = 122;
  drawCard(ctx, left, hiTop, innerW, hiH, cardFill, 28);
  drawText(ctx, model.labels.highlights, left + 32, hiTop + 38, {
    size: 15,
    weight: 700,
    color: TEXT,
  });
  const highlights = [
    model.stats[4] ? { value: model.stats[4].value, label: model.stats[4].label } : null,
    model.stats[5] ? { value: model.stats[5].value, label: model.stats[5].label } : null,
    model.bestDay ? { value: model.bestDay.value.split("  ")[1] ?? model.bestDay.value, label: model.bestDay.label } : null,
  ].filter((item): item is { value: string; label: string } => item !== null);
  const hiW = (innerW - 64 - 24 * (highlights.length - 1)) / Math.max(1, highlights.length);
  highlights.forEach((item, index) => {
    const hx = left + 32 + index * (hiW + 24);
    drawText(ctx, item.value, hx, hiTop + 78, { size: 24, weight: 800, color: palette[index] });
    drawText(ctx, item.label, hx, hiTop + 102, { size: 12, color: MUTED });
    if (index < highlights.length - 1) {
      ctx.strokeStyle = DIVIDER;
      ctx.beginPath();
      ctx.moveTo(hx + hiW + 12, hiTop + 46);
      ctx.lineTo(hx + hiW + 12, hiTop + 112);
      ctx.stroke();
    }
  });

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
