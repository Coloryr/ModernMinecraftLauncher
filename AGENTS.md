# M²L 项目约定

> 仅面向 AI Agent：以下是条目式硬规则，照做即可；背景、历史与踩坑经过不写。

## 1. 屏幕与桌面操作（硬性）

- 禁止截图 / 录屏 / 抓取窗口图像，除非用户在当轮明确允许。
- 禁止操作用户桌面：不移动 / 点击鼠标、不发送键盘输入、不切换前台、不枚举或操纵窗口、不抓窗口矩形。
- 确认界面效果：说明改了哪些文件、期望表现，由用户自己启动查看；或给出用户可打开的入口（命令 / URL / 按钮位置）。

## 2. 临时验证代码

- 临时验证代码（假数据、自动开窗、调试输出）在代码里标 `TEMP`，验证完立即还原，不留工作区。

## 3. 构建与运行

- 只做与改动直接相关的最小验证：`cargo check -p <crate>`，必要时一次 `cargo check -p mml-gui`；不跑 `cargo check --workspace --all-targets`；同一结论不重复跑（改代码后重验除外）。
- **禁止全量测试**：只测改动落到的 crate——`cargo test -p <crate> --lib` 或 `--test <name>`，能过滤到单个用例就加用例名；禁止 `cargo test --workspace` / `--all` / `--all-targets`，不把没改到的 crate 顺带跑一遍。前端只跑改到的包 / 检查（如 `mml-vue` 的 `npm run lint`）。不相关的失败交给 CI。
- 整仓检查：先跑 `build/vendor/tauri-plugin-decoration/prepare.*` 与 `build/vendor/sdl3-src/prepare.mjs` 还原两份 vendor 源码，再 `cargo check --workspace`。
- 桌面壳：`cd mml-gui && .\tauri.ps1 dev`（Linux / macOS `bash tauri.sh dev`）；它会起 1420 的 vite，端口必须空闲。
- 只跑前端：`build/dev-frontend.ps1`（bash 版 `build/dev-frontend.sh`），只在后端 `cargo run` 调试时配合；`tauri dev` 自带 vite，不要同时起。浏览器直连只有空数据。
- 出包：
  - 正式：`build/build-release.ps1`（bash 版 `.sh`）= `cd mml-gui && cargo tauri build`；Windows 默认 x64 + arm64，要单架构加 `-Arch x64`。`release` 是 fat LTO + `codegen-units = 1`，末段单线程是正常的。
  - 预发布：`build/build-prerelease.ps1`（bash 版 `.sh`）= `cd mml-gui/src-tauri && cargo build --profile prerelease --features custom-protocol,prerelease`，只出 exe。
  - 带预发布标记的安装包：`MML_FEATURES=custom-protocol,prerelease` 传给 `build-release`（PowerShell 先设 `$env:MML_FEATURES`）；漏 feature 出的包与正式版一样。
  - 通道口径：debug 构建「测试版」，带 `prerelease` feature「预发布版」，正式版不提示（见 `src-tauri/src/build_info.rs`）。
  - `--features custom-protocol` 不能漏，漏了会去连 `localhost:1420`。
  - 安装包版本取 `docs/version` 去掉 `-pre` 的纯数字（WiX 只收数字）。
- Rust workspace 在仓库根，target 在根目录 `target\`。

- 只针对单个源文件的单元测试直接写在该文件末尾的 `#[cfg(test)] mod tests` 内，不再用 `#[path = ...]` 拆到 `tests/unit`；共享测试辅助、跨文件或集成测试才留在 `tests/`。

## 4. IPC 约定

- 命令名 = 函数名 = `窗口名_方法名`（`main_get_instances`、`add_list_dir`）。
- 命令与 DTO 的唯一来源是 Rust 源码：缺命令 / 字段先改 Rust，再跑生成；不在 `bindings.ts` 或前端另写类型。`src/lib/api.ts` 只做包装，类型 `import` 自 `./bindings`。
- 事件名 = `emit_xxx_yyy` 去掉 `emit_`、`_` 换 `-`（`emit_account_change` → `account-change`）。
- 生成物在 `mml-ipc/src/`（勿手改）：`types/` 按来源 .rs 一个 .ts（`index.ts` 是 barrel）、`bindings.ts`（`createCommands(invoke)`）、`listens.ts`（事件常量、`EventPayloads`、`createEvents(on)`）。命令签名、DTO、`rename_all`、事件 payload 都从 Rust 源码解析。
- `window.mml` 契约是手写的 `mml-ipc/src/home.ts`，不参与扫描。
- `mml-vue/src/lib/bindings.ts` / `listens.ts` 只是兼容层；`custom-main-demo` 直接用 `mml-ipc`。
- 新增命令加 `#[gui_macros::command]`，新增事件加 `#[gui_macros::emit]`；单独重新生成跑 `cargo check -p mml-gui`。
- `mml-ipc` 在 mml-vue 里按路径解析（vite alias 与 tsconfig `paths` 指向 `../mml-ipc/src/index.ts`），不建 `node_modules` 链接；目录改名后报 resolve 错，不要用 `npm link` 恢复。
- 生成器在 `ipc-gen/`（`gui-ipc-gen`），宏在 `ipc-gen/macros/`（`gui-macros`）；改生成规则跑 `cd ipc-gen && cargo test`。
- 命令按来源模块分组：组键 = 模块最后一段，组内剥命令名公共前段；同名命令不能定义两次；组内按最终方法名排序，所以搬文件不改变生成结果（判据：拆完 `bindings.ts` 逐字节不变）。
- 命令下沉到子模块：加 `#[gui_macros::ipc_group("原组名")]`（写原始模块名，不是驼峰），子模块写 `pub(crate) mod`。值写错会分成两组，前端 TS1117。判据：`npm run build` 过，同一组只有一个对象。
- 扫描是裸文本：注释里不要写出 `#[gui_macros::command]` / `#[gui_macros::emit]` 字面量。
- 命令可见性不能降：写 `pub(super)` 后 `generate_handler!` 引用不到（E0603）。
- 集成测试按原路径引用命令：命令拆进子模块后要在 `mod.rs` 再导出，否则 `cargo check --all-targets` 才报错。
- DTO 换文件会改生成物顺序；判"没改契约"比类型块集合，不看 diff 行数。
- 磁盘 JSON 键用大驼峰；跨 IPC 经 `src-tauri/src/dtos/` 转 camelCase。
- 显示实例列表的窗口都挂 `useInstanceChange(...)`（`src/composables/useInstanceChange.ts`）：事件来了重拉，选中项失效就清空 / 回退。实例名下的四类窗口由 `close_instance_windows` 关掉。
- 删除实例先在 `windows/main/deleting.rs` 标记、广播、关窗，再删文件；列表命令按标记过滤；删失败撤销标记再广播。标记守卫只能在释放锁之后构造（`Drop` 会拿同一把锁）。
- 实例被占用禁止删除 / 改名：判据集中在 `windows/main/instance/group.rs` 的 `busy_of`，`ensure_idle` 与列表 DTO 的 `busy` 都用它；整份读实例目录的命令开头挂 `instance_task::begin(&uuid)?`。

## 5. 目录分工

| 目录 | 职责 |
| --- | --- |
| `mml-core/` | 启动器内核（多 crate，隶属根目录 workspace） |
| `mml-gui/` | Tauri 桌面壳：只放 GUI 相关代码（窗口、界面状态、IPC 适配、系统集成）；下载、协议、存储、算法等非界面业务逻辑放 `mml-core` 对应 crate；`src-tauri/src/windows/<窗口>.rs` 只保留该窗口的 GUI 规格 / 模型 / IPC |
| `mml-vue/` | 前端（Vue3 + Vite）；窗口在 `src/windows/<kind>/`，通用组件在 `src/components/` |
| `mml-lang/` | 全项目文案唯一来源：`zh_cn.json` / `en_us.json` 各放一种语言，`gen.mjs` 生成前端、内核与 GUI 的语言代码 |
| `ipc-gen/` | IPC 代码生成器（`gui-ipc-gen`）+ 过程宏（`ipc-gen/macros`，`gui-macros`） |
| `mml-ipc/` | npm 契约包：类型、命令包装、事件订阅、`window.mml` 契约与自定义界面注册表 |

- 不保留只剩 `mod` 声明的模块入口（`mod.rs` 或同名 `.rs`）：把声明内联合并到父模块，或把内容并进相邻实现文件里；不要只改文件名了事。

## 6. 临时文件与缓存目录

### 6.1 临时文件

- 中间产物与测试临时目录统一放根目录 `target/temp`，不放系统 `%TEMP%`，不进版本控制。
- 测试临时目录走 `mml_testutil::temp_dir()` / `temp_path(..)`（dev-dependency），不自己拼仓库根；生产代码仍用系统临时目录。
- 每个用例各用各的子目录（名字带用例特征 + Uuid / 进程 id）。
- 内核单例（`mml_base` / `mml_names` / `mml_log` / `mml_config`）每进程只 boot 一次，同 crate 共用 boot（见 `mml-game/src/test_support.rs`）；`mml_log::STREAM` 第二次 start 会 panic。

### 6.2 缓存目录

- 跨进程复用的运行缓存放 `mml-core/mml-tex-draw/tests/out/run`；出图 / 重生成参考图的工具放 `examples/`，不要写成 `#[ignore]` 测试。
- 一轮用完即弃的放 `target/temp`。

### 6.3 TASK.md

- `TASK.md` 是临时清单，不是文档：开工可读一次，做完删掉；不要主动改，除非用户明确要求。
- 长期约定写 `AGENTS.md`。

## 7. 写应用会读取的文件（重要）

- 应用读取的 JSON（`gui_config.json`、`window_save.json` 等）必须无 BOM；`serde_json` 遇 BOM 会解析失败，表现为配置静默重置。
- PowerShell 5.1 的 `Set-Content -Encoding UTF8` / `Out-File -Encoding UTF8` 会写 BOM；写这类文件用：

  ```powershell
  $utf8 = [System.Text.UTF8Encoding]::new($false)
  [System.IO.File]::WriteAllText($path, $json, $utf8)
  ```

### 7.1 前端本地存储（localStorage）只放临时数据

- `mml-vue/src/lib/storage.ts` 只放浏览上下文、一次性开关、丢了无所谓的缓存。
- 用户数据与配置由 Rust 落本地文件；样板 `mml-gui/src-tauri/src/collect_utils.rs`（内存 RwLock + init/load/set + 异步落盘，前端一对命令整份读写）。
- 新加这类数据：文件名进 `mml-names` 的 `names.rs`（并在测试列表登记），落盘任务 uuid 进 `uuids.rs`；模块放 `src-tauri/src/`，不要塞 `dtos/`。

## 8. 网页获取

- 获取网页内容用 `python`（urllib / requests）或 `curl`，不用其他抓取工具（含内置 WebFetch）。

## 10. 子代理使用

- 查找代码等探索类工作可以用子代理。
- 写方案 / 计划自己来，不派 Plan 代理。

## 12. 前后端分工（默认只做前端，必要就一起改完）

- 默认只改前端 `mml-vue/`；功能需要后端能力（重启进程、读写磁盘 / 注册表、拉起外部程序、拿本机信息）就把 `#[gui_macros::command]` 与函数体一起实现，改完跑 `cargo check -p mml-gui` 重新生成 `bindings.ts`。
- 不留 `todo!()` / 空实现。
- 只有用户明确说"只加接口"才只写骨架（命令 + DTO + 注册，函数体留空）。
- 用户改 Rust DTO 后：读源码、跑生成、在前端接上新结构。
- 命令与 DTO 的唯一来源仍是 Rust 源码。

### 12.1 前端只留这份界面要用的数据

- 前端只存这一屏当下渲染要用的：列表副本、选中项、展开 / 折叠、输入框草稿。
- 跨界面复用或要重算的数据放后端窗口 model（`windows/lifecycle.rs` 的 `WINDOW_MODELS`，代码在各窗口 `model.rs`）；命令按这一屏需要什么返回什么，不推整份数据让前端筛。
- 模组关系由后端算：查看依赖用 `resource_*` 返回的节点 / 边，前端不建图、不缓存关系表。
- 窗口 model 跟窗口生命周期走：开窗首次用到时建立，关窗前取消里面的任务。

### 12.2 自定义界面（三种换皮，互相独立）

| 种 | 作用 | 产物 | 开关 | 设置位置 |
| --- | --- | --- | --- | --- |
| 1 自定义主页面 | 主窗口主页内容区 | `home`（`index.html` 或 `custom.js`） | `client.custom_home` | 客户端设置 |
| 2 自定义 CSS | 内置界面换皮，可装多份 | `custom_ui/css/<id>.zip`，包根 `custom.css`，可选 `custom.js` | `client.custom_css_on` 加每条 `enabled` | 界面 |
| 3 完全自定义界面 | 整个主窗口 / 按 kind 换窗口组件 | `custom_ui/pages/<id>.zip`（`index.html` 或 `custom.js`） | `client.custom_page_on` + `custom_page_id` | 界面 |

- 三者互不联锁：装 1 不动 2 / 3，装 3 不动 2；3 开着时 1 的页面在后面属正常叠加；2 只作用于内置界面。
- 1 的包走 `mml-home`，2 / 3 的包走 `mml-ui`；整页包与 1 共用 `windows/web_assets.rs` 的整包句柄与越界检查，新协议直接复用。
- 2 的列表与两个开关存 `gui_config.client`；文件在 `custom_ui/`；CSS / HTML 不进配置。
- 3 可装多份，`custom_page_id` 选一份；旧版 `page.zip` 启动时迁移成列表条目。
- 三种都打包成 zip：1 / 3 包根认 `index.html` 或 `custom.js`（可带 `custom.css`），2 包根认 `custom.css`（可带 `custom.js`）；整包套一层目录也认。
- 导入先校验再替换：1 / 3 认 `index.html` 或 `custom.js`，2 认 `custom.css`；3 走 `.tmp` 再 rename；2 按 uuid 存 `css/<id>.zip`，先删文件再改配置。
- 包内资源同源伺服：CSS 包的 `/css/<id>/<路径>` 与整页包共用 `resolve_entry`。
- 2 的 `custom.js` 可选：`custom_ui_status` 给 `scriptUrl`；`lib/customUi.ts` 先挂 `<link>` 再插 classic script，脚本 `window.__mmlCustomCss.push(fn)` 注册；`main.ts` 在 `app.mount` 后调 `startCustomCss()`。入口不要用 import / export（IIFE）。
- 1 的 `custom.js` / `custom.css`：`custom_home_status` 给 `scriptUrl` / `styleUrl`；`lib/customHomeUi.ts` 只在主窗口挂载前加载并装 host 版 `window.mml`，脚本 `window.__mmlHomePages.push(...)`。
- 3 的 `custom.js` / `custom.css`：`custom_ui_status` 给 `pageScriptUrl` / `pageStyleUrl`；`lib/customUi.ts` 在挂载前 await 加载并装 `window.mml`，脚本 `window.__mmlWindowPages.push((kind) => Component | null)`；`App.vue` 先取替换组件再回落；关包 / 换包移除脚本与样式、清回调。
- 事件：开关 / 列表变更走 `window_save_gui_config` → `client-config-change`；文件导入 / 删除走 `custom-ui-change`。
- 启动顺序：`main.ts` 挂载前 `await initCustomUi()`。
- 安全：整页 iframe 保留 sandbox 且不给 `allow-same-origin`；`mml-ui` 只伺服 `custom_ui/`，CSS 路径 id 必须是 uuid。
- 锁定开关预留：加在 `ClientConfig`，拦 `window_save_gui_config` 与 `custom_ui_*`。
- 契约类型（`WindowPageRegistry` / `HomePageRegistry` / `CustomCssContext`）在 `mml-ipc/src/customUi.ts`。
- 控件唯一来源：`gen-ui.ts` 在 `mml-vue/src/generated` 生成 `ui-kit.ts` / `ui-kit.css` / `controls.ts` / `windows.ts` / `components.ts`，由 mml-vue 的 exports 暴露；改控件重跑 `node mml-vue/scripts/gen-ui.ts`。
- 示例用 `mml-vue/ui-kit` 与 kit 图标入口；CSS 示例源码不进包（`pack.ts` 先 build 再打包）。
- 恢复路径：删当前 `custom_ui/pages/<id>.zip` 或关 `customPageOn`。

### 12.3 实例选择器统一用 `components/InstanceSelect.vue`

- 从实例列表挑一个的界面一律用它，不写原生 `<select>`。
- 自带搜索、分组、↑↓ / Enter、虚拟滚动、Teleport 到 body；分组按 `main_get_groups` 顺序，空组不画，只有一组不画标题。
- 两档外观：`variant="card"`（主窗口列表模式）/ 默认 `field`。
- 实例项用 `lib/instancePicker.ts` 的 `InstanceOption`（`InstanceInfoDto` 直接传；无分组的列表传 `{ uuid, name, running }`）。不另写分组 / 匹配逻辑，默认分组用 `t("group.default")`。
- 额外项用 `emptyLabel`（如「全部实例」「不锁定」，值为空串），底部入口用 `addLabel` + `add` 事件。
- 选择器自己拉分组表；新增显示实例列表的窗口仍挂 `useInstanceChange`。

## 13. 复杂问题先写日志调试（硬性）

- 原因不明显的问题（并发 / 时序 / 缓存 / 取消 / 跨窗口 / 只在用户环境复现）先加日志定位，再改代码；一次只改被日志指认的那一处。
- 临时诊断日志带 `[TEMP]` 前缀，问题解决立即删；正式运行日志不带。
- 用 `mml_log::info(...)`（参数是 `String`），前端用 `console`，不用 `println!`。
- 日志要能独立回答一个是非问题（走到了没 / 值是多少 / 耗时多久）；并发要有世代号 / 任务 id。
- 让用户复现一次贴日志，并给判定表。

## 14. 注释约定

**总则：精炼。** 只写读代码看不出来的意图、约束、口径、原因；不复述代码，长说明放文件头 `//!`。一律中文。不堆括号（一行至多一处，只放短的补充）；单位写成「，单位 X」；控件文案只写它自己。

### 14.1 函数（Rust）

- `///` 写功能一句；有参数逐条 ``- `参数名`: 说明``；有返回值写 `# 返回值`。私有小函数只留功能一行。
- 函数内部只在逻辑不自明处加一行注释。

### 14.2 结构体 / 枚举与字段

- 类型写用途与所在链路；每个字段 / 变体都要 `///`（口径、单位、范围、可否缺省）；状态机枚举列出取值。
- 复合元组只在函数体内当局部值；作为参数 / 返回值 / 集合元素 / 模块级数据时定义具名结构体。

### 14.3 四条硬约束（写错会出事）

- 注释里不写 `#[gui_macros::command]` / `#[gui_macros::emit]` 字面量（生成器裸文本扫描）。
- DTO 的 `///` 与 `#[serde(...)]` 之间不插普通 `//`。
- 临时痕迹标 `TEMP` / 带 `[TEMP]`，用完一次搜净。
- 注释里不写"彩蛋 / 愚人节"这类字样，只按行为描述。

### 14.4 前端（TS / Vue）

- JSDoc 同 14.1：功能一句、输入逐条、输出 `# 返回值`。
- 组件的 props / emits / 具名插槽逐条说明（含义、取值、可缺省）。
- 界面代码从简：只说"这块是干什么的、为什么这么排"，不逐行注释模板，不解释显而易见的 CSS；反直觉点才写。
- 复杂交互在文件顶部或区块开头说明。
- 临时 `console.log` 不留仓库。

## 15. 文案与日志的国际化（硬性）

- 会被人看到的字都要 i18n：前端界面文案、日志（`[TEMP]` 除外）。
- 所有语言文案的统一来源是仓库根 `mml-lang/{zh_cn,en_us}.json`（每种语言一个文件）；`node mml-lang/gen.mjs`（或 `cd mml-vue && npm run gen:i18n`）生成前端 `mml-vue/src/lib/i18n/locales/{zh-CN,en-US}.ts`、内核 `mml-core/mml-names/src/i18/{zh_cn,en_us}.rs`、GUI `mml-gui/src-tauri/src/log_text_generated.rs`。生成物勿手改；语法与分工见 `mml-lang/README.md`。
- 消费入口：前端 `t("winSettings.xxx")`；内核 `info_type` / `error_type` 等 `i18_items` 与 `I18Lang`；GUI `LogText::X{..}.text()`、`NotifyText::X.parts()`。
- 两种语言一起加；`zh_cn` / `en_us` 与 `LogText` 的 match 是穷尽的，别绕过。
- 新加变体，不往现成变体塞别的语义；带数据的用结构体字段传。
- 判据：会出现在界面或用户会贴进 issue 的字必须 i18n；只有 `[TEMP]` 与 debug 日志可写字面量。
- 机器标识（URL / 文件名 / SHA1 / JSON 字段名 / 协议名 / 异常原文）不翻译。
- 前端模板不写中文，tooltip / placeholder / aria-label 同样走 `t()`。

## 16. 前端样式统一（硬性）

一套外观只有一个来源：窗口样式只写"这一屏怎么排"，控件长什么样只在 `styles/`。

- **Esc 不关闭弹窗 / 浮层 / 窗口**：`BaseModal`、子窗口、菜单和下拉都不响应 `Esc`；关闭走标题栏按钮、弹窗按钮或点外部。不要在组件里监听 `Escape` 做关闭或收起（全局 `main.ts` 也会吞掉 Esc）。

### 16.1 四个来源，各管一摊

| 位置 | 管什么 |
| --- | --- |
| `styles/themes.css` | 颜色 / 阴影 / 遮罩 / 跨窗口固定尺寸（`--titlebar-h`、`--rail-w`） |
| `styles/controls.css` | 控件外观唯一来源：`--ctl-h` / `--ctl-radius` / `--ctl-font`，`.field-*` / `.ui-btn` / `.page-btn` / `.empty-tip` |
| `styles/` 其余 | 全局行为：重置、过渡、弹窗、标题栏、提示、滚动条、骨架 |
| `windows/<窗口>/<窗口>.css`、组件 `<style scoped>` | 这一屏的排版与独有装饰 |

- 新加全局样式写进对应文件并在 `styles/index.css` 注册。
- 跨窗口共用的尺寸必须提成 `themes.css` 变量。
- 判断：换个窗口还用得上 → `styles/`；只属于这一屏 → 窗口 css。

### 16.2 颜色只用变量

- 除 `themes.css` 外不写 `#rrggbb` / `rgb()` / `hsl()`，一律 `var(--xxx)`。
- 主题变量成对加（Dark / Light 各一块并写用途）。
- 半透明表面用 `color-mix(in srgb, var(--bg) 85%, transparent)` 或现成的 `--accent-soft` / `--overlay` / `--bg-modal`；不自己调 rgba。
- 状态色只有 `--green` / `--red` / `--yellow` 与 `--accent*`；新色先加进主题。

### 16.3 字号 / 圆角 / 间距只有这几档

字号：

| 档 | 值 | 用途 |
| --- | --- | --- |
| caption | 10.5px | 角标、徽章 |
| meta | 11.5px | 次要说明、表头、时间 |
| body | 12.5px，即 `--ctl-font` | 正文、控件、列表项 |
| title | 13px | 卡片名、小标题 |
| heading | 15px | 页面标题、`lg` 主操作按钮 |
| display | 18px | 只给空状态、首屏引导 |

圆角：

| 值 | 用途 |
| --- | --- |
| 8px，即 `--ctl-radius` | 控件：输入框、下拉、按钮 |
| 10px | 卡片、列表项 |
| 12px | 面板、弹窗、大容器 |
| 999px | 胶囊：标签、开关滑块 |
| 50% | 圆形：头像、状态点 |

间距：2px 网格，只用 2 / 4 / 6 / 8 / 10 / 12 / 14 / 16 / 20 / 24 / 32；密集处可用 `4px 8px` 组合，每个数仍取档位。

### 16.4 一个视觉角色只定义一次

- 同一外观出现第二处就抽出来：控件类进 `controls.css`，整块界面进 `styles/parts/<域>.css`。
- 进度条统一 `.progress-track` + `.progress-fill`，尺寸只允许 8px（卡片 / 弹窗）与 6px（表格行内）。
- 空状态统一 `.empty-tip`；货架页（添加资源 / 下载整合包）用 `.empty-tip.s-lg`，窗口里不再重写 padding / 字号。
- 右键菜单只有一套：`components/ui/RowMenu.vue` + `styles/parts/ctxmenu.css`；调用方只给 `RowMenuItem[]` 与动作分发。
- 左侧标签栏只有一套：`components/ui/TabRail.vue`；设置式排版用 `styles/parts/page.css` 的 `.page-scope`。
- 抽出来的类在定义处写一行用途与尺寸口径。

### 16.5 按钮与表单只用既有控件

- 按钮 / 开关 / 分段 / 步进器 / 弹窗 / 折叠 / 搜索框用 `BaseButton` / `BaseSwitch` / `SegmentedTabs` / `NumberStepper` / `BaseModal` / `CollapsePanel` / `SearchBox`；裸标签写 `.ui-btn` + `.v-*` + `.s-*`。
- 表单行用 `.field-label` / `.field-input` / `.field-select` / `.field-hint` / `.field-row-2` / `.path-row` / `.is-invalid`。
- 实例下拉一律 `InstanceSelect.vue`（§12.3）。
- 弹窗页脚：确认 / 继续 / 保存 / 应用用 `variant="primary"`；取消用默认（plain）；删除 / 覆盖用 `danger`；只有并列二选一（CurseForge / Modrinth、跳过 / 全部）才用 `accent`。
- 存量类名（`.mini-btn` / `.icon-btn` / `.refresh-btn`）不许新增，改到时换成上面的写法。
- 悬停反馈只有两种：`.ui-btn` 底色变化、存量类描边变强调色。

### 16.6 层级与动效

| 值 | 用途 |
| --- | --- |
| -1 | 背景图层 |
| 1–10 | 窗口内粘性元素：表头、工具条 |
| 20 / 40 | 窗口内浮层：下拉、右键菜单、浮动卡 |
| 100 | 弹窗内浮层 |
| 200 | 模态遮罩与弹窗本体 |
| 250 | 挂 body 的弹层（如日期选择器），要盖过模态里的控件 |
| 300 | 全局提示、tooltip |
| 999 以上 | 只给启动画面这类必须压住一切的，代码里写一行理由 |

- 过渡时长四档：`0.12s`（颜色 / 边框）、`0.15s`（背景 / 位移 / 缩放）、`0.18s`（浮层展开）、`0.3s`（宽高形变）。
- 缓动走 `var(--ease-out)`（进入 / 展开）与 `var(--ease-in-out)`（来回切换）。
- 关闭动画由 `base.css` 的 `html.no-anim *` 接管，组件里不写判断。

### 16.7 命名与作用域

- 类名小写 kebab-case，按角色命名；状态 `is-*`、修饰 `v-*`、尺寸 `s-*`。
- 组件样式默认 `<style scoped>`；穿透用 `:deep()` 并写一行理由。
- 组件样式跟组件走；窗口 css 只放多组件共用的排版。
- 内联 `:style` 只用于运行时算出来的值；静态外观进样式表。
- 内联不混用 `background` 简写与 `background-image` 长写，底色用 `background-color`。
- `!important` 只允许在 `styles/` 的全局覆盖里。

### 16.8 检查

- `cd mml-vue && npm run lint` 必须 0 error；`vue/no-mutating-props` 是已知共享设置对象模式，不新增。
- 样式靠 review：字号 / 圆角 / 间距 / 颜色是否都在档位，有没有抄第二套外观。

### 16.9 子窗口

- **定义**：窗口的"下一层"在同一窗口里**覆盖上去**，叫**子窗口** —— 标题栏换成子窗口的标题 + 返回键，内容区整块替换。
  既不是弹窗（`BaseModal`），也不是新开一个 Tauri 窗口；"从这一屏点进去看另一屏"（表格 / 详情 / 报告 / 依赖图）都用它。
- 返回键用 `WindowFrame` 的 `:title` 与 `:back`（`back` 文案即悬停提示与读屏名），页面里不自己画返回键；
  标题由窗口层按"子窗口是否打开"切换。
- 内容区整块替换：主内容 `v-if="!sub"`、子窗口 `v-if="sub"` 并列，不串 `v-else`。
- 是否在子窗口由窗口层持有；下层组件只 `emit` 打开事件。
- 画布 / 表格类开 `body-flush`（整页不滚，滚动交给内部容器）。
- 子窗口打开时隐藏主页面专属的元素：标题栏那几个按钮整槽 `<template v-if="!sub" #head-right>` 摘掉，
  实例标签、下载入口同样收起来。
- 页面级按钮（导出 / 保存 / 应用）放 `#head-right`，或子窗口页头那一行的右端（页头有选项卡时并排）；
  经 `defineExpose` 调子窗口方法。只有并列二选一才用 `accent`。
- 子窗口不用 `Esc` 关闭，与弹窗一样只能走标题栏返回键 / 关闭按钮；见 §16 顶部的 Esc 约定。
- 退出子窗口回到主页面时状态不丢：选中项、滚动位置、时间段都由窗口层持有，进子窗口只换渲染。
- 参考：`AddModpackWindow` 的整合包详情、`ResourceWindow` 的模组依赖图、`StatsWindow` 的年度游玩报告。

### 16.10 标题栏按钮

- `#head-right` 只放图标按钮：`BaseButton size="sm" variant="ghost" class="icon-btn-head"`，`GlyphIcon` 15px / `weight=1.8`，配 `v-tip` + `aria-label`。
- 例外：日志窗口的测试启动按钮用 `icon-btn-head launch-live` 定宽文本档。
- 尺寸 / 圆角 / 悬停由 `styles/titlebar.css` 的 `.icon-btn-head` 统一给，不再抄一套。
- 标题栏下拉用 `.head-select`，宽度特例写窗口 scoped 样式并注明理由。

### 16.11 Tailwind 与 CSS 的分工

- 工具类只写纯排版：布局、间距、六档字号（`text-caption`…`text-display`）、五档圆角（`rounded-ctl` / `rounded-card` / `rounded-panel` / `rounded-pill`）、token 颜色（`bg-page` / `bg-card` / `text-dim` / `border-accent-border` 等）。
- 留在 CSS：状态与伪类、后代 / 兄弟选择器、`:deep()`、`@keyframes`、媒体查询、会覆盖全局类的规则、带口径的几何、多态 `:class` 的结构性样式。
- 语义类名一个不能删（主题包与 ui-kit 按类名覆盖）；语义类不许与工具类重名（`.collapse` / `.block` / `.grow` / `.ring` / `.select-text` 都踩过）。
- 条件工具类会被静态工具类压掉，状态色一律写无层 CSS。
- 全局重置必须进 `@layer base`，否则压掉所有 `p-*` / `m-*`。
- 任意值（`text-[19px]` / `z-[200]`）只在原值不在档位时用，改到时归并到档位；带引号的任意值不生成（用下划线形式或放 CSS）。
- 同一视觉组合出现第三次抽回具名类。

### 16.12 窗口归类

- 窗口按**骨架**归类，不按业务话题：同一类共用骨架、边距、导航与列表口径，窗口里只写这一屏的差异。
- 已归类：**资源类** = 资源管理 / 资源收藏 / 方块列表；**项目浏览类** = 添加资源 / 添加整合包；**设置类** = 启动器设置 / 生成服务器实例 / 实例云同步（联机大厅同骨架，归组待定）。
- 其余窗口暂不归类；新增窗口先对照已有类，不为一个窗口另造骨架。
- 资源类判据（三条都中）：内容区是「左导航 + 右内容」两栏；左栏按分类 / 分组组织并带条目数；右侧是一屏同类项目的列表或网格。
- 项目浏览类判据：顶部一张筛选卡；中间是项目卡片列表 + 分页；点开详情整页替换成同一个详情页。
- 设置类判据：左栏是「图标 + 标题 + 一行说明」的标签栏；右栏是「大标题 + 分组 + 行卡片」的设置式页面。

资源类骨架：

- 内容区两栏、整页不滚：两栏 `flex gap-4`（16px），右栏 `min-w-0 flex-1`，右栏内 `flex-col gap-3`（12px）；滚动交给右栏内部的列表容器。
- 边距就是 `.frame-body` 的 22 / 26，窗口里不另写；分类栏用 `margin: -22px 0 -22px -26px` 吃掉它贴到窗口上、下、左三边。
- 分类栏只有一份 `components/CategoryRail.vue`：宽度 160–360（`useRailWidth`，三窗口共用一份）、右缘 6px 拖宽热区、选中色块、拖动排序、栏底固定的添加条都由它给。
  - 资源管理带分类顺序与「添加资源」，现在是另一份实现；改它时向共用件并，不许再加第三份。
- 右栏 `-mr-[26px]`（`mr-[-26px]`）把常驻滚动条压进右边距，内容右缘与标题栏落在同一条线上。
- 内容头 / 工具条只有一行：搜索框、筛选与本屏的操作按钮排在同一行，工具按钮按可用宽度在「图标 + 文本」与纯图标之间切换。
- 列表 / 网格贴窗口下沿，22px 留白只在滚到底时出现；空状态在内容区居中，区分「分类为空」与「搜索无结果」。
- 多选条、渲染进度条这类临时条压在内容上方，不改变栏位与滚动区口径。
- 允许的差异只有右栏形态（行 / 卡片网格 / 表格）、内容头控件、空状态文案与图标、本屏独有的弹窗；骨架、边距、分类栏、工具栏外观一律共用。

项目浏览类骨架：

- 外壳 `WindowFrame` + `body-gutter`；内容 `flex flex-col gap-2.5`（10px）。
- 顶部筛选卡单独一张：`rounded-panel border border-border bg-card px-[18px] py-2.5`，里面排「源 / 类型页签、版本、排序、分类」这些筛选与本窗口的搜索行（输入框 + 搜索按钮）；筛选与搜索可合成一行也可分两行，搜索中整条禁用。
- 搜索行只有一个来源 `styles/parts/project-search.css`（`.modpack-search` 与 `.res-search` 共用同一组选择器），输入框、按钮与按钮里的转圈不另写。
- 结果区：上方一条 `.list-bar` 细进度，首次加载用 `.sk-row` 骨架，加载中旧列表 `.is-loading-dim` 压暗；骨架 / 错误 / 空三态都内联在列表里。
- 列表每页 20（后端分页），底部 `.page-btn` 翻页；切页 `scrollToContentTop`，换批用 `Transition` + `useStaggerEnter(".pack-item")`。
- 项目卡片只有 `components/ProjectCard.vue`；已安装 / 下载中角标由 `useDownloadBadges` 给，窗口不自己判断。
- 详情只有 `components/ProjectDetailPage.vue`，整页子窗口（§16.9）：返回键在标题栏（`:back` + `@back`），`detailOpen` 由窗口层持有，进出详情不丢列表状态。
- 下载 / 安装命令立即返回，进度走标题栏指示器与弹窗；资源窗口在列表下挂 `ResourceDownloadBar`（`hide-finished`），整合包窗口不内嵌。
- 下载源统一用 `lib/projectSources.ts` 的 `sourceOptions` / `pickSource`，选择落 `gui_config.json`（`addModpackSource` / `addResourceSource`），版本与排序不记。
- 本窗口的弹窗（选存档、选实例、前置勾选、重名确认）用 `BaseModal` + `.modal-text` + `.modal-actions`。
- 允许的差异只有筛选维度（资源类型、加载器、分组输入）、底部下载条、存档源锁 CurseForge、McMod 占位、本屏独有的弹窗与标题栏上下文。

设置类骨架：

- 外壳 `WindowFrame` + `body-fill` + `body-flush`；根 `flex min-h-0 flex-1`，左栏固定宽、右栏 `flex-1 min-w-0` 自己滚。
- 左栏只有 `components/ui/TabRail.vue`：图标 + 标题 + 一行说明；条目文案由窗口 `t()` 好再传，TabRail 不认 i18n 键。
- 右栏留白 `padding: 0 17px 22px 26px`：右边少 9px 让滚动条落在边距里，内容右缘仍是 26px；顶部 22px 留白写在滚动内容里，标题跟着内容滚走。
- 页面头走 `styles/parts/page.css` 的 `.page-scope` + `.page-head`（19px / 800 标题 + 12px 说明），页面级按钮放标题行右端。
- 分组用 `.page-group` + `.page-group-title`（3px 强调竖条 + 底部分隔线）；行卡片 `.page-row`，提示行 `.page-hint`。
- 切页用 `Transition`（淡入 / 位移）；需要错峰的分组用 `useStaggerEnter`，标题只渐变、不位移。
- 表格页整屏高：页加 `.stretch`，内容区不滚、表格自己滚；表单页由右栏整页滚。
- 全局上下文（设置搜索、实例选择、云服务器选择）放标题栏的 `.head-select` / 图标键，不放内容区。
- 背景图 / 材质模式下右栏补一层 `--bg`：`themes.css` 现在只覆盖 `.tab-content`，其余容器要自己补并写一行理由。
  - 现有偏差（改到时并）：设置窗口还是 `.set-page` / `.set-content-head` / `.group-title`，云同步面板还是 `.cloud-page-head` / `.cloud-body`；两套口径与 `page.css` 相同、类名不同，不许再加第三份。
- 允许的差异只有左栏条目、页内形态（表单 / 表格 / 文件树）、页面级按钮与标题栏上下文。

## 17. 版本控制

- 不提交：不跑 `git commit` / `git tag` / `git push`，不改写历史（`git reset` / `git rebase` / `git commit --amend`）。改动留在工作区。
- 只读查询可用：`git status` / `git diff` / `git log` / `git show` / `git blame`。
- 还原自己改过的文件用 `git checkout -- <路径>`，不要顺手还原别的改动。

## 18. 多 agent 并行修改（硬性）

同一工作区可能同时有多个 agent / 人改不同任务：**所有不属于本次任务的东西都是别人的**。

- 只动自己任务范围内的文件：不顺手格式化、整理、重命名、删注释，不做全仓批量替换。
- 不许全仓级回滚 / 清理（`git checkout .` / `git reset --hard` / `git clean` / `git stash` / 全仓 `cargo fmt`）。
- 改共享文件（生成物、`urls.rs`、注册表）前先重读当前内容，只插入自己那一段。
- 重新生成后先看 diff；出现不属于本任务的改动就停下确认，不覆盖。
- 不动别人的未完成改动、临时文件；不杀别人的进程、不删 `target\`。
- 冲突就停：先读清再合并，合不了列出冲突点交给用户。

## 19. 全局搜索（硬性）

- **主窗口、资源管理、设置三个窗口共用一套全局搜索**：入口与交互只有一份 `mml-vue/src/components/GlobalSearchBar.vue`，三个窗口都放搜索指令的放大镜图标（主窗口顶栏用 `variant="topbar"` 的 `.topbar-icon-btn`，资源管理与设置在 `#head-right` 用 `variant="titlebar"` 的 `icon-btn-head`）。不要为某个窗口另写一份搜索输入框、下拉或弹窗，也不要换一套样式；新增功能窗口需要全局搜索时也挂这一份组件。
- 主窗口顶栏初始只显示放大镜按钮；点开后原地展开搜索框，同时隐藏搜索按钮右边的 5 个图标按钮（主页 + 4 个功能入口，手柄入口存在时也一起隐藏），账户选择器保留；收起或关闭弹窗后恢复。输入框宽度随窗口宽度自适应（`clamp(160px, 24vw, 240px)`）。资源管理与设置窗口不隐藏标题栏其它按钮。
- **默认交互是标题栏内联搜索**：点放大镜后原地展开 `SearchBox`，输入文字时在下方下拉列出结果（与设置窗口的设置项搜索同一套思路：`SearchBox` 的 `drop` 插槽 + 绝对定位下拉，`↑/↓` 选择、`Enter` 执行、点外部收起）。输入框内右侧固定放一枚「在弹窗中搜索」按钮（`SearchBox` 的 `action` 插槽 + `.input-clear` 图标键），点它把当前输入带进 `mml-vue/src/windows/main/GlobalSearchModal.vue` 弹窗搜索；弹窗是同一套指令与高亮的放大视图，不是另一套搜索。
- 指令在 `mml-vue/src/windows/main/globalSearchCommands.ts` 的 `buildGlobalSearchCommands(context)` 构建，按上下文传入当前窗口锁定的实例与 `openResource` 回调；`main` 只由主窗口传入专属动作（启动、停止、重命名等），其它窗口自动改用可直接打开的窗口入口。搜索匹配与别名高亮口径在 `mml-vue/src/lib/globalSearch.ts`。
- 主窗口的搜索范围还包括**实例、分组与实例设置**：实例按名称 / 版本 / 加载器 / 分组匹配，选中后切到该实例；分组按名称匹配，选中后切到分组视图、展开侧栏与分组并滚到分组标题；实例设置（窗口大小、内存、Java、游戏版本、加载器、游戏内语言、渲染器、日志编码、整合包类型、GC、主类、JVM 参数等）匹配后展开实例设置并滚到对应设置行。新增实例设置项时同步补 `INSTANCE_SETTING_DEFS` 与对应 DOM 锚点 id。
- **指令要尽量填满**：应用里能从主窗口或当前实例直接执行的常用操作、能直接打开的窗口 / 资源管理分类 / 文件夹 / 设置标签页，以及设置搜索索引里的设置项，都应登记为指令；新增窗口入口、实例操作、文件夹打开命令或设置项时同步补上。不要只放少数几条「打开文件夹」。
- 指令标题、说明、别名、分组全部走 `t()`，zh-CN / en-US 两份；模板里不写死文案。未选中实例时，依赖实例的指令保留在列表里但置灰；全局窗口、启动器文件夹与设置项始终可执行，键盘 ↑↓ / Enter 要跳过并拒绝置灰项。
- **搜索命中必须显示标记颜色**：标题 / 说明里命中的文字用共享的 `mml-vue/src/components/ui/HighlightText.vue` 包 `<mark>`，背景走 `.hl-hit` 的 `--accent-soft` / `color-mix(... var(--accent) 30%, transparent)`，与方块列表、账户、设置等搜索保持同一外观；不得另写一套高亮颜色，也不要用整行底色代替命中文字高亮。查询词按空白分词，每一词都高亮。
- 只命中别名、标题与说明里看不到命中片段时，必须把命中的别名补显示在结果行内并同样高亮（`matchedKeywordOf`），不能让用户看不出为什么这一条被搜出来。
- 指令高亮与键盘选中态是两回事：选中行可保留 `--accent-soft` 底色，但命中文字的高亮不能因此被覆盖或省略。
