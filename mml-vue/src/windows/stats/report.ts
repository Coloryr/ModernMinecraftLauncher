// 游玩报告（年度总结）：仿 Steam Replay 的竖版海报
//
// 版式是"一叠彩色大卡片"：深色底 + 纯色块 + 大号白字，月柱与列表放在深色卡里。
// 预览与导出是同一张 canvas，看到什么就导出什么。
//
// 颜色只从主题的强调色取色相（派生四档），底色与卡片按色相压暗或提亮：跟随窗口主题出
// 暗色 / 亮色两套海报，两套都不取具体色值，只取同一个色相。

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
  /** 加载器 id，没有真实图标时按它画对应占位图；空串按自定义加载器画 */
  loader: string;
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
  /** 加载器分布：加载器与版本合成一行，如「Fabric 0.16.9」 */
  loaders: ReportRow[];
  /** 各块小标题 */
  labels: {
    /** 每月游玩 */
    months: string;
    /** 玩得最多的实例 */
    topInstance: string;
    /** 游戏版本 */
    versions: string;
    /** 加载器（含版本） */
    loaders: string;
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

/** 预渲染图里立方体的上边缘（实测 0.008） */
const ART_TOP = 0.008;
/** 预渲染图里立方体底边在画框里的位置（实测 0.984） */
const ART_BOTTOM = 0.984;

/**
 * 画一块方块：有预渲染的 3D 图就贴图，没有才用顶面 / 侧面现拼等距立方体
 *
 * 现拼的立方体正面只有半个方框高，比游戏里的方块图标扁一截，所以优先贴图。
 *
 * - `img`: 预渲染图，可为 null
 * - `cx` / `bottom`: 立方体底边中点落在哪，单位 px
 * - `size`: 立方体高度，单位 px（宽度按图形的比例走）
 * - `faces`: 现拼用的顶面与侧面
 * - `alpha`: 不透明度，默认 1
 */
function drawCube(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement | null | undefined,
  cx: number,
  bottom: number,
  size: number,
  faces: BlockTextures | null | undefined,
  alpha = 1,
) {
  if (img) {
    // 按高度定画框，立方体顶边正好落在 bottom - size，不会顶进上面的标签
    const box = size / (ART_BOTTOM - ART_TOP);
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.drawImage(img, cx - box / 2, bottom - box * ART_BOTTOM, box, box);
    ctx.restore();
    return;
  }
  if (faces) {
    drawIsoBlock(ctx, cx - size / 2, bottom - size, size, faces, alpha);
  }
}

/**
 * 在卡片里点立体方块当装饰
 *
 * `maxBlocks > 0` 时随机：每张卡随机 1..maxBlocks 块、随机挑方块、随机大小与位置；
 * `maxBlocks = 0` 时固定一块，大小与位置写死（小卡片用，每次生成都一样）。
 * 方块都画在卡片底色之上、正文之前，文字与图表始终压在上面。
 *
 * - `picks`: 可用的立体方块贴图；固定模式下只用第一块
 * - `art`: 与 picks 同序的预渲染 3D 图，优先贴图
 * - `maxBlocks`: 随机模式下的上限，0 表示固定位置
 */
function drawCardBlocks(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  radius: number,
  picks: BlockTextures[],
  art: (HTMLImageElement | null)[],
  maxBlocks: number,
) {
  ctx.save();
  roundRect(ctx, x, y, w, h, radius);
  ctx.clip();
  if (maxBlocks === 0) {
    // 位置固定、方块也固定：调用方只给一块，压在同一处，每次生成都一样
    const size = 96;
    const img = art[0] ?? null;
    const faces = picks[0] ?? null;
    if (img) {
      ctx.save();
      ctx.globalAlpha = 0.9;
      ctx.drawImage(img, x + w - size * 0.62, y + h - size * 0.72, size, size);
      ctx.restore();
    } else if (faces) {
      drawIsoBlock(ctx, x + w - size * 0.62, y + h - size * 0.72, size, faces, 0.9);
    }
    ctx.restore();
    return;
  }
  const count = 1 + Math.floor(random01() * maxBlocks);
  const minX = x + w * 0.52;
  const maxX = x + w - 12;
  for (let i = 0; i < count; i += 1) {
    const pick = Math.floor(random01() * Math.max(picks.length, art.length, 1));
    const img = art.length > 0 ? art[pick % art.length] : null;
    const faces = picks.length > 0 ? picks[pick % picks.length] : null;
    if (!img && !faces) continue;
    // 边长取 16 的整数倍（4~6 格像素），等距方块才是 1:1 的贴图比例
    const size = BLOCK_SIZES[Math.floor(random01() * BLOCK_SIZES.length)];
    const px = minX + random01() * Math.max(0, maxX - minX - size);
    // 让开卡片顶部那一条（标题与统计期间压在那儿）
    const top = y + Math.min(48, h * 0.28);
    const py = top + random01() * Math.max(0, y + h - size - 12 - top);
    if (img) {
      ctx.save();
      ctx.globalAlpha = 0.85;
      ctx.drawImage(img, px, py, size, size);
      ctx.restore();
    } else if (faces) {
      drawIsoBlock(ctx, px, py, size, faces, 0.85);
    }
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
  art: (HTMLImageElement | null)[] = [],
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
  if ((picks && picks.length > 0) || art.length > 0) {
    drawCardBlocks(ctx, x, y, w, h, radius, picks ?? [], art, maxBlocks);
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
 * 方块边上某个方向到中心的距离
 *
 * 射线起点贴着方块边缘用：正对边时是半边长，斜对角落时是最远的 sqrt(2) 倍。
 *
 * - `angle`: 方向弧度
 * - `half`: 方块半边长，单位 px
 *
 * # 返回值
 *
 * 该方向到方块边缘的距离，单位 px
 */
function blockEdgeAt(angle: number, half: number): number {
  const dx = Math.abs(Math.cos(angle));
  const dy = Math.abs(Math.sin(angle));
  return half / Math.max(dx, dy, 0.0001);
}

/**
 * 画一圈向外辐射的光爆
 *
 * 在离屏画布上铺一圈扇形再原样贴回来：射线是实心的，不做渐变也不做模糊。
 *
 * - `cx` / `cy`: 圆心
 * - `inner` / `outer`: 射线的默认起点与最大半径，单位 px
 * - `tint`: 光的颜色
 * - `edgeAt`: 按角度给起点距离；给了就让每根射线贴着自己的方块边起头
 */
function drawLightBurst(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  inner: number,
  outer: number,
  tint: string,
  edgeAt?: (angle: number) => number,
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
    const half = step * (0.16 + Math.random() * 0.26);
    // 起点贴着方块（给了 edgeAt 时按角度取），射线一律从起点往 outer 方向长
    const baseL = edgeAt ? edgeAt(angle - half) : inner;
    const baseC = edgeAt ? edgeAt(angle) : inner;
    const baseR = edgeAt ? edgeAt(angle + half) : inner;
    const len = baseC + Math.max(8, (outer - baseC) * (0.5 + Math.random() * 0.5));
    layer.beginPath();
    layer.moveTo(Math.cos(angle - half) * baseL, Math.sin(angle - half) * baseL);
    layer.lineTo(Math.cos(angle) * len, Math.sin(angle) * len);
    layer.lineTo(Math.cos(angle + half) * baseR, Math.sin(angle + half) * baseR);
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
 * 领奖台用 2D 平铺的方块面，和立体图不是一套观感。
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
/** 每个加载器的占位像素画色块只合并一次，键是加载器 id（认不出归 custom） */
const PLACEHOLDER_BLOCKS = new Map<string, ReturnType<typeof pixelArtBlocks>>();

/**
 * 画实例占位图：实例列表那枚像素画，不画成立体方块
 *
 * 像素画那层每块向外扩 0.3px：相邻色块互相压住，缩放时缝里不透出底色。
 *
 * - `x` / `y` / `size`: 图标方框
 * - `loader`: 加载器 id；与实例列表的占位图同一套，认不出时用自定义扳手
 */
function drawPlaceholder(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  size: number,
  loader: string,
) {
  const key = INSTANCE_ART[loader] ? loader : "custom";
  const art = INSTANCE_ART[key];
  let blocks = PLACEHOLDER_BLOCKS.get(key);
  if (!blocks) {
    blocks = pixelArtBlocks(art);
    PLACEHOLDER_BLOCKS.set(key, blocks);
  }
  // 与 InstancePlaceholder 的 SVG 默认 preserveAspectRatio 一致：非正方形画布按比例居中
  const cell = Math.min(size / art.rows[0].length, size / art.rows.length);
  const left = x + (size - art.rows[0].length * cell) / 2;
  const top = y + (size - art.rows.length * cell) / 2;
  blocks.forEach((b) => {
    ctx.fillStyle = b.fill;
    ctx.fillRect(left + b.x * cell - 0.3, top + b.y * cell - 0.3, b.w * cell + 0.6, cell + 0.6);
  });
}

/** 报告要贴的图，没加载出来时用色块 / 像素画兜底 */
export interface ReportImages {
  /** 启动器图标 */
  launcher?: HTMLImageElement | null;
  /** 玩家头像 */
  avatar?: HTMLImageElement | null;
  /** 榜单里那几个实例的图标，键为实例 uuid */
  instances?: Record<string, HTMLImageElement | null>;
  /** 底图世界的方块贴图；缺图就是纯色底 */
  world?: WorldTextures;
  /** 预算好的地形底图（Rust 的切片）；有它就贴图，没有才画程序化那张 */
  backdrop?: HTMLImageElement | null;
  /** 卡片装饰用的立体方块，每张卡随机挑几块点到右上到下右的位置 */
  decor?: BlockTextures[];
  /** 卡片装饰 / 月柱顶上的预渲染 3D 方块图，与 `decor` 同序；拿不到时退回现拼 */
  decorArt?: (HTMLImageElement | null)[];
  /** 颁奖台的方块，按冠军 / 亚军 / 季军排 */
  podium?: BlockTextures[];
  /** 三张数据小卡右下角固定的那块方块，按卡片顺序；缺项时退回随机装饰 */
  cardDecor?: (BlockTextures | null)[];
  /** 与 `cardDecor` 同序的预渲染 3D 图，优先贴图 */
  cardArt?: (HTMLImageElement | null)[];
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
    // 小卡位置固定、方块也固定：每张卡只给自己那一块，缺图才退回随机装饰
    const cardFaces = images?.cardDecor?.[index] ?? null;
    const cardImg = images?.cardArt?.[index] ?? null;
    drawCard(
      ctx,
      x,
      smallTop,
      smallW,
      smallH,
      cardFill,
      24,
      cardFaces ? [cardFaces] : decor,
      cardImg ? [cardImg] : images?.decorArt ?? [],
      0,
    );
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

  // 冠亚季军与第四、第五：五块方块并排压在同一条底线上，冠军居中最高，名次越靠外越矮
  const topFive = model.topInstances.slice(0, 5);
  const podium = images?.podium ?? [];
  /** 五块共用的底边，台阶的高低差全由边长给 */
  const podiumBottom = rankTitleY + 376;
  /** 冠 / 亚 / 季 / 第四 / 第五的方块边长：一路递减，后一名一定比前一名小 */
  const podiumSizes = [200, 168, 140, 112, 88];
  /** 相邻两块之间的缝：五块之间四条缝一样宽 */
  const podiumGap = 48;
  /** 各块上方那个实例图标的边长：跟着方块一起递减 */
  const podiumIcons = [88, 72, 60, 46, 38];
  /** 从左到右的排列：第四、亚军、冠军、季军、第五 */
  const podiumRow = [3, 1, 0, 2, 4];
  /** 整排宽度：五块边长加四条缝 */
  const podiumW = podiumSizes.reduce((sum, size) => sum + size, 0) + podiumGap * 4;
  /**
   * 整排的左起点：按整排宽度居中，左右留白一样宽
   *
   * 两侧的块大小不同（季军比亚军小），把冠军钉在正中会让整排偏一边；
   * 这里居中整排，冠军会略偏中线右侧几十像素，远看才是居中的。
   */
  const podiumLeft = (REPORT_W - podiumW) / 2;
  /** 五块方块的左边缘，按名次索引；podiumX[0] 是冠军 */
  const podiumX = new Array<number>(5).fill(0);
  let podiumCursor = podiumLeft;
  for (const index of podiumRow) {
    podiumX[index] = podiumCursor;
    podiumCursor += podiumSizes[index] + podiumGap;
  }

  /**
   * 名次 → 光晕与光爆的颜色
   *
   * 五个名次各不相同，且跟各自那块方块的料子对得上：冠军钻石青、亚军金、季军铁银、
   * 第四绿宝石、第五铜橙。换领奖台方块时这里要一起换，别让两个名次撞色。
   */
  const lightOf = (rank: number): { glow: [string, string, string]; burst: string } => {
    if (rank === 2) {
      return {
        glow: ["rgba(255, 240, 170, 0.9)", "rgba(255, 208, 96, 0.5)", "rgba(255, 196, 70, 0.2)"],
        burst: "rgba(255, 208, 78, 1)",
      };
    }
    if (rank === 3) {
      return {
        glow: ["rgba(238, 248, 255, 0.9)", "rgba(196, 220, 244, 0.5)", "rgba(176, 204, 236, 0.2)"],
        burst: "rgba(220, 238, 255, 1)",
      };
    }
    if (rank === 4) {
      return {
        glow: ["rgba(198, 255, 220, 0.9)", "rgba(94, 242, 168, 0.5)", "rgba(52, 200, 136, 0.2)"],
        burst: "rgba(112, 246, 176, 1)",
      };
    }
    if (rank === 5) {
      return {
        glow: ["rgba(255, 226, 196, 0.9)", "rgba(238, 154, 96, 0.5)", "rgba(220, 118, 62, 0.2)"],
        burst: "rgba(246, 160, 96, 1)",
      };
    }
    return {
      glow: ["rgba(190, 252, 255, 0.95)", "rgba(110, 228, 240, 0.5)", "rgba(80, 196, 214, 0.2)"],
      burst: "rgba(150, 244, 252, 1)",
    };
  };

  /**
   * 铺一位获奖实例的「太阳」：光从实例图标发出来，一圈光晕加一圈往外射的光
   *
   * 圆心取图标中心，每根射线的根部按角度贴在图标边上（正对边是半边长、对着角是最远的
   * 对角距离），整圈从图标边缘往外射，像手画的太阳；光晕同样围着图标。
   * 下半圈按领奖台底线裁掉，不会盖到第六名往后的列表。
   *
   * - `rank`: 名次，从 1 起，决定光的颜色与半径
   */
  const drawWinnerSun = (rank: number) => {
    const size = podiumSizes[rank - 1];
    const icon = podiumIcons[rank - 1];
    const cx = podiumX[rank - 1] + size / 2;
    const statsY = podiumBottom - size - 14;
    const cy = statsY - 18 - icon / 2;
    const light = lightOf(rank);
    // 图标边长的一半是射线最近的落点，斜着看要再放大对角的距离
    const inner = icon * Math.SQRT1_2 + 5;
    // 光的最大半径：图标越大光越长，五个名次各按自己的图标算
    const outer = inner + icon * 0.72;
    const glow = ctx.createRadialGradient(cx, cy, icon * 0.42, cx, cy, outer * 0.96);
    glow.addColorStop(0, light.glow[0]);
    glow.addColorStop(0.45, light.glow[1]);
    glow.addColorStop(0.8, light.glow[2]);
    glow.addColorStop(1, "rgba(255, 255, 255, 0)");
    ctx.save();
    ctx.globalAlpha = 0.8;
    ctx.fillStyle = glow;
    ctx.fillRect(cx - outer, cy - outer, outer * 2, outer * 2);
    ctx.restore();
    // 射线只留在领奖台底线以上
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, 0, REPORT_W, podiumBottom);
    ctx.clip();
    // 每根射线从图标边缘起头，整圈贴着图标往外射
    drawLightBurst(ctx, cx, cy, inner, outer, light.burst, (angle) =>
      blockEdgeAt(angle, icon / 2) + 4,
    );
    ctx.restore();
  };

  /**
   * 画一位获奖实例，从下往上排：方块（里面写名次）→ 时长与占比 → 图标 → 名字
   *
   * - `rank`: 名次，从 1 起，同时是 topFive 的下标 + 1，决定方块材质、字号与位置
   */
  const drawWinner = (rank: number) => {
    const row = topFive[rank - 1];
    if (!row) return;
    const size = podiumSizes[rank - 1];
    const icon = podiumIcons[rank - 1];
    const x = podiumX[rank - 1];
    const wx = x + size / 2;
    const top = podiumBottom - size;
    // 占比行贴着方块顶，图标再往上，名字压在图标上方
    const statsY = top - 14;
    const iconTop = statsY - 18 - icon;
    const main = rank === 1;

    const faces = podium[rank - 1] ?? podium[0] ?? null;
    if (faces) {
      drawPodiumBlock(ctx, x, top, size, faces);
    }
    // 名次写在方块正面偏下，字号跟块大小走
    ctx.save();
    ctx.shadowColor = "rgba(6, 10, 18, 0.6)";
    ctx.shadowBlur = 10;
    drawText(ctx, String(rank), wx, top + size * 0.64, {
      size: Math.round(size * 0.32),
      weight: 800,
      color: "#ffffff",
      align: "center",
      outline: "rgba(18, 28, 44, 0.85)",
      outlineWidth: main ? 6 : 5,
    });
    ctx.restore();

    drawIcon(ctx, images?.instances?.[row.uuid] ?? null, wx - icon / 2, iconTop, icon, row.loader);
    fitTextCenter(ctx, row.name, wx, iconTop - 12, size + 70, {
      size: main ? 15 : 12,
      weight: 700,
      color: "#ffffff",
      outline: "rgba(18, 28, 44, 0.8)",
      outlineWidth: 4,
    });
    drawText(ctx, row.value + " · " + row.percent + "%", wx, statsY, {
      size: main ? 14 : 12,
      weight: 700,
      color: "#ffffff",
      align: "center",
      outline: "rgba(18, 28, 44, 0.85)",
      outlineWidth: 4,
    });
  };

  // 五圈光先全部铺好，再压方块与文字：光的颜色不会盖到旁边的方块上
  for (let rank = 5; rank >= 1; rank -= 1) {
    if (topFive[rank - 1]) drawWinnerSun(rank);
  }
  // 标题压在光上面：冠军的射线会扫到这一行，先画就会被盖住
  drawText(ctx, model.labels.topInstance, left, rankTitleY, { size: 18, weight: 700, color: TEXT });
  drawText(ctx, model.labels.rank, right, rankTitleY, { size: 13, color: MUTED, align: "right" });
  // 名次越靠后越先画，冠军最后压在最上面
  for (const rank of [4, 5, 2, 3, 1]) drawWinner(rank);
  // 第 6 名往后：排在领奖台下面，左列 6~8、右列 9~10
  const rest = model.topInstances.slice(5);
  /** 每个列表列宽：两列平分内容区，行内从左到右是名次、图标、名字、占比 */
  const sideW = (innerW - 40) / 2;
  const restRowH = 40;
  const restTop = podiumBottom + 30;
  /** 左列放前一半，右列放剩下的一半 */
  const restHalf = Math.ceil(rest.length / 2);
  rest.forEach((row, index) => {
    const onLeft = index < restHalf;
    const line = onLeft ? index : index - restHalf;
    const x0 = onLeft ? left : right - sideW;
    const y0 = restTop + line * restRowH;
    const mid = y0 + restRowH / 2;
    drawText(ctx, String(index + 6), x0 + 2, mid + 5, { size: 13, weight: 700, color: MUTED });
    drawIcon(ctx, images?.instances?.[row.uuid] ?? null, x0 + 28, mid - 14, 28, row.loader);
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
  const rowY = restTop + restRowH * Math.max(1, restHalf) + 4;

  // ---------- 每月游玩 ----------
  const monthTop = rowY + 22;
  const monthH = 340;
  // 随机方块只点在右下角：铺在柱子后面，不挡读数
  const monthPick = Math.floor(
    Math.random() * Math.max(decor.length, images?.decorArt?.length ?? 0, 1),
  );
  drawCard(
    ctx,
    left,
    monthTop,
    innerW,
    monthH,
    cardFill,
    28,
    decor.length > 0 ? [decor[monthPick % decor.length]] : [],
    images?.decorArt?.length ? [images.decorArt[monthPick % images.decorArt.length]] : [],
    0,
  );
  // 标题左边点一块小方块，与下面分布卡的栏标题同一套；标题、说明与柱子一起右让
  const monthMark = 26;
  const monthInset = monthMark + 12;
  const monthMarkArt = images?.decorArt?.length
    ? images.decorArt[Math.floor(Math.random() * images.decorArt.length)]
    : null;
  drawCube(ctx, monthMarkArt, left + 32 + monthMark / 2, monthTop + 54, monthMark, null);
  drawText(ctx, model.labels.months, left + 32 + monthInset, monthTop + 48, {
    size: 18,
    weight: 700,
    color: TEXT,
  });

  // 最活跃的一天放在标题下面一行
  if (model.bestDay) {
    drawText(
      ctx,
      model.bestDay.label + "  " + model.bestDay.value,
      left + 32 + monthInset,
      monthTop + 74,
      { size: 13, color: TEXT, alpha: 0.72 },
    );
  }
  // 同一行右端补上页面上没有的「平均每天」与「最忙的月份」：这一行右边本来空着，
  // 月柱从下一行才开始
  const rhythm = [model.stats[4], model.stats[5]].filter((item): item is ReportStat => !!item);
  if (rhythm.length > 0) {
    drawText(
      ctx,
      rhythm.map((item) => item.label + " " + item.value).join(" · "),
      right - 32,
      monthTop + 74,
      { size: 13, color: MUTED, align: "right" },
    );
  }
  const barsLeft = left + 32 + monthInset;
  const barsW = innerW - 64 - monthInset;
  const barsTop = monthTop + 96;
  const barsH = 200;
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
      const art = images?.decorArt?.length
        ? images.decorArt[index % images.decorArt.length]
        : null;
      const barBlock = decor.length > 0 ? decor[index % decor.length] : null;
      const cube = 30;
      // 方块与柱顶之间留一道缝，不贴着柱子长
      const barGap = 8;
      drawCube(ctx, art, bx + slot / 2, barTop - barGap, cube, barBlock);
      const valueY = art || barBlock ? barTop - barGap - cube - 8 : barTop - barGap;
      drawText(ctx, bar.value, bx + slot / 2, valueY, {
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

  // ---------- 游戏版本 / 加载器（含版本） ----------
  const listTop = monthTop + monthH + 22;
  /** 卡高：六行之外还要留出右下角那块方块的位置，所以比月柱卡更高 */
  const listH = 420;
  // 右下角点一块随机方块：位置固定、只露一角，方块每次生成都换
  const cornerPick = Math.floor(
    Math.random() * Math.max(decor.length, images?.decorArt?.length ?? 0, 1),
  );
  drawCard(
    ctx,
    left,
    listTop,
    innerW,
    listH,
    cardFill,
    28,
    decor.length > 0 ? [decor[cornerPick % decor.length]] : [],
    images?.decorArt?.length ? [images.decorArt[cornerPick % images.decorArt.length]] : [],
    0,
  );
  const colGap = 24;
  const colW = (innerW - 64 - colGap) / 2;
  const lists = [
    { title: model.labels.versions, rows: model.versions, color: palette[0] },
    { title: model.labels.loaders, rows: model.loaders, color: palette[2] },
  ];
  /** 栏标题左边那块小方块的边长，单位 px */
  const mark = 26;
  lists.forEach((list, index) => {
    const lx = left + 32 + index * (colW + colGap);
    // 标题左边点一块随机方块：标题与下面的行一起右移，列内仍然左对齐
    const markArt = images?.decorArt?.length
      ? images.decorArt[Math.floor(Math.random() * images.decorArt.length)]
      : null;
    const markFaces = decor.length > 0 ? decor[Math.floor(Math.random() * decor.length)] : null;
    drawCube(ctx, markArt, lx + mark / 2, listTop + 54, mark, markFaces);
    const tx = lx + mark + 12;
    const rowW = colW - mark - 12;
    drawText(ctx, list.title, tx, listTop + 48, { size: 15, weight: 700, color: TEXT });
    list.rows.forEach((row, rowIndex) => {
      const rowTop = listTop + 82 + rowIndex * 46;
      // 先量右侧数值的宽度，名字按剩下的宽度截断
      ctx.save();
      ctx.font = "400 11.5px " + fontCache;
      const valueW = ctx.measureText(row.value).width;
      ctx.restore();
      fitText(ctx, row.name, tx, rowTop + 14, rowW - valueW - 10, { size: 13, color: TEXT });
      drawText(ctx, row.value, tx + rowW, rowTop + 14, {
        size: 11.5,
        color: MUTED,
        align: "right",
      });
      drawTrack(ctx, TRACK_BG, list.color, tx, rowTop + 22, rowW, row.ratio, 4);
    });
  });


  // ---------- 页脚：左边生成时间，右边统计期间 ----------
  drawText(ctx, model.generated, left, REPORT_H - 34, { size: 13, color: MUTED });
  if (model.period) {
    drawText(ctx, model.period, right, REPORT_H - 34, { size: 13, color: MUTED, align: "right" });
  }
}

/**
 * 画实例图标：方角，完整铺满一格的图；没有图标时铺实例列表那枚像素画
 *
 * - `loader`: 没有真实图标时按加载器选占位图，与实例列表保持同一套
 */
function drawIcon(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement | null,
  x: number,
  y: number,
  size: number,
  loader: string,
) {
  if (!img) {
    drawPlaceholder(ctx, x, y, size, loader);
    return;
  }
  ctx.drawImage(img, x, y, size, size);
}
