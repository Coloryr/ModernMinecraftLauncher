# 开发与构建

写给要改代码、跑起来或自己出包的人。界面用法见[软件手册](README.md)；
协作约定（IPC 生成、窗口拆分、临时目录、日志调试、样式规范等）统一在仓库根目录 [AGENTS.md](../AGENTS.md)。

## 技术栈

- **内核**：Rust workspace（`mml-core/` 本体 + 23 个子 crate，edition 2024）；实例云同步服务端已拆成独立仓库 [Coloryr/mml-cloud-server](https://github.com/Coloryr/mml-cloud-server)
- **界面**：Tauri 2 桌面壳（`mml-gui/`）+ Vue 3 / Vite 前端（`mml-vue/`）
- **IPC**：Rust 源码是命令与 DTO 的唯一来源，`ipc-gen` 生成独立的 npm 契约包 `mml-ipc`，
  启动器前端与自定义主页面共用
- **渲染**：wgpu（方块 / 物品图标、皮肤与披风 2D / 3D）+ glow（皮肤模型预览）

## 目录结构

| 目录 | 职责 |
| --- | --- |
| `mml-core/` | 启动器内核，多 crate：游戏启动、版本管理、Mod 加载器、整合包、下载、认证、Java 管理、网络 API（Mojang / Modrinth / CurseForge / Fabric 等）、皮肤与贴图渲染、NBT 解析等 |
| `mml-gui/` | Tauri 桌面壳；窗口规格与 IPC 命令在 `src-tauri/src/windows/`，命令与 DTO 由 `ipc-gen` 扫描生成到 `mml-ipc` |
| `mml-vue/` | 前端（Vue3 + Vite）；窗口在 `src/windows/`，通用组件在 `src/components/` |
| `ipc-gen/` | IPC 契约生成器（`gui-ipc-gen`）与过程宏（`ipc-gen/macros`，`gui-macros`） |
| `mml-ipc/` | npm 契约包：按来源拆分的跨 IPC 类型、命令包装、事件订阅函数与自定义主页 `window.mml` 契约，`mml-vue` 与 `custom/` 下的示例共用 |
| `custom/` | 五个自定义界面示例：`custom-main-demo/`（自定义主页面 · 组件）、`custom-main-html-demo/`（自定义主页面 · HTML）、`custom-ui-demo/`（整页主题 · 组件）、`custom-ui-html-demo/`（整页主题 · HTML）、`custom-ui-css-demo/`（自定义 CSS）；各自构建出可直接导入启动器的 zip，用法见 [custom/README.md](../custom/README.md) |
| `build/` | 版本文件、版本同步 / 打包辅助脚本，以及初始化 / 开发 / 构建脚本 |
| `design/` | 程序图标的 SVG 源文件；改完用 `tauri icon` 重新生成各平台图标。[icons.html](design/icons.html) 是全项目 SVG 图标的总览页：图标表、组件内联手写的、独立文件与动态图形合成一张表，由 `npm run gen:icons` 生成 |

各子项目的内部目录（`mml-core` 的各个 crate、`mml-gui` / `mml-vue` / `mml-ipc` 的子目录等）
见根 README 的[项目结构](../README.md#项目结构)。各子项目另有 README：[mml-gui](../mml-gui/README.md)、
[mml-vue](../mml-vue/README.md)、[mml-ipc](../mml-ipc/README.md)、[custom](../custom/README.md)、
[mml-theme-studio](../mml-theme-studio/README.md)。

## IPC 契约：Rust 是唯一来源

```text
mml-gui/src-tauri/src/            ipc-gen/                 mml-ipc/src/
  命令 #[gui_macros::command] ──▶ 扫描 + 生成 ──▶ bindings.ts（createCommands + DTO）
  事件 #[gui_macros::emit]                        listens.ts（事件名常量）
                                                       │
                                       ┌───────────────┴───────────────┐
                                       ▼                               ▼
                              mml-vue（Tauri invoke）      custom-main-demo（window.mml 桥接）
```

- 新增命令加 `#[gui_macros::command]`（过程宏在 `ipc-gen/macros/`，展开成 Tauri 的命令宏），
  新增事件加 `#[gui_macros::emit]`；改完在 `mml-gui` 里跑 `cargo check --manifest-path src-tauri/Cargo.toml`。
- `mml-ipc/src/` 下的 `types/`、`bindings.ts`、`listens.ts` 是生成产物，**不要手改**：DTO 按
  来源 .rs 拆在 `types/` 下（`types/index.ts` 是 barrel），`bindings.ts` 是 `createCommands(invoke)`
  命令包装，`listens.ts` 是事件名、payload 类型映射与 `createEvents(on)` 订阅函数。
  命令与事件都不绑定传输层，调用方自己给 `invoke` / `on`；`mml-vue/src/lib/bindings.ts` 只是
  绑定 Tauri `invoke` 的兼容层。
- 自定义主页面的 `window.mml` 契约（`MmlApi`、白名单事件）在 `mml-ipc/src/home.ts`，手写、
  不参与扫描；`custom-main-demo` 从这里取类型、事件名与生成的 `onXxx` 函数，不再自建一份。
- 生成规则、分组方式与常见坑见 [AGENTS.md](../AGENTS.md) §4；包内用法见 [mml-ipc/README.md](../mml-ipc/README.md)。

## 环境要求

- **通用**：Rust stable（edition 2024，需 1.89+）、Node.js 24（Vite 8 要求 20.19+ / 22.12+，CI 用 24）、
  `cargo install tauri-cli --version "^2" --locked`（提供 `cargo tauri`）。
- **Windows**：Rust 的 MSVC 工具链、Visual Studio 生成工具（勾选「使用 C++ 的桌面开发」）、
  WebView2 运行时（Windows 11 和较新的 Windows 10 已自带）。
- **Linux**：Tauri 2 需要的 WebKitGTK 4.1、GTK 3、libappindicator、librsvg、patchelf、libxdo，
  以及 `mml-sys`「在文件管理器中显示」用的 D-Bus 开发包、手柄读取用的 libudev 开发包。
  SDL3 只启用手柄子系统，不要求 X11 / Wayland 开发包。Debian / Ubuntu 上：

  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
      librsvg2-dev patchelf libxdo-dev libdbus-1-dev libudev-dev rpm
  ```

  打 AppImage 还要 FUSE 2 运行库（Ubuntu 24.04 起包名是 `libfuse2t64`）；
  打 Flatpak 需要 `flatpak`；Arch 包由脚本直接组装，不依赖 `makepkg`。
- **macOS**：Xcode Command Line Tools。

## 开发与构建

启动器本体先跑 `build/init.ps1` 或 `bash build/init.sh`，它会装好 `mml-vue` 的 npm 依赖并检查
`cargo tauri`；`custom/` 下前三个示例各自 `npm install`。
示例的 `mml-ipc` / `mml-vue` 由 `scripts/deps.mjs` 在安装前链接到本仓库，仓库不在时
自动浅克隆一份，不需要单独发布。`custom-ui-html-demo` 没有 npm 依赖，不用 install。

| 命令 | 说明 |
| --- | --- |
| `build/init.ps1` | 首次安装 `mml-vue` 的 npm 依赖并检查 `cargo tauri`（bash 版 `build/init.sh`） |
| `cd mml-gui && .\tauri.ps1 dev` | 桌面开发模式（自动还原 vendor 插件；Linux / macOS 用 `bash tauri.sh dev`；端口 1420 必须空闲） |
| `build/dev-frontend.ps1` | 只起 Vite，配合 debug 版 Rust 后端单独运行；`tauri dev` 已自带 Vite，不要重复起 |
| `build/build-release.ps1` | 正式发布构建（fat LTO，含安装包，按版本收集到 `build_out/`；Windows 默认 x64 / arm64；Linux / macOS 的 x64 / arm64 由 CI 原生 runner 出） |
| `build/build-prerelease.ps1` | 本地快速预发布构建（thin LTO，只出 exe，不打包；Windows 两种架构，`target/prerelease/mml-gui-<arch>.exe`） |
| `build/build-frontend-debug.ps1` | 前端调试版（前端不压缩 + source map，F12 可开 DevTools；thin LTO，产物收进 `build_out/`，文件名带 `-frontend-debug`） |
| `bash build/package-flatpak.sh` | 用已构建的二进制打 `.flatpak`，需要 `flatpak`，不重新编译 |
| `bash build/package-arch.sh` | 用已构建的二进制打 `.pkg.tar.zst`，不依赖 `makepkg`，任一 Linux 可跑 |
| `cargo check --workspace` | 整仓检查；先跑 `build/vendor/tauri-plugin-decoration/prepare.*` 与 `build/vendor/sdl3-src/prepare.mjs` 还原 vendor 源码 |
| `cd mml-gui && cargo check --manifest-path src-tauri/Cargo.toml` | 改过 Rust 侧命令 / DTO 后重新生成 `mml-ipc` 契约 |
| `cd mml-vue && npm run build` | 只构建前端到 `mml-vue/dist/` |
| `cd mml-vue && npm run lint` | 前端 lint，必须 0 error |
| `cd mml-vue && npm test` | 前端单测 |
| `cd mml-vue && npm run shots` | 无后端渲染前端页面截图，`--scene=<名字>` 只跑一张；场景表见[前端页面截图目录](screenshots.md) |
| `cd mml-vue && npm run shots:docs` | 按 `scenarios.mjs` 重新生成 `docs/screenshots.md` |
| `cd mml-gui && .\tauri.ps1 icon ../design/icon/f-blend.svg` | 改过程序图标后重新生成 `src-tauri/icons/`；会顺带产出 `android/` 与 `ios/`，桌面端用不到可删 |
| `cd custom/custom-main-demo && npm run build` | 构建自定义主页面示例并打包成 `custom-main-demo.zip`（五个示例的用法见 [custom/README.md](../custom/README.md)） |

`build/` 下带 PowerShell 版（`.ps1`，Windows）与 bash 版（`.sh`，Linux / macOS / Git Bash）：
PowerShell 版在 Windows 默认出 x64 / arm64 两架构，bash 版构建当前架构；`build/*.mjs` 是版本同步与产物打包用的
跨平台辅助脚本。Windows 上执行策略拦脚本时，用
`powershell -ExecutionPolicy Bypass -File .\build\init.ps1`（其它脚本同理）。

独立服务器实例更新器 `mml-server-sync` 已拆到 [Coloryr/mml-server-sync](https://github.com/Coloryr/mml-server-sync)，
源码、构建与用法都在那个仓库。本仓库只留构建好的 `mml-gui/src-tauri/resources/mml-server-sync.jar`：
启动器用 `include_bytes!` 从这里把 jar 嵌进 exe，放到别处不会被打进产物。改了 Java 工具就在独立仓库里
重新构建，再把 jar 复制回来一次，否则 exe 里嵌的还是旧 jar。

Flatpak 与 Arch 包不在 `build-release` 里自动跑，由 `build/package-flatpak.sh`、
`build/package-arch.sh` 单独完成，输入都是 `target/release/ModernMinecraftLauncher`：
Flatpak 走 `flatpak build-export` + `build-bundle`，不依赖 SDK / runtime；
Arch 包按 `.PKGINFO` + `tar.zst` 直接组装，不依赖 `makepkg`，有 `bsdtar` 时顺带生成 `.MTREE`。
桌面文件与 AppStream 元数据在 `build/linux/`。

Flatpak 默认声明 `org.freedesktop.Platform//25.08`，安装时由 Flathub 提供运行时：
`flatpak install --user ./mml-linux-x64-0.0.1.flatpak`。本地系统比 25.08 新时（例如 Ubuntu 26.04），
编出的二进制可能要求更高版本的 glibc，只有 CI 在 `ubuntu-22.04` 上编的包才与 25.08 匹配；
要换运行时用 `MML_FLATPAK_RUNTIME=26.08 bash build/package-flatpak.sh`。

版本号写在仓库根的 `docs/version`（一行纯数字，如 `0.1.9`）；预览版由发版标签的 `-pre` 后缀表示，
CI 把后缀拼进构建版本。`build-release` 先把**去掉后缀**的版本同步到 `mml-gui/src-tauri/Cargo.toml` 与
`tauri.conf.json`，再把 Tauri 产物按版本重命名到 `build_out/`。安装包元数据只收纯数字
（WiX 拒绝 `0.1.1-pre`），所以产物名带 `-pre`、清单不带。
`MML_VERSION` 可以临时覆盖版本，只用于试构建；发版标签只决定什么时候发，
CI 会校验标签的数字部分与文件一致，见[自动化构建](#自动化构建github-actions)。

**版本号在界面上的写法按通道区分**（见 `src-tauri/src/build_info.rs`）：

| 通道 | 写法 |
| --- | --- |
| 正式发布 | `1.0.0`，不带日期 |
| 预发布版（`prerelease` feature） | `1.0.0.20261028`；清单带后缀时是 `1.0.0-pre.20261028` |
| 前端调试版（`frontend-debug` feature） | `1.0.0.20261028` |
| 测试版（`cargo run` / `tauri dev`） | `1.0.0.20261028` |

日期由 `src-tauri/build.rs` 在编译期取当天写进 `MML_BUILD_DATE`，所以查版本时看到的是
**这份二进制哪天编出来的**，不是运行日期。标签里不带日期，日期不进安装包元数据。

内核的配置版本 `mml_names::VERSION` 也是同一套写法：测试版 `1.0.0.20261028`、
正式版 `1.0.0`。日期由 `mml-names/build.rs` 注入 ——
配置结构没变、只是换了一天出的包，它也会跟着变，这是"配置是哪天的构建写的"这条线索。

构建 profile 与产物：正式发布是 `[profile.release]`（fat LTO + `codegen-units = 1`），
预发布是 `[profile.prerelease]`（thin LTO + `codegen-units = 16`）；两者分别在
`target/<三元组>/release/` 与 `target/<三元组>/prerelease/` 下，来回切不会互相刷缓存。
前端调试版复用 `[profile.prerelease]`，只是换前端产物与 `frontend-debug` feature。

Windows 的正式 / 预发布脚本默认构建 **x64 / arm64**：

- 只要一种：`-Arch x64`；
- arm64 只打 NSIS，x64 出 MSI + NSIS；
- 交叉编译要求 `rustup target add aarch64-pc-windows-msvc`，
  以及 Visual Studio 对应架构的 MSVC 工具链（ARM64 要装「MSVC v143 - VS 2022 C++ ARM64/ARM64EC 生成工具」）。
  CI 的 arm64 跑在 `windows-11-arm` 原生 runner 上，不需要交叉工具链。
- Linux / macOS 本地只构建当前架构；需要多架构时用 `MML_TARGETS` 指定三元组（空格分隔）：
  `MML_TARGETS=x86_64-apple-darwin bash build/build-release.sh` 可在 Apple Silicon 上交叉出 macOS x64
  （需先 `rustup target add x86_64-apple-darwin`）；Linux arm64 建议直接在 arm64 机器上构建。
  打包类型用 `MML_BUNDLES` 限定（如 `MML_BUNDLES=deb,rpm`），不写就交给 tauri 决定该平台的全套。
  macOS 通用包可用 `MML_TARGETS=universal-apple-darwin`，仅正式发布支持。

产物按平台与版本命名，本地与 CI 一致，统一收集到 `build_out/`：

| 平台 | 产物示例 |
| --- | --- |
| Windows x64 | `mml-windows-x64-0.0.1.msi`、`mml-windows-x64-0.0.1-setup.exe` |
| Windows arm64 | `mml-windows-arm64-0.0.1-setup.exe` |
| Linux x64 | `mml-linux-x64-0.0.1.deb`、`mml-linux-x64-0.0.1.rpm`、`mml-linux-x64-0.0.1.AppImage` |
| Linux arm64 | `mml-linux-arm64-0.0.1.deb`、`mml-linux-arm64-0.0.1.rpm`、`mml-linux-arm64-0.0.1.AppImage` |
| Linux（Flatpak） | `mml-linux-x64-0.0.1.flatpak` |
| Arch Linux | `mml-arch-x64-0.0.1.pkg.tar.zst` |
| macOS x64 | `mml-macos-x64-0.0.1.dmg`、`mml-macos-x64-0.0.1.app.tar.gz` |
| macOS arm64 | `mml-macos-arm64-0.0.1.dmg`、`mml-macos-arm64-0.0.1.app.tar.gz` |
| Windows（前端调试版） | `mml-windows-x64-0.0.1-frontend-debug.exe` |
| Linux / macOS（前端调试版） | `mml-linux-x64-0.0.1-frontend-debug.tar.gz` |

预发布在 Windows 只出裸可执行文件、macOS 只出自签的 `.app` 压缩包，文件名保留 `-pre` 后缀，
安装包内部版本仍是纯数字。

预发布也要安装包时，只能覆盖 release 的设置（`tauri` CLI 不认 `--profile`）：

```powershell
$env:CARGO_PROFILE_RELEASE_LTO = 'thin'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
cd mml-gui
cargo tauri build --features prerelease
```

`--features prerelease` 不能漏，否则主界面不会提示「预发布版」，出的包与正式版一样。
vendor 插件的还原方式见 [AGENTS.md](../AGENTS.md) §3。

前端调试版是第三种产物，不替代正式 / 预发布：`build/build-frontend-debug.*` 用
`frontend-debug` feature（带 `tauri/devtools`）与 `[profile.prerelease]`，前端按
`npm run build:frontend-debug` 生成不压缩、带 source map 的 dist。界面标「调试版」，
按 F12 打开控制台；它不改变 `isSourceBuild`，联机大厅 / 云同步这些半成品仍不会露出。
发版时 CI 在各平台正式构建之后顺手再跑一遍，产物随同一个 Release 上传，文件名带
`-frontend-debug`。

测试按改动范围只跑相关的那几个：`cargo test -p <crate>`（不要整仓全量测试）。

## 自动化构建（GitHub Actions）

[`.github/workflows/build.yml`](../.github/workflows/build.yml) 把 `init` 与 `build-release`
两个本地脚本串成三平台流水线，正式 / 预发布两个通道共用同一套构建，前端调试版在每个平台
构建完后再补一份：数字版本来自 `docs/version`，发版标签带
`-pre` 后缀就出 Pre-release；标签只决定什么时候跑，数字部分必须与文件一致：

| 触发 | 行为 |
| --- | --- |
| 推送正式版标签（如 `v0.0.1`） | `check-version` 先校验标签与 `docs/version` 一致，再并行构建三平台安装包，最后汇总成一个 GitHub Release |
| 推送预发布标签（如 `v1.0.0-pre`） | 多带 `prerelease` feature 让界面标「预发布版」；Windows 用 `--no-bundle` 跳过安装文件、只出可执行文件，macOS 用 `--bundles app` 只打自签的 `.app` 压缩包，Linux 仍出安装包，最后汇总成一个标记为 Pre-release 的 GitHub Release |
| 推送测试构建标签（如 `testbuild`） | 完整跑一遍构建，版本取 `docs/version`、走正式版通道；产物全部丢弃——`upload-artifact` 步骤、Flatpak / Arch 附加包与 Release 都不执行，只看构建是否通过 |
| 推送 `releases/**` 分支 | 只构建、把产物传成 Actions artifact，不发 Release，用来验证构建 |

每个平台都走同一套骨架，两个通道只在 `MML_FEATURES` / `MML_NO_BUNDLE` / `MML_BUNDLES` 上分叉：

1. `actions/checkout@v5` + `actions/setup-node@v5`（Node 24，按 lockfile 缓存）+
   `dtolnay/rust-toolchain@stable` + `Swatinem/rust-cache@v2`；
2. 用 `taiki-e/install-action` 装 `cargo-binstall`，再由它下载 Tauri CLI 的**预编译**
   `cargo-tauri`（GitHub Release 资产），不跑 `cargo install`。上游 binstall 元数据只给
   x64 的 zip 包写了格式覆盖，macOS / Windows 的 ARM64 产物其实也是 zip，工作流按平台显式传
   `--pkg-fmt`，避免回退到源码编译；
3. Windows 拆成 x64 / arm64 两行 matrix，各跑 `build/init.ps1` 再跑
   `build/build-release.ps1 -Arch <arch>`（arm64 用 `windows-11-arm` 原生 runner）；
   Linux 跑 x64（`ubuntu-22.04`）与 arm64（`ubuntu-24.04-arm`）；macOS 两行都跑
   `macos-latest`，用 `MML_TARGETS` 指定 `aarch64-apple-darwin` / `x86_64-apple-darwin`
   （x64 交叉编译），都执行 `bash build/init.sh` 再跑 `bash build/build-release.sh`；
   随后各平台再跑 `build/build-frontend-debug.*`，把前端调试版一起放进 `build_out/`；
4. Linux x64 构建完先上传 deb / rpm / AppImage，再单独上传原始二进制；`package-linux-extra` job
   下载这份二进制后跑 `build/package-flatpak.sh` 与 `build/package-arch.sh`，把 `.flatpak` 与
   `.pkg.tar.zst` 也放进 `build_out/`。附加包失败不影响主产物，但发版 job 会等它，缺包时不发 Release；
   arm64 只出 deb / rpm / AppImage；
5. 两个通道都由脚本把安装包按版本改名到 `build_out/`，`actions/upload-artifact@v6` 收走；
   发版 job（正式版与预发布各一个）用 `actions/download-artifact@v7` 取产物，都按 `mml-*`；
   先检查文件名有无重复，再由 `build/release-body.mjs` 从 `docs/changelog.md` 取本版本的更新日志、
   并用产物现算 SHA1 / SHA256 生成发布说明，最后交给 `softprops/action-gh-release@v3`。

- Linux runner 固定 `ubuntu-22.04` 作为 glibc 基线，并预装 Tauri 需要的
  `libwebkit2gtk-4.1-dev` / `libayatana-appindicator3-dev` / `librsvg2-dev` /
  `patchelf` / `libxdo-dev` / `rpm` / `libdbus-1-dev` / `libudev-dev`；
  FUSE 运行时 x64 用 `libfuse2`、arm64 用 `libfuse2t64`。`libdbus-1-dev` 是 `mml-sys` 在 Linux 上
  「在文件管理器中显示」用的 D-Bus 绑定，缺了会编译失败；`libudev-dev` 是手柄读取在 Linux 上的后端依赖；
  `libarchive-tools` 与 `zstd` 给 Arch 包生成 `.MTREE`。
- macOS 的 x64 在 arm64 的 `macos-latest` 上交叉编译：Tauri 只把 `--target` 透传给 cargo，
  打包与签名都在宿主上跑，不看目标架构，所以不需要单独的 Intel runner
  （`macos-26-intel` 是最后一代 Intel 镜像）。工作流用 `rustup target add x86_64-apple-darwin`
  装好目标三元组，再把 `MML_TARGETS` 传给它。
- 产物名与本地一致：`mml-windows-x64-0.0.1.msi`、`mml-linux-x64-0.0.1.deb`、
  `mml-linux-x64-0.0.1.flatpak`、`mml-arch-x64-0.0.1.pkg.tar.zst`、
  `mml-macos-arm64-0.0.1.dmg` 等，架构取自产物目录里的目标三元组。
- 预发布在 Windows 只留可执行文件，macOS 只出自签的 `.app` 压缩包：
  `mml-windows-x64-1.0.0-pre.exe`、`mml-macos-arm64-1.0.0-pre.app.zip`（解压得到 `.app`）；
  Linux 与正式版一样出 `mml-linux-x64-1.0.0-pre.deb` 等。安装包内部版本是 `1.0.0`
  （WiX 不收 `-pre`），文件名的后缀让两个通道区分得开。
- Flatpak 不需要在 runner 上装 `org.freedesktop.Platform`：封装只做 OSTree 提交与 bundle，
  runtime 是安装时由用户从 Flathub 获取的依赖。Arch 包只是把二进制与 `.PKGINFO` 打成 tar.zst，
  不需要装 `base-devel` 或 WebKitGTK。
- 版本号只来自 `docs/version`：`check-version` 读文件里的数字版本，发版标签的数字部分必须与它一致
  （`build/version.mjs --tag` 解析后比对），不一致直接失败。标签带 `-pre` 后缀（如 `v0.1.9-pre`）走
  预发布通道，构建版本变成 `0.1.9-pre`：产物名保留后缀、清单与安装包元数据去掉后缀；不带后缀就是正式版。
- macOS runner 的 `bash` 是 3.2，`build/*.sh` 与 `build/vendor/tauri-plugin-decoration/prepare.sh` 都不能用
  `mapfile` / `readarray` 这类 bash 4 语法。
- FUSE 运行时包在 24.04 改名为 `libfuse2t64`：工作流装依赖前先用 `apt-cache show` 断言包名存在，
  将来再改名时直接失败并列出候选包，不会只留一句 `Unable to locate package`。
- macOS 构建会读 `APPLE_CERTIFICATE` / `APPLE_CERTIFICATE_PASSWORD` / `APPLE_SIGNING_IDENTITY` /
  `APPLE_ID` / `APPLE_PASSWORD` / `APPLE_TEAM_ID` 完成签名与公证；`APPLE_CERTIFICATE` 是 base64 后的
  `.p12`，`APPLE_PASSWORD` 是 App 专用密码。secrets 没配置时这些变量是空串，
  而 Tauri 只看变量是否存在，所以工作流先把空值 `unset`。**没有证书时一定要补一道 ad-hoc 签名**：
  把 `APPLE_SIGNING_IDENTITY` 设成单个 `-`，Tauri 就会用 `codesign --sign -` 签一遍。
  Apple Silicon 上未签名的二进制根本起不来，Intel 上也会被 Gatekeeper 判成「已损坏」。
  预发布在 macOS 上仍走 Tauri 打包（`--bundles app`，不出 dmg），由 `build/package-release.mjs`
  给 `.app` 补一道 ad-hoc 签名再压成 zip；Windows 预发布只有裸可执行文件。
  ad-hoc 不等于公证，首次打开仍需在「隐私与安全性」里放行。
- 发版前检查产物重名：不同平台产物同名时会在 GitHub Release 上互相覆盖，发现重名直接失败。
- 发布说明的「更新日志」取自 `docs/changelog.md`：发版前要有 `## <三段版本号>` 一节，
  后面可以带「（开发中）」这类说明；缺了这一节发版 job 会直接失败。
- 发布说明里的校验和是当场对下载下来的产物算的：SHA1 与 SHA256 各一列，随 Release 正文发布。
- `windows-11-arm` 与 `ubuntu-24.04-arm` 是 GitHub 公共预览 runner，私有仓库可能不可用；
  届时改自托管，或回退到 x64 runner 交叉编译。
- 发版 job 需要 `contents: write`（工作流默认只给 `contents: read`），只在 tag 触发时执行。
