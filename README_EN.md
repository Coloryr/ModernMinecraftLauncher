<p align="center">
  <img src="design/icon/f-blend.svg" width="128" alt="M²L application icon">
</p>

# ModernMinecraftLauncher (M²L)

<p align="center">
  <a href="README.md">简体中文</a> | <strong>English</strong>
</p>

**A modern Minecraft launcher. One launcher is enough.**

M²L is a successor to [ColorMC](https://github.com/Coloryr/ColorMC). The interface has been completely rewritten, while instances, mods, downloads, accounts, multiplayer and other features are retained and improved.

**Preview builds are available. Download and try them, and report any issues you find.**

> **Important before you start**: If you have never signed in with a Microsoft account on this machine, offline accounts cannot launch the game.

<p align="center">
  <img src="pics/image.png" width="900" alt="M²L main window">
</p>

## Features

- Multiple instances: manage as many game versions as you need
- Loader support: Forge, NeoForge, Fabric, Quilt, Cleanroom, OptiFine, LiteLoader and custom loaders
- Advanced instance settings: memory, window, Java, GC mode, renderer (since Minecraft 26.2), JVM and game arguments, commands before and after launch, and more
- Modpack launching: install and launch CurseForge and Modrinth modpacks, plus specially modified instances such as GTNH-Java17 and Labymod
- Resource management: mods, texture packs, worlds, resource packs, structure files and more
- Account management: OAuth, LittleSkin, external login and Unified Pass login and launch
- Window appearance: theme colors, window backgrounds and custom theme packs
- Import from other launchers: instances from ColorMC, MMC, HMCL and other launchers
- Multiplayer: Terracotta multiplayer support and a built-in FRP launcher that downloads and starts FRPC to obtain an external address
- Gamepad play: in-game controller support with controller input handled through ColoryrASM
- Instance cloud sync: custom MML cloud sync servers, OpenList, OneDrive and Google Drive
- Play statistics: record play sessions for all instances and view play statistics

## Screenshots

| Launcher home | Instance details |
| --- | --- |
| <img src="pics/image1.png" width="440" alt="Launcher home"> | <img src="pics/image2.png" width="440" alt="Instance details"> |
| **Modpack search** | **Resource management** |
| <img src="pics/image3.png" width="440" alt="Modpack search"> | <img src="pics/image4.png" width="440" alt="Resource management"> |
| **Mod dependencies** | **Resource pack management** |
| <img src="pics/image5.png" width="440" alt="Mod dependencies"> | <img src="pics/image9.png" width="440" alt="Resource pack management"> |
| **Config file editing** | **Play statistics** |
| <img src="pics/image10.png" width="440" alt="Config file editing"> | <img src="pics/image6.png" width="440" alt="Play statistics"> |
| **Resource collection** | **Download resources** |
| <img src="pics/image7.png" width="440" alt="Resource collection"> | <img src="pics/image11.png" width="440" alt="Download resources"> |
| **Account management** | **Skin preview** |
| <img src="pics/image8.png" width="440" alt="Account management"> | <img src="pics/image12.png" width="440" alt="Skin preview"> |
| **Terracotta multiplayer** | **Instance cloud sync** |
| <img src="pics/image13.png" width="440" alt="Terracotta multiplayer"> | <img src="pics/image14.png" width="440" alt="Instance cloud sync"> |

## Quick Start

1. **Download and run**
   Download an installer from [Releases](https://github.com/Coloryr/ModernMinecraftLauncher/releases), or start from source using [Build and Run](#build-and-run) below.
2. **Add an account**: Click the "Add Account" button on the launcher home page and add a Microsoft account in the account window.
3. **Add a game instance**: Click "Add Game Instance" on the launcher home page and create a new game instance.
4. **Launch the game**: Select the instance, then click "Launch Game".

## Build and Run

### Requirements

- **Build tools**: Rust stable (edition 2024, 1.89+) and Node.js 24.
- **tauri-cli**: <code>cargo install tauri-cli --version "^2" --locked</code>.
- **Windows**: MSVC toolchain, Visual Studio Build Tools with "Desktop development with C++", and the WebView2 Runtime.
- **Linux**: WebKitGTK 4.1, GTK 3, libappindicator, librsvg, patchelf, libxdo, and D-Bus and libudev development packages.
- **macOS**: Xcode Command Line Tools.

After cloning the repository, initialize dependencies once:

```bash
build/init.ps1      # Windows
bash build/init.sh  # Linux / macOS / Git Bash
```

Initialization only installs the npm dependencies for mml-vue and checks <code>cargo tauri</code>. It does not start or build the application. If PowerShell execution policy blocks the script, use:

```powershell
powershell -ExecutionPolicy Bypass -File .\build\init.ps1
```

### Development

```bash
cd mml-gui
.\tauri.ps1 dev        # Linux / macOS: bash tauri.sh dev
```

Before starting, the wrapper restores the vendor plugins and launches Vite and the desktop window. **Port 1420 must be free.** Frontend changes hot-reload; Rust changes trigger a rebuild.

### Building binaries

| Target | Command |
| --- | --- |
| Release | <code>build/build-release.ps1</code> (or <code>.sh</code>) |
| Local prerelease | <code>build/build-prerelease.ps1</code> (or <code>.sh</code>) |
| Linux add-on packages | <code>bash build/package-flatpak.sh</code> / <code>bash build/package-arch.sh</code> |

## Project Structure

```text
ModernMinecraftLauncher/
├─ Cargo.toml                      Rust workspace manifest (kernel, desktop shell, theme tool, ipc-gen)
├─ mml-core/                        Launcher kernel, the main Rust workspace
│  ├─ src/                         Kernel entry: init / load / stop
│  ├─ mml-base/                    Base library: JSON/TOML, hashing, archives, events, versions
│  ├─ mml-config/                  Global config loading, deferred saving and version migration
│  ├─ mml-log/                     Asynchronous logging
│  ├─ mml-link/                    Resource mapping: shared-directory index and instance hard links
│  ├─ mml-upgrade/                 Versioned data upgrade steps
│  ├─ mml-names/                   Directory / file name constants, reserved UUIDs, i18n
│  ├─ mml-game/                    Instance creation / import / launch, versions, loaders, modpacks
│  ├─ mml-downloader/              Multi-threaded downloads, resume, hash verification
│  ├─ mml-auth/                    Offline / Microsoft OAuth / Nide8 / Authlib-Injector authentication
│  ├─ mml-jvms/                    Java discovery, version and architecture matching
│  ├─ mml-net/                     HTTP client and Mojang / Modrinth / CurseForge APIs
│  ├─ mml-ipc/                     Local IPC between launcher and game processes
│  ├─ mml-nbt/                     NBT and chunk read/write
│  ├─ mml-analysis/                Crash log analysis
│  ├─ mml-cloud/                   Cloud sync client
│  ├─ mml-gamepad/                 Gamepad input and button mapping
│  ├─ mml-skin/                    Skin type detection and bitmap I/O
│  ├─ mml-skin-draw/               2D / 3D rendering of skins, capes and avatars
│  ├─ mml-tex-draw/                Offline block / item icon rendering
│  ├─ mml-terrain-draw/            Vanilla-style 2D terrain cross-sections (annual report art, sliced output)
│  ├─ mml-gpu/                     Shared wgpu offscreen rendering backend
│  ├─ mml-sys/                     System integration: processes / paths / memory / clipboard
│  ├─ mml-tools/                   Bundled toolchain (Python runtime under tools/, etc.)
│  └─ mml-testutil/                Test temporary-directory utilities
├─ mml-gui/                        Tauri 2 desktop shell
│  ├─ src-tauri/src/windows/       Window specs, models and IPC; registry / geometry / lifecycle are shared
│  ├─ src-tauri/src/dtos/          DTOs used across IPC
│  ├─ src-tauri/src/               Entry; config/ holds GUI config and user data, sys/ holds tray / notifications / startup args / error dialogs
│  ├─ src-tauri/tests/             Integration tests and migration samples
│  ├─ src-tauri/capabilities/      Tauri permissions
│  └─ vendor/                      Patch and restore scripts for tauri-plugin-decoration
├─ mml-vue/                        Frontend (Vue 3 + Vite + TypeScript)
│  ├─ src/windows/                 Window pages, one per backend window
│  ├─ src/components/              Shared components; ui/ holds base controls
│  ├─ src/lib/                     Command wrappers, i18n, theme, custom UI, etc.
│  ├─ src/styles/                  Global styles and theme variables
│  ├─ src/composables/             Shared composables
│  ├─ src/generated/               Control manifests and style exports generated by gen-ui
│  └─ scripts/gen-ui.ts            Generates UI exports
├─ mml-ipc/                        npm contract package
├─ mml-lang/                       Single source for frontend / kernel / GUI copy (zh_cn.json, en_us.json)
│  └─ gen.mjs                      Generates TS and Rust locale code from both JSON files (with validation)
├─ mml-ipc/                        npm contract package
│  └─ src/
│     ├─ types/                    Generated DTOs, split by source .rs file
│     ├─ bindings.ts               Generated command wrappers
│     ├─ listens.ts                Generated event names, payload map and subscribe helpers
│     ├─ home.ts                   Handwritten window.mml contract for custom homepages
│     └─ customUi.ts               Handwritten custom UI types and contexts
├─ ipc-gen/                        IPC code generator
│  ├─ src/                         Scans Rust sources and generates TypeScript
│  └─ macros/                      Command / event proc macros (gui-macros)
├─ custom/                         Five custom UI examples, each builds an importable zip
│  ├─ custom-main-demo/            Custom homepage · Vue component (home)
│  ├─ custom-main-html-demo/       Custom homepage · HTML (home)
│  ├─ custom-ui-demo/              Full-page theme · Vue component (page)
│  ├─ custom-ui-html-demo/         Full-page theme · HTML (page)
│  └─ custom-ui-css-demo/          Custom CSS (css)
├─ mml-theme-studio/               Standalone theme editor (Tauri + Vue + Monaco)
│  ├─ src/                         Editor UI
│  ├─ src-tauri/src/               Projects / files / child processes / preview service
│  └─ preview/                     Preview scripts
├─ .github/workflows/              GitHub Actions: three-platform builds and releases
├─ build/
│  ├─ version.mjs                  Version parser: reads docs/version, can be overridden by MML_VERSION
│  ├─ set-version.mjs              Synchronizes the version to application manifests
│  ├─ package-release.mjs          Renames and collects installers into build_out/
│  ├─ linux/                       Desktop files and AppStream metadata
│  └─ *.ps1 / *.sh                 Init, dev, release, prerelease, Flatpak / Arch packaging scripts
├─ design/                         Application icon SVG sources
├─ docs/                           User manual (manual/ chapters), server instance guide, development, changelog, licenses
│  └─ version                      Version number used by builds, see "Versioning and releases"
└─ pics/                           README screenshots
```

Documentation for subprojects:

- Frontend: [mml-vue](mml-vue/README.md) (UI development, IPC contracts, style conventions)
- Desktop shell: [mml-gui](mml-gui/README.md) (windows, builds, vendor restore)
- Contract package: [mml-ipc](mml-ipc/README.md) (command wrappers, events, custom page APIs)
- Locale copy: [mml-lang](mml-lang/README.md) (Chinese/English JSON and source generator)
- Custom UI: [custom](custom/README.md) (five examples and packaging)
- Theme editor: [mml-theme-studio](mml-theme-studio/README.md) (visual editing and live preview)
- Third-party source restore: [build/vendor](build/vendor/README.md) (SDL trim patch, plugin restore)

The instance cloud sync server is maintained separately at [Coloryr/mml-cloud-server](https://github.com/Coloryr/mml-cloud-server) under AGPL-3.0; this repository only contains the client protocol implementation (<code>mml-core/mml-cloud</code>). The server instance updater <code>mml-server-sync</code> is maintained at [Coloryr/mml-server-sync](https://github.com/Coloryr/mml-server-sync); this repository only keeps the bundled <code>mml-gui/src-tauri/resources/mml-server-sync.jar</code>.

## Documentation

| Document | Audience | Contents |
| --- | --- | --- |
| [User Manual](docs/README.md) | Players | Illustrated steps: first launch, instances, resources, accounts, multiplayer, settings and troubleshooting |
| [Server Instance Guide](docs/server-instance.md) | Server owners | Creating, publishing, MML / HMCL / MMC / Prism player import, updating and troubleshooting |
| [Development and Build](docs/development.md) | Contributors | Tech stack, IPC contracts, build configuration, GitHub Actions releases |
| [Licenses](docs/licensing.md) | Everyone | Bundled components, frontend libraries, Rust dependencies, third-party services and licenses |
| [Changelog](docs/changelog.md) | Everyone | Visible changes in every release |

The manual and guides linked above are currently written in Chinese.

Manual chapters: [Quick Start](docs/manual/01-quick-start.md) · [Instance Management](docs/manual/02-instances.md) · [Launching the Game](docs/manual/03-launch.md) · [Resource Management](docs/manual/04-resources.md) · [Downloads & Modpacks](docs/manual/05-downloads.md) · [Accounts & Java](docs/manual/06-accounts-java.md) · [Config & Logs](docs/manual/07-config-logs.md) · [Appearance & Themes](docs/manual/08-appearance.md) · [Multiplayer & Statistics](docs/manual/09-lobby-stats.md) · [Servers](docs/manual/10-servers.md) · [Data & Settings](docs/manual/11-data-settings.md) · [FAQ & Help](docs/manual/12-faq-help.md)

## Planned

- Experimental features: cross-version migration assistant, mod binary-search mode, .minecraft compatibility;
- Launcher self-update.

Feel free to share more ideas and suggestions in [Issues](https://github.com/Coloryr/ModernMinecraftLauncher/issues).

## Feedback and Contributing

If you encounter a problem, include <code>logs.log</code> from the run directory, reproduction steps and a screenshot if possible, then submit it to [GitHub Issues](https://github.com/Coloryr/ModernMinecraftLauncher/issues).

## License

This project is released under the **Apache-2.0** License. See [LICENSE](LICENSE) for the full text.
License information for bundled third-party components is available in [Licenses](docs/licensing.md).
