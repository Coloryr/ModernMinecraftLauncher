# 年度报告出图

这个页面用 [report.ts](../../src/windows/stats/report.ts) 画一张 2160×4120 的年度报告，支持亮色和暗色两套，用来检查排版或导出素材。底图、方块贴图和启动器图标都由后端图片源提供，与启动器实际使用的样式一致。

## 运行

需要两个终端：

```bash
cargo run -p mml-terrain-draw --example serve_report_assets
cd mml-vue && npm run dev
```

打开 http://localhost:1420/scripts/report-preview/index.html，默认是暗色；加 ?theme=Light 查看亮色。

导出 PNG 时用无头浏览器按 2160×4120 截图，例如：

```powershell
& "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --headless=new --disable-gpu --hide-scrollbars --user-data-dir=target/temp/edge-report --window-size=2160,4120 --force-device-scale-factor=1 --virtual-time-budget=30000 --screenshot=target/temp/report/report-dark.png "http://localhost:1420/scripts/report-preview/index.html?theme=Dark"
```

输出目录 target/temp/report/ 需要提前创建。

## 可配置项

- MML_REPORT_PORT：图片源端口，默认 1421。
- MML_RUN_DIR：运行目录，默认 target/debug/mml。
- MML_TEST_JAR：可选，指定客户端 jar。

底图与 settings_terrain_bg("report") 使用同一种子和参数；方块贴图取运行目录的 block2d，缺侧面时回退到顶面。页面空白时先确认图片源已启动、端口一致。修改 report.ts 后刷新页面即可，但要在启动器里再检查最终导出效果。
