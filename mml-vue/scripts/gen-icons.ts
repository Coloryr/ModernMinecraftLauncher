/* eslint-disable no-console */
// 生成项目图标总览页 design/icons.html（在仓库根或 mml-vue 下都能跑）
//
//   node mml-vue/scripts/gen-icons.ts        （= cd mml-vue && npm run gen:icons）
//
// 数据全部现读源码，不另存一份清单：
//   - 图标表：src/components/ui/glyphs.ts，名字 / 说明 / 分类都从注释里取
//   - 内联图标：src/**/*.vue|ts 里手写的 <svg>，按几何去重，列出每一处使用位置
//   - 静态资源：src/assets/*.svg 与 design/ 下的设计源文件
//   - 动态图形：形状由脚本算出来的，图表、手柄示意图、方块占位图这类，只列说明不渲染
//
// 产物是一张合并的表：四个来源都进同一张网格，同一个形状只出现一次——
// 与图标表同形的手写副本并进图标那一格，卡片徽章标明来源，页面上的按钮只做筛选、不分组。
//
// 内联图标的说明写在 INLINE_NOTES，按几何指纹索引：形状一改指纹就变，
// 对应说明会退回"未登记"，页面上一眼能看出来，重新登记即可。

import { createHash } from "node:crypto";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(root, "..");
const srcRoot = join(root, "src");
const outFile = join(repoRoot, "design", "icons.html");

/** 图标表里的一项 */
interface Glyph {
  /** 图标名，即 GLYPHS 的键 */
  name: string;
  /** 视窗内的几何，不含 svg 外壳 */
  markup: string;
  /** glyphs.ts 里那行注释写的用途 */
  note: string;
  /** 图标表里的分组名 */
  section: string;
}

/** 内联图标按几何去重后的一项 */
interface Inline {
  /** 几何指纹，也是 INLINE_NOTES 的键 */
  hash: string;
  /** 外壳标签，渲染时按需要补 fill / stroke */
  tag: string;
  /** 视窗内的几何 */
  inner: string;
  /** 出现位置，形如 src/x.vue:123 */
  sites: string[];
  /** 形状是否有一半由脚本算出来 */
  dynamic: boolean;
  /** 动态图形里能剥出一份静态形态时给这份几何，否则为空串 */
  preview: string;
  /** 与图标表里某个图标完全同形时给它的名字 */
  sameAs: string;
}

/** 内联图标的说明，键是几何指纹 */
const INLINE_NOTES: Record<string, { name: string; note: string }> = {
  // ---- 只此一处的内联图标 ----
  "3e28689e": { name: "check 12", note: "窗口最大化菜单里的勾选项，按 12 视窗画，线宽比其他图标细一档。" },
  "5406d42d": { name: "eye", note: "查看皮肤：眼睛轮廓加瞳孔。" },
  "e4c13430": { name: "refresh-user", note: "一件短袖（皮肤）加右上角一圈刷新箭头，与「刷新 Token」的纯循环箭头区分开。" },
  "703d253c": { name: "logout", note: "重新登录：门框加向外的箭头。" },
  "571f606a": { name: "alert-triangle", note: "测试版 / 预发布版提示条左侧的警告三角。" },
  "e70ee9f4": { name: "users", note: "联机大厅入口：两个人的轮廓。" },
  "3ea0520d": { name: "mcmod", note: "MC 百科站标的矢量重绘：圆角方框加 MC 文字，颜色跟按钮走。" },
  "af31757a": { name: "external", note: "打开项目页面，方框加向外的箭头。" },
  "1fa96d93": { name: "minimize 12", note: "窗口最小化，12 视窗、1.1 线宽。" },
  "45190b4c": { name: "close 12", note: "窗口关闭，12 视窗。" },
  "8447174d": { name: "maximize 12", note: "窗口最大化按钮，两态切换；这里画的是常规态，最大化后换成两框叠放那版。" },
  "3e31ed4b": { name: "cape", note: "账户网格的披风角标。" },
  "55f75465": { name: "link", note: "收藏窗口「打开网址」，两段链条。" },
  "ea2d3fba": { name: "home", note: "顶栏「启动器主页」开关。" },
  "10e5f688": { name: "book", note: "顶栏「帮助」。" },
  // ---- 形状有一半由脚本算出来 ----
  "caab198a": { name: "方块占位图", note: "空实例图标：按种子生成一片色块，再用 SVG 逐块铺出来，视窗跟着方块数走。" },
  "b425c2d7": { name: "手柄示意图", note: "设置页的手柄图：机身、触摸板、摇杆、十字键、按键的矩形都由 geo 算出来，还会高亮当前按下的键。" },
  "94ccab8a": { name: "环形统计图", note: "统计页的实例占比环：每个实例一段 dasharray，颜色取实例配色。" },
  "da39a3ee": { name: "账户占位图", note: "账户头像 / 皮肤 / 披风的兜底：运行时按种子拼一份 SVG 再转成 data URI。" },
};

/** 静态 SVG 文件：独立文件，不走内联 */
const ASSETS = [
  {
    file: "mml-vue/src/assets/app-icon.svg",
    name: "app-icon.svg",
    note: "程序图标，512 视窗；与 src-tauri/icons 那套同源。",
    where: "用在帮助窗口顶部",
  },
  {
    file: "mml-vue/src/assets/java.svg",
    name: "java.svg",
    note: "Java 运行时入口的咖啡杯，固定橙色描边，不跟 currentColor 走。",
    where: "用在 Java 安装弹窗",
  },
  {
    file: "design/icon/f-blend.svg",
    name: "f-blend.svg",
    note: "图标方案 F「拼接」：左半科技方块、右半草方块。",
    where: "设计源文件，app-icon.svg 由它导出",
  },
  {
    file: "design/icon/f-blend-gear.svg",
    name: "f-blend-gear.svg",
    note: "方案 F 的齿轮版。",
    where: "设计源文件，主题工坊 mml-theme-studio 用它",
  },
  {
    file: "design/cursor/gamepad-cursor.svg",
    name: "gamepad-cursor.svg",
    note: "一圈带径向渐变的灰色圆环，按 32 画、24 到 32 等比缩放。",
    where: "设计源文件，手柄驱动时当指针",
  },
];

/** 几何里要保留的属性；class、stroke-width 这类外观不算形状 */
const GEOM_ATTRS = ["d", "points", "cx", "cy", "r", "x", "y", "width", "height", "rx", "transform", "x1", "y1", "x2", "y2", "fill", "stroke"];

/** 命中说明形状由脚本算，静态渲染不出来 */
const DYNAMIC_RE = /\{\{|\$\{|v-for|v-if|v-else|v-show|:\w+=/;

/** 每种图形必须自带的几何属性，缺一个就说明它原来是绑定出来的 */
const REQUIRED_ATTRS: Record<string, string[]> = {
  path: ["d"],
  rect: ["x", "y", "width", "height"],
  circle: ["cx", "cy", "r"],
  ellipse: ["cx", "cy", "rx", "ry"],
  line: ["x1", "y1", "x2", "y2"],
  polyline: ["points"],
  polygon: ["points"],
  text: ["x", "y"],
};

/**
 * HTML 文本转义
 *
 * - `value`: 要写进属性或文本的字符串
 *
 * # 返回值
 *
 * 转义后的字符串
 */
function esc(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

/**
 * 把一段 SVG 子元素压成形状指纹
 *
 * 只留几何元素与几何属性；class、stroke-width 这类外观会被丢掉，所以同一形状
 * 换个尺寸或换个类名仍然算同一项。
 *
 * - `markup`: svg 外壳之内的几何
 *
 * # 返回值
 *
 * 可直接比较的指纹串
 */
function geometry(markup: string): string {
  const parts: string[] = [];
  for (const match of markup.matchAll(/<([a-z]+)\b([^>]*?)\/?>/g)) {
    const tag = match[1];
    const kept: string[] = [];
    for (const attr of match[2].matchAll(/([\w:-]+)="([^"]*)"/g)) {
      if (!GEOM_ATTRS.includes(attr[1])) continue;
      kept.push(attr[1] + "=" + attr[2].replace(/\s+/g, ","));
    }
    parts.push(tag + (kept.length ? "{" + kept.join(";") + "}" : ""));
  }
  return parts.join("|");
}

/**
 * 读图标表：名字、几何、说明、分组都从 glyphs.ts 里取
 *
 * # 返回值
 *
 * 按文件里的先后顺序排列的图标
 */
function readGlyphs(): Glyph[] {
  const source = readFileSync(join(srcRoot, "components/ui/glyphs.ts"), "utf8");
  const out: Glyph[] = [];
  let section = "";
  let note = "";
  let inNote = false;
  for (const line of source.split("\n")) {
    const heading = line.match(/^\s*\/\/ -{4,} (.+) -{4,}\s*$/);
    if (heading) {
      section = heading[1];
      note = "";
      inNote = false;
      continue;
    }
    const single = line.match(/^\s*\/\*\*\s*(.+?)\s*\*\/\s*$/);
    if (single) {
      note = single[1];
      inNote = false;
      continue;
    }
    if (/^\s*\/\*\*\s*$/.test(line)) {
      note = "";
      inNote = true;
      continue;
    }
    if (inNote && /^\s*\*\s+(.+?)\s*$/.test(line)) {
      note += (note ? " " : "") + line.trim().replace(/^\*\s+/, "");
      continue;
    }
    if (/^\s*\*\/\s*$/.test(line)) {
      inNote = false;
      continue;
    }
    const entry = line.match(/^\s*(?:"([a-z0-9-]+)"|([a-z0-9-]+)):\s*'(.*)',\s*$/);
    if (entry) {
      out.push({ name: entry[1] ?? entry[2], markup: entry[3], note, section });
      note = "";
    }
  }
  return out;
}

/**
 * 递归收集要扫描的源码文件
 *
 * - `dir`: 起始目录
 * - `out`: 结果追加到这里
 */
function collectSource(dir: string, out: string[]): void {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "generated") continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory()) collectSource(full, out);
    else if (/\.(vue|ts)$/.test(entry.name)) out.push(full);
  }
}

/**
 * 把一条内联 svg 拆成外壳标签与壳内几何
 *
 * - `svg`: 源码里那段完整的 svg
 *
 * # 返回值
 *
 * 外壳标签已去掉 Vue 绑定，壳内几何已去掉注释，另外给出外壳上有没有视窗
 */
function splitSvg(svg: string): { tag: string; inner: string; box: boolean } {
  const open = svg.match(/^<svg\b[^>]*>/);
  if (!open) return { tag: "", inner: svg, box: false };
  return {
    tag: open[0].replace(/\s(?::[\w-]+|v-[a-z-]+)="[^"]*"/g, ""),
    inner: svg.slice(open[0].length, svg.lastIndexOf("</svg>")).replace(/<!--[\s\S]*?-->/g, ""),
    box: /viewBox/i.test(open[0]),
  };
}

/**
 * 从动态图形里剥出一份静态形态
 *
 * 只处理"两态里挑一态"这种写法：去掉 template v-else 与绑定后还剩合法几何的才认，
 * 剥完仍有插值或绑定的一律返回空串，宁可不画也不画错。
 *
 * - `inner`: svg 外壳之内的几何
 *
 * # 返回值
 *
 * 静态几何；剥不出来时为空串
 */
function previewOf(inner: string): string {
  let text = inner.replace(/<template v-else>[\s\S]*?<\/template>/g, "");
  text = text.replace(/\s(?::[\w-]+|v-if|v-else-if|v-else|v-for|v-show)="[^"]*"/g, "");
  text = text.replace(/\s(v-else|v-if|v-for)(?=[\s>])/g, "");
  if (/{{|\$\{|:\w+=/.test(text)) return "";
  // 位置原本是绑定出来的图形，剥掉绑定就没了尺寸，画出来是空白，按剥不出来处理
  for (const element of text.matchAll(/<([a-z]+)\b([^>]*)>/g)) {
    const required = REQUIRED_ATTRS[element[1]];
    if (required && required.some((name) => !element[2].includes(" " + name + "="))) return "";
  }
  return text.trim();
}

/**
 * 外壳缺 fill / stroke 时补上默认描边，否则这些图标在本页会被画成黑色实心
 *
 * - `tag`: svg 的外壳标签
 *
 * # 返回值
 *
 * 补好默认外观的外壳标签
 */
function decorate(tag: string): string {
  if (!tag) return tag;
  const hasFill = /\sfill="/.test(tag);
  const hasStroke = /\sstroke="/.test(tag);
  if (hasFill && hasStroke) return tag;
  // 有的图标只写 fill="none"，stroke 交给父级的 CSS（如文件树的 .tree-folder-icon），
  // 到这里就没那条 CSS 了：缺哪个补哪个，否则要么填成实心、要么什么都画不出来
  const extra = (hasStroke ? "" : ' stroke="currentColor"') + (hasFill ? "" : ' fill="none"');
  return tag.replace(/^<svg\b/, "<svg" + extra);
}

const glyphs = readGlyphs();
const glyphByGeometry = new Map(glyphs.map((glyph) => [geometry(glyph.markup), glyph.name]));

const sourceFiles: string[] = [];
collectSource(srcRoot, sourceFiles);

const inlineByHash = new Map<string, Inline>();
for (const file of sourceFiles.sort()) {
  const source = readFileSync(file, "utf8");
  for (const match of source.matchAll(/<svg\b[^>]*>[\s\S]*?<\/svg>/g)) {
    const { tag, inner, box } = splitSvg(match[0]);
    // 注释里顺口提到的 svg 没有视窗，不算图标；视窗写成绑定的仍算图形，只是渲染不了
    if (!tag || !box) continue;
    const shape = geometry(inner);
    const hash = createHash("sha1").update(shape).digest("hex").slice(0, 8);
    const dynamic = DYNAMIC_RE.test(inner);
    let item = inlineByHash.get(hash);
    if (!item) {
      item = {
        hash,
        tag,
        inner,
        sites: [],
        dynamic,
        preview: dynamic ? previewOf(inner) : inner,
        sameAs: glyphByGeometry.get(shape) ?? "",
      };
      inlineByHash.set(hash, item);
    }
    const line = source.slice(0, match.index).split("\n").length;
    item.sites.push(relative(root, file).split("\\").join("/") + ":" + line);
  }
}

const inlineAll = [...inlineByHash.values()].sort((a, b) => (a.sites[0] ?? "").localeCompare(b.sites[0] ?? ""));
const dynamicItems = inlineAll.filter((item) => item.dynamic && item.preview === "");
const inlineItems = inlineAll.filter((item) => !(item.dynamic && item.preview === ""));
// 与图标表同形的内联副本折进图标那一格：同一形状在页面里只出现一次
const inlineOnly = inlineItems.filter((item) => item.sameAs === "");
const glyphSites = new Map<string, string[]>();
for (const item of inlineItems) {
  if (!item.sameAs) continue;
  glyphSites.set(item.sameAs, [...(glyphSites.get(item.sameAs) ?? []), ...item.sites]);
}
const inlineSites = inlineOnly.reduce((sum, item) => sum + item.sites.length, 0);
const duplicateSites = [...glyphSites.values()].reduce((sum, list) => sum + list.length, 0);
const duplicateShapes = inlineItems.filter((item) => item.sameAs !== "");

for (const item of inlineAll) {
  // 并进图标卡的手写副本不单独渲染，用不到自己的说明
  if (!item.sameAs && !INLINE_NOTES[item.hash]) console.warn("未登记说明：" + item.hash + " " + item.sites.join(" "));
}

/** 总览里的一格；四种来源合成一张表，靠徽章区分 */
interface Entry {
  /** 来源：图标表 / 组件内联 / 静态文件 / 动态图形 */
  kind: "glyph" | "inline" | "file" | "dynamic";
  /** 徽章文案，如「图标表 · 手写 14 处」 */
  badge: string;
  /** 名字 */
  name: string;
  /** 一句话说明 */
  note: string;
  /** 图标框里的内容 */
  icon: string;
  /** 图标框要不要放大，静态文件用 */
  big: boolean;
  /** 附注，没有时为空串 */
  extra: string;
  /** 动态图形的源码片段，没有时为空串 */
  snippet: string;
  /** 使用位置，一行一个 */
  sites: string[];
  /** 复制按钮的内容，没有时为空串 */
  copy: string;
  /** 搜索串 */
  search: string;
}

/**
 * 图标表的一格
 *
 * 有手写副本时把那些位置挂在这里，同时不再单列一条内联记录。
 *
 * - `glyph`: 图标表里的一项
 *
 * # 返回值
 *
 * 见 [`Entry`]
 */
function glyphEntry(glyph: Glyph): Entry {
  const sites = glyphSites.get(glyph.name) ?? [];
  return {
    kind: "glyph",
    badge: sites.length ? "图标表 · 手写 " + sites.length + " 处" : "图标表",
    name: glyph.name,
    note: glyph.note,
    icon:
      '<svg class="glyph" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">' +
      glyph.markup +
      "</svg>",
    big: false,
    extra: sites.length ? "这 " + sites.length + " 处手写的形状与它完全一样，换成 GlyphIcon 即可" : "",
    snippet: "",
    sites,
    copy: '<GlyphIcon name="' + glyph.name + '" />',
    search: [glyph.name, glyph.note, glyph.section, "图标表", sites.join(" ")].join(" ").toLowerCase(),
  };
}

/**
 * 只在组件里手写、图标表里没有的一格
 *
 * - `item`: 去重后的一项
 *
 * # 返回值
 *
 * 见 [`Entry`]
 */
function inlineEntry(item: Inline): Entry {
  const known = INLINE_NOTES[item.hash];
  const name = known ? known.name : "未登记";
  return {
    kind: "inline",
    badge: "内联 ×" + item.sites.length,
    name,
    note: known ? known.note : "形状刚改过，说明还没登记，见 INLINE_NOTES。",
    icon: decorate(item.tag) + (item.dynamic ? item.preview : item.inner) + "</svg>",
    big: false,
    extra: "",
    snippet: "",
    sites: item.sites,
    copy: "",
    search: [name, item.hash, "内联", item.sites.join(" ")].join(" ").toLowerCase(),
  };
}

/**
 * 动态图形的一格：不画几何，给说明与源码片段
 *
 * - `item`: 去重后的一项
 *
 * # 返回值
 *
 * 见 [`Entry`]
 */
function dynamicEntry(item: Inline): Entry {
  const known = INLINE_NOTES[item.hash];
  const name = known ? known.name : "未登记";
  const note = known ? known.note : "形状刚改过，说明还没登记，见 INLINE_NOTES。";
  return {
    kind: "dynamic",
    badge: "动态",
    name,
    note,
    icon: "动态",
    big: false,
    extra: "",
    snippet: item.inner.trim(),
    sites: item.sites,
    copy: "",
    search: [name, note, item.hash, "动态", item.sites.join(" ")].join(" ").toLowerCase(),
  };
}

/**
 * 静态 SVG 文件的一格
 *
 * 文件内容就地转成 data URI，页面不依赖外部文件。
 *
 * - `asset`: ASSETS 里的一项
 *
 * # 返回值
 *
 * 见 [`Entry`]
 */
function fileEntry(asset: (typeof ASSETS)[number]): Entry {
  const data = readFileSync(join(repoRoot, asset.file));
  const kb = Math.max(1, Math.round(data.length / 1024));
  return {
    kind: "file",
    badge: "文件 · " + kb + " KB",
    name: asset.name,
    note: asset.note,
    icon: '<img alt="" src="data:image/svg+xml;base64,' + data.toString("base64") + '">',
    big: true,
    extra: asset.where,
    snippet: "",
    sites: [asset.file],
    copy: "",
    search: [asset.name, asset.note, asset.where, "文件"].join(" ").toLowerCase(),
  };
}

/**
 * 一格卡片
 *
 * - `entry`: 见 [`Entry`]
 *
 * # 返回值
 *
 * 卡片 HTML
 */
function entryCard(entry: Entry): string {
  const sites = entry.sites.map((site) => '<li class="site">' + esc(site) + "</li>").join("");
  const snippet = entry.snippet
    ? '<details class="snippet"><summary>看源码</summary><pre>' + esc(entry.snippet) + "</pre></details>"
    : "";
  const copy = entry.copy
    ? '<button class="card-copy" type="button" data-copy="' + esc(entry.copy) + '">复制</button>'
    : "";
  const box =
    '<div class="icon-box' +
    (entry.big ? " big" : "") +
    (entry.kind === "dynamic" ? " is-empty" : "") +
    '">' +
    entry.icon +
    "</div>";
  return (
    '<article class="item" data-kind="' +
    entry.kind +
    '" data-s="' +
    esc(entry.search) +
    '">' +
    box +
    '<div class="entry-body">' +
    '<p class="entry-head"><span class="entry-name">' +
    esc(entry.name) +
    '</span><span class="src">' +
    esc(entry.badge) +
    "</span>" +
    copy +
    "</p>" +
    '<p class="entry-note">' +
    esc(entry.note) +
    "</p>" +
    (entry.extra ? '<p class="entry-extra">' + esc(entry.extra) + "</p>" : "") +
    snippet +
    (sites ? '<ul class="sites">' + sites + "</ul>" : "") +
    "</div></article>"
  );
}
/** 页面样式：只用主题变量，与启动器同一套颜色与字号档位 */
const PAGE_CSS = `
:root {
  --icon-size: 26px;
  --glyph-weight: 1.5;
  color-scheme: dark;
}
[data-theme="Light"] {
  color-scheme: light;
}
* {
  box-sizing: border-box;
}
body {
  margin: 0;
  background: var(--bg);
  color: var(--text);
  font-family: "Microsoft YaHei", "PingFang SC", "Segoe UI", system-ui, sans-serif;
  font-size: 12.5px;
  line-height: 1.65;
  -webkit-font-smoothing: antialiased;
}
code {
  padding: 1px 5px;
  border-radius: 6px;
  background: var(--bg-hover);
  font-family: Consolas, "Cascadia Mono", monospace;
  font-size: 11.5px;
}
.page-head {
  position: sticky;
  top: 0;
  z-index: 20;
  padding: 14px 28px;
  border-bottom: 1px solid var(--border);
  background: color-mix(in srgb, var(--bg) 92%, transparent);
  backdrop-filter: blur(12px);
}
.head-row {
  display: flex;
  flex-wrap: wrap;
  gap: 24px;
  align-items: flex-end;
  justify-content: space-between;
}
h1 {
  margin: 0;
  font-size: 18px;
  font-weight: 650;
  letter-spacing: 0.2px;
}
.head-sub {
  margin: 4px 0 0;
  color: var(--text-dim);
  font-size: 11.5px;
}
.head-tools {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  align-items: center;
}
.tool-input {
  width: 220px;
  height: 28px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--bg-card);
  color: var(--text);
  font: inherit;
}
.tool-input:focus {
  border-color: var(--accent);
  outline: none;
}
.tool-slider {
  display: flex;
  gap: 6px;
  align-items: center;
  color: var(--text-dim);
  font-size: 11.5px;
}
.tool-slider input {
  width: 96px;
  accent-color: var(--accent);
}
.tool-slider span {
  min-width: 26px;
  color: var(--text);
  font-variant-numeric: tabular-nums;
  text-align: right;
}
.tool-btn {
  height: 28px;
  padding: 0 12px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--bg-card);
  color: var(--text);
  font: inherit;
  cursor: pointer;
  transition: background 0.12s ease-out, border-color 0.12s ease-out;
}
.tool-btn:hover {
  border-color: var(--accent-border);
  background: var(--bg-hover);
}
main {
  max-width: 1760px;
  padding: 20px 28px 72px;
}
.intro {
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--bg-card);
}
.intro p {
  margin: 0 0 8px;
}
.intro p:last-child {
  margin-bottom: 0;
}
.rules {
  margin: 8px 0;
  padding-left: 18px;
  color: var(--text-dim);
}
.rules li {
  margin: 2px 0;
}
.dim {
  color: var(--text-dim);
}
.toolbar {
  position: sticky;
  top: var(--head-h, 96px);
  z-index: 10;
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: center;
  margin: 16px 0 12px;
  padding: 8px 0;
  background: color-mix(in srgb, var(--bg) 92%, transparent);
  backdrop-filter: blur(12px);
}
.chip {
  height: 26px;
  padding: 0 12px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--bg-card);
  color: var(--text-dim);
  font: inherit;
  font-size: 11.5px;
  cursor: pointer;
  transition: background 0.12s ease-out, border-color 0.12s ease-out, color 0.12s ease-out;
}
.chip:hover {
  border-color: var(--accent-border);
  color: var(--text);
}
.chip.is-on {
  border-color: var(--accent-border);
  background: var(--accent-soft);
  color: var(--accent);
}
.chip b {
  margin-left: 4px;
  color: var(--text);
  font-weight: 600;
}
.chip.is-on b {
  color: var(--accent);
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(400px, 1fr));
  gap: 10px;
  align-items: start;
}
.item {
  display: flex;
  gap: 10px;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-card);
}
.item[hidden] {
  display: none;
}
.icon-box {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: center;
  width: calc(var(--icon-size) + 18px);
  height: calc(var(--icon-size) + 18px);
  overflow: hidden;
  border-radius: 8px;
  background: var(--bg-hover);
  color: var(--text);
}
.icon-box svg {
  width: var(--icon-size);
  height: var(--icon-size);
}
.icon-box.big {
  width: 64px;
  height: 64px;
}
.icon-box.big img {
  display: block;
  width: 52px;
  height: 52px;
}
.icon-box.is-empty {
  color: var(--text-sub);
  font-size: 10.5px;
  letter-spacing: 1px;
}
.glyph {
  stroke-width: var(--glyph-weight);
}
.entry-body {
  flex: 1 1 auto;
  min-width: 0;
}
.entry-head {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: center;
  margin: 0;
}
.entry-name {
  font-size: 12.5px;
  font-weight: 600;
  overflow-wrap: anywhere;
}
.src {
  padding: 1px 8px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--bg-hover);
  color: var(--text-sub);
  font-size: 10.5px;
}
.entry-note {
  margin: 2px 0 0;
  color: var(--text-dim);
  font-size: 11.5px;
}
.entry-extra {
  margin: 4px 0 0;
  color: var(--text-sub);
  font-size: 10.5px;
}
.card-copy {
  margin-left: auto;
  padding: 2px 6px;
  border: 1px solid transparent;
  border-radius: 6px;
  background: none;
  color: var(--text-sub);
  font: inherit;
  font-size: 10.5px;
  cursor: pointer;
  transition: color 0.12s ease-out, border-color 0.12s ease-out;
}
.card-copy:hover {
  border-color: var(--accent-border);
  color: var(--accent);
}
.sites {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 10px;
  margin: 6px 0 0;
  padding: 0;
  list-style: none;
}
.site {
  color: var(--text-sub);
  font-family: Consolas, "Cascadia Mono", monospace;
  font-size: 10.5px;
}
.snippet summary {
  margin-top: 4px;
  color: var(--text-sub);
  font-size: 10.5px;
  cursor: pointer;
}
.snippet pre {
  max-height: 220px;
  margin: 6px 0 0;
  padding: 8px 10px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--bg);
  color: var(--text-dim);
  font-size: 11px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.empty {
  margin: 48px 0;
  color: var(--text-sub);
  text-align: center;
}
@media print {
  .page-head,
  .toolbar {
    position: static;
  }
  .head-tools,
  .toolbar {
    display: none;
  }
}
`;

/** 页面脚本：按来源筛选、搜索、尺寸 / 线宽预览、明暗切换、复制 */
const PAGE_JS = `
(function () {
  var root = document.documentElement;
  var head = document.querySelector(".page-head");
  var search = document.getElementById("q");
  var size = document.getElementById("size");
  var sizeVal = document.getElementById("size-val");
  var weight = document.getElementById("weight");
  var weightVal = document.getElementById("weight-val");
  var themeBtn = document.getElementById("theme");
  var empty = document.getElementById("empty");
  var chips = Array.prototype.slice.call(document.querySelectorAll(".chip[data-filter]"));
  var items = Array.prototype.slice.call(document.querySelectorAll(".item"));
  var kind = "all";

  function measureHead() {
    root.style.setProperty("--head-h", head.offsetHeight + "px");
  }

  function applyFilter() {
    var term = search.value.trim().toLowerCase();
    var shown = 0;
    items.forEach(function (item) {
      var hitKind = kind === "all" || item.getAttribute("data-kind") === kind;
      var hitTerm = term === "" || (item.getAttribute("data-s") || "").indexOf(term) >= 0;
      var hit = hitKind && hitTerm;
      item.hidden = !hit;
      if (hit) shown += 1;
    });
    empty.hidden = shown > 0;
  }

  function legacyCopy(text) {
    var box = document.createElement("textarea");
    box.value = text;
    box.setAttribute("readonly", "");
    box.style.position = "fixed";
    box.style.top = "-100px";
    document.body.appendChild(box);
    box.select();
    try {
      document.execCommand("copy");
    } finally {
      document.body.removeChild(box);
    }
    return Promise.resolve();
  }

  function copyText(text) {
    // 剪贴板权限被拒时（file:// 打开最常见）退回选区复制，按钮反馈照常给
    if (navigator.clipboard && window.isSecureContext) {
      return navigator.clipboard.writeText(text).then(function () {}, function () {
        return legacyCopy(text);
      });
    }
    return legacyCopy(text);
  }

  chips.forEach(function (chip) {
    chip.addEventListener("click", function () {
      kind = chip.getAttribute("data-filter");
      chips.forEach(function (other) {
        other.classList.toggle("is-on", other === chip);
      });
      applyFilter();
    });
  });
  measureHead();
  if (window.ResizeObserver) new ResizeObserver(measureHead).observe(head);
  search.addEventListener("input", applyFilter);
  size.addEventListener("input", function () {
    root.style.setProperty("--icon-size", size.value + "px");
    sizeVal.textContent = size.value;
  });
  weight.addEventListener("input", function () {
    root.style.setProperty("--glyph-weight", weight.value);
    weightVal.textContent = Number(weight.value).toFixed(1);
  });
  themeBtn.addEventListener("click", function () {
    var next = root.getAttribute("data-theme") === "Dark" ? "Light" : "Dark";
    root.setAttribute("data-theme", next);
    themeBtn.textContent = next === "Dark" ? "切到浅色" : "切到深色";
  });
  document.addEventListener("click", function (event) {
    var button = event.target && event.target.closest ? event.target.closest("[data-copy]") : null;
    if (!button) return;
    var label = button.textContent;
    copyText(button.getAttribute("data-copy")).then(function () {
      button.textContent = "已复制";
      window.setTimeout(function () {
        button.textContent = label;
      }, 900);
    });
  });
  applyFilter();
})();
`;

const themes = readFileSync(join(srcRoot, "styles/themes.css"), "utf8");

const entries: Entry[] = [
  ...glyphs.map(glyphEntry),
  ...inlineOnly.map(inlineEntry),
  ...dynamicItems.map(dynamicEntry),
  ...ASSETS.map(fileEntry),
];

const FILTERS = [
  { id: "all", label: "全部", count: entries.length },
  { id: "glyph", label: "图标表", count: glyphs.length },
  { id: "inline", label: "内联", count: inlineOnly.length },
  { id: "file", label: "文件", count: ASSETS.length },
  { id: "dynamic", label: "动态", count: dynamicItems.length },
];

const chips = FILTERS.map(
  (filter, index) =>
    '<button type="button" class="chip' + (index === 0 ? " is-on" : "") + '" data-filter="' + filter.id + '">' +
    filter.label + " <b>" + filter.count + "</b></button>",
).join("");

const html = [
  "<!doctype html>",
  '<html lang="zh-CN" data-theme="Dark">',
  "<head>",
  '<meta charset="utf-8">',
  '<meta name="viewport" content="width=device-width, initial-scale=1">',
  "<title>M²L 图标总览</title>",
  "<style>" + themes + "</style>",
  "<style>" + PAGE_CSS + "</style>",
  "</head>",
  "<body>",
  '<header class="page-head">',
  '  <div class="head-row">',
  '    <div class="head-brand"><h1>图标总览</h1><p class="head-sub">项目里全部 SVG 图标：来源、说明、用在哪里。</p></div>',
  '    <div class="head-tools">',
  '      <input id="q" class="tool-input" type="search" placeholder="搜名字 / 说明 / 文件名" aria-label="搜索图标">',
  '      <label class="tool-slider">尺寸 <input id="size" type="range" min="14" max="48" step="1" value="26"><span id="size-val">26</span></label>',
  '      <label class="tool-slider">线宽 <input id="weight" type="range" min="1" max="2.6" step="0.1" value="1.5"><span id="weight-val">1.5</span></label>',
  '      <button id="theme" class="tool-btn" type="button">切到浅色</button>',
  "    </div>",
  "  </div>",
  "</header>",
  "<main>",
  '  <section class="intro">',
  "    <p>项目里的 SVG 图标只有这几个来源：<b>图标表</b>（<code>mml-vue/src/components/ui/glyphs.ts</code>，由 <code>GlyphIcon</code> 渲染）、组件里<b>手写的 <code>&lt;svg&gt;</code></b>、<b>独立文件</b>（<code>assets</code> 与 <code>design</code> 下的 svg）、以及由脚本算出来的<b>动态图形</b>。本页把它们合成一张表：同一个形状只出现一次，与图标表同形的手写副本并进图标那一格。卡片上的徽章说明这一格来自哪里。</p>",
  '    <ul class="rules">',
  "      <li><b>24 视窗</b>：图标几何一律按 <code>0 0 24 24</code> 画，唯一的例外是窗口控制按钮的 12 视窗。</li>",
  "      <li><b>只画几何</b>：颜色走 <code>currentColor</code>，不写死色值；尺寸与线宽由调用处的 <code>size</code> / <code>weight</code> 给。</li>",
  "      <li><b>新图标进图标表</b>：内联手写的形状没有第二份来源，改一次要找好几处。</li>",
  "    </ul>",
  '    <p class="dim">现状：图标表 <b>' + glyphs.length + "</b> 个图标；另有 <b>" + duplicateSites + "</b> 处手写副本（<b>" + duplicateShapes.length + "</b> 种形状）并进了对应图标；只在组件里手写、图标表里没有的有 <b>" + inlineOnly.length + "</b> 种（" + inlineSites + " 处）；动态图形 <b>" + dynamicItems.length + "</b> 个；静态文件 <b>" + ASSETS.length + "</b> 个。</p>",
  '    <p class="dim">本页由 <code>mml-vue/scripts/gen-icons.ts</code> 生成，改完图标跑 <code>npm run gen:icons</code> 重新生成；内联图标的说明写在那份脚本里。</p>',
  "  </section>",
  '  <div class="toolbar">' + chips + "</div>",
  '  <div class="grid">' + entries.map(entryCard).join("") + "</div>",
  '  <p id="empty" class="empty" hidden>没有匹配的图标。</p>',
  "</main>",
  "<script>" + PAGE_JS + "</script>",
  "</body>",
  "</html>",
  "",
].join("\n");

writeFileSync(outFile, html, "utf8");
console.log(
  "图标总览：" + entries.length + " 个图标（图标表 " + glyphs.length + "、内联 " + inlineOnly.length +
    "、文件 " + ASSETS.length + "、动态 " + dynamicItems.length + "），并入图标表的手写副本 " + duplicateSites + " 处",
);
console.log("已写入 " + relative(repoRoot, outFile) + "（" + Math.round(html.length / 1024) + " KB）");
