<p align="center">
  <img src="design/icon/f-blend.svg" width="128" alt="M²L 程序图标">
</p>

# ModernMinecraftLauncher (M²L)

<p align="center">
  <strong>简体中文</strong> | <a href="README_EN.md">English</a>
</p>

**现代化Minecraft启动器，一个启动器就够用了**

M²L 是 [ColorMC](https://github.com/Coloryr/ColorMC) 的迭代产品，界面已完全重写，但实例、模组、下载、账户和联机等都保留并进行了迭代。

**预览版已发布，欢迎下载试用、反馈问题，QQ群：571239090**

> **使用前的重要提醒**：未登录过微软正版账户时，禁止使用离线账户启动游戏。

<p align="center">
  <img src="pics/image.png" width="900" alt="M²L 主界面">
</p>

## 功能列表

- 多实例模式：高效管理超多游戏版本
- 多加载器类型支持：Forge、NeoForge、Fabric、Quilt、Cleanroom、OptiFine、LiteLoader和自定义加载器都能支持
- 高级实例设置：可以调整内存、窗口、Java、GC模式、渲染器（游戏 26.2 起）、JVM 与游戏参数、启动前后命令等
- 整合包启动：支持CurseForge/Modrinth整合包安装与启动，支持特殊修改实例启动，例如GTNH-Java17和Labymod
- 资源管理：模组、材质包、存档、资源包、结构文件等资源管理支持
- 账户管理：支持OAuth、LittleSkin、外置登录、统一通行证登录启动
- 个性化窗口外观：支持修改主题颜色，添加窗口背景图，自定义主题包加载
- 其他启动器导入：支持其他启动器实例的导入，支持ColorMC，MMC，HMCL等启动器实例导入
- 联机玩法：支持陶瓦联机，内置FRP启动器，自动下载FRPC并启动获取外部地址
- 手柄游玩：支持游戏内手柄游玩，通过ColoryrASM输入手柄信号
- 实例云同步：支持自定义mml云同步服务器、OpenList、OneDrive 和 Google Drive 云盘同步
- 游戏实例游玩统计：可以统计所有实例游玩记录，并查看游玩统计信息

## 界面预览

| 启动器主页 | 实例详情 |
| --- | --- |
| <img src="pics/image1.png" width="440" alt="启动器主页"> | <img src="pics/image2.png" width="440" alt="实例详情"> |
| **整合包搜索** | **资源管理** |
| <img src="pics/image3.png" width="440" alt="整合包搜索"> | <img src="pics/image4.png" width="440" alt="资源管理"> |
| **模组依赖关系** | **资源包管理** |
| <img src="pics/image5.png" width="440" alt="模组依赖关系"> | <img src="pics/image9.png" width="440" alt="资源包管理"> |
| **配置文件修改** | **游玩统计** |
| <img src="pics/image10.png" width="440" alt="配置文件修改"> | <img src="pics/image6.png" width="440" alt="游玩统计"> |
| **资源收藏** | **下载资源** |
| <img src="pics/image7.png" width="440" alt="资源收藏"> | <img src="pics/image11.png" width="440" alt="下载资源"> |
| **账户管理** | **皮肤查看** |
| <img src="pics/image8.png" width="440" alt="账户管理"> | <img src="pics/image12.png" width="440" alt="皮肤查看"> |
| **陶瓦联机** | **实例云同步** |
| <img src="pics/image13.png" width="440" alt="陶瓦联机"> | <img src="pics/image14.png" width="440" alt="实例云同步"> |

## 快速入门

1. **下载与启动**
从[发布页](https://github.com/Coloryr/ModernMinecraftLauncher/releases)下载安装包，或按下面的[构建与运行](#构建与运行)从源码启动。
2. **添加账户**：点击启动器主页面的「添加账户」按钮，打开账户窗口，添加一个微软账户。
3. **添加游戏实例**：点启动器主页面的「添加游戏实例」，新建一个游戏实例。
4. **启动游戏**：选中实例，然后点击「启动游戏」。

## 构建与运行

### 环境要求

- **编译工具**：Rust stable（edition 2024，需要 1.89+）、Node.js 24。
- **tauri-cli工具**：<code>cargo install tauri-cli --version "^2" --locked</code>。
- **Windows**：MSVC 工具链、Visual Studio 生成工具（勾选「使用 C++ 的桌面开发」）和 WebView2 运行时。
- **Linux**：WebKitGTK 4.1、GTK 3、libappindicator、librsvg、patchelf、libxdo，以及 D-Bus、libudev 开发包。
- **macOS**：Xcode Command Line Tools。

克隆仓库后先初始化一次依赖：

```bash
build/init.ps1      # Windows
bash build/init.sh  # Linux / macOS / Git Bash
```

初始化只安装 mml-vue 的 npm 依赖并检查 <code>cargo tauri</code>，不会启动或构建程序。如果 PowerShell 执行策略拦截脚本，可以改用：

```powershell
powershell -ExecutionPolicy Bypass -File .\build\init.ps1
```

### 开发运行

```bash
cd mml-gui
.\tauri.ps1 dev        # Linux / macOS 使用 bash tauri.sh dev
```

启动前会还原 vendor 插件并启动 Vite 与桌面窗口，**端口 1420 必须空闲**。改前端会热更新，改 Rust 会重新编译。

### 生成可执行二进制

| 目标 | 命令 |
| --- | --- |
| 正式发布 | <code>build/build-release.ps1</code>（或 <code>.sh</code>） |
| 本地预发布 | <code>build/build-prerelease.ps1</code>（或 <code>.sh</code>） |
| Linux 附加包 | <code>bash build/package-flatpak.sh</code> / <code>bash build/package-arch.sh</code> |

## 项目结构

```text
ModernMinecraftLauncher/
├─ Cargo.toml                      Rust workspace 清单（收编内核、桌面壳、主题工具与 ipc-gen）
├─ mml-core/                       启动器内核，Rust workspace 主体
│  ├─ src/                         内核总入口：init / load / stop
│  ├─ mml-base/                    基础库：JSON/TOML、哈希、压缩包、事件、版本号
│  ├─ mml-config/                  全局配置读写、延迟保存与版本迁移
│  ├─ mml-log/                     异步日志
│  ├─ mml-link/                    资源映射：公共目录索引与实例硬链接
│  ├─ mml-upgrade/                 按版本分模块的数据升级步骤
│  ├─ mml-names/                   目录 / 文件名常量、保留 uuid、i18n
│  ├─ mml-game/                    实例创建 / 导入 / 启动、版本与加载器、整合包
│  ├─ mml-downloader/              多线程下载、断点续传、哈希校验
│  ├─ mml-auth/                    离线 / 微软 OAuth / Nide8 / Authlib-Injector 认证
│  ├─ mml-jvms/                    Java 扫描、版本与架构匹配
│  ├─ mml-net/                     HTTP 客户端与 Mojang / Modrinth / CurseForge 等 API
│  ├─ mml-ipc/                     启动器与游戏进程的本机 IPC
│  ├─ mml-mcp/                     本地 MCP 协议核心与 Streamable HTTP 传输
│  ├─ mml-nbt/                     NBT 与区块读写
│  ├─ mml-analysis/                崩溃日志分析
│  ├─ mml-cloud/                   云同步客户端
│  ├─ mml-gamepad/                 手柄读取与按键映射
│  ├─ mml-skin/                    皮肤类型识别与位图读写
│  ├─ mml-skin-draw/               皮肤 / 披风 / 头像的 2D / 3D 渲染
│  ├─ mml-tex-draw/                方块 / 物品图标离线渲染
│  ├─ mml-terrain-draw/            原版 2D 地形剖面生成与渲染（年度报告底图、切片出图）
│  ├─ mml-gpu/                     公共 wgpu 离屏渲染后端
│  ├─ mml-sys/                     进程 / 路径 / 内存 / 剪贴板等系统交互
│  ├─ mml-tools/                   启动器自带的工具链（tools/ 下的 Python 运行时等）
│  └─ mml-testutil/                测试临时目录工具
├─ mml-gui/                        Tauri 2 桌面壳
│  ├─ src-tauri/src/windows/       各窗口规格、模型与 IPC；registry / geometry / lifecycle 是共用窗口逻辑
│  ├─ src-tauri/src/dtos/          跨 IPC 的 DTO
│  ├─ src-tauri/src/               入口；config/ 是 GUI 配置与用户数据，sys/ 是托盘 / 通知 / 启动参数 / 错误弹窗
│  ├─ src-tauri/tests/             集成测试与迁移样本
│  ├─ src-tauri/capabilities/      Tauri 权限
│  └─ vendor/                      tauri-plugin-decoration 的 patch 与还原脚本
├─ mml-vue/                        前端（Vue 3 + Vite + TypeScript）
│  ├─ src/windows/                 各窗口页面，与后端窗口一一对应
│  ├─ src/components/              跨窗口组件；ui/ 是基础控件
│  ├─ src/lib/                     命令包装、i18n、主题、自定义界面等
│  ├─ src/styles/                  全局样式与主题变量
│  ├─ src/composables/             通用组合式函数
│  ├─ src/generated/               gen-ui 生成的控件清单与样式出口
│  └─ scripts/gen-ui.ts            生成 UI 出口
├─ mml-ipc/                        npm 契约包
├─ mml-lang/                       前端 / 内核 / GUI 文案的唯一来源（zh_cn.json、en_us.json）
│  └─ gen.mjs                      由两份 JSON 生成 TS 与 Rust 语言代码（含校验）
├─ mml-ipc/                        npm 契约包
│  └─ src/
│     ├─ types/                    生成的 DTO，按来源 .rs 拆分
│     ├─ bindings.ts               生成的命令包装
│     ├─ listens.ts                生成的事件名、payload 映射与订阅函数
│     ├─ home.ts                   自定义主页 window.mml 契约（手写）
│     └─ customUi.ts               自定义界面类型与上下文（手写）
├─ ipc-gen/                        IPC 代码生成器
│  ├─ src/                         扫描 Rust 源码并生成 TypeScript
│  └─ macros/                      命令 / 事件标记过程宏（gui-macros）
├─ custom/                         五种自定义界面示例，各自构建成可导入的 zip
│  ├─ custom-main-demo/            自定义主页面 · Vue 组件（home）
│  ├─ custom-main-html-demo/       自定义主页面 · HTML（home）
│  ├─ custom-ui-demo/              整页主题 · Vue 组件（page）
│  ├─ custom-ui-html-demo/         整页主题 · HTML（page）
│  └─ custom-ui-css-demo/          自定义 CSS（css）
├─ mml-theme-studio/               独立的主题开发工具（Tauri + Vue + Monaco）
│  ├─ src/                         编辑器界面
│  ├─ src-tauri/src/               项目 / 文件 / 子进程 / 预览服务
│  └─ preview/                     预览脚本
├─ .github/workflows/              GitHub Actions：三平台构建与发版
├─ build/
│  ├─ version.mjs                  版本解析：读 docs/version，可被 MML_VERSION 覆盖
│  ├─ set-version.mjs              把解析到的版本同步到应用清单
│  ├─ package-release.mjs          安装包按版本重命名后收集到 build_out/
│  ├─ linux/                       桌面文件与 AppStream 元数据
│  └─ *.ps1 / *.sh                 初始化、开发、正式发布、预发布、Flatpak / Arch 打包脚本
├─ design/                         程序图标 SVG 源文件
├─ docs/                           软件手册（manual/ 分章）、服务器实例指导、开发与构建、更新日志、开源许可
│  └─ version                      版本号，构建从这里取，见「版本与发布」
└─ pics/                           README 截图
```

子项目的详细说明：

- 前端：[mml-vue](mml-vue/README.md)（界面开发、IPC 契约、样式约定）
- 桌面壳：[mml-gui](mml-gui/README.md)（窗口、构建、vendor 还原）
- 契约包：[mml-ipc](mml-ipc/README.md)（命令包装、事件与自定义页面接口）
- 语言文案：[mml-lang](mml-lang/README.md)（中英文 JSON 与源生成器）
- 自定义界面：[custom](custom/README.md)（五个示例与打包方式）
- 主题开发工具：[mml-theme-studio](mml-theme-studio/README.md)（可视化编辑、实时预览）
- 第三方源码还原：[build/vendor](build/vendor/README.md)（SDL 裁剪补丁、插件还原）

实例云同步服务端独立维护在 [Coloryr/mml-cloud-server](https://github.com/Coloryr/mml-cloud-server)，按 AGPL-3.0 发布；本仓库只保留客户端协议实现（<code>mml-core/mml-cloud</code>）。服务器实例更新器 <code>mml-server-sync</code> 独立维护在 [Coloryr/mml-server-sync](https://github.com/Coloryr/mml-server-sync)，本仓库只保留随应用内嵌的 <code>mml-gui/src-tauri/resources/mml-server-sync.jar</code>。

## 文档

| 文档 | 适合谁看 | 内容 |
| --- | --- | --- |
| [启动器使用手册](docs/README.md) | 玩家 | 图文步骤：第一次启动、实例、资源、账户、联机、设置与排错 |
| [服务器实例操作指导](docs/server-instance.md) | 服主 | 生成、发布、MML / HMCL / MMC / Prism 玩家导入、更新与排错 |
| [开发与构建](docs/development.md) | 贡献者 | 技术栈、IPC 契约、构建配置、GitHub Actions 发版 |
| [开源许可](docs/licensing.md) | 所有使用者 | 内嵌组件、前端库、Rust 依赖、第三方服务与许可说明 |
| [更新日志](docs/changelog.md) | 所有使用者 | 每个版本看得见的变化 |

手册章节直达：[快速上手](docs/manual/01-quick-start.md) · [实例管理](docs/manual/02-instances.md) · [启动游戏](docs/manual/03-launch.md) · [资源管理](docs/manual/04-resources.md) · [下载与整合包](docs/manual/05-downloads.md) · [账户与 Java](docs/manual/06-accounts-java.md) · [配置与日志](docs/manual/07-config-logs.md) · [界面与个性化](docs/manual/08-appearance.md) · [联机与统计](docs/manual/09-lobby-stats.md) · [服务器](docs/manual/10-servers.md) · [数据与设置](docs/manual/11-data-settings.md) · [常见问题](docs/manual/12-faq-help.md)

## 计划中

- 实验性功能：跨版本迁移助手、模组二分模式、.minecraft 兼容；
- 启动器自更新。

欢迎在 [Issues](https://github.com/Coloryr/ModernMinecraftLauncher/issues) 里提供更多想法与建议。

## 反馈与参与

遇到问题时，请带上运行目录下的 <code>logs.log</code>、复现步骤和（如果方便）截图，提交到 [GitHub Issues](https://github.com/Coloryr/ModernMinecraftLauncher/issues)。

## 许可证

本项目以 **Apache-2.0** 许可证发布，全文见 [LICENSE](LICENSE)。
随包分发的第三方组件及各自的许可说明见[开源许可](docs/licensing.md)。
