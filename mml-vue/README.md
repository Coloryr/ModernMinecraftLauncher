# mml-vue

M²L 启动器的前端界面（Vue 3 + Vite + TypeScript）。构建产物由 `mml-gui`（Tauri 壳）作为
`frontendDist` 载入，开发时经 `devUrl` 连本项目的 Vite 服务器。

## 运行

```bash
npm install
npm run dev      # http://localhost:1420（与 mml-gui 的 devUrl 一致，端口被占用会直接失败）
npm run build    # vue-tsc --noEmit && vite build → dist/
npm run lint     # ESLint（0 error 是硬要求）
npm test         # 单元测试（node --test，纯 Node，不需要浏览器）
npm run shots    # 用假数据把所有窗口渲染成 PNG，见 scripts/screenshot/
```

可以脱离 Tauri 在浏览器里预览单个窗口，用 `?window=<kind>` 指定：

```
http://localhost:1420/?window=settings
```

`<kind>` 取 `src/windows/registry.ts` 里的 `WindowKind`。此时没有 IPC 数据，界面按空状态渲染。

需要带假数据的整页截图时用 `npm run shots`：脚本会起 Vite 与 Edge headless，按
`scripts/screenshot/scenarios.mjs` 逐页截图到 `target/screens/`。加页面 / 加状态、
假数据与已知限制见 [scripts/screenshot/README.md](scripts/screenshot/README.md)。

## 目录结构

| 路径 | 说明 |
| --- | --- |
| `src/main.ts`、`src/App.vue` | 入口与根组件；按当前窗口标识挂载对应窗口 |
| `src/windows/registry.ts` | 窗口注册表（kind / 标题）。宽高的唯一来源是后端，前端不维护 |
| `src/windows/windowManager.ts` | 开窗 / 关窗 / 聚焦、`?window=` 解析、多窗口与单窗口两种模式 |
| `src/windows/<kind>/` | 各窗口页面；复杂窗口再分 `parts/`、`composables/`、`views/`、`modes/` |
| `src/components/` | 跨窗口通用组件；`src/components/ui/` 是基础控件（按钮 / 开关 / 弹窗 / 骨架屏等） |
| `src/lib/` | 命令包装（`api.ts`）、`bindings.ts`、`i18n/`、`theme.ts`、`storage.ts`、`toast.ts`、`customHomeBridge.ts` 等 |
| `src/composables/` | 通用组合式函数（拖拽、多选、文件拖放、事件退订、行 key 等） |
| `src/styles/` | 全局样式：`themes.css`（主题变量）、`controls.css`（控件外观）、Tailwind 入口与 token 映射、各域 `parts/` |
| `src/generated/` | `gen-ui` 生成的控件清单与样式出口，经 `mml-vue/ui-kit*` 暴露给自定义主题 |
| `scripts/` | `gen-ui.ts`（生成 `src/generated/`）、`gen-icons.ts`、`gen-monaco-nls.ts`、`screenshot/`（整页截图） |
| `tests/` | `node --test` 用例：请求竞态、配置编辑器、文本差异、虚拟滚动等 |

## IPC 契约：来自 mml-ipc

跨 IPC 的类型、命令包装与事件名由 `ipc-gen` 扫描 Rust 源码生成，放在独立的 npm 包
[`mml-ipc`](../mml-ipc)。`src/lib/bindings.ts` 与 `src/lib/listens.ts` 只是兼容层：
前者把 Tauri 的 `invoke` 绑到 `createCommands`，后者再导出事件名，既有导入路径不变。
前端缺命令或字段时，先在 Rust 侧补 `#[gui_macros::command]` 或改 DTO，再重新生成：

```bash
cd ../mml-gui && cargo check --manifest-path src-tauri/Cargo.toml
```

- `mml-ipc` 是仓库内的本地包，没有发到 npm。`vite.config.ts` 的 `resolve.alias` 与
  `tsconfig.json` 的 `paths` 都直接指向 `../mml-ipc/src/index.ts`，**不经过 `node_modules` 链接**：
  链接里存的是绝对路径，仓库目录改名或挪位置后就会悬空，界面整个解析失败。
  因此不需要为它跑 `npm link`，移动仓库后也不用重装依赖。
- `src/lib/api.ts` 是**手写**的便捷包装层，其中的类型一律 `import` 自 `./bindings`；
  不要在这里另写一套类型（下次生成会被覆盖，也与 Rust 侧脱节）。
- 命令名 = 函数名 = `窗口名_方法名`（如 `main_get_instances`）；事件名由 `emit_xxx_yyy`
  去掉 `emit_` 前缀、下划线换成 `-` 推导。完整约定见仓库根 [`ipc-gen/`](../ipc-gen/) 的扫描实现。

## 界面约定

- 窗口宽高不在前端维护，唯一来源是后端 `WINDOWS_INFO`（经 `window_get_window_sizes` 下发）。
- 主题、皮肤与头像显示等 GUI 配置走 `window_get_gui_config` / `window_save_gui_config`，
  变更通过事件跨窗口同步。
- 标题栏自绘：窗口先以原生装饰创建并隐藏，前端量出按钮矩形交给 `tauri-plugin-decoration`
  激活，以保留 Win11 贴靠布局（见 `src/lib/decoration.ts`）。
- 自定义主页面走 iframe + `src/lib/customHomeBridge.ts` 的 `postMessage` 桥接，
  事件有白名单限制。
- 样式：全局在 `src/styles/`（主题变量 / 控件外观 / 毛玻璃表），窗口自己的排版留在窗口 css。
  Tailwind 只出工具类：启动器自己用 `src/styles/tailwind.css`，给自定义主题的入口是
  `src/styles/tailwind-theme.css`（不带 `@source`，扫描范围交给主题工程），两者都引
  `src/styles/tailwind-tokens.css` 的 token 映射，颜色一律指回主题变量。`package.json` 的
  `./tailwind.css` 出口指向 `tailwind-theme.css`，所以主题工程里 `@import "mml-vue/tailwind.css"`
  拿到的是不带 `@source` 的那份。
- 改控件后重跑 `node scripts/gen-ui.ts`（`npm run gen`），`src/generated/` 与 `mml-vue/ui-kit*` 一起更新。
