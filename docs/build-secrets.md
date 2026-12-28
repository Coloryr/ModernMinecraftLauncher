# 构建期密钥

Google OAuth 桌面客户端、CurseForge API Key 与微软 OAuth 客户端 ID 不再写死在源码里，改为编译时注入。所有本地密钥文件都在仓库根目录、已加入 `.gitignore`，不会被提交；GitHub Actions 通过 **Repository secrets** 在 runner 上写出同样的文件后再编译。

## 一览

| 用途 | 本地文件（仓库根） | 环境变量（优先于本地文件） | GitHub Repository Secret |
| --- | --- | --- | --- |
| Google Drive / Google OAuth 桌面客户端 | `.google-oauth-client.json`（Google Cloud 下载的完整 JSON） | `MML_GOOGLE_OAUTH_JSON`（JSON 文件路径） | `GOOGLE_OAUTH_CLIENT_JSON`（整个 JSON 文本） |
| CurseForge API Key | `.mml-keys.json` 的 `curseforge_key` | `MML_CURSEFORGE_KEY`（Key 文本） | `MML_CURSEFORGE_KEY` |
| 微软 OAuth 客户端 ID（微软账户登录 / OneDrive） | `.mml-keys.json` 的 `oauth_key` | `MML_OAUTH_KEY`（客户端 ID 文本） | `MML_OAUTH_KEY` |

`.mml-keys.json` 示例：

```json
{
  "curseforge_key": "你的 CurseForge API Key",
  "oauth_key": "你的 Azure 应用客户端 ID"
}
```

## 编译时怎么注入

- `mml-gui/src-tauri/build.rs` 编译时读取上面的文件 / 环境变量：
  - Google 客户端生成到 `OUT_DIR/google_oauth_gen.rs`（`GOOGLE_OAUTH_CLIENT_ID`、`GOOGLE_OAUTH_CLIENT_SECRET`）；
  - 其它两个密钥生成到 `OUT_DIR/extra_keys_gen.rs`（`MML_CURSEFORGE_KEY`、`MML_OAUTH_KEY`）。
- `src/main.rs` 启动时把 CurseForge Key / 微软 OAuth 客户端 ID 交给内核（`mml_core::init` 与 `mml_cloud::onedrive::set_client_id`）。
- 改了本地文件或环境变量会触发 Cargo 重新生成。
- 两处都没有时生成空串：构建照常成功，但 CurseForge / 微软登录等依赖这些密钥的功能不可用；此时设置页的 Google Drive 仍可手填客户端 ID 与密钥。

## GitHub Actions

工作流 [`.github/workflows/build.yml`](../.github/workflows/build.yml) 的 `build-windows` / `build-linux` / `build-macos` 在 checkout 后各有两步（Secret 只注入对应步骤，不暴露给无关 action）：

- `node build/google-oauth-client.mjs`：读取 `GOOGLE_OAUTH_CLIENT_JSON`，校验是 `installed` 桌面客户端 JSON 后写出 `.google-oauth-client.json`；不合法时让构建失败。
- `node build/mml-keys.mjs`：读取 `MML_CURSEFORGE_KEY` 与 `MML_OAUTH_KEY`，写出 `.mml-keys.json`。

设置位置：仓库 **Settings → Secrets and variables → Actions → New repository secret**。**不要**建在 Environment secrets 里，除非你同时给三个构建 job 增加 `environment:`。

- 三个 Secret 都没设置时：脚本只输出 warning，工作流照常编译，只是产物里没有内置密钥。
- Secret 为空时脚本会删除 runner 上可能残留的旧文件（自托管 runner 场景），避免旧密钥被编进新包。
- Fork 仓库拿不到上游仓库的 Secret，需要在自己的仓库里单独配置。
- 编进二进制的只有客户端 ID / API Key 等构建期公开值，不会包含用户本机的 refresh token、access token 或 cloud.json。

## 安全提示

桌面应用的客户端密钥 / API Key 被编进二进制后都可以被提取。不要把它们提交到 Git 或日志里；公开分发的 Google Cloud 项目建议把 OAuth 同意屏幕设为「测试」并只加入允许的测试用户。更换密钥时改本地文件 / GitHub Secret 后重新构建即可，无需改代码。
