# 开发与构建

写给要改代码、跑起来或自己出包的人。这里只保留日常开发最常用的信息：

- 第一次参与：看[环境要求](#2-第一次跑起来)和[常用命令](#3-常用命令速查)。
- 要改 Rust 命令 / DTO：先看 [IPC 契约](#4-改代码前要知道的几件事)。
- 要出安装包：看[出包](#5-出包)和 [GitHub Actions](#8-github-actions)。
- 界面怎么用：看[软件手册](README.md)；协作硬规则（IPC 生成、窗口拆分、临时目录、日志调试、样式规范等）统一看根目录 [AGENTS.md](../AGENTS.md)。

## 1. 项目地图

| 目录 | 负责什么 |
| --- | --- |
| `mml-core/` | Rust 内核：启动、版本与加载器、整合包、下载、认证、Java、网络 API、渲染、NBT 等 |
| `mml-gui/` | Tauri 2 桌面壳：窗口、IPC 命令、系统集成 |
| `mml-vue/` | Vue 3 + Vite 前端：各窗口页面、通用组件、主题与设置 |
| `ipc-gen/` + `mml-ipc/` | 扫描 Rust 源码生成 TypeScript 契约；前端和自定义界面共用 |
| `custom/` | 五个自定义界面（主页 / 样式包 / 主题包）示例，各自可打成可导入的 zip |
| `build/` | 初始化、开发、打包脚本；版本同步与发布辅助脚本 |
| `design/` | 程序图标源文件；[图标总览](../design/icons.html)由 `npm run gen:icons` 生成 |

技术上：内核是 edition 2024 的 Rust workspace；桌面是 Tauri 2 + Vue 3/Vite；IPC 由 `ipc-gen` 生成；离屏渲染用 wgpu（方块、皮肤、披风），皮肤模型预览用 glow。更细的目录到[根 README](../README.md#项目结构)或各子项目 README 查：

- [mml-gui](../mml-gui/README.md) · [mml-vue](../mml-vue/README.md) · [mml-ipc](../mml-ipc/README.md)
- [custom](../custom/README.md) · [mml-theme-studio](../mml-theme-studio/README.md) · [build/vendor](../build/vendor/README.md)

## 2. 第一次跑起来

### 环境要求

- **通用**：Rust stable（edition 2024，建议 1.89+）；Node.js 24（Vite 8 最低 20.19 / 22.12，CI 用 24）；`cargo install tauri-cli --version "^2" --locked`。
- **Windows**：Rust 的 MSVC 工具链、Visual Studio 生成工具（勾选「使用 C++ 的桌面开发」）、WebView2 运行时（Win11 和较新的 Win10 自带）。
- **Linux**：WebKitGTK 4.1、GTK 3、libappindicator、librsvg、patchelf、libxdo，以及 D-Bus 开发包和 libudev 开发包。Debian / Ubuntu：

  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
      librsvg2-dev patchelf libxdo-dev libdbus-1-dev libudev-dev rpm
  ```

  打 AppImage 还需要 FUSE 2 运行库（Ubuntu 24.04 起叫 `libfuse2t64`）；打 Flatpak 需要 `flatpak`。Arch 包由脚本直接组装，不需要 `makepkg`。SDL3 只用手柄子系统，不用装 X11 / Wayland 开发包。
- **macOS**：Xcode Command Line Tools。

### 初始化并启动

在仓库根目录执行：

```bash
build/init.ps1          # Windows，安装 mml-vue 的 npm 依赖并检查 cargo tauri
bash build/init.sh      # Linux / macOS / Git Bash，作用相同
```

Windows 如果被 PowerShell 执行策略拦住，用：

```powershell
powershell -ExecutionPolicy Bypass -File .\build\init.ps1
```

然后启动桌面开发模式：

```bash
cd mml-gui
.\tauri.ps1 dev        # Windows；Linux / macOS 用 bash tauri.sh dev
```

它会自动还原 vendor 源码，再启动 Vite 和桌面窗口。**1420 端口必须空闲**；改前端热更新，改 Rust 重新编译。

只调试界面时，也可以跑 `build/dev-frontend.ps1`（或 `.sh`），再用 `cargo run` 单独起 debug 后端；`tauri dev` 已经自带 Vite，不要重复起。浏览器直接打开 `http://localhost:1420/?window=<kind>` 时没有 IPC 数据，只会显示空状态。

自定义示例在 `custom/` 下：三个 Vite 示例各自 `npm install`；两个 HTML 示例没有依赖，直接 `npm run pack`。它们需要的 `mml-ipc` / `mml-vue` 会由示例自己的 `scripts/deps.mjs` 链接到本仓库，详见 [custom/README.md](../custom/README.md)。

## 3. 常用命令速查

| 想做什么 | 命令 |
| --- | --- |
| 首次装前端依赖、检查 Tauri CLI | `build/init.ps1` / `bash build/init.sh` |
| 启动桌面开发 | `cd mml-gui && .\tauri.ps1 dev`（Linux / macOS 用 `bash tauri.sh dev`） |
| 只起前端 Vite（配合 debug 后端） | `build/dev-frontend.ps1` / `.sh` |
| 检查一个 Rust crate | `cargo check -p <crate>`；改过窗口命令 / DTO 后也用它重新生成 IPC |
| 跑一个 crate 的测试 | `cargo test -p <crate> --lib`；只跑改动涉及的，别整仓全量跑 |
| 构建 / 检查 / 单测前端 | `cd mml-vue` 后分别 `npm run build`、`npm run lint`、`npm test` |
| 前端 lint 硬要求 | `npm run lint` 必须 0 error |
| 渲染界面截图 | `cd mml-vue && npm run shots -- --scene=main-group`；全部场景见[截图目录](screenshots.md) |
| 重新生成截图目录 | `cd mml-vue && npm run shots:docs` |
| 更新真实截图数据 | 明确允许联网后 `cd mml-vue && npm run shots:sync -- --allow-network`（只写 `target/temp`，不进仓库） |
| 改程序图标后重生图标 | `cd mml-gui && .\tauri.ps1 icon ../design/icon/f-blend.svg`；会顺带生成桌面端用不到的 android / ios 目录，可删 |
| 构建某个自定义界面示例 | 进 `custom/<示例>` 后 `npm run build`（HTML 示例是 `npm run pack`） |

> 检查整个 workspace、还原 vendor、测试范围的具体规则见 [AGENTS.md](../AGENTS.md) 第 3 节；不要把「一个 crate 的检查」换成整仓检查。`build/vendor` 下的 tauri 插件和 SDL 源码在运行 `cargo` 前必须先还原好，`init` / `tauri.ps1` / `build-*` 脚本已经代劳。

## 自更新本地测试

不用发新的 GitHub 发布也能走完整更新链路。仓库带一个虚假更新服务器，模拟 GitHub Releases 列表和产物下载：

```bash
python3 build/fake-update-server.py --port 8765 --version 9.9.9
# 指定真实构建产物目录，或用默认生成的 Linux / macOS 占位包：
python3 build/fake-update-server.py --port 8765 --version 9.9.9 --assets build_out
```

不传 `--assets` 时会在 `target/temp/fake-update-assets` 生成占位产物：Linux x64/arm64 的 AppImage、deb、rpm、flatpak 和 Arch 包，macOS x64/arm64 的 `.app.zip`。macOS 占位包里的可执行文件是一个脚本，启动后会在 `~/MML-fake-update-launched.log` 写一行记录。要测真实包，把构建产物放进 `--assets` 目录即可，文件名沿用 release 的 `mml-<os>-<arch>-<版本>.<扩展名>`。

启动器默认从 GitHub 拉发布；设环境变量 `MML_UPDATE_URL` 可改成本地虚假服务器（完整地址指到 `/releases`），不需要重启或改配置：

```bash
# Linux / macOS（在终端里直接跑启动器二进制）
MML_UPDATE_URL=http://192.168.1.10:8765/releases ./ModernMinecraftLauncher
# macOS 也可以：/Applications/ModernMinecraftLauncher.app/Contents/MacOS/ModernMinecraftLauncher
# Windows PowerShell
$env:MML_UPDATE_URL = "http://192.168.1.10:8765/releases"; .\mml-gui.exe
```

服务器启动时会打印本机局域网地址；跨机器测试把 `127.0.0.1` 换成本机 IP，并放行端口。版本号必须高于客户端当前版本，主页顶部就会出现绿色「发现新版本 v9.9.9」提示条。Linux 下载后让你选择保存位置；macOS 会解包 `.app.zip`、替换当前 `.app` 里的可执行文件、补 ad-hoc 签名并重启（占位程序会写上面那个日志）。去掉环境变量后回到 GitHub 正式更新源。

macOS 从 Finder / `open` 启动时不会继承终端环境变量，可先在终端 `launchctl setenv MML_UPDATE_URL http://<host>:8765/releases` 再 `open -a ModernMinecraftLauncher`；测试完用 `launchctl unsetenv MML_UPDATE_URL` 清掉。macOS 的占位更新会把当前 `.app` 的可执行文件换成脚本，测试前先复制一份 `.app` 备份。

## 4. 改代码前要知道的几件事

### IPC：Rust 是唯一来源

新增或修改窗口命令 / DTO 时，改 Rust 源码，再由 `ipc-gen` 生成 TypeScript，**不要手改生成物**。

1. 在 `mml-gui/src-tauri/src/` 里给命令加 `#[gui_macros::command]`（过程宏在 `ipc-gen/macros/`），事件加 `#[gui_macros::emit]`；
2. 在 `mml-gui` 里运行 `cargo check --manifest-path src-tauri/Cargo.toml`；
3. 检查生成的 `mml-ipc/src/` 变更，然后在前端或自定义界面里正常 import 使用。

`mml-ipc/src/` 下的 `types/`、`bindings.ts`、`listens.ts` 是生成物：命令包装、DTO、事件名和 payload 类型都在这里。`mml-vue/src/lib/bindings.ts` / `listens.ts` 只是绑定 Tauri 的兼容层。自定义主页面使用的 `window.mml` 契约在 `mml-ipc/src/home.ts`，是手写的，不参与扫描。

完整规则、分组与事件命名见 [AGENTS.md](../AGENTS.md) 第 4 节和 [mml-ipc/README.md](../mml-ipc/README.md)。

### 测试

只跑改动落到的部分：

```bash
cargo test -p <改到的 crate> --lib     # 或 --test <name>；能过滤到单个用例更好
cd mml-vue && npm test                 # 前端单元测试（纯 Node）
```

前端改动还要跑 `npm run lint`（0 error）和 `npm run build`（包含 `vue-tsc --noEmit`）。不要跑整仓全量测试；详见 [AGENTS.md](../AGENTS.md) 第 3 节。涉及窗口 / 样式 / 自定义界面时，各自 README 里还有对应检查命令。

### 其他约定

窗口拆分、临时目录、日志调试、i18n、样式和 Tailwind 的规则集中在 [AGENTS.md](../AGENTS.md)，改对应代码前按需查阅。每个子项目的详细说明以各自的 README 为准。

## 5. 出包

| 目标 | 命令 | 说明 |
| --- | --- | --- |
| 正式发布 | `build/build-release.ps1` / `.sh` | fat LTO + `codegen-units = 1`，含安装包，产物收集到 `build_out/` |
| 本地预发布 | `build/build-prerelease.ps1` / `.sh` | thin LTO，只出 exe，不打包；Windows 默认 x64 / arm64，产物在 `target/prerelease/mml-gui-<arch>.exe` |
| 前端调试版 | `build/build-frontend-debug.ps1` / `.sh` | 前端不压缩并带 source map，界面标「调试版」，按 F12 打开 DevTools；复用 prerelease profile，产物收进 `build_out/` 并带 `-frontend-debug` |
| Linux Flatpak | `bash build/package-flatpak.sh` | 用已构建的二进制打 `.flatpak`，不重新编译，需要 `flatpak` |
| Linux Arch 包 | `bash build/package-arch.sh` | 用已构建的二进制打 `.pkg.tar.zst`，不依赖 `makepkg`，任一 Linux 可跑 |

- PowerShell 版面向 Windows，默认 x64 + arm64；只要一种加 `-Arch x64`。bash 版只构建当前架构；需要多架构用 `MML_TARGETS` 指定三元组（空格分隔），打包类型用 `MML_BUNDLES` 限定（如 `deb,rpm`），macOS 通用包用 `MML_TARGETS=universal-apple-darwin`（仅正式发布）。
- Windows 的 arm64 交叉编译需要 `rustup target add aarch64-pc-windows-msvc` 和对应 MSVC 工具链；Linux / macOS 多架构也先装好目标三元组。CI 的 Windows arm64、Linux arm64 用原生 runner。
- 正式发布使用 `[profile.release]`（fat LTO、`codegen-units = 1`），预发布和前端调试版使用 `[profile.prerelease]`（thin LTO、`codegen-units = 16`）。两套 profile 的 target 目录独立，来回切不会互刷缓存。
- 预发布在 Windows 只出裸可执行文件，macOS 只出自签的 `.app` 压缩包，Linux 仍出安装包；文件名保留 `-pre`，安装包内部版本是纯数字。
- 产物统一收集到 `build_out/`，本地与 CI 命名一致，例如 `mml-windows-x64-<ver>.msi`、`mml-windows-x64-<ver>-setup.exe`、`mml-linux-x64-<ver>.deb`、`mml-linux-x64-<ver>.AppImage`、`mml-macos-arm64-<ver>.dmg`；前端调试版文件名带 `-frontend-debug`，Linux / macOS 为 `.tar.gz`。
- 前端调试版使用 `frontend-debug` feature（带 `tauri/devtools`）和 `npm run build:frontend-debug` 产出的 dist；界面标「调试版」。它不会打开 `isSourceBuild` 下的半成品入口，联机大厅 / 云同步不会因为构建成这个版本就露出来。
- 改过 `mml-gui/src-tauri/resources/mml-server-sync.jar` 时注意：这个 jar 由 `include_bytes!` 嵌进 exe，本仓库只存成品；源码与构建在 [Coloryr/mml-server-sync](https://github.com/Coloryr/mml-server-sync)，重新构建后要手动把 jar 复制回来，否则打出来的还是旧 jar。

**预发布也要安装包**时，需要临时代替正式 profile 的环境变量（`tauri` CLI 不认 `--profile`）：

```powershell
$env:CARGO_PROFILE_RELEASE_LTO = 'thin'
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
cd mml-gui
cargo tauri build --features prerelease
```

不要漏 `--features prerelease`；走 `cargo tauri build` 时 CLI 自己会启用 `custom-protocol`，直接 `cargo build` 的预发布脚本则需要显式写 `custom-protocol,prerelease`（脚本里已写，别删）。更多平台签名与仓库脚本细节直接看 `build/` 和 `.github/workflows/build.yml`。

## 6. 版本与发布

- 版本号只写在 `docs/version`（一行数字，当前格式如 `0.1.17`），构建前由脚本同步到 `mml-gui/src-tauri/Cargo.toml` 与 `tauri.conf.json`。
- 正式标签形如 `v0.1.17`；预发布标签带 `-pre`（如 `v0.1.17-pre`），数字部分必须与 `docs/version` 一致，标签决定发布通道，不能代替版本文件。
- 安装包元数据只收纯数字；`-pre` 只保留在产物文件名里。`MML_VERSION` 可以临时覆盖版本，只用于试构建。
- 界面里的版本按通道显示：正式版是 `1.0.0`；预发布、前端调试版和开发构建由 `src-tauri/src/build.rs` 在编译时追加当天日期，如 `1.0.0.20261028`（预发布清单带后缀时为 `1.0.0-pre.20261028`）。这是「二进制哪天编的」，不是运行日期。
- 内核配置版本 `mml_names::VERSION` 用同一套规则（开发构建带编译日期，正式版不带），方便看出配置是哪天的构建写的。
- 发布说明从 `docs/changelog.md` 取当前版本的三段版本号小节，并在下载产物后现算 SHA1 / SHA256；发版前缺对应小节会直接失败。

## 7. Linux 附加包

Flatpak 与 Arch 包不在 `build-release` 里自动跑，单独用 `build/package-flatpak.sh`、`build/package-arch.sh` 打包，输入都是 `target/release/ModernMinecraftLauncher`；桌面文件和 AppStream 元数据在 `build/linux/`。

- **Flatpak**：走 `flatpak build-export` + `build-bundle`，不需要安装 SDK / runtime。默认依赖 `org.freedesktop.Platform//25.08`，要换版本用 `MML_FLATPAK_RUNTIME=26.08 bash build/package-flatpak.sh`。本地 glibc 比 25.08 新时（例如 Ubuntu 26.04）可能编出不兼容的二进制，发布用的包以 CI 的 `ubuntu-22.04` 构建为准。
- **Arch**：按 `.PKGINFO` + `tar.zst` 直接组装，有 `bsdtar` 时顺带生成 `.MTREE`。它只需要二进制和元数据，不依赖 `base-devel`、WebKitGTK 或 `makepkg`。

## 8. GitHub Actions

[`.github/workflows/build.yml`](../.github/workflows/build.yml) 把 `init` 和 `build-release` 串成三平台流水线；正式、预发布共用构建流程，前端调试版在各平台正式构建后再补一份。完整 matrix、action 版本、缓存与 secret 名称以 workflow 文件为准，这里只列约定。

| 触发 | 结果 |
| --- | --- |
| 正式标签（如 `v0.1.17`） | 校验标签与 `docs/version` 一致，三平台并行构建，汇总成一个 GitHub Release |
| 预发布标签（如 `v0.1.17-pre`） | 带 `prerelease` feature；Windows 只出可执行文件、macOS 只出自签 `.app` 压缩包、Linux 仍出安装包；发布为 Pre-release |
| `testbuild` 标签 | 完整跑正式通道构建，但丢弃产物 / 不建 Release，只看能否通过 |
| `releases/**` 分支 | 只构建并上传 Actions artifact，用来验证构建，不发 Release |

主要步骤：`check-version` 校验版本 → 各平台跑 `init` 与 `build-release`（随后补前端调试版）→ Linux x64 额外跑 Flatpak / Arch → 收集 `build_out/` 产物并检查重名 → 用 `docs/changelog.md` 和产物校验和生成 Release 正文。

需要注意的几件事：

- **Linux x64 固定在 `ubuntu-22.04`** 保证 glibc 基线；不要随意换新 runner。CI 安装的 Tauri 系统依赖列表在 workflow 里，与上文的 Linux 环境要求对应。
- **macOS x64 在 `macos-latest`（arm64）上交叉编译**：用 `rustup target add x86_64-apple-darwin` 加 `MML_TARGETS`，不需要单独的 Intel runner。macOS 签名 / 公证用 `APPLE_*` secrets；没有证书时会走 ad-hoc 签名，首次打开仍需用户在系统设置里手动放行，不代表已公证。
- **macOS runner 的 bash 是 3.2**：`build/*.sh` 里不能用 `mapfile` / `readarray` 等 bash 4 语法。
- Flatpak 不需要在 runner 上安装 `org.freedesktop.Platform`；runtime 是安装时从 Flathub 获取的。
- 发版 job 需要 `contents: write`；只有标签触发时才会执行发布。正式与预发布的发布说明都从 `docs/changelog.md` 取对应章节，缺章节时直接失败。

## 9. 相关文档

- [软件手册](README.md) · [实例云同步](cloud-sync.md) · [服务器实例操作指导](server-instance.md)
- [截图场景目录](screenshots.md) · [截图工具说明](../mml-vue/scripts/screenshot/README.md) · [开源许可](licensing.md) · [更新日志](changelog.md)
- [AGENTS.md 协作约定](../AGENTS.md)
