// 把 GitHub Actions 仓库 Secret 里的 CurseForge API Key 与微软 OAuth 客户端 ID
// 写到仓库根 .mml-keys.json，供 mml-gui/src-tauri/build.rs 编译时注入。
// 都没设置时告警并清掉旧文件，构建回退到空串（对应功能不可用但能编译）。
import { rmSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const target = resolve(root, ".mml-keys.json");
const curseforge = (process.env.MML_CURSEFORGE_KEY ?? "").trim();
const oauthKey = (process.env.MML_OAUTH_KEY ?? "").trim();

if (!curseforge && !oauthKey) {
  rmSync(target, { force: true });
  console.log("::warning::MML_CURSEFORGE_KEY / MML_OAUTH_KEY Secret 未设置：构建不含 CurseForge API Key 与微软 OAuth 客户端 ID。");
  process.exit(0);
}

if (!curseforge) {
  console.log("::warning::MML_CURSEFORGE_KEY Secret 未设置：构建不含 CurseForge API Key。");
}
if (!oauthKey) {
  console.log("::warning::MML_OAUTH_KEY Secret 未设置：构建不含微软 OAuth 客户端 ID。");
}

const data = {};
if (curseforge) data.curseforge_key = curseforge;
if (oauthKey) data.oauth_key = oauthKey;
writeFileSync(target, JSON.stringify(data, null, 2) + "\n", { mode: 0o600 });
console.log("构建期平台密钥已写入 .mml-keys.json（来自仓库 Secret）");
