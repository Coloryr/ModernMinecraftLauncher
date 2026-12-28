# Google Drive 云盘使用说明

启动器可以把 Google Drive 当作和 OpenList、OneDrive 一样的网盘：文件源窗口里浏览、上传、下载、新建文件夹、重命名与删除，也可以用它做存储型实例云同步。文件仍然放在 `/mml` 下，实例同步数据放在 `/mml/sync/<实例 UUID>`。

Google Drive API（REST v3）需要 OAuth 2.0 授权。默认需要在自己的 Google Cloud 项目里创建一个「桌面应用」类型的 OAuth 客户端，把客户端 ID 与客户端密钥填进启动器；也可以按文末「构建时内置 OAuth 客户端」把客户端编进二进制，这样用户不用手填。

## 一、创建 OAuth 客户端

1. 打开 [Google Cloud Console](https://console.cloud.google.com/)，新建或选择一个项目。
2. 在「API 和服务 → 资料库」中启用 **Google Drive API**。
3. 配置 OAuth 同意屏幕；应用处于「测试」状态时，把自己的 Google 账号加入测试用户。
4. 在「API 和服务 → 凭据 → 创建凭据 → OAuth 客户端 ID」中，应用类型选 **桌面应用**，记下客户端 ID 与客户端密钥。
5. 启动器 → 设置 → **云同步** → 「添加服务器」→ 类型选 **Google Drive**，填入客户端 ID 与客户端密钥，点「登录 Google Drive」。若这个构建已内置 OAuth 客户端，不会显示这两个输入框，直接点登录即可。

浏览器会打开 Google 授权页；同意后账户自动加入列表。登录只需一次，之后启动器用 refresh token 自动续期。可以重复登录多个 Google 账户。

## 二、授权范围

启动器请求 `https://www.googleapis.com/auth/drive` 完整 Drive 范围（另带 openid、email、profile 以读取显示名和邮箱），可以浏览与修改 Google Drive 里的文件。

- 「移除」只会删除启动器本地保存的账户与令牌，不会撤销 Google 授权，也不会删除云端文件；
- 需要撤销授权时，到 Google 账号的第三方应用授权页操作；
- 请求受 Google Cloud 项目的 API 配额约束；「测试」状态的应用只能由已加入的测试用户登录。

## 三、/mml 目录

第一次使用某个账户时，启动器会在该 Google Drive 根目录创建 `/mml`，并默认进入；创建失败或没有写权限时回落到根目录 `/`。

    /mml/
    ├─ instances.json
    └─ ...

文件浏览与实例列表都使用这个目录。用该账户做实例云同步时，每个云端实例的目录是 `/mml/sync/<实例 UUID>`，与 OpenList、OneDrive 的存储协议一致。

## 四、浏览与文件操作

在云同步列表里点该账户的「浏览文件」，或打开文件源窗口，在标题栏选择 Google Drive 账户：

- 路径框可以直接改，回车跳转；「上级」返回上一层；「刷新」重读当前目录；
- 点目录进入，点文件下载；压缩包下载完会自动打开「添加实例」；
- 支持上传本机文件、新建文件夹、重命名、删除。

只支持单文件下载，不递归下载文件夹。Google 文档、表格、幻灯片和快捷方式（`application/vnd.google-apps.*`，文件夹除外）不能按二进制下载，不会在列表里显示。

大文件上传会走可续传会话（10 MiB 分片），小文件走单请求上传。

## 五、限制

- 需要自己的 Google Cloud 项目与 OAuth 桌面客户端；
- 只用 Drive v3 的文件与目录接口，不管理共享权限、评论与版本历史；
- 不提供移动文件或跨目录复制。

## 六、构建时内置 OAuth 客户端

编译 mml-gui 时，`mml-gui/src-tauri/build.rs` 会读取一份 Google OAuth 桌面客户端 JSON，把 `installed.client_id` 与 `installed.client_secret` 生成进 `OUT_DIR`，编入二进制作为默认客户端。默认读取仓库根目录的 `.google-oauth-client.json`（已写入 `.gitignore`，不入库）；也可以用环境变量 `MML_GOOGLE_OAUTH_JSON` 指向别的 JSON 文件。

- 有注入时：添加 Google Drive 的弹窗不再显示客户端 ID / 密钥输入框，直接点「登录 Google Drive」；
- 没有注入时：仍然显示输入框，按上面的步骤手填；
- 改了 JSON 或环境变量后，Cargo 会按 `rerun-if-changed` / `rerun-if-env-changed` 重新生成；
- 编进二进制的只有客户端 ID 与客户端密钥，**不会包含用户的 refresh token**。

### GitHub Actions

仓库的 [build.yml](../../.github/workflows/build.yml) 在 Windows、Linux、macOS 三个构建任务里，checkout 之后都会运行 `node build/google-oauth-client.mjs`：

1. 到 GitHub 仓库 **Settings → Secrets and variables → Actions → New repository secret**；
2. Name 填 `GOOGLE_OAUTH_CLIENT_JSON`，Secret 原样粘贴上面 Google Cloud 下载的整个 JSON 文件内容（根节点是 `installed`）；
3. 之后推送标签或 `releases/**` 分支触发的构建会自动把该 JSON 写成 runner 上的 `.google-oauth-client.json`，再被 `build.rs` 注入二进制。

- 该 Secret 只在 Actions 运行环境里发给 job 和步骤，不会出现在仓库文件、构建日志或 `tauri.conf.json` 中；
- 没有设置该 Secret 时 helper 只输出一条 warning，工作流照常编译，产物不含内置客户端（设置页回退到手动填写）；
- Secret 里的 JSON 不合法、缺少 `installed.client_id` / `installed.client_secret`（例如误用了 Web 应用类型）时，helper 会让该构建直接失败，避免悄悄编出不带客户端的包；
- Fork 仓库默认拿不到上游仓库的 Secret，需要在自己的仓库里单独设置；拉取请求（PR）也不会拿到仓库 Secret；
- 更换 OAuth 客户端时只需更新这个 Secret，无需改代码。

注意：桌面应用的客户端密钥被编进二进制后可以被提取，Google 本来也不把它当作机密；不要把 `.google-oauth-client.json` 或构建产物提交到 Git，公开分发的构建最好把 OAuth 同意屏幕设为「测试」并只加入允许的测试用户。
