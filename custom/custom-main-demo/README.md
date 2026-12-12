# custom-main-demo —— 服务器主页组件示例

M²L 启动器可以把你自己的 Vue 组件当成「启动器主页」（顶栏「主页」按钮切过去的那一页）。
本工程演示的就是**服务器主页**：公告 / 活动日历 / 进服必读 / 群号 / 开服时间 / 赞助名单，
加上一个「一键进服」按钮——点下去真的会调启动器启动游戏，页面还能实时显示启动阶段。

只保留组件入口，没有 `index.html` / `main.ts`：包根是 `custom.js`、`custom.css`
与声明类型的 `theme.json`，mml-vue 在挂载前加载并渲染组件，不再使用 iframe。
主题清单由开发者手写，源文件是 `src/theme.json`，打包时原样复制到包根。

## 快速开始

```bash
npm install
npm run build      # vue-tsc + 组件入口构建 + 打包
```

产物：

```
custom-main-demo.zip
├─ theme.json      主题清单，type 为 home
├─ custom.js       主页组件入口（IIFE，Vue 走 __mmlVue）
└─ custom.css      限定在 .mml-home 内的样式
```

`src/theme.json` 声明包类型，导入时按包根的那份判定；没有清单的包与其它类型入口重合时会被拒绝。

## 样式与 Tailwind

样式源码是 `src/App.vue` 的 `<style>` 与 `src/theme.css`，后者第一行
`@import "mml-vue/tailwind.css";`：只出 utilities、不含 preflight，token 映射到启动器
主题变量（`bg-card` / `text-dim` / `text-meta` / `rounded-panel`），换深浅色与强调色都跟着变。

- 工具类与普通 CSS 可以混写，示例里 `.card` 的底色、`.card-head` 的排版就走工具类。
- 这个示例用 `postcss-prefix-selector` 把选择器限定在 `.mml-home` 内，它把 Tailwind 的
  `:root` 变量映射成 `.mml-home`，工具类输出成 `.mml-home .bg-card`，正好是后代，变量能继承；
  **不要**给前缀插件加 `:root` 的 exclude，那会让变量漏到宿主页面根上。
- 不用 Tailwind 也完全可以：删掉 `src/theme.css` 的 `@import` 与 `entry.ts` 里的引用即可。

## 依赖从哪来

`mml-ipc` 与 `mml-vue`（Tailwind token 与 ui-kit 都从它取）没有发布到 npm，
`package.json` 里写的是 `file:.mml-deps/<名字>`，由 `scripts/deps.mjs` 在 npm 解析依赖之前铺好：

- 上级目录有本仓库（示例在 `custom/<示例>/` 下）→ 直接链到 `../../mml-ipc`、`../../mml-vue`，
  改仓库里的源码立即生效；
- 上级目录没有 → 浅克隆仓库到 `.mml-deps/repo`，只检出这两个包，再链过去。

`.mml-deps/` 是生成物，已忽略；要手动重建跑 `npm run deps`。克隆地址可用
`MML_REPO_URL` 覆盖，指向内网镜像或自己的 fork。

导入：启动器 → **设置 → 客户端设置 → 自定义主页面 → 导入**，选 `custom-main-demo.zip`，
再打开「启用自定义主页面」开关 → 回到主窗口主页即可看到。

## 组件入口

`src/entry.ts` 把 `App` 注册给 mml-vue：

```ts
(window as ...).__mmlHomePages.push(() => App);
```

- mml-vue 用 `custom_home_status` 取 `scriptUrl` / `styleUrl`，在挂载前加载；
- 组件直接渲染在主窗口主页内容区，`window.mml` 由宿主提供；
- `custom.css` 由 PostCSS 前缀限定在 `.mml-home` 内，不会改到设置 / 下载等窗口；
- 自定义主页包仍然支持 `index.html` + iframe，本示例不用那条回退路径。

## 页面能力：`window.mml`

组件运行在启动器窗口里，宿主会提供：

```js
window.mml = {
  invoke(cmd, args) -> Promise<any>,  // 调启动器命令
  on(event, cb) -> () => void,        // 订阅事件，返回取消订阅函数
  onTheme(cb) -> () => void,          // 订阅主题变化
  theme: "Dark" | "Light",            // 当前主题
  ready: Promise,                     // 宿主握手
};
```

- 底层 `invoke` 收原始命令名 + camelCase 参数；本工程再套一层 `mml-ipc` 的
  `createCommands`（`src/bridge.ts`），命令名与参数类型在编译期检查。
- 事件订阅同理：`createEvents` 由 `mml-ipc` 生成，`src/bridge.ts` 接到 `window.mml.on`。
- 本工程实际用到：

  ```ts
  const list = await commands.main.getInstances();
  await commands.main.launchGame(uuid, null, null, null);
  onLaunchState((e) => { /* 启动阶段与进度 */ });
  ```

## 改哪里

服务器内容集中在 `src/App.vue` 顶部的两个常量里：

| 想改什么 | 改哪 |
| --- | --- |
| 服务器名 / 标语 / 滚动公告 | `SERVER.name` / `slogan` / `ticker` |
| 进服方式（地址、群号、版本） | `SERVER.join` |
| 进服必读、开服时间、赞助名单、页脚联系人 | `SERVER.rules` / `schedule` / `sponsors` / `contact` |
| 活动日历 | `EVENTS` |
| 配色（暗色 / 亮色两套） | `src/style.css` 的 `:root` 与 `[data-mml-theme="Light"]` |
| 页面结构 | `src/App.vue` 的 `<template>` |

## 目录

```
src/
├── App.vue         主页内容（服务器信息 + 启动交互）
├── bridge.ts       window.mml → mml-ipc 的命令 / 事件封装
├── entry.ts        注册 __mmlHomePages 回调
├── style.css       主页样式（构建时被限定在 .mml-home 内）
├── theme.css       Tailwind 入口（@import mml-vue/tailwind.css）
├── theme.json      包清单（type 为 home），打包时复制到包根
└── vite-env.d.ts   Vite 类型
scripts/pack.mjs    把 dist-theme 与 src/theme.json 打成 zip
scripts/deps.mjs    安装前铺好 mml-ipc（见下）
vite.theme.config.ts 组件入口构建配置
```

`dist-theme/` 与 `dist/` 都是构建产物，已忽略、不进版本库：前者是 Vite 的输出
（`custom.js` + 一个 CSS），后者是打包时组装包根的暂存目录，打完就删。

依赖只有 `mml-ipc` 与 `vue`；不依赖 `mml-vue`，组件由宿主加载。
