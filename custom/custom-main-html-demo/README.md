# custom-main-html-demo：HTML 自定义主页面

这个示例用普通 HTML 页面替换主窗口的主页内容区。启动器把页面放进 sandbox iframe 并注入 window.mml；标题栏、实例列表和其它窗口仍由启动器绘制。

适合完全自己画主页，或想使用其它前端技术栈的场景。想复用启动器的 Vue 控件见 [custom-main-demo](../custom-main-demo/README.md)。

## 构建与导入

不需要安装依赖：

```bash
npm run pack      # 将 src/ 压成自定义主页面 zip
```

在「设置 → 客户端设置 → 自定义主页面 → 导入」选择 custom-main-html-demo.zip 并启用。也可以直接打开 src/index.html 预览，没有 window.mml 时页面使用内置假数据。

## 示例功能

- 从 main_get_instances 获取实例列表，选中后调用 main_launch_game 启动。
- 订阅 launch-state、launch-error、game-exit，显示启动阶段和进度；订阅 instance-change 在实例变化后刷新列表。
- 通过 onTheme 获取主题，更新 html 的 data-mml-theme；预览模式提供主题切换按钮。
- 启动器不在时自动降级为预览模式。

## 接入方式

启动器通过 custom_home_status 获取页面入口。没有组件入口时，由 [CustomHomePage.vue](../../mml-vue/src/components/CustomHomePage.vue) 使用 sandbox="allow-scripts allow-forms allow-popups allow-modals" 的 iframe 加载页面，不授予 allow-same-origin。

页面由 [Rust 侧协议](../../mml-gui/src-tauri/src/windows/) 伺服，桥接脚本注入在 </head> 前，页面因此能取得 window.mml。包根同时存在 custom.js 时优先走组件回调，本示例只有 index.html。

页面与启动器是两个文档：不能访问宿主 DOM、cookie 或 localStorage。数据通过命令获取，更新通过事件订阅；请求自己的服务端时要允许跨域，iframe 的 Origin 为 null。

## Tailwind

src/tailwind.css 已预编译并随包发布，index.html 通过 link 引用，因此 npm run pack 不需要依赖。改了新的工具类后必须重新生成：

```bash
mkdir -p target/temp/tw-pre && cd target/temp/tw-pre
npm init -y && npm i -D tailwindcss @tailwindcss/cli mml-vue@file:../../../mml-vue
cat > main.css <<'EOF'
@layer theme, base, components, utilities;
@import "tailwindcss/theme.css" layer(theme) source(none);
@import "tailwindcss/utilities.css" layer(utilities) source(none);
@import "../../../mml-vue/src/styles/tailwind-tokens.css";
@source "../../../custom/custom-main-html-demo/src";
EOF
npx @tailwindcss/cli -i main.css -o out.css
cp out.css ../../../custom/custom-main-html-demo/src/tailwind.css
```

source(none) 关闭自动扫描，@source 只指向示例源码，产物较小。token 直接引用 mml-vue/src/styles/tailwind-tokens.css。

iframe 是独立文档，颜色类需要主题变量。index.html 的 head 监听 theme-tokens 消息，把收到的变量写到 :root 后 bg-card、text-dim 才生效；只写 flex、gap-* 等排版类不需要。消息格式见 [custom 根说明](../README.md#iframe-主题拿主题色)。

## 目录与修改

| 文件 | 作用 |
| --- | --- |
| src/index.html | 页面结构和包入口 |
| src/style.css | 深 / 浅两套配色和布局 |
| src/app.js | window.mml 接线：实例、启动、事件、主题 |
| src/theme.json | 清单，type 为 home，打包时复制到包根 |
| scripts/pack.mjs | 把 src/ 复制到包根并压 zip，零依赖 |

src/ 会全部进入 zip，图片等资源放进去用相对路径引用即可。文案和布局改 index.html；配色改 style.css 的 :root 和 [data-mml-theme="Light"]；数据与按钮逻辑改 app.js 的 loadInstances、launch。

## 包格式

zip 根目录需要 index.html；theme.json 声明 type 为 home；其余文件可改名或拆到子目录。不要使用 import / export（脚本按普通 script 加载），不要写 base 标签。整包只套一层文件夹也认；单份包有条目数和解压大小上限。同属自定义主页面的包只能装一份。

## 与组件路线的区别

| | custom-main-demo | 本示例 |
| --- | --- | --- |
| 包入口 | custom.js + custom.css | index.html |
| 渲染 | 在启动器页面挂 Vue 组件，可用 mml-vue 控件 | sandbox iframe 中的独立网页 |
| 技术栈 | Vue + Vite | 原生 HTML / CSS / JS，零依赖 |

## 注意

- window.mml 只在启动器里存在，直接打开页面时要准备兜底。
- 页面只铺满主页内容区，不绘制标题栏或窗口按钮。
- 可用事件：launch-state、launch-error、game-exit、game-log、instance-change、account-change。
- 改完重新 npm run pack，并在启动器导入新 zip 验证。
