# 前端页面截图

把启动器各窗口按固定视口渲染成 PNG，用于界面走查和视觉回归。不需要启动 Rust 后端。新闻、整合包、模组、资源、收藏、Java 列表和图标来自公开真实列表快照；快照缓存放在已忽略的 target/temp/screenshot-real/，不进入版本库，截图运行时不联网。

```bash
cd mml-vue
npm run shots -- main-group
```

图片输出到 target/screens/main/main-group.png。全部场景与视口见 [docs/screenshots.md](../../../docs/screenshots.md)，也可以运行 npm run shots -- --list。

## 命令

```bash
npm run shots:sync -- --allow-network           # 明确允许联网后抓公开列表与图片到 target/temp 缓存
npm run shots:sync -- --allow-network --java-only  # 只刷新 Java 下载源的真实列表，合并进已有快照
npm run shots                                   # 全部场景
npm run shots -- main-group                     # 只跑一个场景
npm run shots -- --scene=main-group,settings-ui # 多个场景
npm run shots -- --only=settings                # id 包含 settings
npm run shots -- --skip=lobby                   # 排除包含 lobby 的场景
npm run shots -- --list                         # 列出 id
npm run shots -- --list=md                      # 输出 Markdown 表
npm run shots -- --clean                        # 清空后重跑全部
npm run shots -- --bg="<图片路径>"               # 连同 -bg 背景场景一起跑
npm run shots -- --scrollbars                   # 保留滚动条
npm run shots -- --help
```

只跑部分场景时会保留其它图片和索引，方便逐张补齐；npm run shots:sync 只刷新本地快照，不改场景。没有 --allow-network 时它不会发任何请求，直接提示退出。

要求 Node.js 20.19+、Microsoft Edge 和空闲的 1420 端口。Edge 默认路径为 C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe，可用 --edge=<路径> 修改。脚本会在 Vite 未运行时自动启动，结束后按进程树关闭。

## 真实数据

[sync-real.mjs](sync-real.mjs) 只有在命令行传入 --allow-network 或设置 MML_SHOTS_ALLOW_NETWORK=1 时才联网抓取公开列表。产物写到已忽略的 target/temp/screenshot-real/real-data.json 与 target/temp/screenshot-real/assets/，不进入版本库；截图只读这份本地缓存。没有缓存时 npm run shots 会提示先准备快照。

| 内容 | 来源 |
| --- | --- |
| 首页新闻 | Minecraft 官网 image_grid_a_copy_64.articles.page-1.json 的前三条及配图 |
| 整合包、详情、版本 | Modrinth /search（下载量排序）和 /project/<slug>、/version；包含图标、团队、正文、分类、下载量、日期、版本文件和三张画廊图 |
| 模组、资源、依赖 | Modrinth NeoForge 1.21.4 搜索命中；作者、版本、文件名、SHA1、图标和依赖都取接口字段 |
| 资源收藏 | Modrinth 项目 Sodium、Complementary Shaders - Reimagined、Create 的图标和链接 |
| Java 下载列表 | Adoptium /v3/assets/latest、Zulu community bundles、IBM Semeru 下载页、Foojay Disco /packages、BellSoft Liberica /releases 的 Windows x64 JDK 列表；自定义源用本机 JDK 目录与 exe |
| 方块图标 | MML 运行目录 block/ 的 256×256 渲染缓存，名称取 langs/zh_cn.json |
| 账户头像 | Minecraft 公开档案 jeb_、Dinnerbone 的头像；离线账户使用默认头像 |

npm run shots:sync -- --allow-network 需要网络和系统 curl。可用 MML_SCREENSHOT_REAL_DIR 指定别的缓存目录。其它窗口状态、分组和错误提示仍由 data.mjs 按界面需要构造。

## 背景图版本

每个窗口另有 <场景>-bg 版本，把启动器背景图设为 --bg 指定的图片。图片由脚本临时本地服务提供，不写进页面或仓库。没有 --bg 时跳过这些场景，不会覆盖旧图。

背景图不透明、不模糊、开启毛玻璃，与启动器默认背景图样式一致。要判断滚动条位置时加 --scrollbars：

```bash
npm run shots -- --only=java-download --scrollbars --out=target/temp/screens-scroll
```

默认给 Edge 加 --hide-scrollbars，避免滚动条盖住右缘 9px 影响边距判断。需要保留滚动条的单个场景可在场景上设置 scrollbars: true。

## 产物与视口

产物默认在仓库根目录的 target/screens/：

- <窗口>/<场景 id>.png：每个场景一张，控件预览在 control/。
- index.html：按窗口分组的索引页，标出失败和未 mock 命令。
- report.json：失败原因、页面错误和未 mock 命令。

窗口类场景的视口取该窗口最小客户区尺寸，唯一来源是 mml-gui/src-tauri/src/windows_manager/registry/spec.rs 的 WINDOWS_INFO，由 windowSizes.mjs 运行时读取。控件预览页不是启动器窗口，使用场景自己的 size。运行结束会清理 target/temp/shot-edge-<pid>/ 临时目录。

## 控件预览与拦截

controls/ 是只用于截图的控件总览页，不进启动器。运行 npm run shots -- --only=control 或打开 http://localhost:1420/scripts/screenshot/controls/index.html?section=buttons。现有分区：buttons、inputs、selects、select-open、switches、segmented、steppers、search、form、date、date-open、modal、collapse、tabs、icons。

- mock.js 在页面脚本前替换 window.__TAURI_INTERNALS__，所有 IPC 返回 window.__SHOT__.commands 的假数据，事件、对话框和窗口 API 给无副作用兜底。
- data.mjs 提供命令数据和 DTO，按界面需要构造列表状态、进度、错误等。
- scenarios.mjs 是场景表：窗口 kind、label、数据覆盖和操作；带 path 的场景直接打开对应页面。
- 真实账号头像由 run.mjs 启的本地图片服务提供，截图时不访问公网。

## 交互断言

需要确认点击后命令是否发出时，在 actions 中加断言：

```js
{ assert: "window.__SHOT__.callsOf('main_launch_game').length > 0", label: "启动命令已发出" }
```

断言表达式返回假值会让场景失败，label 写入报告。callsOf(命令名) 返回本次调用记录，可继续检查参数。这类场景要在 commands 中准备链路经过的全部命令，避免 unknown。

## 新增场景

1. 在 data.mjs 补数据；多个场景共用时导出常量。
2. 在 scenarios.mjs 加场景，例如：

```js
{
  id: "resource-mods",
  kind: "resource",
  label: "mml-resource-inst-1",
  query: "uuid=inst-1",
  commands: base({ ... }),
  actions: [{ eval: clickTab("Java"), after: 500 }],
}
```

3. 运行 npm run shots -- --scene=<id> 检查输出，再跑 npm run shots:docs 更新 docs/screenshots.md。新文案若出现未登记词，将其加入 catalog.mjs 的 TOKEN 或 OVERRIDE。

窗口标签决定挂载的窗口：普通窗口是 mml-<kind>，窗口族（resource、config、log、add_resource）是 mml-<kind>-<实例 uuid>，uuid 同时放在 URL query 中。

## 注意事项

- 数据只到界面层：截图时不跑网络，安装、启动、下载交互不会真的执行。
- 截图关闭动画（html.no-anim），滚动位置和系统字体可能与真实环境有小差异。
- fakeDate 场景会固定页面 Date，用来复现只在特定月份出现的入口。
- 截图工具用于界面走查和视觉回归，不是功能测试。场景失败后先看 report.json 的 unknown、runtimeErrors 与 consoleErrors。
