# TASK

- [ ] 添加资源窗口：McMod 源出错时把 502 的整段 HTML 报文直接印在列表区（2026-12-06 记录）
  - 复现：添加资源 → 选 McMod 页签搜索 / 首次加载下载源，`https://api.coloryr.com/findmod` 返回 502
  - 现象：结果区一行红字「网络请求 … 失败: <html><head><title>502 Bad Gateway</title>…（状态码 502）」，压在背景图上，没有重试入口，也不是弹窗
  - 期望：mcmod信息获取失败直接跳过，不要报错
  - 涉及：`mml-vue/src/windows/add_resource/AddResourceWindow.vue`（`error` 状态与 `.load-error`）、`mml-core/mml-names/src/i18/{zh_cn,en_us}.rs` 的 HTTP 错误文案（响应体是否截断 / 去标签）、`mml-core/mml-net` 的错误构造
  - 顺带：添加整合包窗口的 `load-error` 也是内联一行，统一时一起看
- [ ] 第一组（资源类）窗口：右侧内容区需要叠一层底色
  - 现状：资源管理 / 资源收藏 / 方块列表的右栏在背景图与材质模式下是透的，只有空状态、行、分组头各自零散垫底，密集列表仍然透图
  - 期望：右栏内容区整体垫一层 `--bg`，与设置类的 `.tab-content` 同一口径；左栏保持 `--bg-side`、标题栏保持半透明
  - 涉及：`windows/resource/ResourceWindow.vue`（`.cat-content`）与 `resource.css` 里现存的 `html.has-bg` 规则、`windows/collect/CollectWindow.vue`（`.collect-body` / `.collect-content`）、`windows/block/BlockPanel.vue`（`.block-content`）
  - 收尾：垫底之后逐条核对原来的零散规则，能删的删，别叠成两层
- [ ] 第二组（项目浏览类）窗口：整体叠一层底色
  - 现状：添加资源 / 添加整合包在背景图与材质模式下整窗透明，只有筛选卡与项目卡片自带底色，列表空白、骨架行与分页区都透图
  - 期望：内容区整体垫一层 `--bg`（与设置类 `.tab-content` 同一口径），筛选卡与项目卡片仍在底色之上，标题栏保持半透明
  - 涉及：`AddResourceWindow.vue` 的 `.res-mode`、`ModpackMode.vue` 的 `.modpack-mode`（外层还有 `.modpack-body`）
  - 收尾：两个窗口写一份共享规则（`styles/parts/project-search.css` 或新建 parts），别各抄一遍；材质模式按 `--window-alpha` 折一层
