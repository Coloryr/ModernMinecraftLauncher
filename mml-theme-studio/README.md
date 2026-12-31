# M²L Theme Studio

M²L 的主题与自定义界面开发工具，使用 Tauri 2、Vue 3 和 Monaco。左侧编辑源码，右侧实时预览，按 F12 可以在预览中点选元素查看样式。工作区包含项目文件、编辑器、预览、元素检查和输出面板；预览支持缩放、八个手柄和窗口大小输入，覆盖启动器全部 22 个窗口。

## 运行

需要 Rust（Windows 使用 MSVC）、Node.js 24+、npm、Git 和系统 WebView2。

```powershell
cd mml-theme-studio
npm install
npm start
```

npm start 等同于 tauri dev：还原 vendor 插件与 SDL 源码，启动 1421 端口的 Vite 并编译桌面壳。npm run dev 只启动前端，适合调试工具自身界面，没有 Tauri IPC。工具不依赖正在运行的启动器。

## 使用流程

1. **新建或打开项目**：没有打开项目时会列出最近项目。点「新建项目」，选择 demo 类型、父目录和项目名；默认下载官方 demo 及同一提交的 mml-ipc、mml-vue，也可以选择本地启动器源码仓库。工具会复制源码、安装依赖并打开预览。
2. **修改代码**：左侧文件树选择文件，Monaco 提供 CSS、HTML、JS、TS 补全，包括主题变量和控件类名。Ctrl+S 保存后自动重建预览；外部编辑器修改同一文件后会阻止覆盖，可以点刷新按钮重读。外部编辑器按钮可用 VS Code 或 Cursor 打开项目，两者都没装时打开目录。
3. **查看预览**：可切换启动器 22 个窗口和窗口大小，点「适应预览区」让预览铺满。顶部「界面配色」只切换工具自身的亮 / 暗色和 Monaco、标题栏，预览配色在右侧单独切换。
4. **插入控件或变量**：「CSS 控件 / CSS 变量」读取当前项目 SDK 的 mml-vue/ui-kit/controls，点击后把选择器骨架或变量定义追加到 custom.css，并自动引入入口。两个 HTML 模板直接改 src/style.css。
5. **检查元素**：按 F12 或 Ctrl+Shift+I 进入检查模式，点预览中的元素后，下方显示元素树、命中的 CSS 规则、行内样式和计算值；行内样式修改只作用于预览。再按 F12 退出；编辑器里的 F12 留给 Monaco。
6. **构建 ZIP**：点「构建 ZIP」生成主题包并查看输出路径，导入启动器验证实际效果。
   自定义主页面（`home` / `home-html`）模板在 `src/theme.json` 里写了 `update.url` 时，还会在 ZIP 旁生成同名 `.json` 更新清单：`version` 取 `theme.json`，`url` 取 `update.url`，`sha1` / `size` 按新 ZIP 现算；`update.notes` 可写字符串或字符串数组，会原样写进清单。把清单的地址填到启动器「自定义主页面 → 更新清单地址」即可自动更新；没写 `update.url` 不生成。

预览使用内存里的 window.mml 假实现：账户与实例是假数据，不会写磁盘、登录服务器或启动游戏。顶部「标题栏」只对自定义主页面预览精简按钮；主题包和自定义 CSS 不精简。left activity bar 可以切换文件、编辑器、预览、检查和输出，编辑器 / 预览分隔条可拖动，底部输出可折叠为 30px。

## Demo 对照

| Demo | 编辑入口 | ZIP 入口 |
| --- | --- | --- |
| 自定义主页面 | src/App.vue、src/entry.ts | custom.js、custom.css |
| 自定义主页面（HTML） | src/index.html、src/style.css、src/app.js | index.html |
| 整页主题 | src/ReplaceWindow.vue、src/replace.ts | custom.js、custom.css |
| 整页 HTML | src/index.html、src/style.css、src/app.js | index.html |
| 自定义 CSS | src/custom.css、src/replace.ts | custom.css、custom.js |

三个组件类 demo 使用项目快照里的 mml-vue 宿主预览，加载方式与启动器一致。两个 HTML demo 用内置浏览器预览，src/tailwind.css 是预编译产物，改了 Tailwind 类名要按各自 README 的命令重新生成。预览没有后端，登录、启动游戏和文件操作仍需在启动器中验证。

关闭工具时会结束安装、构建和预览子进程；有未保存内容或任务运行时会先确认。

## 结构与数据

```text
src/            Vue 编辑器（Monaco、文件树、预览、输出）
src-tauri/      Rust 壳：项目、文件、子进程、预览服务、命令
preview/        系统 Node 执行的预览脚本
lib/messages.mjs 中英文界面文案
```

- 工具配置：Windows 为 %APPDATA%\com.coloryr.mml-theme-studio\studio.json，键用大驼峰，无 BOM；菜单里可切换语言与界面配色。
- 源码运行时的下载和构建缓存：target/temp/theme-studio。
- 分发版缓存在工具数据目录的 target/temp，SDK 缓存和预览临时文件不进主题 ZIP。

## 构建与验证

```powershell
npm run pack                         # 等同 npm run tauri build，安装包输出到仓库 target/release/bundle
npm run lint
npm test
npm run test:rust
npm run build
npm run tauri build -- --debug --no-bundle
```

npm test 覆盖预览脚本和静态资源边界；Rust 单测覆盖项目创建、文件读写和构建产物识别。界面、预览画布和元素检查需要启动后手动验证：新建 CSS demo、修改样式保存后不刷新整页、切换窗口与配色、缩放预览和拖动滚动、F12 检查元素、构建 ZIP 并导入启动器。关闭有未保存内容的窗口时会先弹出确认框。

## English

M²L Theme Studio is a Tauri 2 / Vue 3 / Monaco desktop editor for M²L homepages, CSS packs and full-page themes. Install Rust, Node.js 24+, npm and Git, then run npm install and npm start in this directory. The dev server listens on 127.0.0.1:1421.

Create a project from one of five official demos; recent projects are listed as cards. Edit files with completion for CSS, HTML, JS, TS, theme variables and control classes. Ctrl+S saves and rebuilds the preview. The right side is a scrollable design canvas with eight resize handles and size input, covering all 22 launcher windows. The left activity bar toggles the file tree, editor, preview, inspector and output; split bars are draggable and the output collapses to a 30px bar. F12 / Ctrl+Shift+I toggles the inspector to highlight elements, browse the DOM tree and inspect styles and CSS variables. Preview data is in memory: accounts and instances are fake, and nothing is written to disk or launched. The HTML demos use precompiled src/tailwind.css; regenerate it as described in each demo README after adding utility classes. npm run pack builds desktop installers; building user projects still needs system Node.js 24+, npm and Git.
