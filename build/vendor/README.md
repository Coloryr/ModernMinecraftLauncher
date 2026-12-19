# build/vendor：第三方源码还原

仓库不保存第三方源码副本，只保存版本来源和补丁。构建前由这里的脚本还原到 target/vendor（已被 git 忽略），Cargo 再通过 path 依赖或 [patch.crates-io] 使用。

| 目录 | 来源 | 产物 | 调用方 |
| --- | --- | --- | --- |
| tauri-plugin-decoration/prepare.ps1 / .sh | GitHub oovz/tauri-plugin-decoration 固定提交 | target/vendor/tauri-plugin-decoration | build/init、build/build-*、mml-gui/tauri、CI |
| sdl3-src/prepare.mjs | crates.io 的 sdl3-src 3.4.22（优先本机 registry，缺失时下载并校验；版本不符直接报错） | target/vendor/sdl3-src | 同上 |

Cargo 解析依赖图时就会读取这些 Cargo.toml，早于构建脚本运行。直接运行 cargo check 或 cargo tauri 前，需要先跑一次还原；构建脚本已经包含这一步。

## SDL 裁剪补丁

[sdl3-src/patches/sdl-trim.patch](sdl3-src/patches/sdl-trim.patch) 做了三件事：

1. 在 SDL/src/dynapi/SDL_dynapi.h 关闭 SDL_DYNAMIC_API。启动器静态链接 SDL，不需要运行时换库。
2. 在 SDL/CMakeLists.txt 中去掉 video、render、audio、gpu、camera、haptic、sensor、power，只保留实际使用的 joystick / gamepad / hidapi，并强制只编译静态库。
3. 新增 SDL/src/mml_stubs.c，为保留代码中会被引用、但运行时不会调用的 API 提供空实现。

Windows 上 exe 内的 SDL 体积从约 2.5 MB 降到约 0.9 MB，手柄功能不变。补丁已在 Windows、Linux 和 macOS 上验证；macOS 调试版的静态库从 8.1 MB 降到 3.9 MB。

## 固定版本

SDL 固定使用：sdl3 0.23.0、sdl3-sys 0.7.4（Cargo.lock 为 0.7.4+SDL-3.4.22）、sdl3-src 3.4.22。

根 Cargo.toml 的 sdl3 和 mml-core/mml-gamepad/Cargo.toml 的 sdl3-sys 都使用 = 精确版本约束；Cargo.lock 锁定下载校验和；prepare.mjs 的 PINNED_VERSION 再校验源码版本。任何一处对不上都会直接失败，不会自动跟新版本。

Windows x64 预发布构建已用这组版本验证。

## 显式升级 SDL

需要升级时手动改以下位置，不能只跑 cargo update：

1. 根 Cargo.toml：把 sdl3 的 =0.23.0 改成目标版本。
2. mml-core/mml-gamepad/Cargo.toml：把 sdl3-sys 的 =0.7.4 改成与 sdl3 配套的目标版本。
3. 本脚本 prepare.mjs：把 PINNED_VERSION 改成新的 SDL 源码版本，例如 3.4.22 → 新版本。
4. 执行 cargo update -p sdl3 -p sdl3-sys，确认 Cargo.lock 中 sdl3-sys 和 sdl3-src 版本。
5. 运行 node build/vendor/sdl3-src/prepare.mjs；补丁冲突时按新源码更新 sdl-trim.patch，保留 MML 标记。
6. 链接时报缺符号（Windows 常见为 LNK2019）时，把空实现补进 mml_stubs.c，再重新生成补丁。
