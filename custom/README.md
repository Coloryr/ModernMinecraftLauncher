# custom：自定义界面示例

这里放着五个可直接导入 M²L 的示例，覆盖三种互相独立的换皮方式：自定义主页面、样式包（自定义 CSS）和整页主题包。每个示例都是独立的 npm 工程，按需构建对应目录即可。

| 目录 | 换哪一块 | 包入口 | 清单 type | 启用位置 | 构建产物 |
| --- | --- | --- | --- | --- | --- |
| [custom-main-demo](custom-main-demo/README.md) | 主窗口主页内容区 · Vue 组件 | custom.js + custom.css | home | 客户端设置 → 自定义主页面 | custom-main-demo.zip |
| [custom-main-html-demo](custom-main-html-demo/README.md) | 主窗口主页内容区 · HTML | index.html | home | 客户端设置 → 自定义主页面 | custom-main-html-demo.zip |
| [custom-ui-demo](custom-ui-demo/README.md) | 整个主窗口 · 替换组件 | custom.js + custom.css | page | 界面 → 主题包 | custom-ui-demo.zip |
| [custom-ui-html-demo](custom-ui-html-demo/README.md) | 整个主窗口 · HTML | index.html | page | 界面 → 主题包 | custom-ui-html-demo.zip |
| [custom-ui-css-demo](custom-ui-css-demo/README.md) | 内置界面样式，可叠加多份 | custom.css，可选 custom.js | css | 界面 → 样式包 | custom-ui-css-demo.zip |

三种方式互不影响：安装自定义主页面不会关闭样式包，主题包开启时自定义主页面仍叠加在主页上。要可视化编辑，可以使用 [M²L Theme Studio](../mml-theme-studio/README.md)。

## 构建

组件路线（由 Vite 构建）：

```bash
cd custom/custom-main-demo && npm install && npm run build
cd ../custom-ui-demo && npm install && npm run build
cd ../custom-ui-css-demo && npm install && npm run build
```

HTML 路线不需要安装依赖：

```bash
cd custom/custom-main-html-demo && npm run pack
cd ../custom-ui-html-demo && npm run pack
```

zip 生成在各自目录，已被 git 忽略；重新构建会覆盖。

mml-ipc 与 mml-vue 没有发布到 npm。组件示例的 package.json 使用 file:.mml-deps/<名字>，由 scripts/deps.mjs 在 npm 安装前准备：能找到本仓库时直接链接 ../../mml-ipc 和 ../../mml-vue，否则浅克隆仓库到 .mml-deps/repo 再链接。.mml-deps/ 是生成物，手动重建运行 npm run deps；克隆地址可用 MML_REPO_URL 修改。

## 示例

### custom-main-demo：自定义主页面（Vue）

一个服务器主页样板：公告、活动日历、进服必读、群号、开服时间、赞助名单，以及会真正启动游戏的「一键进服」按钮。

- 组件在 src/App.vue，由 src/entry.ts 通过 window.__mmlHomePages.push 注册。
- 命令与事件封装在 src/bridge.ts，类型来自 mml-ipc。
- 样式用 PostCSS 限定在 .mml-home 内，不影响启动器其它窗口。

### custom-main-html-demo：自定义主页面（HTML）

主页区域的 iframe 路线，包根只有 index.html、style.css、app.js。

- 页面放在 sandbox iframe 中，启动器向 iframe 注入 window.mml。
- 启动器标题栏、侧栏和其它窗口仍由内置界面绘制。
- 直接打开 src/index.html 会进入预览模式，用假数据查看效果。

### custom-ui-demo：整页主题（Vue）

通过 window.__mmlWindowPages 按窗口 kind 替换组件。main 返回 ReplaceWindow，直接渲染宿主内置 MainWindow 后附加自己的面板，其它窗口返回 null 继续用内置页面。

- 不需要重新打包 MainWindow，custom.js 约几十 KB。
- 右下角主题按钮通过 getCommands 调用 window_get_gui_config / window_save_gui_config。
- 关闭主题包即可恢复内置窗口。

### custom-ui-html-demo：整页 HTML 主题

页面自己绘制标题栏、实例列表和启动按钮，启动器放入 iframe 并注入 window.mml。

- 包根只有 index.html、style.css、app.js，没有 Vue 和打包器。
- 直接打开 src/index.html 可预览；iframe 是 opaque origin，不能访问父窗口 DOM、cookie 或 localStorage。

### custom-ui-css-demo：自定义 CSS

先加载 custom.css，再执行可选的 custom.js。

- CSS 可以覆盖主题变量和控件样式，支持同时安装多份并按列表顺序叠加。
- custom.js 用 ctx.select、ctx.replace 和 ctx.onCleanup 修改页面或挂载替换组件。
- npm run controls 可列出可覆盖的控件与 CSS 变量，并生成骨架。

## 包格式

- zip 根目录就是包根，整包只套一层文件夹也认；导入时按 theme.json 的 type 校验。
- 三种包只使用固定入口文件名：custom.css、custom.js、index.html。
- 脚本按 classic script 加载，不使用 import / export；组件回调通过 document.currentScript 判断属于哪个包。
- 组件不打包 Vue，入口把 vue 标为 external，运行时使用页面全局 __mmlVue。
- 图片、字体等静态资源放子目录，CSS 用相对路径引用。整页包和主页包共用同一套包内资源解析。
- 恢复内置界面：关掉对应开关，或在列表里删除、停用安装的包。

### Tailwind

| 示例 | 构建方式 | Tailwind 来源 |
| --- | --- | --- |
| custom-main-demo | Vite | 构建时编译，入口 src/theme.css |
| custom-ui-demo | Vite | 构建时编译，入口 src/theme.css |
| custom-ui-css-demo | Vite | 构建时编译，入口 src/theme.css，皮肤规则在 src/custom.css |
| custom-main-html-demo | 无 | 预编译 src/tailwind.css |
| custom-ui-html-demo | 无 | 预编译 src/tailwind.css |

组件示例在构建时编译 @import "mml-vue/tailwind.css"。这个入口不含 preflight，token 映射到启动器主题变量，例如 bg-card、text-dim、rounded-panel、border-border；也接受 bg-bg-card 这类长名。两个 HTML 示例的 src/tailwind.css 是预编译产物，修改类名后要按各自 README 的命令重新生成。

## 与启动器的接口

### 账户接口

自定义主页面可以先在自己的服务器完成验证，再调用 window.mml.account.addCustom 写入账户：

```ts
const account = await window.mml.account.addCustom({
  name,
  uuid,
  accessToken,
  server: "https://auth.example.com/api/yggdrasil",
  customType: "XX 服登录", // 可选
  clientToken, // 可选，启动器会生成
});
await window.mml.account.setCurrent(account.uuid);
```

- server 是 Authlib-Injector 兼容的 Yggdrasil 根地址，启动器按 custom 类型保存并在启动时注入。
- 自定义账户的令牌刷新和重新登录由页面负责，内置账户窗口不提供刷新；重新验证后再调一次 addCustom 会覆盖同 UUID 的账户。
- 其它接口：window.mml.account.list()、setCurrent(uuid)、remove(uuid)。账户变化会广播 account-change。
- 页面请求自己的服务器时，对方需允许跨域；iframe 是 opaque origin（Origin: null），组件路线也不与服务端同源。

### 实例与版本接口

```ts
const instances = await window.mml.instances.list(); // 含 running / launching
const running = await window.mml.instances.running(); // UUID 数组
const first = instances[0];
if (first) {
  const precheck = await window.mml.instances.check(first.uuid); // 无检查项时为 null
  await window.mml.instances.launch(first.uuid);
}
await window.mml.instances.stop(first.uuid);
const build = await window.mml.version();
```

launch 使用实例自己的账户、世界、服务器包和启动前后命令。启动阶段订阅 launch-state，其它事件和 DTO 见 [mml-ipc](../mml-ipc/README.md) 及 [window.mml 契约](../mml-ipc/src/home.ts)。

### iframe 主题拿主题色

iframe 拿不到宿主 CSS 变量。启动器在握手后以及主题、强调色变化时会向 iframe 发送：

```js
{ __mml: 1, type: "theme-tokens", theme: "Dark" | "Light", tokens: Record<string, string> }
// iframe 主动索取：window.parent.postMessage({ __mml: 1, type: "theme-tokens?" }, "*")
```

tokens 是变量名到计算值的映射，例如 { "--bg-card": "rgb(34 38 46 / 85%)", "--text": "#e8eaed" }。页面监听 message，确认 e.source === window.parent、data.__mml === 1 后，把 data.tokens 写入 document.documentElement.style，并设置 root.dataset.mmlTheme = data.theme。父窗口会在 iframe load 时补发一次；变量是具体值，刷新后需要重新接收。

拿到变量后即可使用 tailwind.css 的颜色类；纯排版类不依赖这些变量。--accent-grad 等渐变不会下发，需要渐变时用 --accent 自行拼。
