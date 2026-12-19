# custom-ui-html-demo：HTML 整页主题

这个示例用一张独立 HTML 页面替换整个主窗口。启动器把页面放进铺满窗口的 sandbox iframe 并注入 window.mml，页面自己绘制标题栏、实例列表和启动按钮。不需要 Vue，也不需要构建。

## 构建与导入

不需要安装依赖：

```bash
npm run pack      # 将 src/ 压成 custom-ui-html-demo.zip
```

在「设置 → 界面 → 主题包 → 导入主题包」选择 zip 并启用。直接打开 src/index.html 可以用假数据预览；没有 window.mml 时启动按钮会降级，窗口按钮只弹提示。

## 示例功能

- 自绘标题栏：拖动、双击最大化、最小化 / 最大化 / 关闭都会调用启动器命令。
- main_get_instances 获取实例列表，选中后调用 main_launch_game 启动。
- 订阅 launch-state、launch-error、game-exit、instance-change，在启动阶段显示进度并刷新列表。
- 主题按钮修改 window_get_gui_config / window_save_gui_config 中的 theme，页面通过 html 的 data-mml-theme 跟随主题。

## 接入方式

mml-vue 启动时调用 initCustomUi() 拉取 custom_ui_status，取得 pageEntryUrl。[App.vue](../../mml-vue/src/App.vue) 在主窗口渲染 [CustomUiPage.vue](../../mml-vue/src/components/CustomUiPage.vue)，用 sandbox="allow-scripts allow-forms allow-popups allow-modals" 的 iframe 加载，不授予 allow-same-origin。

Rust 侧的 mml-ui 协议提供包内页面，并在 </head> 前注入桥接脚本。包根同时有 custom.js 时优先走组件回调，本示例只放 index.html。页面不能访问启动器 DOM、localStorage 或 cookie；需要数据时调用命令，需要更新时订阅事件。启动器只加载 custom_ui_status 给出的整页地址，没有临时 URL 参数。

## Tailwind 与主题变量

src/tailwind.css 是提交在仓库里的预编译产物，通过 link 引入，所以示例仍然零依赖。改了 Tailwind 类名必须重新生成，生成方式与 [custom-main-html-demo](../custom-main-html-demo/README.md#tailwind) 相同，只把 @source 和输出目录换成本示例的 custom/custom-ui-html-demo/src。

颜色类依赖主题变量，iframe 需要监听 head 中的 theme-tokens 消息并写入 :root；只写 flex、gap-* 等排版类不需要。消息格式见 [custom 根说明](../README.md#iframe-主题拿主题色)。

## 目录与修改

| 文件 | 作用 |
| --- | --- |
| src/index.html | 整页结构和包入口 |
| src/style.css | 深浅色和布局 |
| src/app.js | window.mml 接线：实例、启动、事件、窗口按钮 |
| src/tailwind.css | 预编译的 Tailwind 工具类 |
| src/theme.json | 清单，type 为 page，打包时复制到包根 |
| scripts/pack.mjs | 将 src/ 复制到包根并压 zip |

src/ 会全部进包，静态资源可放子目录。文案和布局改 index.html；配色改 style.css；数据和按钮改 app.js。包根需要 index.html 和 theme.json；不写 import / export 和 base 标签。整包只套一层目录也认，单份包有大小与条目数上限，同属主题包只能安装一份。

## 注意

- window.mml 只在启动器里存在，浏览器预览要自己兜底。
- 不要访问 document.cookie、localStorage、parent.document。
- 可用事件：launch-state、launch-error、game-exit、game-log、instance-change、account-change。
- 窗口关闭走启动器的确认流程。
- 改完重新 npm run pack 并重新导入。
