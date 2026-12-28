// 把 GitHub Actions 仓库 Secret 里的 Google OAuth 桌面客户端 JSON 写到仓库根，
// 供 mml-gui/src-tauri/build.rs 编译时注入。没设置 Secret 时只告警，构建回退到手填客户端。
import { rmSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const target = resolve(root, ".google-oauth-client.json");
const raw = (process.env.GOOGLE_OAUTH_CLIENT_JSON ?? "").trim();

if (!raw) {
  // 自托管 runner 会保留上一次构建的临时文件：未配置 Secret 时清掉，避免旧凭据被编进新包。
  rmSync(target, { force: true });
  console.log("::warning::GOOGLE_OAUTH_CLIENT_JSON Secret 未设置：构建不含内置 Google Drive OAuth 客户端，设置页仍可手填客户端 ID 与密钥。");
  process.exit(0);
}

let parsed;
try {
  parsed = JSON.parse(raw);
} catch {
  console.error("GOOGLE_OAUTH_CLIENT_JSON 不是合法 JSON");
  process.exit(1);
}

const installed = parsed?.installed;
if (!installed?.client_id || !installed?.client_secret) {
  console.error("GOOGLE_OAUTH_CLIENT_JSON 缺少 installed.client_id 或 installed.client_secret（需要桌面应用类型）");
  process.exit(1);
}

writeFileSync(target, raw, { mode: 0o600 });
console.log("Google OAuth 客户端已写入 .google-oauth-client.json（来自仓库 Secret）");
