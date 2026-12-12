// 报告出图页：底图、方块贴图、启动器图标都由后端图片源现取
// 见 mml-core/mml-terrain-draw/examples/serve_report_assets.rs 与同目录 README
import { drawReport, REPORT_H, REPORT_W, type ReportImages, type ReportModel } from "../../src/windows/stats/report";

/** 后端图片源地址，端口对应 serve_report_assets 的 MML_REPORT_PORT */
const BASE = "http://127.0.0.1:1421";

/**
 * 载入一张后端图片
 *
 * - `src`: 后端路由，如 `/tex/grass_block_top.png`
 *
 * # 返回值
 *
 * 解码好的图片；404 或解码失败时返回 null
 */
function loadImage(src: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    if (!src) return resolve(null);
    const img = new Image();
    // 后端带 CORS 头，标记后画布不会被污染
    img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = BASE + src;
  });
}

const params = new URLSearchParams(location.search);
document.documentElement.dataset.theme = params.get("theme") ?? "Dark";

/** 底图世界要用的方块，键与 `WORLD_BLOCK_IDS` 对应 */
const worldFiles = {
  grass: "grass_block", dirt: "dirt", stone: "stone", diorite: "diorite", granite: "granite",
  andesite: "andesite", deepslate: "deepslate", log: "oak_log", leaves: "oak_leaves",
  birchLog: "birch_log", birchLeaves: "birch_leaves", sand: "sand", water: "water",
  coal: "coal_ore", copper: "copper_ore", iron: "iron_ore", gold: "gold_ore",
  redstone: "redstone_ore", lapis: "lapis_ore", diamond: "diamond_ore", bedrock: "bedrock",
};

const world: Record<string, HTMLImageElement> = {};
for (const [key, file] of Object.entries(worldFiles)) {
  const img = await loadImage("/tex/" + file + "_side.png");
  if (img) world[key] = img;
}

/**
 * 取一个方块的两面贴图
 *
 * - `file`: 方块 id，如 `grass_block`
 */
const face = async (file: string) => ({
  top: (await loadImage("/tex/" + file + "_top.png")) as HTMLImageElement,
  side: (await loadImage("/tex/" + file + "_side.png")) as HTMLImageElement,
});

/**
 * 装饰方块池：后端给出全部 1×1 方块，这里随机抽一批，与真机同一套规则
 *
 * 抽多少与 StatsWindow 的 DECOR_POOL_SIZE 一致。
 */
const pool = [...((await (await fetch(BASE + "/blocks")).json()) as string[])];
for (let i = pool.length - 1; i > 0; i -= 1) {
  const j = Math.floor(Math.random() * (i + 1));
  [pool[i], pool[j]] = [pool[j], pool[i]];
}
const decorFiles = pool.slice(0, 96);
const podiumFiles = ["diamond_block", "gold_block", "iron_block", "emerald_block", "copper_block",
  "lapis_block", "redstone_block", "netherite_block", "quartz_block", "coal_block"];

/** 三张数据小卡固定的方块，顺序与 StatsWindow 的 CARD_BLOCK_IDS 一致 */
const cardFiles = ["gold_block", "redstone_block", "grass_block"];

const [podium, decorArt, cardDecor, cardArt] = await Promise.all([
  Promise.all(podiumFiles.map(face)),
  // 装饰与月柱贴预渲染的 3D 图，比现拼的等距方块厚
  Promise.all(decorFiles.map((file) => loadImage("/block/" + file + ".png"))),
  Promise.all(cardFiles.map(face)),
  Promise.all(cardFiles.map((file) => loadImage("/block/" + file + ".png"))),
]);

const topInstances = [
  { name: "All the Mods 10", hours: 212.4, percent: 23 },
  { name: "Create: Astral", hours: 168.2, percent: 19 },
  { name: "GTNH 2.7.2", hours: 141.8, percent: 16 },
  { name: "Better MC [FORGE]", hours: 96.5, percent: 11 },
  { name: "Fabulously Optimized", hours: 74.1, percent: 8 },
  { name: "Vault Hunters 3rd", hours: 63.7, percent: 7 },
  { name: "DawnCraft", hours: 48.9, percent: 5 },
  { name: "RLCraft", hours: 37.2, percent: 4 },
  { name: "Pixelmon 9", hours: 28.4, percent: 3 },
  { name: "穹顶之下 · 生存服", hours: 16.1, percent: 2 },
];

const rows = (items: [string, string, number][]) =>
  items.map(([name, value, ratio]) => ({ name, value, ratio }));

const model: ReportModel = {
  appName: "M²L 启动器",
  kicker: "年度游玩报告",
  account: "Color_yr",
  year: "2026",
  coverOwner: "Color_yr 的",
  coverTitle: "2026 年的 Minecraft 之旅回顾",
  coverLine: "你在游戏里度过了 904 小时",
  coverHint: "以下是你的年度亮点……",
  scope: "全部实例",
  total: "904 小时",
  equivalent: "相当于 37.7 天",
  summary: "11 个实例 · 6 个版本 · 4 种加载器",
  stats: [
    { value: "412", label: "启动次数" },
    { value: "238", label: "有游玩的天数" },
    { value: "2.2h", label: "平均每次" },
    { value: "27 天", label: "最长连续游玩" },
    { value: "3.8h", label: "平均每天" },
    { value: "8 月", label: "最活跃的月份" },
  ],
  bestDay: { label: "最活跃的一天", value: "2026-08-17  9.2h" },
  months: [
    { label: "1", ratio: 0.31, value: "28.4h" }, { label: "2", ratio: 0.42, value: "38.6h" },
    { label: "3", ratio: 0.38, value: "35.1h" }, { label: "4", ratio: 0.55, value: "50.2h" },
    { label: "5", ratio: 0.47, value: "43.0h" }, { label: "6", ratio: 0.62, value: "56.7h" },
    { label: "7", ratio: 0.84, value: "76.8h" }, { label: "8", ratio: 1, value: "91.3h" },
    { label: "9", ratio: 0.58, value: "53.0h" }, { label: "10", ratio: 0.44, value: "40.1h" },
    { label: "11", ratio: 0.29, value: "26.5h" }, { label: "12", ratio: 0.35, value: "32.0h" },
  ],
  topInstances: topInstances.map((item, index) => ({
    uuid: "sample-" + index,
    name: item.name,
    value: item.hours + "h",
    ratio: item.hours / 904,
    percent: item.percent,
    launches: 0,
  })),
  versions: rows([
    ["1.21.1", "402.6h · 180 次", 1], ["1.20.1", "301.8h · 142 次", 0.75],
    ["1.12.2", "128.4h · 58 次", 0.32], ["1.19.2", "46.2h · 21 次", 0.11],
    ["1.18.2", "20.3h · 9 次", 0.05], ["1.16.5", "4.8h · 2 次", 0.01],
  ]),
  loaders: rows([
    ["Fabric 0.16.9", "402.4h · 181 次", 1], ["NeoForge 21.1.77", "247.9h · 108 次", 0.62],
    ["Forge 47.2.20", "171.2h · 79 次", 0.43], ["Quilt 0.27.0", "66.5h · 31 次", 0.17],
    ["Quilt 1.0.1", "16.7h · 13 次", 0.04],
  ]),
  labels: {
    months: "每月游玩", topInstance: "玩得最多的实例", versions: "游戏版本",
    loaders: "加载器 / 版本", share: "占全年",
    launches: "启动次数", total: "全年游玩", rank: "按占全年时长排名", highlights: "年度亮点",
  },
  period: "统计期间 2026-01-01 00:00 – 2026-12-31 23:59",
  generated: "生成于 2026-12-11 17:00",
  emptyText: "这一年还没有游玩记录",
  footer: "M²L · 现代 Minecraft 启动器",
};

const images: ReportImages = {
  launcher: await loadImage("/launcher.png"),
  avatar: null,
  instances: {},
  world,
  backdrop: await loadImage("/backdrop.png"),
  decor: [],
  podium,
  decorArt,
  cardDecor,
  cardArt,
};

const canvas = document.createElement("canvas");
canvas.width = REPORT_W * 2;
canvas.height = REPORT_H * 2;
document.getElementById("app")!.appendChild(canvas);
drawReport(canvas, model, images);
document.title = "ready";
