# custom-main-demo：服务器主页示例

这是一个可导入 M²L 的「自定义主页面」示例，用 Vue 组件替换主窗口的主页内容区。示例做成了服务器主页，包含公告、活动日历、进服必读、群号、开服时间和赞助名单，还有一个会真正启动游戏的「一键进服」按钮。

它不修改标题栏、侧栏或其它窗口。整页替换见 [custom-ui-demo](../custom-ui-demo/README.md)，纯 HTML 主页见 [custom-main-html-demo](../custom-main-html-demo/README.md)。

## 构建与导入

```bash
npm install
npm run build      # vue-tsc + 构建入口 + 压 zip
```

在启动器打开「设置 → 客户端设置 → 自定义主页面 → 导入」，选择 custom-main-demo.zip，再启用「自定义主页面」。

包内容：

```text
custom-main-demo.zip
├─ theme.json      主题清单，type 为 home
├─ custom.js       主页组件入口，Vue 来自页面全局 __mmlVue
└─ custom.css      限定在 .mml-home 内的样式
```

入口文件是 src/entry.ts，通过 window.__mmlHomePages.push 注册组件。mml-vue 在挂载前加载 custom.js 和 custom.css；包根没有 index.html，不使用 iframe。

## 修改内容

| 想改什么 | 位置 |
| --- | --- |
| 服务器名、标语、滚动公告 | src/App.vue 顶部的 SERVER.name / slogan / ticker |
| 进服地址、群号、版本 | SERVER.join |
| 进服必读、开服时间、赞助名单、联系人 | SERVER.rules / schedule / sponsors / contact |
| 活动日历 | EVENTS |
| 配色 | src/style.css 的 :root 与 [data-mml-theme="Light"] |
| 页面结构 | src/App.vue 的 template |

## 样式

样式写在 src/App.vue 的 style 和 src/theme.css。theme.css 引入 @import "mml-vue/tailwind.css"，不含 preflight，token 映射到启动器主题变量，切换深浅色和强调色时会自动变化。

示例用 postcss-prefix-selector 把选择器限定在 .mml-home 内，Tailwind 工具类会输出成 .mml-home .bg-card。不要给前缀插件排除 :root，否则变量会作用到宿主页面。不用 Tailwind 时删掉 theme.css 的 @import 和 entry.ts 中的引用即可。

## 依赖

mml-ipc 与 mml-vue 没有发布到 npm。package.json 使用 file:.mml-deps/<名字>，scripts/deps.mjs 会在 npm 解析依赖前链接到上级仓库，或者在 .mml-deps/repo 浅克隆。.mml-deps 已忽略，手动重建运行 npm run deps，克隆地址可用 MML_REPO_URL 修改。

## window.mml

宿主提供 window.mml：

```js
window.mml = {
  invoke(cmd, args),       // 调启动器命令
  on(event, cb),           // 订阅事件，返回取消函数
  onTheme(cb),             // 订阅主题变化
  theme: "Dark" | "Light",
  ready: Promise,
};
```

示例通过 src/bridge.ts 使用 mml-ipc 的 createCommands 和 createEvents 包装 window.mml，例如 commands.main.getInstances()、commands.main.launchGame(uuid, null, null, null)，并监听 launch-state 更新进度。

src/ 是源码，scripts/pack.mjs 把 dist-theme 的输出和 src/theme.json 打成 zip；dist-theme/ 与 dist/ 都是构建产物，不提交。组件依赖只有 mml-ipc 与 vue，由宿主加载。
