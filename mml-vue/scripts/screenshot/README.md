# 前端页面截图

把启动器的每个窗口按固定视口渲染成 PNG，不需要启动 Rust 后端，也不需要真实数据。

## 用法

```bash
cd mml-vue
npm run shots                           # 全部场景
npm run shots -- main-group             # 只跑一张，名字见 docs/screenshots.md
npm run shots -- --scene=main-group     # 同上
npm run shots -- --scene=main-group,settings-ui  # 一次跑多张
npm run shots -- --only=settings        # 只跑 id 含 settings 的场景
npm run shots -- --skip=lobby           # 排除 id 含 lobby 的场景
npm run shots -- --list                 # 只列场景 id
npm run shots -- --list=md              # 输出 Markdown 表
npm run shots -- --clean                # 先清空旧截图再跑
npm run shots -- --bg="<图片路径>"       # 连同背景图版本一起跑（-bg 场景）
npm run shots -- --scrollbars           # 保留滚动条出图（默认藏掉）
npm run shots -- --help                 # 全部参数
```

全部场景名与视口见仓库的[前端页面截图目录](../../../docs/screenshots.md)，
也可以直接 `npm run shots -- --list`。场景名就是产物文件名去掉 `.png`。

默认给 Edge 加 `--hide-scrollbars`：滚动条会盖住右边缘那 9px，出图时内容左右边距看着不对称，
容易误判成排版问题。要判断滚动条位置本身（比如它该落在 26px 边距里、还是吃掉内容盒），
加 `--scrollbars` 单独出一份，别覆盖正常那套：

```bash
npm run shots -- --only=java-download --scrollbars --out=target/temp/screens-scroll
```

## 背景图版本

每个窗口另有一张 `<场景>-bg`：同一屏，额外把启动器背景图设成指定图片。图片不在仓库里，
跑图时用参数给：

```bash
npm run shots -- --bg="C:\Users\me\Pictures\bg.png" --only=-bg
```

- 不带 `--bg` 时这些场景会被跳过（不会覆盖成没有背景的图）；
- 图片由脚本临时起的一个本地服务伺服，不写进页面脚本、也不往仓库放拷贝；
- 背景图统一 100% 不透明、不模糊、开毛玻璃，也就是启动器默认的背景图样式。

只跑部分场景时，输出目录里的其他截图与索引会保留，方便逐张补齐；要整批重来才加 `--clean`。

要求：

- Node.js 20.19+（用到内置 WebSocket 与 fetch）；
- Microsoft Edge（默认 `C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe`，
  可用 `--edge=<路径>` 指定）；
- 端口 1420 空闲。脚本发现 Vite 没跑会自己起 `npm run dev`，跑完一起收掉。

产物在仓库根目录 `target/screens/`（`target/` 已在 `.gitignore`）。

每次运行结束会删掉临时的 `target/temp/shot-edge-<pid>/`；如果进程异常退出，下次启动会清掉
已退出进程留下的目录。Vite 与 Edge 都按进程树关闭，不会留下占着 1420 端口的子进程。
`screens/` 是产物，保留：

- `<窗口>/<场景 id>.png`：每个场景一张，按窗口 kind 分目录（控件预览在 `control/`），
  视口取该窗口的最小尺寸，见下面「视口」；
- `index.html`：按窗口分组排列的索引页，失败与未 mock 的命令一并标出；
- `report.json`：每个场景的失败原因、页面错误、未 mock 的命令。

## 视口

窗口类场景一律按该窗口的最小尺寸出图，也就是没有历史几何时的默认尺寸：唯一来源是
`mml-gui/src-tauri/src/windows/common/registry/spec.rs` 里的 `WINDOWS_INFO`，
由 `windowSizes.mjs` 运行时解析，场景里不再写 `size`。
截图要代表窗口缩到最小时的排布，加高的视口看不出小窗口下的挤压与溢出。

控件预览页不是启动器窗口，视口仍由场景自己的 `size` 决定。

## 控件预览

`controls/` 是只给截图用的控件总览页，不进启动器本体。

```bash
npm run shots -- --only=control              # 全部控件图
npm run shots -- --scene=control-buttons     # 单张
```

也可以起 Vite 自己看：打开 `http://localhost:1420/scripts/screenshot/controls/index.html`，
加 `?section=buttons` 只看一个分区。分区有：`buttons` / `inputs` / `selects` /
`select-open` / `switches` / `segmented` / `steppers` / `search` / `form` / `date` /
`date-open` / `modal` / `collapse` / `tabs` / `icons`。

加控件时改 `controls/ControlsGallery.vue`，再在 `scenarios.mjs` 的「控件」段补一条带 `path` 的场景。

## 交互断言

截图只能证明「画出来了」，点下去之后命令有没有真的发出去，用 `assert` 动作断：

```js
actions: [
  { eval: click(".launch-main-btn"), after: 1400 },
  { assert: "window.__SHOT__.callsOf('main_launch_game').length > 0", label: "启动命令已发出" },
],
```

- `assert` 里是任意 JS 表达式，返回假值就让这个场景判失败，`label` 进报告。
- 页面里的 `window.__SHOT__.callsOf(命令名)` 能取到本次场景调用过的命令，也可以断言参数。
- 这类场景的 `commands` 要把链路经过的命令都 mock 上，否则会落进 `unknown`。

## 它怎么工作

```
run.mjs
  ├─ 起 Vite（1420）
  ├─ 起 Edge headless（CDP）
  └─ 每个场景：
       Target.createTarget → 注入 mock.js + window.__SHOT__ 假数据
       → Page.navigate(?window=<kind>) → 等 #app 有内容
       → 执行 actions（点击页签 / 等待）
       → Page.captureScreenshot
```

- **mock.js** 在页面脚本之前替换 `window.__TAURI_INTERNALS__`：所有 IPC 命令都走
  `window.__SHOT__.commands` 里的假数据，事件、对话框、窗口 API 给的是无副作用兜底值。
- **data.mjs** 是假数据：实例 / 账户 / 模组 / 设置 / 更新记录……只覆盖界面读到的字段。
- **scenarios.mjs** 是场景表：窗口 kind + 窗口标签 + 数据覆盖 + 操作。
  带 `path` 的场景会直接打开那个页面，不拼 `?window=<kind>`，控件预览就是这么跑的。
- **windowSizes.mjs** 定视口：窗口类场景用该窗口在 `mml-gui` 注册表
  （`windows/common/registry/spec.rs` 的 `WINDOWS_INFO`）里的最小尺寸，运行时读那份源码解析，
  脚本里不另存一份；控件预览页不是启动器窗口，仍用场景自己的 `size`。

窗口标签决定挂哪个窗口（`windows/windowManager.ts` 的 `resolveKind`）：普通窗口是
`mml-<kind>`，窗口族（resource / config / log / add_resource）是 `mml-<kind>-<实例uuid>`，
实例 uuid 同时放在 URL 的 `uuid` 参数上。

## 加一个页面 / 状态

1. 在 `data.mjs` 里补假数据（优先加导出常量，被多个场景复用）；
2. 在 `scenarios.mjs` 里加一条：

```js
{
  id: "resource-mods",
  kind: "resource",
  label: "mml-resource-inst-1",
  query: "uuid=inst-1",                 // 窗口族要带实例
  commands: base({ ... }),              // 覆盖公共命令
  actions: [{ eval: clickTab("Java"), after: 500 }],
}
```

3. 跑一次 `npm run shots -- --scene=<新场景 id>` 检查输出；
4. `npm run shots:docs` 重新生成 `docs/screenshots.md`，新场景若用了词元表里没有的生词，
   表格里会原样出现，补进 `catalog.mjs` 的 `TOKEN` 或 `OVERRIDE` 即可。

常用选择器：

- 设置页签：`.tab-rail .tab-item`（按文字找，见 `clickTab`）；
- 资源分类：`.cat-nav .cat-item`；
- 窗口级按钮 / 弹窗：直接在 `actions` 里写 `document.querySelector(...).click()`。

## 注意

- 假数据是**界面级**的：不跑网络、不读磁盘，列表之外的交互（安装、启动、下载）不会真的发生。
- 截图关掉了动画（`html.no-anim`），但滚动位置、系统字体与真实运行环境可能有细微差异。
- 带 `fakeDate` 的场景会把页面里的 `Date` 固定到指定时间，用来复现「只在某个月出现」的入口
  （如年度报告只在 12 月露出）。
- 单个场景要保留滚动条时，在场景上加 `scrollbars: true`，不用整批加 `--scrollbars`。
- 只用于界面走查与视觉回归；不要作为功能测试。
- 新增场景后先看 `report.json` 里的 `unknown`：那里是还没准备假数据的命令。
