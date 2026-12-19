# ColorMC 迁移测试样本

这里是从真实 ColorMC 工作目录裁剪出的迁移测试样本，供 mml-gui/src-tauri/src/windows/colormc/ 的用例使用。样本来自 ColorMC 仓库 src/ColorMC.Launcher/bin/Debug/net10.0/colormc/，不要随手改数据来迎合测试。

## 保留的内容

- config.json、collect.json、count.dat、gui.json、window.json、cloud.json、frp.json、lock 等真实小文件。
- logs.log 只保留真实文件的前 64 KB，按字节截断并对齐到换行。
- minecraft/instances/ 下三个真实实例：1.12.2-Forge-14.23.5.2864、1.21.11-NeoForge-21.11.38-beta、26.1-NeoForge-26.1.0.19-beta。它们包含 game.json、launch.json、.minecraft/，部分实例带 guisetting.json、modfileinfo.json。

## 未搬运的内容

- download/（933 MB）、image/（223 MB）、block/（2346 个文件，6.2 MB）。
- minecraft/assets、minecraft/libraries、minecraft/versions（约 1.7 GB）。
- java/、tools/、frpc/、inputs/ 等空目录。

mods/ 和 .minecraft/.cache/jij/ 里的真实 jar 用同名 .jar.txt 占位文件代替，文件内记录原 jar 大小。被替换的 5 个 jar 包括 jei-1.21.11-neoforge-27.4.0.15.jar（1456 KB）、mixinextras-neoforge-0.5.0.jar（706 KB）、neoforge-coremods-21.11.38-beta.jar（14 KB）、mixinextras-neoforge-0.5.3.jar（709 KB）、neoforge-coremods-26.1.0.19-beta.jar（14 KB）。

## 注意

- 用例只读样本；移动模式相关用例会先复制到 target/temp 再操作。
- 样本里没有 auth.json。ColorMC 的账户文件位于 %LOCALAPPDATA%\ColorMC\auth.json，不随工作目录搬运，也不放真实令牌。

## 运行

```bash
cargo test -p mml-gui colormc
```

用例位于 src/windows/colormc/ 的 #[cfg(test)] 模块，共用 crate::test_support 的进程级 boot。临时目录使用 mml-testutil，位于仓库的 target/temp。
