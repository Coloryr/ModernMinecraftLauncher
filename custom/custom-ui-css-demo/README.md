# custom-ui-css-demo：自定义 CSS

这个示例是「样式包」：把一个 zip 导入启动器，即可覆盖内置界面的外观。包根是 custom.css，可选带一个 custom.js 脚本。示例既覆盖主题色变量，也用 Vue 组件替换了实例启动按钮。

样式包可以安装多份，每份单独开关，启用的按列表顺序叠加。需要整页替换时看 [custom-ui-demo](../custom-ui-demo/README.md) 或 [custom-ui-html-demo](../custom-ui-html-demo/README.md)。

## 构建与导入

```bash
npm install
npm run pack         # 构建入口与样式，生成 custom-ui-css-demo.zip
```

在「设置 → 界面 → 样式包 → 导入样式包」选择 zip。

常用开发命令：

```bash
npm run controls                 # 列出可覆盖的控件
npm run controls -- --filter btn # 只看按钮相关
npm run controls -- --variables  # 列出 CSS 变量
npm run controls -- --pick       # 选择控件并生成覆盖骨架
```

控件清单来自 mml-vue 的全局样式文件；scoped 样式里的内部类名不在清单中。--variables 显示 --bg、--accent 等主题变量名称。

## 文件

| 文件 | 作用 |
| --- | --- |
| src/custom.css | 皮肤源码：覆盖主题色变量和替换按钮的样式，可使用 @apply |
| src/replace.ts | 入口函数：找到实例启动按钮并用 ctx.replace 挂载组件 |
| src/ReplaceButton.vue | 替换后的 Vue 按钮 |
| src/theme.css | Tailwind 入口，引入 mml-vue/tailwind.css |
| src/theme.json | 清单，type 为 css；打包时复制到包根 |
| scripts/pack.ts | 先 vite build，再打包 custom.js 与 custom.css |
| scripts/controls.ts | 开发工具：列控件、变量、生成骨架 |
| vite.config.ts | 入口以 IIFE 打包，Vue 映射到页面全局 __mmlVue |

scripts/ 与 src/ 不会直接进入 zip；src/theme.json 会复制为包根清单。根目录的 custom.css / custom.js 和 dist/ 都是构建产物，不提交。改样式改 src/custom.css。

## 示例做了什么

- 覆盖 --accent、--accent-hover、--accent-grad、--accent-soft、--accent-border，把默认蓝色换成青绿色。选择器带 [data-accent]，可覆盖 themes.css 的预设；用户自定义强调色走内联变量，优先级更高。
- src/replace.ts 找到 .launch-actions .launch-main-btn，把 ReplaceButton.vue 挂在旁边：原按钮隐藏，新按钮显示，点击时调用原按钮的 click()，启动逻辑仍由内置实现负责。

## Tailwind 与 Vue

src/theme.css 是 Tailwind 入口，src/custom.css 是示例自己的规则，两者编译进包根的 custom.css。可以在 custom.css 用：

```css
.mml-custom-launch {
  @apply inline-flex items-center gap-2 text-heading font-bold cursor-pointer;
}
```

颜色、字号、圆角映射到启动器主题变量；入口不含 preflight，避免重置内置界面。不用 Tailwind 时删除 theme.css 与 replace.ts 对它的引用。控件清单由 node mml-vue/scripts/gen-ui.ts 生成，不手抄。

custom.js 不包含 Vue，Vite 配置把 vue 标成 external，映射到页面全局 __mmlVue；mml-vue 在 main.ts 暴露同一份 Vue。ReplaceButton 通过 ctx.replace 挂载，组件样式由包根 custom.css 提供。

## 入口脚本契约

custom_ui_status 会返回每个启用样式包的 scriptUrl，mml-vue 以 classic script 插入页面。脚本同步注册入口：

```js
window.__mmlCustomCss.push((ctx) => {
  ctx.loadCss();
  const btn = ctx.select(".launch-actions .launch-main-btn");
  if (btn) ctx.replace(btn, { text: "开始冒险", className: "mml-custom-launch" });
});
```

入口在 app.mount("#app") 之后执行，可用：

- ctx.id：包 id，对应 custom_ui/css/<id>.zip。
- ctx.loadCss()：确保本包 custom.css 已加载，可重复调用。
- ctx.select(selector)：等价于 document.querySelector。
- ctx.replace(target, options)：text、className、style 直接修改原控件；component 与 props 会隐藏原控件并挂载 Vue 组件，此时 text 不生效。
- ctx.onCleanup(fn)：关闭、删除或替换脚本时执行，用来还原修改。

示例等实例列表异步渲染出启动按钮，所以用 MutationObserver 等待节点。脚本不能用 import / export，入口注册必须同步，否则 document.currentScript 已经变化，无法区分包。组件 scoped 样式若需要随包发布，要一起打进 CSS 并注入；示例直接把样式写在 custom.css。

## 依赖与打包

npm install 前会运行 scripts/deps.mjs：能找到仓库时链接 ../mml-vue 与 ../mml-ipc，否则浅克隆到 .mml-deps/repo。.mml-deps/ 是生成物，手动重建运行 npm run deps，克隆地址可用 MML_REPO_URL 修改。

npm run pack 的流程：Vite 把 replace.ts 与 ReplaceButton.vue 打成 IIFE dist/custom.js；复制到包根；从 src/theme.json 复制清单；与 custom.css 一起压成 custom-ui-css-demo.zip；删除临时的包根 custom.js、theme.json 和 dist。

## 包格式

zip 根目录需要 custom.css；theme.json 声明 type 为 css，可选 custom.js，图片、字体放子目录并用相对路径引用。整包只套一层文件夹也认，单份包有条目数和解压后大小上限。

## 注意

- 注入的 CSS 位于页面末尾，普通规则后写可以覆盖先写的；scoped 样式带 [data-v-xxx]，必要时提高选择器优先级。
- 颜色优先使用主题变量，避免只适配一种深浅色。
- 选择器依赖启动器 DOM；优先使用 styles/ 里的稳定类（.ui-btn、.field-*、.window-frame 等），升级后类名可能变化。
- 不要用 * 或 body > * 之类的大范围重置。
- 样式包只作用于启动器内置界面，不影响 iframe 中的主页或主题包。
- 入口脚本在页面主文档运行，清理函数中还原改过的 DOM。改完重新打包并导入验证。
