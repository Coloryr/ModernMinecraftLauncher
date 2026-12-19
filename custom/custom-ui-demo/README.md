# custom-ui-demo：整页主题（Vue 组件）

这个示例用组件替换主窗口，但不重画整个界面：main 返回 ReplaceWindow，它渲染宿主里的内置 MainWindow，再在右下角添加主题按钮和面板。启动按钮、数据和标题栏拖动仍由内置实现负责。

## 构建与导入

```bash
npm install
npm run build     # vue-tsc + vite lib 构建 + 打包
```

在「设置 → 界面 → 主题包 → 导入主题包」选择 custom-ui-demo.zip，再启用主题包。

包内容：

```text
custom-ui-demo.zip
├─ theme.json      type 为 page
├─ custom.js       窗口组件回调，Vue 来自全局 __mmlVue
└─ custom.css      ReplaceWindow 的样式
```

源码只有几个关键文件：src/ReplaceWindow.vue 渲染 __mmlWindows.main 并追加自己的面板；src/replace.ts 注册窗口回调，main 返回 ReplaceWindow，其它窗口返回 null；src/theme.json 是手写清单，打包时复制到包根。没有 App.vue、main.ts、bridge.ts 或 iframe。

## 工作方式

- 回调在 createApp().mount() 之前加载并注册，窗口第一帧就是替换后的组件。
- ReplaceWindow 使用 window.__mmlWindows.main 的内置主窗口，不重新打包 MainWindow，custom.js 约 26 KB。
- 主题按钮通过 getCommands() 调用 window_get_gui_config / window_save_gui_config 切换主题。
- 只替换 main；设置、下载、资源管理等其它窗口仍显示内置页面。

## 样式与依赖

src/theme.css 引入 @import "mml-vue/tailwind.css"。它不含 preflight，token 映射到启动器主题变量，如 bg-card、text-dim、border-border、rounded-panel、text-meta；构建时 Tailwind 只打入用到的类，custom.css 约 6 KB。

mml-vue 与 mml-ipc 没有发布到 npm。package.json 使用 file:.mml-deps/<名字>，scripts/deps.mjs 在 npm 安装前链接到 ../../mml-vue、../../mml-ipc，或浅克隆到 .mml-deps/repo。.mml-deps/ 是生成物，手动重建运行 npm run deps；克隆地址可用 MML_REPO_URL 修改。

custom.js 由 vite.theme.config.ts 打成 IIFE；scripts/pack.mjs 把 dist-theme/ 中的 custom.js 和 CSS 复制到包根，并把 src/theme.json 复制成包根清单。dist-theme/ 与 dist/ 都是构建产物，不提交。

## 注意

包根没有 index.html 也可以导入：存在 custom.js 就会走窗口组件回调，customPageOn 开启后主窗口使用 ReplaceWindow。关闭主题包可恢复内置界面。改完重新构建并导入。需要可视化编辑时使用 [M²L Theme Studio](../../mml-theme-studio/README.md)。
