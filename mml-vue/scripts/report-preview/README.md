# 年度报告出图

把 [report.ts](../../src/windows/stats/report.ts) 画到 2160×4120（与导出一致），亮色 / 暗色各出一张。
图片不走文件复制：底图、方块贴图、启动器图标都由后端图片源现取。

## 用法

```bash
# 1. 起后端图片源（首次会渲染底图，约几秒）
cargo run -p mml-terrain-draw --example serve_report_assets

# 2. 起前端（端口 1420 要空闲）
cd mml-vue && npm run dev
```

浏览器打开 `http://localhost:1420/scripts/report-preview/index.html`，
加 `?theme=Light` 看亮色；`?theme=Dark` 是默认。

要出 PNG 就用无头浏览器按 2160×4120 截图，例如：

```powershell
& "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --headless=new --disable-gpu --hide-scrollbars `
  --user-data-dir=target/temp/edge-report --window-size=2160,4120 --force-device-scale-factor=1 `
  --virtual-time-budget=30000 --screenshot=target/temp/report/report-dark.png `
  "http://localhost:1420/scripts/report-preview/index.html?theme=Dark"
```

## 后端图片源

`MML_REPORT_PORT`（默认 1421）、`MML_RUN_DIR`（默认 `target/debug/mml`）、`MML_TEST_JAR`。
底图与 `settings_terrain_bg("report")` 同种子同参数；方块贴图取运行目录的 `block2d`，
侧面缺图按应用同一规则回退顶面。