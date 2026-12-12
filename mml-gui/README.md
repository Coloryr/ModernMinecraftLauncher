# mml-gui

M²L 启动器的 Tauri 2 桌面壳（Rust 后端 + 打包）。

## 结构

```
mml-vue  前端界面（独立 Vue 3 项目，纯浏览器可运行）
mml-gui  Tauri 壳（Rust 后端 + 打包）
mml-core 启动器内核（Rust workspace，成员与 profile 见仓库根 Cargo.toml）
```

`mml-gui` 本身不含前端代码，通过 [src-tauri/tauri.conf.json](src-tauri/tauri.conf.json) 引用 `../mml-vue`：

- `devUrl` → `http://localhost:1420`（mml-vue 的 Vite 开发服务器）
- `frontendDist` → `../../mml-vue/dist`（mml-vue 的构建产物）
- `beforeDevCommand` / `beforeBuildCommand` → 自动进入 `mml-vue` 执行 npm 脚本

## 运行

```bash
# 纯浏览器预览界面（不需要 Tauri）
cd ../mml-vue && npm install && npm run dev

# 以 Tauri 桌面应用运行（会自动还原 vendor 插件；端口 1420 必须空闲）
.\tauri.ps1 dev        # Linux / macOS 用 bash tauri.sh dev
```

Tauri CLI 由 Cargo 安装：`cargo install tauri-cli --version "^2" --locked`。
`tauri.ps1` / `tauri.sh` 只是 `cargo tauri` 的包装：先跑 `../build/vendor` 下的还原脚本，再转发参数；
直接 `cargo tauri` 前仍要先还原插件。
`cargo tauri dev/build` 会执行 `tauri.conf.json` 里的 `beforeDevCommand` /
`beforeBuildCommand`，进入 `../mml-vue` 起 Vite 或构建前端，所以 Node 仍需要，
只是 mml-gui 自己不再有 npm 依赖。

## 源码布局

| 路径 | 说明 |
| --- | --- |
| `src/main.rs`、`src/lib.rs` | 入口与 `run()`：注册 `mml-image` / `mml-home` / `mml-ui` 协议、窗口事件、Java 与下载器回调，再异步执行 `mml_core::load()`；模块表现在本文件头部 |
| `src/windows/<窗口>/` | 各窗口的规格（标签 / 标题 / 尺寸）、窗口专属数据模型与 IPC 命令；`mod.rs` 统一做创建 / 聚焦 / 关闭 |
| `src/windows/common/` | 窗口共用逻辑：注册表 `registry/`（`WINDOWS_INFO` 与最小尺寸）、几何（`window_save.json`）、生命周期 |
| `src/config/` | GUI 配置与用户数据：`gui_config` / `gui_setting`、收藏与方块分组、云同步设置、客户端锁、集成设置 |
| `src/sys/` | 系统集成：托盘、通知、单开、启动参数、菜单、错误弹窗、音乐协议、构建信息 |
| `src/dtos/` | 跨 IPC 的 DTO（磁盘配置 `snake_case` → 前端 `camelCase`） |
| `src/err_keys.rs` | 命令返回给前端的错误键，与语言表对账 |
| `src/log_text.rs` | 界面侧日志文案，中英两套，不进内核 i18n |
| `src/image_manager/` | `mml-image://` 协议：图片资源加载 |
| `src/windows/custom_home/` | `mml-home://` 协议：自定义主页面（zip 常驻句柄、按条目现读，不落盘解压） |
| `src/windows/custom_ui/` | `mml-ui://` 协议：自定义 CSS 包与整页包，与主页包同一套现读口径 |
| `src/windows/custom_config.rs` | 自定义页面共用的 `.custom_config` 读写（`read_custom_config` 及其兼容拼写） |
| `resources/custom_home_bridge.js` | 注入自定义主页面的桥接脚本（内置资源，不在用户包里） |

## IPC 代码生成

**命令与 DTO 的唯一来源是 Rust 源码。** `src-tauri/build.rs` 调用仓库根的 `ipc-gen` 扫描 `src/`，
产物落在独立的 npm 包 `mml-ipc/src/`：

- `bindings.ts`：`createCommands(invoke)` 命令包装 + 跨 IPC 类型
- `listens.ts`：事件名常量

**生成物不要手改。** 新增命令加 `#[gui_macros::command]`，新增事件加 `#[gui_macros::emit]`，
然后重新生成：

```bash
# vendor 插件已还原的前提下，cargo check 会触发 build.rs 重新生成
cargo check --manifest-path src-tauri/Cargo.toml
```

命名、分组、事件名推导等规则见仓库根 [`ipc-gen/`](../ipc-gen/) 的扫描实现。

## vendor：第三方源码还原（build/vendor）

自绘窗口装饰依赖 `tauri-plugin-decoration`，但它需要本地改动（接受应用提供的窗口按钮矩形，
从而既保住 M²L 自己的标题栏外观、又保留 Win11 贴靠布局）。仓库里**只存 patch**，构建前由
[../build/vendor/tauri-plugin-decoration/prepare.ps1](../build/vendor/tauri-plugin-decoration/prepare.ps1) 按**固定 commit** 从上游克隆到 `target/vendor/` 再打补丁；
SDL 也走同一套（[../build/vendor/sdl3-src/](../build/vendor/sdl3-src/)，取 crates.io 的 `sdl3-src` 再应用裁剪补丁）。

```bash
powershell -NoProfile -ExecutionPolicy Bypass -File build/vendor/tauri-plugin-decoration/prepare.ps1           # Windows
bash build/vendor/tauri-plugin-decoration/prepare.sh                                                         # Linux / macOS
powershell -NoProfile -ExecutionPolicy Bypass -File build/vendor/tauri-plugin-decoration/prepare.ps1 -Force  # 强制重拉
```

必须早于任何 cargo 命令：cargo **解析依赖图时**就要读它的 `Cargo.toml`。
两个构建脚本（`build/build-release.*` / `build/build-prerelease.*`）都已接好这一步；
手工 `cargo tauri dev` / `cargo check` 前先跑一次。

## 构建

| 命令（仓库根目录） | 说明 |
| --- | --- |
| `build/build-release.ps1` | 正式发布：fat LTO + `codegen-units = 1`，含安装包。末尾的跨 crate 优化是单线程的，**构建时只有一个核在跑** |
| `build/build-prerelease.ps1` | 预发布：thin LTO + 16 个 codegen unit，只出 exe，快很多 |

两个脚本都有 bash 版（`build/*.sh`），做的是同一件事。

两者 target 目录独立（`target\release` / `target\prerelease`），来回切不会互相刷缓存。
预发布也要安装包时用
`CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo tauri build --features prerelease`
（会与正式发布共用 target，来回切要重编末尾那几个单元）。

## 测试

```bash
cargo test -p mml-gui
```

- 内核那几个系统是进程级单例，测试共用 `src/test_support.rs` 里的一份 boot
  （文件在 `tests/unit/lib_test_support.rs`，由 `lib.rs` 的 `#[path]` 挂进来）。
- 测试的临时目录统一走 `mml-testutil`（落到根目录 `target/temp`），不要用系统 `%TEMP%`。
- `tests/colormc/` 是从真实 ColorMC 工作目录裁出的迁移测试样本（用例在 `src/windows/colormc/`），
  见该目录的 [README](src-tauri/tests/colormc/README.md)。
