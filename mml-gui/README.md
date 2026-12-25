# mml-gui

M²L 的 Tauri 2 桌面壳：Rust 后端、窗口、IPC、原生对话框和打包都在这里；界面在 [mml-vue](../mml-vue/README.md)，内核在 [mml-core](../mml-core/)。

## 运行

需要 Rust stable（edition 2024）、Node.js 24 和 Tauri CLI：

```bash
cargo install tauri-cli --version "^2" --locked
```

在 mml-gui 目录执行：

```bash
.\tauri.ps1 dev        # Windows
bash tauri.sh dev     # Linux / macOS
```

tauri.ps1 / tauri.sh 只是包装 cargo tauri：先还原 vendor 插件，再转发参数。它会启动 ../mml-vue 的 Vite（端口 1420 必须空闲）并编译桌面壳。改前端会热更新，改 Rust 会重新编译。

只预览界面时运行 cd ../mml-vue && npm install && npm run dev，但浏览器没有真实 IPC 数据。

## 源码

| 路径 | 说明 |
| --- | --- |
| src/main.rs、src/lib.rs | 入口、协议注册、窗口事件、Java 与下载器回调，再执行 mml_core::load() |
| src/windows/<窗口>/ | 各窗口的规格、模型和 IPC 命令；mod.rs 处理创建、聚焦、关闭 |
| src/windows_manager/ | 窗口注册表、几何与生命周期共用逻辑 |
| src/config/ | gui_config / gui_setting、收藏、云同步设置、客户端锁等用户数据 |
| src/sys/ | 托盘、通知、单开、启动参数、菜单、错误弹窗、音乐协议、构建信息 |
| src/dtos/ | 跨 IPC 的 DTO |
| src/err_keys.rs、src/log_text.rs | 前端错误键与界面日志文案 |
| src/image_manager/、windows/custom_home/、windows/custom_ui/ | mml-image、mml-home、mml-ui 协议 |
| resources/custom_home_bridge.js | 注入自定义主页面的桥接脚本 |

完整仓库结构见根 [README.md](../README.md#项目结构)。

## 生成 IPC

命令与 DTO 的唯一来源是 Rust 源码。src-tauri/build.rs 调用 [ipc-gen](../ipc-gen/) 扫描 src/，把产物写到 [mml-ipc](../mml-ipc/README.md)：bindings.ts、listens.ts 和 types/。

生成物不要手改。新增命令或事件时给 Rust 函数加 #[gui_macros::command] 或 #[gui_macros::emit]，然后：

```bash
cargo check --manifest-path src-tauri/Cargo.toml
```

重新生成后检查 mml-ipc 的 diff，只保留本次契约变化。命名和分组规则见 [ipc-gen](../ipc-gen/)。

## vendor 插件

自绘窗口装饰依赖 tauri-plugin-decoration 的本地补丁，SDL 也需要裁剪补丁；仓库只保存补丁，构建前要还原到 target/vendor/，详见 [build/vendor](../build/vendor/README.md)。

```bash
powershell -NoProfile -ExecutionPolicy Bypass -File build/vendor/tauri-plugin-decoration/prepare.ps1           # Windows
bash build/vendor/tauri-plugin-decoration/prepare.sh                                                         # Linux / macOS
powershell -NoProfile -ExecutionPolicy Bypass -File build/vendor/tauri-plugin-decoration/prepare.ps1 -Force  # 强制重拉
node build/vendor/sdl3-src/prepare.mjs
```

Cargo 解析依赖图时就要读取插件的 Cargo.toml，还原必须先于任何 cargo 命令。tauri.ps1 / tauri.sh 和 build/build-* 已经包含这一步。

## 出包

| 命令（仓库根目录） | 用途 |
| --- | --- |
| build/build-release.ps1（或 .sh） | 正式发布：fat LTO、codegen-units = 1，生成安装包 |
| build/build-prerelease.ps1（或 .sh） | 本地预发布：thin LTO、16 个 codegen unit，只生成 exe |

两个 target 目录独立，来回切换不会互相刷缓存。预发布也想要安装包时：

```bash
CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 cargo tauri build --features prerelease
```

发版与签名说明见 [docs/development.md](../docs/development.md)。

## 测试

```bash
cargo test -p mml-gui
```

内核单例每进程只能启动一次，测试共用 src/test_support.rs 的 boot，入口是 tests/unit/lib_test_support.rs。临时目录使用 mml-testutil，落在仓库的 target/temp。ColorMC 迁移测试样本见 [tests/colormc/README.md](src-tauri/tests/colormc/README.md)。只跑与改动相关的用例，范围见 [AGENTS.md](../AGENTS.md)。
