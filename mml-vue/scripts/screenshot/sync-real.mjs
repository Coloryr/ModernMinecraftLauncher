/* eslint-disable no-console */
// 把公开列表里的真实内容抓成截图夹具：Modrinth 项目 / 版本 / 依赖、Minecraft 官网新闻、
// 各 Java 下载源列表（Adoptium / Zulu / OpenJ9 / Foojay / Liberica）。产物只写到已忽略的 target/temp/screenshot-real（不进仓库），截图本身不联网。
//
// 用法（在 mml-vue 下，需要明确允许联网）：
//   npm run shots:sync -- --allow-network
//   npm run shots:sync -- --allow-network --java-only   # 只刷新 Java 下载源，合并进已有快照
// 或设置环境变量 MML_SHOTS_ALLOW_NETWORK=1。没有允许时脚本不会发任何请求。
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { Buffer } from "node:buffer";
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

/** 发请求取 JSON；任何非 2xx 都直接失败，避免把错误对象写进夹具。公开接口偶发连接重置，失败时重试几次。 */
async function getJson(url, attempts = 3) {
  let last;
  for (let i = 0; i < attempts; i += 1) {
    try {
      return JSON.parse(curl(url).toString("utf8"));
    } catch (error) {
      last = error;
      if (i + 1 < attempts) console.warn("重试 " + (i + 1) + "/" + attempts + " " + url + ": " + error.message);
    }
  }
  throw last;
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

/** 版本号拆成数值段，供逐段比较排序 */
function versionKey(version) {
  return String(version || "")
    .split(/[.+_]/)
    .map((item) => Number.parseInt(item, 10))
    .filter((item) => !Number.isNaN(item));
}

/** 数值段逐段倒序比较：新版本在前 */
function compareVersionDesc(a, b) {
  const len = Math.max(a.length, b.length);
  for (let i = 0; i < len; i += 1) {
    const x = a[i] ?? 0;
    const y = b[i] ?? 0;
    if (x !== y) return y - x;
  }
  return 0;
}

/** 取包格式，保留 tar.gz / tar.xz 这样的一段 */
function extensionOf(name) {
  const lower = String(name || "").toLowerCase();
  const tar = lower.lastIndexOf(".tar.");
  if (tar >= 0) return "tar." + lower.slice(tar + 5);
  const dot = lower.lastIndexOf(".");
  return dot >= 0 ? lower.slice(dot + 1) : "";
}

/** 只保留能被 mml_jvms 解包的压缩包 */
function unpackable(name) {
  const lower = String(name || "").toLowerCase();
  return !(
    lower.endsWith(".msi") ||
    lower.endsWith(".exe") ||
    lower.endsWith(".pkg") ||
    lower.endsWith(".dmg") ||
    lower.endsWith(".deb") ||
    lower.endsWith(".rpm") ||
    lower.endsWith(".apk") ||
    lower.endsWith(".zst") ||
    lower.endsWith(".sh")
  );
}

/** 文件名非空且扩展名可解包 */
function usableFilename(name) {
  return Boolean(name) && unpackable(name);
}

/** 拼列表显示名：发行版 + 版本 + 类型 / 平台 / 格式 */
function displayName(dist, version, javaType, os, arch, ext, fx) {
  return dist + " " + version + " (" + javaType + ", " + os + " " + arch + ", " + ext + (fx ? ", FX" : "") + ")";
}

/** 发行版标识首字母大写 */
function cap(value) {
  const text = String(value || "");
  return text ? text[0].toUpperCase() + text.slice(1) : "";
}

/** 从下载地址取文件名，即最后一段路径 */
function fileNameOf(url) {
  const text = String(url || "");
  const slash = text.lastIndexOf("/");
  return slash >= 0 ? text.slice(slash + 1) : text;
}

/** 从下载地址生成稳定的包 id，与后端 Uuid::new_v5(NAMESPACE_URL, url) 一致 */
function uuidOf(url) {
  const namespace = Buffer.from("6ba7b8119dad11d180b400c04fd430c8", "hex");
  const hash = createHash("sha1").update(namespace).update(String(url || "")).digest();
  hash[6] = (hash[6] & 0x0f) | 0x50;
  hash[8] = (hash[8] & 0x3f) | 0x80;
  const hex = hash.subarray(0, 16).toString("hex");
  return hex.slice(0, 8) + "-" + hex.slice(8, 12) + "-" + hex.slice(12, 16) + "-" + hex.slice(16, 20) + "-" + hex.slice(20);
}

/** Zulu 的 arch + hw_bitness 组合转统一架构名 */
function zuluArch(arch, bitness) {
  if (arch === "x86" && bitness === "64") return "x86_64";
  if (arch === "arm" && bitness === "64") return "aarch64";
  if (arch === "ppc" && bitness === "64") return "ppc64";
  return arch;
}

/** 拆分逗号分隔的取值串，去空项 */
function splitValues(data) {
  return String(data || "")
    .split(",")
    .map((item) => item.trim())
    .filter(Boolean);
}

/** 取 HTML 里指定 id 的 select 下全部 option 的属性串 */
function selectOptions(html, id) {
  const start = html.indexOf('id="' + id + '"');
  if (start < 0) return [];
  const selectStart = html.lastIndexOf("<select", start);
  const end = html.indexOf("</select>", start);
  if (selectStart < 0 || end < 0) return [];
  const body = html.slice(selectStart, end);
  const out = [];
  const re = /<option([^>]*)>/g;
  let match;
  while ((match = re.exec(body))) out.push(match[1]);
  return out;
}

/** 取标签属性值 */
function attr(attrs, name) {
  const match = String(attrs).match(new RegExp(name + '="([^"]*)"'));
  return match ? match[1] : "";
}

/** 把页面里的 JS 对象字面量转成 JSON 文本：单引号字符串、无引号键、尾随逗号 */
function jsObjectToJson(script) {
  const bytes = Buffer.from(script, "utf8");
  let out = "";
  let i = 0;
  const isIdent = (b) =>
    (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || (b >= 48 && b <= 57) || b === 95 || b === 36;
  while (i < bytes.length) {
    const b = bytes[i];
    if (b === 39) {
      const start = i + 1;
      let end = start;
      while (end < bytes.length && bytes[end] !== 39) end += 1;
      out += '"';
      for (const ch of bytes.subarray(start, end).toString("utf8")) {
        if (ch === '"' || ch === "\\") out += "\\";
        out += ch;
      }
      out += '"';
      i = end + 1;
    } else if (b === 44) {
      let next = i + 1;
      while (next < bytes.length && (bytes[next] === 32 || bytes[next] === 10 || bytes[next] === 13 || bytes[next] === 9)) next += 1;
      if (next < bytes.length && (bytes[next] === 125 || bytes[next] === 93)) {
        i += 1;
        continue;
      }
      out += ",";
      i += 1;
    } else if ((b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b === 95 || b === 36) {
      const start = i;
      let end = i;
      while (end < bytes.length && isIdent(bytes[end])) end += 1;
      const prev = out.trimEnd().slice(-1);
      let next = end;
      while (next < bytes.length && (bytes[next] === 32 || bytes[next] === 10 || bytes[next] === 13 || bytes[next] === 9)) next += 1;
      const isKey = (prev === "{" || prev === ",") && next < bytes.length && bytes[next] === 58;
      const ident = bytes.subarray(start, end).toString("utf8");
      if (isKey) out += '"' + ident + '"';
      else out += ident;
      i = end;
    } else {
      let len = 1;
      if (b >= 0x80) len = b < 0xe0 ? 2 : b < 0xf0 ? 3 : 4;
      out += bytes.subarray(i, i + len).toString("utf8");
      i += len;
    }
  }
  const start = out.indexOf("{");
  const end = out.lastIndexOf("}");
  return out.slice(start, end + 1);
}

/** 取 JSON，失败时重试几次：公开接口偶发连接重置 */
async function getJsonRetry(url, attempts = 3) {
  return getJson(url, attempts);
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

  const javaSources = await fetchJavaSources();

  const data = {
    generatedAt,
    sources: {
      news: NEWS_URL,
      modpacks: API + "/search (downloads, modpack)",
      mods: API + "/search + /version (NeoForge 1.21.4)",
      collect: "Modrinth project/search",
      java: "Adoptium / Zulu / OpenJ9 / Foojay / Liberica 的公开列表 + 本机 JDK（自定义源）",
    },
    news,
    modpacks: { items: modpackItems, detail: modpackDetail, files: modpackFiles, primary: primaryPack.slug },
    mods,
    resourceItems,
    resourceDetail,
    resourceFiles,
    resourceDeps,
    collectItems,
    javaSources,
    javaDownloadList: javaSources.adoptium?.list ?? [],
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
      Object.keys(javaSources).length +
      " Java sources",
  );
}

/** 只抓 Java 下载源的真实数据；--java-only 时合并进已有快照，不重抓其它窗口的数据 */
async function fetchJavaSources() {
  // ---- Java 下载源的真实列表：每个源取默认筛选（jdk / 最新主版本 / windows / 本机架构）----
  console.log("real fixture: 拉取 Java 下载源");
  const javaSources = {};

  // Adoptium：可用主版本 + 每个主版本的 Windows x64 JDK 列表
  try {
    const releases = await getJsonRetry("https://api.adoptium.net/v3/info/available_releases");
    const majors = (releases.available_releases || []).slice().sort((a, b) => b - a);
    const byMajor = {};
    for (const major of majors) {
      try {
        const assets = await getJsonRetry(
          "https://api.adoptium.net/v3/assets/latest/" + major + "/hotspot?os=windows",
        );
        const list = [];
        for (const item of assets) {
          const binary = item.binary || {};
          if (binary.architecture !== "x64" || binary.image_type !== "jdk") continue;
          const pkg = binary.package || {};
          const filename = pkg.name || binary.name || fileNameOf(pkg.link || "");
          if (!usableFilename(filename)) continue;
          const ext = extensionOf(filename);
          const url = pkg.link || "";
          list.push({
            uuid: uuidOf(url),
            name: displayName("Temurin", item.version?.semver || "", binary.image_type, binary.os, binary.architecture, ext, false),
            javaVersion: item.version?.semver || "",
            filename,
            size: Math.max(0, pkg.size || 0),
          });
        }
        byMajor[major] = list;
      } catch (error) {
        console.warn("skip Adoptium " + major + ": " + error.message);
      }
    }
    const defaultMajor = majors[0];
    javaSources.adoptium = {
      options: {
        types: ["jdk", "jre"],
        majors,
        systems: ["windows", "linux", "alpine-linux", "mac", "aix", "solaris"],
        archs: ["x64", "x32", "aarch64", "arm", "ppc64le", "ppc64", "s390x", "riscv64"],
        distributions: [],
      },
      list: byMajor[defaultMajor] || [],
      byMajor,
    };
  } catch (error) {
    console.warn("skip Adoptium: " + error.message);
  }

  // Zulu：GA 版本里取最新主版本、Windows x86_64 JDK
  try {
    const raw = await getJsonRetry(
      "https://www.azul.com/wp-admin/admin-ajax.php?action=bundles&endpoint=community&use_stage=false&include_fields=java_version%2Copenjdk_build_number%2Crelease_status%2Csupport_term%2Cos%2Carch%2Chw_bitness%2Cabi%2Cbundle_type%2Cjavafx%2Clatest%2Cext%2Cname%2Csha256_hash%2Curl%2Ccpu_gen%2Cfeatures",
    );
    const ga = raw.filter((item) => item.release_status === "ga");
    const types = [...new Set(ga.map((item) => item.bundle_type).filter(Boolean))].sort();
    const majors = [...new Set(ga.map((item) => item.java_version?.[0]).filter((v) => typeof v === "number"))].sort((a, b) => b - a);
    const systems = [...new Set(ga.map((item) => item.os).filter(Boolean))].sort();
    const archs = [...new Set(ga.map((item) => zuluArch(item.arch, item.hw_bitness)))].sort();
    const defaultMajor = majors[0];
    const list = ga
      .filter(
        (item) =>
          item.latest &&
          item.bundle_type === "jdk" &&
          item.java_version?.[0] === defaultMajor &&
          item.os === "windows" &&
          zuluArch(item.arch, item.hw_bitness) === "x86_64" &&
          unpackable(item.url),
      )
      .sort((a, b) => compareVersionDesc(a.zulu_version || [], b.zulu_version || []));
    const items = [];
    for (const item of list) {
      const filename = fileNameOf(item.url);
      if (!usableFilename(filename)) continue;
      const ext = extensionOf(filename);
      const javaVersion = (item.java_version || []).join(".");
      items.push({
        uuid: uuidOf(item.url),
        name: displayName("Zulu", javaVersion, item.bundle_type, item.os, "x86_64", ext, item.javafx),
        javaVersion,
        filename,
        size: 0,
      });
    }
    javaSources.zulu = {
      options: { types, majors, systems, archs, distributions: [] },
      list: items,
    };
  } catch (error) {
    console.warn("skip Zulu: " + error.message);
  }

  // OpenJ9：页面内嵌的 sourceDataJson 与下拉候选
  try {
    const raw = await getJsonRetry("https://developer.ibm.com/middleware/v1/contents/static/semeru-runtime-downloads");
    const page = raw.results?.[0];
    if (!page) throw new Error("OpenJ9 页面没有 results");
    const html = page.content || "";
    const js = page.pagepost_custom_js_value || "";
    const script = js.includes("function") ? js.slice(0, js.indexOf("function")) : js;
    const downloads = JSON.parse(jsObjectToJson(script)).downloads || [];
    const majors = selectOptions(html, "runtimeVersion")
      .filter((attrs) => attr(attrs, "class").includes("bx--select-option"))
      .map((attrs) => Number(attr(attrs, "value")))
      .filter((v) => Number.isFinite(v))
      .sort((a, b) => b - a);
    const systems = selectOptions(html, "operatingSystem")
      .map((attrs) => attr(attrs, "value"))
      .filter((v) => v && v.toLowerCase() !== "any");
    const archs = selectOptions(html, "arch")
      .map((attrs) => attr(attrs, "value"))
      .filter((v) => v && v.toLowerCase() !== "any");
    const defaultMajor = majors[0];
    const items = [];
    for (const item of downloads) {
      if (item.version !== defaultMajor || item.os !== "Windows" || item.arch !== "x64") continue;
      const side = item.jdk || {};
      const url = side.opt1?.downloadLink || "";
      if (!url || !unpackable(url)) continue;
      const filename = fileNameOf(url);
      if (!usableFilename(filename)) continue;
      const ext = extensionOf(filename);
      const names = String(item.name || "").split("<br>");
      const version = names.length === 3 ? names[1] + "+" + names[2] : String(item.name || "");
      items.push({
        uuid: uuidOf(url),
        name: displayName("Semeru", version, "jdk", item.os, item.arch, ext, false),
        javaVersion: version,
        filename,
        size: 0,
      });
    }
    javaSources.openj9 = {
      options: { types: ["jdk", "jre"], majors, systems, archs, distributions: [] },
      list: items,
    };
  } catch (error) {
    console.warn("skip OpenJ9: " + error.message);
  }

  // Foojay：/parameters + /major_versions 给候选，/packages 取默认筛选的列表
  try {
    const params = await getJsonRetry("https://api.foojay.io/disco/v3.0/parameters");
    const majorRes = await getJsonRetry("https://api.foojay.io/disco/v3.0/major_versions");
    const p = params.result?.[0]?.packages;
    if (!p) throw new Error("Foojay parameters 为空");
    const types = splitValues(p.package_type);
    const systems = splitValues(p.operating_system);
    const archs = [...new Set(splitValues(p.architecture))].sort();
    const distributions = [...new Set(splitValues(p.distribution))].sort();
    const majors = (majorRes.result || [])
      .filter((item) => !item.early_access_only)
      .map((item) => item.major_version)
      .sort((a, b) => b - a);
    const defaultMajor = majors[0];
    const url =
      "https://api.foojay.io/disco/v3.0/packages?jdk_version=" +
      defaultMajor +
      "&latest=per_distro&operating_system=windows&architecture=x86_64&package_type=jdk&release_status=ga&directly_downloadable=true";
    const res = await getJsonRetry(url);
    const list = (res.result || []).slice().sort((a, b) => compareVersionDesc(versionKey(a.java_version), versionKey(b.java_version)));
    const items = [];
    for (const item of list) {
      if (!usableFilename(item.filename)) continue;
      const ext = extensionOf(item.filename);
      items.push({
        uuid: uuidOf(item.links?.pkg_download_redirect || ""),
        name: displayName(cap(item.distribution), item.distribution_version, item.package_type, item.operating_system, item.architecture, ext, item.javafx_bundled),
        javaVersion: item.java_version,
        filename: item.filename,
        size: Math.max(0, item.size || 0),
      });
    }
    javaSources.foojay = {
      options: { types, majors, systems, archs, distributions },
      list: items,
    };
  } catch (error) {
    console.warn("skip Foojay: " + error.message);
  }

  // Liberica：Product Discovery API 的主版本 / 系统 / 包列表
  try {
    const versions = await getJsonRetry("https://api.bell-sw.com/v1/liberica/versions");
    const systems = await getJsonRetry("https://api.bell-sw.com/v1/liberica/operating-systems");
    const majors = [...new Set(versions.filter((item) => item.GA).map((item) => item.featureVersion))].sort((a, b) => b - a);
    const defaultMajor = majors[0];
    const url =
      "https://api.bell-sw.com/v1/liberica/releases?version-feature=" +
      defaultMajor +
      "&os=windows&arch=x86&bitness=64&bundle-type=jdk&version-modifier=latest";
    const raw = await getJsonRetry(url);
    const list = raw
      .filter((item) => item.GA && item.bundleType === "jdk" && (item.packageType === "zip" || item.packageType === "tar.gz") && usableFilename(item.filename))
      .sort((a, b) => compareVersionDesc(versionKey(a.version), versionKey(b.version)));
    const items = list.map((item) => {
      const ext = extensionOf(item.filename);
      return {
        uuid: uuidOf(item.downloadUrl),
        name: displayName("Liberica", item.version, item.bundleType, item.os, "x64", ext, item.FX),
        javaVersion: item.version,
        filename: item.filename,
        size: Math.max(0, item.size || 0),
      };
    });
    javaSources.liberica = {
      options: {
        types: ["jdk", "jre"],
        majors,
        systems,
        archs: ["x64", "x32", "aarch64", "arm", "ppc64", "riscv64", "sparcv9"],
        distributions: [],
      },
      list: items,
    };
  } catch (error) {
    console.warn("skip Liberica: " + error.message);
  }

  // 自定义源没有公开列表：用本机真实 JDK 目录与 exe 作为解压后的示例
  const customDir = [
    process.env.JAVA_HOME,
    "C:\\Program Files\\Java\\jdk-21",
    "C:\\Program Files\\Java\\jdk-17",
    "C:\\Program Files\\Java\\jdk-25",
  ]
    .filter(Boolean)
    .find((dir) => existsSync(path.join(dir, "bin", "javaw.exe")));
  const customJavaDir = customDir || "C:\\Program Files\\Java\\jdk-21";
  javaSources.custom = {
    dir: customJavaDir,
    exes: [path.join(customJavaDir, "bin", "javaw.exe")],
    archive: "E:\\M2L\\download\\OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip",
  };
  return javaSources;
}

const JAVA_ONLY = process.argv.includes("--java-only");
if (JAVA_ONLY) {
  if (!existsSync(DATA_FILE)) {
    console.error("缺少已有快照：" + DATA_FILE + "；先跑一次完整同步");
    process.exit(2);
  }
  const existing = JSON.parse(readFileSync(DATA_FILE, "utf8"));
  const javaSources = await fetchJavaSources();
  existing.javaSources = javaSources;
  existing.javaDownloadList = javaSources.adoptium?.list ?? [];
  existing.sources = {
    ...(existing.sources || {}),
    java: "Adoptium / Zulu / OpenJ9 / Foojay / Liberica 的公开列表 + 本机 JDK（自定义源）",
  };
  writeFileSync(DATA_FILE, JSON.stringify(existing, null, 2) + "\n", "utf8");
  console.log("real fixture: 已更新 Java 下载源 " + Object.keys(javaSources).length + " 个（" + CACHE_ROOT + "）");
} else {
  await main();
}
