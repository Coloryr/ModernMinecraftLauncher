/* eslint-disable no-console */
// 把公开列表里的真实内容抓成截图夹具：Modrinth 项目 / 版本 / 依赖、Minecraft 官网新闻、
// Adoptium Java 列表。产物只写到已忽略的 target/temp/screenshot-real（不进仓库），截图本身不联网。
//
// 用法（在 mml-vue 下，需要明确允许联网）：
//   npm run shots:sync -- --allow-network
// 或设置环境变量 MML_SHOTS_ALLOW_NETWORK=1。没有允许时脚本不会发任何请求。
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "../../..");
const CACHE_ROOT = process.env.MML_SCREENSHOT_REAL_DIR
  ? path.resolve(process.env.MML_SCREENSHOT_REAL_DIR)
  : path.join(ROOT, "target", "temp", "screenshot-real");
const ASSET_ROOT = path.join(CACHE_ROOT, "assets");
const DATA_FILE = path.join(CACHE_ROOT, "real-data.json");
const NETWORK_ALLOWED = process.argv.includes("--allow-network") || process.env.MML_SHOTS_ALLOW_NETWORK === "1";
if (!NETWORK_ALLOWED) {
  console.error("截图真实数据需要联网抓取。确认允许后运行：npm run shots:sync -- --allow-network");
  console.error("产物只会写到 " + CACHE_ROOT + "，不会进入版本库。");
  process.exit(2);
}
const UA = "ModernMinecraftLauncher-docs/0.1.16";
const API = "https://api.modrinth.com/v2";
const NEWS_URL = "https://www.minecraft.net/content/minecraftnet/language-masters/zh-hans/jcr:content/root/container/image_grid_a_copy_64.articles.page-1.json";

const CATEGORY_NAMES = {
  adventure: "冒险",
  challenging: "挑战",
  combat: "战斗",
  optimization: "优化",
  lightweight: "轻量",
  multiplayer: "多人",
  magic: "魔法",
  technology: "科技",
  quests: "任务",
  worldgen: "世界生成",
  exploration: "探索",
  storage: "存储",
  food: "食物",
  utility: "实用",
  decoration: "装饰",
  transportation: "运输",
  equipment: "装备",
  mobs: "生物",
  management: "管理",
  difficulty: "难度",
  "kitchen-sink": "大杂烩",
  fabric: "Fabric",
  forge: "Forge",
  neoforge: "NeoForge",
  quilt: "Quilt",
  iris: "Iris",
  optifine: "OptiFine",
  "vanilla-like": "原版风",
};

/** 用系统 curl 取原始字节；代理、重定向与证书由 curl 处理，失败直接带 stderr 退出。 */
function curl(url) {
  try {
    return execFileSync("curl", ["-fsSL", "--http1.1", "-4", "--connect-timeout", "10", "--max-time", "30", "-A", UA, url], {
      maxBuffer: 64 * 1024 * 1024,
      timeout: 35000,
    });
  } catch (error) {
    const detail = error.stderr ? error.stderr.toString("utf8").trim() : error.message;
    throw new Error("GET " + url + " 失败：" + detail, { cause: error });
  }
}

/** 发请求取 JSON；任何非 2xx 都直接失败，避免把错误对象写进夹具。 */
async function getJson(url) {
  return JSON.parse(curl(url).toString("utf8"));
}

const downloaded = new Map();

/**
 * 下载一张真实图片到缓存目录的 assets/ 下（target/temp/screenshot-real，不进仓库）。
 *
 * - `url`: 图片原始地址
 * - `name`: 相对缓存 assets/ 的文件名（不带后缀，按文件头补扩展名）
 * # 返回值: 写回 real-data.json 的相对路径
 */
function imageExt(data) {
  if (data[0] === 0x89 && data[1] === 0x50 && data[2] === 0x4e && data[3] === 0x47) return ".png";
  if (data[0] === 0xff && data[1] === 0xd8) return ".jpg";
  if (data.subarray(0, 4).toString("ascii") === "RIFF" && data.subarray(8, 12).toString("ascii") === "WEBP") return ".webp";
  if (data.subarray(0, 4).toString("ascii") === "GIF8") return ".gif";
  if (data.subarray(0, 5).toString("ascii").trimStart().startsWith("<svg")) return ".svg";
  return ".bin";
}

async function download(url, name) {
  const key = url + "\n" + name;
  if (downloaded.has(key)) return downloaded.get(key);
  const absolute = new URL(url, "https://www.minecraft.net/").toString();
  console.log("real fixture: 下载图片 " + absolute);
  const data = curl(absolute);
  const ext = imageExt(data);
  const rel = name + ext;
  const target = path.join(ASSET_ROOT, rel);
  mkdirSync(path.dirname(target), { recursive: true });
  writeFileSync(target, data);
  downloaded.set(key, rel);
  return rel;
}

const tags = (categories = []) =>
  categories.map((name) => ({ name: CATEGORY_NAMES[name] || name, logo: null, svg: null }));

const authors = (hit) => [{ name: hit.organization || hit.author || "Modrinth", logo: null }];

/** 把一条 Modrinth 搜索命中转成整合包 / 资源浏览卡片共用的 ProjectItemDto。 */
async function projectItem(hit, fileType) {
  const iconUrl = hit.icon_url || "https://cdn.modrinth.com/placeholder.svg";
  const image = await download(iconUrl, "projects/" + hit.project_id);
  const kinds = { mod: "mod", modpack: "modpack", shader: "shader", resourcepack: "resourcepack", datapack: "datapack" };
  return {
    name: hit.title,
    summary: hit.description,
    image,
    authors: authors(hit),
    tag: tags(hit.display_categories?.length ? hit.display_categories : hit.categories),
    screenshots: [],
    downloadCount: hit.downloads,
    date: hit.date_modified,
    download: false,
    canStar: true,
    isStar: false,
    downloadNow: false,
    url: "https://modrinth.com/" + kinds[fileType] + "/" + hit.slug,
    mcmod: null,
    source: { fileType, source: "modrinth", pid: hit.slug, fid: "" },
  };
}

/** 真实项目详情：正文、团队成员、分类和真实画廊图（最多三张）。 */
async function projectDetail(project, prefix) {
  let members = [];
  if (project.team) {
    try {
      members = await getJson(API + "/team/" + project.team + "/members");
    } catch {
      members = [];
    }
  }
  const gallery = [];
  for (const [i, shot] of (project.gallery || []).slice(0, 3).entries()) {
    const logo = await download(shot.url, "gallery/" + prefix + "-" + i);
    gallery.push({
      name: shot.title || "游戏画面",
      logo,
      description: shot.description || "",
    });
  }
  return {
    summary: project.description,
    body: project.body || project.description || "",
    authors: members.length
      ? members.slice(0, 3).map((m) => ({ name: m.user?.username || "Modrinth 用户", logo: null }))
      : [{ name: project.organization || "Modrinth", logo: null }],
    tag: tags(project.categories),
    screenshots: gallery,
  };
}

/** 按某个游戏版本、加载器筛选版本，返回该项目的真实版本数组。 */
async function versionsOf(slug, loaders, gameVersions) {
  const params = new URLSearchParams();
  if (loaders) params.set("loaders", JSON.stringify(loaders));
  if (gameVersions) params.set("game_versions", JSON.stringify(gameVersions));
  const suffix = params.size ? "?" + params.toString() : "";
  const list = await getJson(API + "/project/" + slug + "/version" + suffix);
  return list
    .slice()
    .sort((a, b) => Date.parse(b.date_published) - Date.parse(a.date_published));
}

function pickFile(version) {
  const files = version.files || [];
  return files.find((f) => f.primary) || files[0] || null;
}

async function main() {
  mkdirSync(ASSET_ROOT, { recursive: true });
  for (const sub of ["news", "projects", "gallery"]) {
    rmSync(path.join(ASSET_ROOT, sub), { recursive: true, force: true });
  }
  const generatedAt = new Date().toISOString();

  // ---- Minecraft 官网新闻（首页取前三条）----
  console.log("real fixture: 拉取 Minecraft 官网新闻");
  const newsBody = await getJson(NEWS_URL);
  const news = [];
  for (const [i, article] of (newsBody.article_grid || []).slice(0, 3).entries()) {
    const tile = article.default_tile;
    const image = await download(tile.image.imageURL, "news/" + i);
    news.push({
      id: i,
      title: tile.title,
      date: tile.sub_header,
      tag: article.primary_category,
      image,
      url: new URL(article.article_url, "https://www.minecraft.net/").toString(),
    });
  }

  // ---- 真实搜索列表：整合包 / 模组（NeoForge 1.21.4）----
  console.log("real fixture: 拉取 Modrinth 搜索列表");
  const params = (facets, limit = 8) =>
    "?" +
    new URLSearchParams({
      facets: JSON.stringify(facets),
      index: "downloads",
      limit: String(limit),
    }).toString();

  const modpackHits = (await getJson(API + "/search" + params([["project_type:modpack"]], 8))).hits;
  const neoHits = (
    await getJson(
      API +
        "/search" +
        (() => {
          const facets = [["project_type:mod"], ["versions:1.21.4"], ["categories:neoforge"]];
          return "?" + new URLSearchParams({ facets: JSON.stringify(facets), index: "downloads", limit: "8" }).toString();
        })(),
    )
  ).hits;

  const modpackItems = [];
  console.log("real fixture: 拉取整合包图标与详情");
  for (const hit of modpackHits) modpackItems.push(await projectItem(hit, "modpack"));

  const mods = [];
  let index = 1;
  for (const hit of neoHits) {
    const iconUrl = hit.icon_url || "https://cdn.modrinth.com/placeholder.svg";
    const icon = await download(iconUrl, "projects/" + hit.project_id);
    const versions = await versionsOf(hit.slug, ["neoforge"], ["1.21.4"]);
    const version = versions[0] || null;
    const file = version ? pickFile(version) : null;
    const uuid = "mod-" + index++;
    mods.push({
      uuid,
      sha1: file?.hashes?.sha1 || "",
      size: file?.size || 0,
      file: file?.filename || hit.slug + ".jar",
      path: "mods\\" + (file?.filename || hit.slug + ".jar"),
      disable: mods.length >= 6,
      fail: false,
      core: false,
      coremod: false,
      hardLink: false,
      library: false,
      modId: hit.slug,
      name: hit.title,
      version: version?.version_number || "1.21.4",
      author: hit.author || hit.organization || "Modrinth",
      description: hit.description,
      loaders: version?.loaders || ["neoforge"],
      side:
        hit.client_side === "unsupported" ? "server" : hit.server_side === "unsupported" ? "client" : "both",
      url: "https://modrinth.com/mod/" + hit.slug,
      source: "modrinth",
      projectId: hit.slug,
      fileId: version?.id || "",
      note: "",
      icon,
      jarInJar: [],
      mixins: [],
      asm: [],
      hasDependencies: !!version?.dependencies?.length,
    });
  }

  // ---- 整合包主项目：详情 + 实际版本列表 ----
  const primaryPack = modpackHits[0];
  const primaryPackProject = await getJson(API + "/project/" + primaryPack.slug);
  const modpackDetail = await projectDetail(primaryPackProject, primaryPack.project_id);
  const packVersions = await versionsOf(primaryPack.slug, null, null);
  const modpackFiles = {
    list: packVersions.slice(0, 4).map((v) => {
      const file = pickFile(v);
      return {
        name: v.name || primaryPack.title + " " + v.version_number,
        download: v.downloads || 0,
        size: file?.size || 0,
        time: v.date_published,
        isDownload: false,
        downloadNow: false,
        source: { fileType: "modpack", source: "modrinth", pid: primaryPack.slug, fid: v.id },
        files: (v.files || []).map((f) => ({ filename: f.filename, size: f.size, primary: !!f.primary, url: f.url })),
      };
    }),
    count: packVersions.length,
    name: primaryPack.title,
    maxPage: Math.max(1, Math.ceil(packVersions.length / 20)),
  };

  // ---- 添加资源列表：同样取真实 NeoForge 1.21.4 模组搜索命中 ----
  console.log("real fixture: 拉取资源列表与依赖");
  const resourceItems = [];
  for (const hit of neoHits.slice(0, 6)) resourceItems.push(await projectItem(hit, "mod"));

  // 详情页/依赖弹窗用列表里的 Iris Shaders 举例（它的版本元数据里明确依赖 Sodium）
  const resourceHit = neoHits.find((h) => h.slug === "iris") || neoHits[0];
  // 让列表第一张卡就是详情 / 依赖图示例所用的真实项目，保证点开的详情与卡片一致。
  const irisIndex = resourceItems.findIndex((item) => item.source.pid === resourceHit.slug);
  if (irisIndex > 0) resourceItems.unshift(resourceItems.splice(irisIndex, 1)[0]);
  const resourceProject = await getJson(API + "/project/" + resourceHit.slug);
  const resourceDetail = await projectDetail(resourceProject, resourceHit.project_id);
  const resourceVersions = await versionsOf(resourceHit.slug, ["neoforge"], ["1.21.4"]);
  const resourceFiles = {
    list: resourceVersions.slice(0, 6).map((v) => {
      const file = pickFile(v);
      return {
        name: v.name || (resourceHit.title + " " + v.version_number),
        download: v.downloads || 0,
        size: file?.size || 0,
        time: v.date_published,
        isDownload: false,
        downloadNow: false,
        isDownloaded: file?.hashes?.sha1 === mods.find((m) => m.modId === resourceHit.slug)?.sha1,
        source: { fileType: "mod", source: "modrinth", pid: resourceHit.slug, fid: v.id },
        files: (v.files || []).map((f) => ({ filename: f.filename, size: f.size, primary: !!f.primary, url: f.url })),
      };
    }),
    count: resourceVersions.length,
    name: resourceHit.title,
    maxPage: Math.max(1, Math.ceil(resourceVersions.length / 20)),
  };

  // 由 Iris Shaders 的真实版本依赖（required Sodium）生成前置列表
  const resourceDeps = [];
  const irisVersion = resourceVersions[0];
  for (const dep of irisVersion?.dependencies || []) {
    if (!dep.project_id) continue;
    let depProject;
    try {
      depProject = await getJson(API + "/project/" + dep.project_id);
    } catch {
      continue;
    }
    const depVersions = await versionsOf(depProject.slug, ["neoforge"], ["1.21.4"]);
    const depIcon = await download(depProject.icon_url || "https://cdn.modrinth.com/placeholder.svg", "projects/" + depProject.id);
    resourceDeps.push({
      pid: depProject.slug,
      fid: depVersions[0]?.id || "",
      name: depProject.title,
      icon: depIcon,
      optional: dep.dependency_type !== "required",
      files: depVersions.slice(0, 3).map((v) => ({
        fid: v.id,
        name: v.version_number,
        time: v.date_published,
      })),
    });
  }

  // ---- 资源收藏：从真实项目元数据取 Sodium、Complementary Reimagined、Create ----
  console.log("real fixture: 拉取收藏项目");
  const shaderHits = (await getJson(API + "/search" + params([["project_type:shader"]], 3))).hits;
  const complementary = shaderHits.find((h) => h.slug === "complementary-reimagined") || shaderHits[0];
  const createProject = await getJson(API + "/project/create");
  const sodiumHit = neoHits.find((h) => h.slug === "sodium") || neoHits[0];
  const collectItems = [];
  {
    const icon = await download(sodiumHit.icon_url, "projects/" + sodiumHit.project_id);
    collectItems.push({
      uuid: "col-1",
      name: sodiumHit.title,
      source: "modrinth",
      fileType: "mod",
      pid: sodiumHit.slug,
      icon,
      url: "https://modrinth.com/mod/" + sodiumHit.slug,
      favTime: Date.parse(generatedAt) - 2 * 3600 * 1000,
      loaders: ["fabric", "neoforge", "quilt"],
      gameVersions: ["1.21.4"],
    });
  }
  {
    const icon = await download(complementary.icon_url, "projects/" + complementary.project_id);
    collectItems.push({
      uuid: "col-2",
      name: complementary.title,
      source: "modrinth",
      fileType: "shaderpack",
      pid: complementary.slug,
      icon,
      url: "https://modrinth.com/shader/" + complementary.slug,
      favTime: Date.parse(generatedAt) - 26 * 3600 * 1000,
      loaders: [],
      gameVersions: (complementary.versions || []).slice(-8),
    });
  }
  {
    const icon = await download(createProject.icon_url, "projects/" + createProject.id);
    collectItems.push({
      uuid: "col-3",
      name: createProject.title,
      source: "modrinth",
      fileType: "mod",
      pid: createProject.slug,
      icon,
      url: "https://modrinth.com/mod/" + createProject.slug,
      favTime: Date.parse(generatedAt) - 50 * 3600 * 1000,
      loaders: createProject.loaders || [],
      gameVersions: (createProject.game_versions || []).slice(-12),
    });
  }

  // ---- Adoptium 的真实 Java 发布列表（只取最新的 LTS 主版本）----
  console.log("real fixture: 拉取 Adoptium Java 列表");
  const javaDownloadList = [];
  for (const major of [25, 21, 17, 11, 8]) {
    try {
      const releases = await getJson(
        "https://api.adoptium.net/v3/assets/latest/" +
          major +
          "/hotspot?architecture=x64&image_type=jdk&os=windows&vendor=eclipse",
      );
      for (const item of releases) {
        const pkg = item.binary?.package;
        if (!pkg) continue;
        javaDownloadList.push({
          uuid: item.release_name,
          name: "Temurin " + major + " (" + (item.version?.optional || "LTS") + ")",
          javaVersion: item.version?.openjdk_version || String(major),
          filename: pkg.name,
          size: pkg.size,
        });
      }
    } catch (error) {
      console.warn("skip Adoptium " + major + ": " + error.message);
    }
  }

  const data = {
    generatedAt,
    sources: {
      news: NEWS_URL,
      modpacks: API + "/search (downloads, modpack)",
      mods: API + "/search + /version (NeoForge 1.21.4)",
      collect: "Modrinth project/search",
      java: "https://api.adoptium.net/v3/assets/latest",
    },
    news,
    modpacks: { items: modpackItems, detail: modpackDetail, files: modpackFiles, primary: primaryPack.slug },
    mods,
    resourceItems,
    resourceDetail,
    resourceFiles,
    resourceDeps,
    collectItems,
    javaDownloadList,
  };
  writeFileSync(DATA_FILE, JSON.stringify(data, null, 2) + "\n", "utf8");
  console.log("real fixture: 已写入忽略目录 " + CACHE_ROOT + "（未写入版本库）");
  console.log(
    "real fixture: " +
      news.length +
      " news, " +
      modpackItems.length +
      " modpacks, " +
      mods.length +
      " mods, " +
      collectItems.length +
      " collects, " +
      javaDownloadList.length +
      " Java downloads",
  );
}

await main();
