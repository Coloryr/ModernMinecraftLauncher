# mml-vue

M²L 的前端界面，使用 Vue 3、Vite 和 TypeScript。构建产物由 [mml-gui](../mml-gui/README.md)（Tauri 2 桌面壳）加载，开发时连接本项目的 Vite 开发服务器。

## 运行

在 mml-vue 目录执行：

```bash
npm install
npm run dev      # http://localhost:1420
```

| 命令 | 作用 |
| --- | --- |
| npm run dev | 启动开发服务器，端口被占用会直接失败 |
| npm run build | vue-tsc --noEmit && vite build，产物在 dist/ |
| npm run lint | ESLint，要求 0 error |
| npm test | node --test 单元测试 |
| npm run gen:i18n | 由仓库根 mml-lang 的 JSON 重新生成全部语言代码 |
| npm run check:i18n | 只校验语言代码生成物是否与 mml-lang JSON 同步 |
| npm run shots | 用公开列表快照把各窗口渲染为 PNG，见 [截图工具](scripts/screenshot/README.md) |
| npm run shots:sync -- --allow-network | 明确允许联网后重新抓取 Modrinth、Minecraft 官网、Adoptium 的真实列表与图片到已忽略的 target/temp/screenshot-real/（不写进仓库） |

只预览单个窗口时打开 http://localhost:1420/?window=<kind>，<kind> 取 src/windows/registry.ts 的 WindowKind。纯浏览器没有 IPC 数据，界面显示为空状态；要使用真实后端，请从 mml-gui 启动。

## 目录

| 路径 | 说明 |
| --- | --- |
| src/main.ts、src/App.vue | 入口与根组件，按窗口标识挂载 |
| src/windows/registry.ts | 窗口注册表；窗口宽高的唯一来源是后端 |
| src/windows/windowManager.ts | 开窗、关窗、聚焦、?window= 解析、多窗口与单窗口模式 |
| src/windows/<kind>/ | 各窗口页面；复杂窗口再分 parts、composables、views、modes |
| src/components/ | 跨窗口组件；components/ui 是基础控件 |
| src/lib/ | 命令包装 api.ts、bindings.ts、i18n、theme、storage、toast 等 |
| src/composables/ | 拖拽、多选、文件拖放、事件退订等通用逻辑 |
| src/styles/ | themes.css 主题变量、controls.css 控件外观、Tailwind 入口和样式 parts |
| src/generated/ | gen-ui 生成的控件与样式出口，通过 mml-vue/ui-kit 提供给主题 |
| scripts/ | gen-ui、图标和 Monaco 数据生成、截图和年度报告预览 |
| tests/ | node --test 用例：请求竞态、配置编辑器、文本差异、虚拟滚动等 |

## IPC 契约

跨 IPC 的类型、命令包装和事件名由 [ipc-gen](../ipc-gen/) 扫描 Rust 源码生成，放在本地 npm 包 [mml-ipc](../mml-ipc/README.md) 中。

src/lib/bindings.ts 和 src/lib/listens.ts 是兼容层：前者把 Tauri 的 invoke 接到 createCommands，后者导出事件名。缺命令或字段时先改 Rust 源码，再运行：

```bash
cd ../mml-gui && cargo check --manifest-path src-tauri/Cargo.toml
```

不要在前端补类型。mml-ipc 没有发布到 npm，vite.config.ts 和 tsconfig.json 都直接指向 ../mml-ipc/src/index.ts，不经过 node_modules 链接；仓库改名或移动后不需要 npm link。api.ts 只做手写包装，类型一律从 ./bindings 导入。命令名是 窗口名_方法名，事件名由 emit_xxx_yyy 去掉 emit_、下划线换为 -。

## 界面约定

- 窗口尺寸由后端 WINDOWS_INFO 提供，前端不维护。
- 主题和用户设置走 window_get_gui_config / window_save_gui_config，变更通过事件跨窗口同步。
- 自绘标题栏先以原生装饰创建并隐藏，前端把按钮矩形交给 tauri-plugin-decoration，再激活装饰。
- 自定义主页面通过 iframe 和 customHomeBridge.ts 的 postMessage 桥接。
- 全局样式放 src/styles/：主题变量、控件外观、毛玻璃和 Tailwind 工具类；窗口专属排版留在窗口 CSS。Tailwind 只负责工具类，颜色指向主题变量，入口不带 preflight。
- 修改 src/components/ui 里的控件后运行 npm run gen，同步 src/generated/ 和 mml-vue/ui-kit。
- 界面规范（字号、颜色、间距、圆角、弹窗等）见 [AGENTS.md](../AGENTS.md) 第 16 节。

## 国际化

文案的唯一来源是仓库根 `mml-lang/{zh_cn,en_us}.json`（结构与模板语法见 [mml-lang/README.md](../mml-lang/README.md)）。`src/lib/i18n/locales/{zh-CN,en-US}.ts` 由 `../mml-lang/gen.mjs` 生成，勿手改；改完 JSON 运行 `npm run gen:i18n`，`npm run check:i18n` 只比对生成物是否最新。同一个生成器还产出 `mml-names` 的 Rust 语言实现与 GUI 的 `log_text_generated.rs`。
