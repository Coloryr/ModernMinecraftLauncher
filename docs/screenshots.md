# 前端页面截图目录

`mml-vue` 把每个窗口与状态做成一个固定截图场景，另有一组控件预览页（`control-*`）。
每个场景都有独立名字，可以只渲染其中一张，不需要等整批跑完。

## 用法

```bash
cd mml-vue

# 只跑一张：名字就是下面的「图片」列
npm run shots -- --scene=main-group
npm run shots -- main-group

# 一次跑多张
npm run shots -- --scene=main-group,settings-ui

# 按前缀成组跑
npm run shots -- --only=settings
npm run shots -- --only=control

# 看全部名字 / 输出 Markdown 表
npm run shots -- --list
npm run shots -- --list=md

# 清空旧截图后整批重跑
npm run shots -- --clean
```

只跑部分场景时，输出目录里的其他截图会保留，可以逐张补齐；`--clean` 才会先清空。
浏览器默认用 Windows Edge，其他平台用 `--edge=<路径>` 指定；端口默认 1420，可用 `--port=` 改。
更多细节见 [`mml-vue/scripts/screenshot/README.md`](../mml-vue/scripts/screenshot/README.md)。

产物：

- `target/screens/<窗口>/<图片名>.png`：每个场景一张，按窗口 kind 分目录，视口见下表；
- `target/screens/index.html`：按窗口分组的索引页；
- `target/screens/report.json`：失败原因、页面错误、未 mock 的命令。

## 场景表

共 404 个场景，按窗口分组。
「窗口」列是页面的 `kind`，窗口族场景会自动带上实例参数，不需要在命令里另写；
控件场景的 `control` 是截图工具里的预览页，不是启动器窗口。

### 主窗口

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `main-group` | 主窗口 · 分组视图 | `main` | 920×600 |
| `main-global-search` | 主窗口 · 全局搜索（标题栏下拉，右侧 5 个按钮隐藏） | `main` | 920×600 |
| `main-global-search-modal` | 主窗口 · 全局搜索（弹窗） | `main` | 920×600 |
| `main-global-search-settings` | 主窗口 · 全局搜索（设置项下拉） | `main` | 920×600 |
| `main-global-search-instance` | 主窗口 · 全局搜索（实例） | `main` | 920×600 |
| `main-global-search-group` | 主窗口 · 全局搜索（分组） | `main` | 920×600 |
| `main-global-search-window-size` | 主窗口 · 全局搜索（实例设置 · 窗口大小） | `main` | 920×600 |
| `main-detail` | 主窗口 · 实例详情 | `main` | 920×600 |
| `main-detail-scroll` | 主窗口 · 实例详情 · 滚动 | `main` | 920×600 |
| `main-advanced` | 主窗口 · 实例设置 · 扩展参数 | `main` | 920×600 |
| `main-advanced-scroll` | 主窗口 · 实例设置 · 扩展参数 · 滚动 | `main` | 920×600 |
| `main-home` | 主窗口 · 主页 | `main` | 920×600 |
| `main-launching` | 主窗口 · 启动中 | `main` | 920×600 |
| `main-running` | 主窗口 · 运行中 | `main` | 920×600 |
| `main-empty` | 主窗口 · 空状态 | `main` | 920×600 |
| `main-ctx-menu` | 主窗口 · 右键菜单 | `main` | 920×600 |
| `main-rename-modal` | 主窗口 · 重命名弹窗 | `main` | 920×600 |
| `main-copy-modal` | 主窗口 · 复制弹窗 | `main` | 920×600 |
| `main-group-menu` | 主窗口 · 分组菜单 | `main` | 920×600 |
| `main-move-group` | 主窗口 · 转移分组 | `main` | 920×600 |
| `main-delete-group` | 主窗口 · 删除分组 | `main` | 920×600 |
| `main-multi-bar` | 主窗口 · 多选工具条 | `main` | 920×600 |
| `main-multi-delete` | 主窗口 · 批量删除 | `main` | 920×600 |
| `main-search-empty` | 主窗口 · 搜索 · 空状态 | `main` | 920×600 |
| `main-add-group-modal` | 主窗口 · 添加分组弹窗 | `main` | 920×600 |
| `main-java-missing` | 主窗口 · 启动缺少 Java | `main` | 920×600 |
| `main-first-run-lang` | 主窗口 · 首次启动 · 语言与窗口模式 | `main` | 920×600 |
| `main-first-run-old-data` | 主窗口 · 首次启动 · 发现旧数据 | `main` | 920×600 |
| `main-first-run-old-data-compat` | 主窗口 · 首次启动 · .minecraft 文件夹兼容 | `main` | 920×600 |
| `main-first-run-old-data-import` | 主窗口 · 首次启动 · .minecraft 导入模式 | `main` | 920×600 |
| `main-first-run-old-data-import-many` | 主窗口 · 首次启动 · 导入模式版本滚动 | `main` | 920×600 |
| `main-first-run-setup` | 主窗口 · 首次启动 · 主页面设置 | `main` | 920×600 |
| `main-first-run-finish` | 主窗口 · 首次启动 · 完成处理并询问重启 | `main` | 920×600 |
| `main-group-max` | 主窗口 · 分组 · 占满 | `main` | 920×600 |
| `main-multi-max` | 主窗口 · 多选 · 占满 | `main` | 920×600 |
| `main-launch` | 主窗口 · 点击启动（断言命令） | `main` | 920×600 |
| `main-delete-confirm` | 主窗口 · 删除 · 确认 | `main` | 920×600 |
| `main-create-group` | 主窗口 · 新建分组（断言命令） | `main` | 920×600 |
| `main-account-menu` | 主窗口 · 账户下拉 | `main` | 920×600 |
| `main-gamepad-popup` | 主窗口 · 手柄弹窗 | `main` | 920×600 |
| `main-download-indicator` | 主窗口 · 标题栏下载指示器 | `main` | 920×600 |
| `main-upgrade-overlay` | 主窗口 · 更新数据浮层 | `main` | 920×600 |
| `main-debugger` | 主窗口 · 使用调试器启动 | `main` | 920×600 |
| `main-icon-pick` | 主窗口 · 修改实例图标 · 截图范围 | `main` | 920×600 |
| `main-block-icon-clear` | 主窗口 · 移除方块图标 · 悬停入口 | `main` | 920×600 |
| `main-block-icon-clear-menu` | 主窗口 · 移除方块图标 · 右键菜单 | `main` | 920×600 |
| `main-modpack-update` | 主窗口 · 整合包有新版本 | `main` | 920×600 |
| `main-launch-check` | 主窗口 · 启动前检查 · 加载器 | `main` | 920×600 |
| `main-launch-check-memory` | 主窗口 · 启动前检查 · 内存 | `main` | 920×600 |
| `main-gamepad-asm` | 主窗口 · 手柄需要 ColorASM | `main` | 920×600 |
| `main-launch-command` | 主窗口 · 启动命令确认 | `main` | 920×600 |
| `main-autosave` | 主窗口 · 自动进入存档确认 | `main` | 920×600 |
| `main-account-lock` | 主窗口 · 账户被占用 | `main` | 920×600 |
| `main-launch-cancel` | 主窗口 · 同步服务器包时取消 | `main` | 920×600 |
| `main-server-pack-update` | 主窗口 · 服务器包有新版本 | `main` | 920×600 |
| `main-server-pack-mods` | 主窗口 · 选择要更新的模组 | `main` | 920×600 |
| `main-task-indicators` | 主窗口 · task · indicators | `main` | 920×600 |
| `main-stop-modal` | 主窗口 · 关闭运行中的游戏 | `main` | 920×600 |
| `main-close-ask` | 主窗口 · 退出启动器确认 | `main` | 920×600 |
| `main-home-bg` | 主窗口 · 主页 · 背景图 | `main` | 920×600 |

### 设置

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `settings-ui` | 设置 · 界面 | `settings` | 850×600 |
| `settings-global-search` | 设置 · 全局搜索（标题栏下拉） | `settings` | 850×600 |
| `settings-bg` | 设置 · 背景图 | `settings` | 850×600 |
| `settings-bg-copy-ask` | 设置 · 复制背景图确认 | `settings` | 850×600 |
| `settings-bg-copied` | 设置 · 背景图已复制（相对路径） | `settings` | 850×600 |
| `settings-java` | 设置 · Java | `settings` | 850×600 |
| `settings-network` | 设置 · 网络与下载 | `settings` | 850×600 |
| `settings-launch` | 设置 · 游戏启动 | `settings` | 850×600 |
| `settings-client` | 设置 · 客户端设置 | `settings` | 850×600 |
| `settings-client-icon` | 设置 · 客户端 · 程序图标 | `settings` | 850×600 |
| `settings-gamepad` | 设置 · 手柄 | `settings` | 850×600 |
| `settings-skin` | 设置 · 皮肤与头像 | `settings` | 850×600 |
| `settings-local` | 设置 · 本地文件 | `settings` | 850×600 |
| `settings-experimental` | 设置 · 实验性功能 | `settings` | 850×600 |
| `settings-search` | 设置 · 搜索 | `settings` | 850×600 |
| `settings-java-scanning` | 设置 · Java · 扫描中 | `settings` | 850×600 |
| `settings-reset-modal` | 设置 · 恢复默认弹窗 | `settings` | 850×600 |
| `settings-java-remove-all` | 设置 · Java · 删除全部 | `settings` | 850×600 |
| `settings-client-lock` | 设置 · 客户端设置 · 登录方式锁定 | `settings` | 850×600 |
| `settings-local-clear` | 设置 · 本地文件 · 清理确认 | `settings` | 850×600 |
| `settings-gamepad-new` | 设置 · 手柄 · 新建配置 | `settings` | 850×600 |
| `settings-custom-css` | 设置 · 界面 · 自定义样式包 | `settings` | 850×600 |
| `settings-save` | 设置 · 改动保存 | `settings` | 850×600 |
| `settings-gamepad-key` | 设置 · 手柄 · 选择按键 | `settings` | 850×600 |
| `settings-gamepad-action` | 设置 · 手柄 · 选择键盘 / 鼠标动作 | `settings` | 850×600 |
| `settings-gamepad-reset` | 设置 · 手柄 · 恢复默认键位 | `settings` | 850×600 |
| `settings-gamepad-delete` | 设置 · 手柄 · 删除配置 | `settings` | 850×600 |
| `settings-client-unlock` | 设置 · 解锁客户端设置 | `settings` | 850×600 |
| `settings-ui-bg` | 设置 · 界面 · 背景图 | `settings` | 850×600 |

### 资源管理

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `resource-mods` | 资源管理 · 模组 | `resource` | 800×510 |
| `resource-global-search` | 资源管理 · 全局搜索（标题栏下拉） | `resource` | 800×510 |
| `resource-mods-table` | 资源管理 · 模组 · 表格 | `resource` | 800×510 |
| `resource-packs` | 资源管理 · 资源包 | `resource` | 800×510 |
| `resource-saves` | 资源管理 · 存档 | `resource` | 800×510 |
| `resource-datapacks` | 资源管理 · 数据包 | `resource` | 800×510 |
| `resource-shaders` | 资源管理 · 光影 | `resource` | 800×510 |
| `resource-servers` | 资源管理 · 服务器 | `resource` | 800×510 |
| `resource-schematics` | 资源管理 · 投影 | `resource` | 800×510 |
| `resource-screenshots` | 资源管理 · 截图 | `resource` | 800×510 |
| `resource-empty` | 资源管理 · 空状态 | `resource` | 800×510 |
| `resource-mods-group-empty` | 资源管理 · 模组 · 分组 · 空状态 | `resource` | 800×510 |
| `resource-saves-empty` | 资源管理 · 存档 · 空状态 | `resource` | 800×510 |
| `resource-packs-empty` | 资源管理 · 资源包 · 空状态 | `resource` | 800×510 |
| `resource-shaders-empty` | 资源管理 · 光影 · 空状态 | `resource` | 800×510 |
| `resource-schematics-empty` | 资源管理 · 投影 · 空状态 | `resource` | 800×510 |
| `resource-servers-empty` | 资源管理 · 服务器 · 空状态 | `resource` | 800×510 |
| `resource-screenshots-empty` | 资源管理 · 截图 · 空状态 | `resource` | 800×510 |
| `resource-datapacks-empty` | 资源管理 · datapacks · 空状态 | `resource` | 800×510 |
| `resource-group-modal` | 资源管理 · 分组弹窗 | `resource` | 800×510 |
| `resource-mod-note` | 资源管理 · 模组 · 备注 | `resource` | 800×510 |
| `resource-auto-mark` | 资源管理 · 自动标记 | `resource` | 800×510 |
| `resource-row-menu` | 资源管理 · 行右键菜单 | `resource` | 800×510 |
| `resource-server-edit` | 资源管理 · 服务器 · 编辑 | `resource` | 800×510 |
| `resource-group-menu` | 资源管理 · 分组菜单 | `resource` | 800×510 |
| `resource-update-check` | 资源管理 · 更新检查 | `resource` | 800×510 |
| `resource-update-log` | 资源管理 · 更新记录 | `resource` | 800×510 |
| `resource-dep-test` | 资源管理 · 依赖检测 | `resource` | 800×510 |
| `resource-dep-test-scroll` | 资源管理 · 依赖检测 · 结果滚动（显示滚动条） | `resource` | 800×510 |
| `resource-dep-graph` | 资源管理 · 依赖图 | `resource` | 800×510 |
| `resource-server-add` | 资源管理 · 服务器 · 添加 | `resource` | 800×510 |
| `resource-export-modal` | 资源管理 · 导出弹窗 | `resource` | 800×510 |
| `resource-rename` | 资源管理 · 重命名 | `resource` | 800×510 |
| `resource-delete-confirm` | 资源管理 · 删除确认 | `resource` | 800×510 |
| `resource-mod-replace` | 资源管理 · 更换模组版本 | `resource` | 800×510 |
| `resource-mod-targets` | 资源管理 · 模组改写目标（Mixin / ASM） | `resource` | 800×510 |
| `resource-drop-conflict` | 资源管理 · 拖入重名（覆盖 / 跳过 / 重命名） | `resource` | 800×510 |
| `resource-save-edit` | 资源管理 · 编辑存档 | `resource` | 800×510 |
| `resource-schematic-detail` | 资源管理 · 结构文件详情 | `resource` | 800×510 |
| `resource-save-restore` | 资源管理 · 选择要还原的备份 | `resource` | 800×510 |
| `resource-mods-bg` | 资源管理 · 模组 · 背景图 | `resource` | 800×510 |

### 账户

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `account-loaded` | 账户 · 已加载 | `account` | 800×560 |
| `account-empty` | 账户 · 空状态 | `account` | 800×560 |
| `account-list` | 账户 · 列表视图 | `account` | 800×560 |
| `account-detail` | 账户 · 详情视图 | `account` | 800×560 |
| `account-list-no-match` | 账户 · 列表视图 · 无匹配 | `account` | 800×560 |
| `account-detail-no-match` | 账户 · 详情视图 · 无匹配 | `account` | 800×560 |
| `account-add` | 账户 · 添加 | `account` | 800×560 |
| `account-add-littleskin` | 账户 · 添加 · LittleSkin | `account` | 800×560 |
| `account-add-authlib` | 账户 · 添加 · 外置登录 | `account` | 800×560 |
| `account-add-invalid` | 账户 · 添加 · 未填用户名 | `account` | 800×560 |
| `account-add-invalid-authlib` | 账户 · 添加 · 未填服务器与账密 | `account` | 800×560 |
| `account-edit` | 账户 · 编辑 | `account` | 800×560 |
| `account-delete` | 账户 · 删除 | `account` | 800×560 |
| `account-relogin` | 账户 · 重新登录 | `account` | 800×560 |
| `account-oauth` | 账户 · 设备码登录 | `account` | 800×560 |
| `account-tooltip` | 账户 · 提示 | `account` | 800×560 |
| `account-context` | 账户 · 右键 | `account` | 800×560 |
| `account-oauth-xbox` | 账户 · 设备码登录 · Xbox | `account` | 800×560 |
| `account-oauth-xsts` | 账户 · 设备码登录 · XSTS | `account` | 800×560 |
| `account-oauth-token` | 账户 · 设备码登录 · 令牌交换 | `account` | 800×560 |
| `account-oauth-profile` | 账户 · 设备码登录 · 拉取档案 | `account` | 800×560 |
| `account-oauth-fail` | 账户 · 设备码登录 · 失败 | `account` | 800×560 |
| `account-skin` | 账户 · 皮肤 | `account` | 800×560 |
| `account-add-ok` | 账户 · 添加成功（断言命令） | `account` | 800×560 |
| `account-login-error` | 账户 · 登录失败 | `account` | 800×560 |
| `account-loaded-bg` | 账户 · 已加载 · 背景图 | `account` | 800×560 |

### 添加实例

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `add-new` | 添加实例 · 新建 | `add` | 780×585 |
| `add-archive` | 添加实例 · 压缩包 | `add` | 780×585 |
| `add-folder` | 添加实例 · 文件夹 | `add` | 780×585 |
| `add-online` | 添加实例 · 在线地址 | `add` | 780×585 |
| `add-cloud` | 添加实例 · 新建 · 未配置云同步服务器 | `add` | 780×585 |
| `add-cloud-instances` | 添加实例 · 云同步 · 云端实例列表 | `add` | 780×585 |
| `add-cloud-empty` | 添加实例 · 云同步 · 服务器上没有实例 | `add` | 780×585 |
| `add-cloud-loading` | 添加实例 · 云同步 · 读取中 | `add` | 780×585 |
| `add-cloud-error` | 添加实例 · 云同步 · 读取失败 | `add` | 780×585 |
| `add-new-loading` | 添加实例 · 新建 · 加载中 | `add` | 780×585 |
| `add-new-loaded` | 添加实例 · 新建 · 已加载 | `add` | 780×585 |
| `add-new-type-drop` | 添加实例 · 新建 · 类型下拉 | `add` | 780×585 |
| `add-new-group-drop` | 添加实例 · 新建分组下拉 | `add` | 780×585 |
| `add-new-version-loading` | 添加实例 · 新建 · 版本 · 加载中 | `add` | 780×585 |
| `add-new-version-loaded` | 添加实例 · 新建 · 版本 · 已加载 | `add` | 780×585 |
| `add-new-loader-version-loading` | 添加实例 · 新建 · 加载器 · 版本 · 加载中 | `add` | 780×585 |
| `add-new-loader-version-loaded` | 添加实例 · 新建 · 加载器 · 版本 · 已加载 | `add` | 780×585 |
| `add-new-empty-error` | 添加实例 · 新建 · 空状态 · 错误 | `add` | 780×585 |
| `add-new-version-error` | 添加实例 · 新建 · 版本 · 错误 | `add` | 780×585 |
| `add-archive-loading` | 添加实例 · 压缩包 · 加载中 | `add` | 780×585 |
| `add-archive-loaded` | 添加实例 · 压缩包 · 已加载 | `add` | 780×585 |
| `add-archive-empty-error` | 添加实例 · 压缩包 · 空状态 · 错误 | `add` | 780×585 |
| `add-archive-read-error` | 添加实例 · 压缩包读取失败 | `add` | 780×585 |
| `add-folder-confirm` | 添加实例 · 文件夹 · 确认 | `add` | 780×585 |
| `add-folder-loading` | 添加实例 · 文件夹 · 加载中 | `add` | 780×585 |
| `add-folder-loaded` | 添加实例 · 文件夹 · 已加载 | `add` | 780×585 |
| `add-folder-tree-loaded` | 添加实例 · 文件夹 · 目录树 · 已加载 | `add` | 780×585 |
| `add-folder-data-ask` | 添加实例 · 文件夹 · 复制资源与运行库 | `add` | 780×585 |
| `add-folder-scan-error` | 添加实例 · 文件夹扫描失败 | `add` | 780×585 |
| `add-folder-read-error` | 添加实例 · 文件夹读取失败 | `add` | 780×585 |
| `add-folder-empty-error` | 添加实例 · 文件夹 · 空状态 · 错误 | `add` | 780×585 |
| `add-online-optional-mods` | 添加实例 · 首次导入挑选可选模组 | `add` | 780×585 |
| `add-online-probing` | 添加实例 · 在线地址 · 探测中 | `add` | 780×585 |
| `add-online-loaded` | 添加实例 · 在线地址 · 已加载 | `add` | 780×585 |
| `add-online-error` | 添加实例 · 在线地址 · 错误 | `add` | 780×585 |
| `add-online-empty-error` | 添加实例 · 在线地址 · 空状态 · 错误 | `add` | 780×585 |
| `add-continue-modal` | 添加实例 · 继续安装弹窗 | `add` | 780×585 |
| `add-name-conflict-modal` | 添加实例 · 重名弹窗 | `add` | 780×585 |
| `add-pack-progress-modal` | 添加实例 · 整合包进度弹窗 | `add` | 780×585 |
| `add-resource-loaded` | 添加资源 · 搜索结果 | `add_resource` | 920×600 |
| `add-resource-loading` | 添加资源 · 加载中 | `add_resource` | 920×600 |
| `add-resource-error` | 添加资源 · 加载失败 | `add_resource` | 920×600 |
| `add-resource-detail` | 添加资源 · 项目详情 | `add_resource` | 920×600 |
| `add-resource-downloading` | 添加资源 · 下载中 | `add_resource` | 920×600 |
| `add-resource-save` | 添加资源 · 存档类型 | `add_resource` | 920×600 |
| `add-resource-save-pick` | 添加资源 · 选择存档 | `add_resource` | 920×600 |
| `add-resource-instance-pick` | 添加资源 · 选择实例 | `add_resource` | 920×600 |
| `add-resource-deps` | 添加资源 · 前置选择 | `add_resource` | 920×600 |
| `add-resource-deps-skip` | 添加资源 · 跳过前置确认 | `add_resource` | 920×600 |
| `add-new-bg` | 添加实例 · 新建 · 背景图 | `add` | 780×585 |
| `add-resource-bg` | 添加资源 · 背景图 | `add_resource` | 920×600 |

### 下载整合包

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `addmodpack` | 下载整合包 | `add_modpack` | 920×600 |
| `addmodpack-mcmod` | 下载整合包 · MC百科 | `add_modpack` | 920×600 |
| `addmodpack-detail` | 下载整合包 · 详情 | `add_modpack` | 920×600 |
| `addmodpack-manual` | 下载整合包 · 手动 | `add_modpack` | 920×600 |
| `addmodpack-unstar` | 下载整合包 · 取消收藏 | `add_modpack` | 920×600 |
| `addmodpack-loading` | 下载整合包 · 加载中 | `add_modpack` | 920×600 |
| `addmodpack-error` | 下载整合包 · 错误 | `add_modpack` | 920×600 |
| `addmodpack-install` | 下载整合包 · 安装 | `add_modpack` | 920×600 |
| `addmodpack-install-popup` | 下载整合包 · 安装进度弹窗 | `add_modpack` | 920×600 |
| `addmodpack-install-done` | 下载整合包 · 安装完成 | `add_modpack` | 920×600 |
| `addmodpack-files` | 下载整合包 · 文件 | `add_modpack` | 920×600 |
| `addmodpack-install-error` | 下载整合包 · 安装失败 | `add_modpack` | 920×600 |
| `addmodpack-bg` | 下载整合包 · 背景图 | `add_modpack` | 920×600 |

### 添加资源

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `add-resource` | 添加资源 · 默认页 | `add_resource` | 920×600 |

### 收藏

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `collect-loaded` | 收藏 · 已加载 | `collect` | 780×480 |
| `collect-group-pick` | 收藏 · 选中分组 | `collect` | 780×480 |
| `collect-group-empty` | 收藏 · 空分组 | `collect` | 780×480 |
| `collect-card-menu` | 收藏 · 卡片菜单 | `collect` | 780×480 |
| `collect-card-menu-group` | 收藏 · 卡片菜单 · 分组 | `collect` | 780×480 |
| `collect-remove-modal` | 收藏 · 移除弹窗 | `collect` | 780×480 |
| `collect-group-menu` | 收藏 · 分组菜单 | `collect` | 780×480 |
| `collect-drag-group` | 收藏 · 拖到分组 | `collect` | 780×480 |
| `collect-clear-modal` | 收藏 · 清空弹窗 | `collect` | 780×480 |
| `collect-delete-group-modal` | 收藏 · 删除分组弹窗 | `collect` | 780×480 |
| `collect-add-group-modal` | 收藏 · 添加分组弹窗 | `collect` | 780×480 |
| `collect-multi-select` | 收藏 · 多选模式 | `collect` | 780×480 |
| `collect-install-modal` | 收藏 · 安装确认弹窗 | `collect` | 780×480 |
| `collect-empty` | 收藏 · 空状态 | `collect` | 780×480 |
| `collect-add-to-group-modal` | 收藏 · 移动到分组 | `collect` | 780×480 |
| `collect-loaded-bg` | 收藏 · 已加载 · 背景图 | `collect` | 780×480 |

### 下载

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `download-loaded` | 下载 · 已加载 | `download` | 670×470 |
| `download-empty` | 下载 · 空状态 | `download` | 670×470 |
| `download-paused` | 下载 · 已暂停 | `download` | 670×470 |
| `download-stop-modal` | 下载 · 停止确认弹窗 | `download` | 670×470 |
| `download-pause` | 下载 · 暂停全部 | `download` | 670×470 |
| `download-failed` | 下载 · 有失败任务 | `download` | 670×470 |
| `download-loaded-bg` | 下载 · 已加载 · 背景图 | `download` | 670×470 |

### 已下载资源

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `downloaded-resources` | 已下载资源 · 列表 | `downloaded_resources` | 980×600 |
| `downloaded-resources-empty` | 已下载资源 · 空列表 | `downloaded_resources` | 980×600 |
| `downloaded-resources-no-match` | 已下载资源 · 搜索无结果 | `downloaded_resources` | 980×600 |
| `downloaded-resources-tidy` | 已下载资源 · 整理项目名进度 | `downloaded_resources` | 980×600 |
| `downloaded-resources-bg` | downloaded-resources · 背景图 | `downloaded_resources` | 980×600 |

### Java 下载

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `java-download` | Java 下载 · Adoptium 列表 | `java_download` | 700×420 |
| `java-download-zulu` | Java 下载 · Zulu 列表 | `java_download` | 700×420 |
| `java-download-openj9` | Java 下载 · OpenJ9 列表 | `java_download` | 700×420 |
| `java-download-foojay` | Java 下载 · Foojay 列表 | `java_download` | 700×420 |
| `java-download-liberica` | Java 下载 · Liberica 列表 | `java_download` | 700×420 |
| `java-download-custom` | Java 下载 · 自定义导入（解压后选 exe） | `java_download` | 700×420 |
| `java-download-required` | Java 下载 · 缺 Java 时预选版本 | `java_download` | 700×420 |
| `java-loading` | Java 下载 · 加载中 | `java_download` | 700×420 |
| `java-download-error` | Java 下载 · 获取列表失败 | `java_download` | 700×420 |
| `java-download-options-error` | Java 下载 · 获取选项失败 | `java_download` | 700×420 |
| `java-download-start` | Java 下载 · 点击下载（断言命令） | `java_download` | 700×420 |
| `java-download-empty` | Java 下载 · 无匹配 | `java_download` | 700×420 |
| `java-download-bg` | Java 下载 · Adoptium 列表 · 背景图 | `java_download` | 700×420 |

### 方块与物品

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `block-empty` | 方块与物品 · 空状态 | `block` | 770×560 |
| `block-rendered` | 方块与物品 · 已渲染 | `block` | 770×560 |
| `block-rendering` | 方块与物品 · 渲染中 | `block` | 770×560 |
| `block-error` | 方块与物品 · 错误 | `block` | 770×560 |
| `block-detail` | 方块与物品 · 详情 | `block` | 770×560 |
| `block-multi` | 方块与物品 · 多选 | `block` | 770×560 |
| `block-group-menu` | 方块与物品 · 分组菜单 | `block` | 770×560 |
| `block-new-group` | 方块与物品 · 新建分组 | `block` | 770×560 |
| `block-set-group` | 方块与物品 · 设置分组 | `block` | 770×560 |
| `block-group-menu-custom` | 方块与物品 · 分组菜单 · 自定义 | `block` | 770×560 |
| `block-group-rename` | 方块与物品 · 分组重命名 | `block` | 770×560 |
| `block-group-remove` | 方块与物品 · 移除分组 | `block` | 770×560 |
| `block-skin-add` | 方块与物品 · 添加皮肤 | `block` | 770×560 |
| `block-close-confirm` | 方块与物品 · 关闭确认 | `block` | 770×560 |
| `block-set-icon` | 方块与物品 · 设为实例图标 · 选实例 | `block` | 770×560 |
| `block-rendered-bg` | 方块与物品 · 已渲染 · 背景图 | `block` | 770×560 |

### 游戏日志

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `log` | 游戏日志 | `log` | 900×600 |
| `log-stop-modal` | 游戏日志 · 停止弹窗 | `log` | 900×600 |
| `log-crash-modal` | 游戏日志 · 崩溃分析 | `log` | 900×600 |
| `log-filter` | 游戏日志 · filter | `log` | 900×600 |
| `log-upload-modal` | 游戏日志 · 上传弹窗 | `log` | 900×600 |
| `log-analysis` | 游戏日志 · 崩溃分析 | `log` | 900×600 |
| `log-analysis-evidence` | 游戏日志 · 崩溃分析 · 日志证据 | `log` | 900×600 |
| `log-analysis-others` | 游戏日志 · 崩溃分析 · 其它发现 | `log` | 900×600 |
| `log-analysis-resized` | 游戏日志 · 崩溃分析 · 拖动调整分区 | `log` | 900×600 |
| `log-empty` | 日志 · 无输出 | `log` | 900×600 |
| `log-upload-done` | 游戏日志 · 上传完成 | `log` | 900×600 |
| `log-bg` | 游戏日志 · 背景图 | `log` | 900×600 |

### 导出实例

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `export` | 导出实例 | `export` | 800×640 |
| `export-meta-filled` | 导出实例 · 元数据已填 | `export` | 800×640 |
| `export-mods` | 导出实例 · 模组 | `export` | 800×640 |
| `export-curseforge` | 导出实例 · CurseForge | `export` | 800×640 |
| `export-curseforge-files` | 导出实例 · CurseForge · 文件 | `export` | 800×640 |
| `export-modrinth` | 导出实例 · Modrinth | `export` | 800×640 |
| `export-modrinth-mods` | 导出实例 · Modrinth · 模组 | `export` | 800×640 |
| `export-modrinth-files` | 导出实例 · Modrinth · 文件 | `export` | 800×640 |
| `export-mmc` | 导出实例 · MMC | `export` | 800×640 |
| `export-mmc-files` | 导出实例 · MMC · 文件 | `export` | 800×640 |
| `export-hmcl` | 导出实例 · HMCL | `export` | 800×640 |
| `export-hmcl-files` | 导出实例 · HMCL · 文件 | `export` | 800×640 |
| `export-progress` | 导出实例 · 进度 | `export` | 800×640 |
| `export-lock-warn` | 服务器包 · 实例 / 登录未锁住的提醒 | `server_pack` | 760×520 |
| `export-close-confirm` | 服务器包 · 导出中关窗确认 | `server_pack` | 760×520 |
| `export-bg` | 导出实例 · 背景图 | `export` | 800×640 |

### 联机大厅

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `lobby` | 联机大厅 | `lobby` | 780×600 |
| `lobby-verifying` | 联机大厅 · 账户验证中 | `lobby` | 780×600 |
| `lobby-verify-failed` | 联机大厅 · 账户验证失败 | `lobby` | 780×600 |
| `lobby-local-games` | 联机大厅 · 本地 · games | `lobby` | 780×600 |
| `lobby-terracotta` | 联机大厅 · terracotta | `lobby` | 780×600 |
| `lobby-waiting` | 联机大厅 · 等待中 | `lobby` | 780×600 |
| `lobby-room` | 联机大厅 · room | `lobby` | 780×600 |
| `lobby-error` | 联机大厅 · 错误 | `lobby` | 780×600 |
| `lobby-natfrp` | 联机大厅 · natfrp | `lobby` | 780×600 |
| `lobby-openfrp` | 联机大厅 · openfrp | `lobby` | 780×600 |
| `lobby-custom` | 联机大厅 · 自定义 | `lobby` | 780×600 |
| `lobby-custom-form` | 联机大厅 · 自定义 · form | `lobby` | 780×600 |
| `lobby-custom-advanced` | 联机大厅 · 自定义 · 扩展参数 | `lobby` | 780×600 |
| `lobby-process` | 联机大厅 · process | `lobby` | 780×600 |
| `lobby-mapping` | 联机大厅 · 映射大厅 | `lobby` | 780×600 |
| `lobby-bg` | 联机大厅 · 背景图 | `lobby` | 780×600 |

### 配置文件

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `config` | 配置文件 | `config` | 820×560 |
| `config-file` | 配置文件 · 文件 | `config` | 820×560 |
| `config-snbt` | 配置文件 · SNBT 语法高亮 | `config` | 820×560 |
| `config-js` | 配置文件 · JavaScript 语法高亮 | `config` | 820×560 |
| `config-tree` | 配置文件 · 目录树 | `config` | 820×560 |
| `config-nbt` | 配置文件 · NBT | `config` | 820×560 |
| `config-mca` | 配置文件 · MCA | `config` | 820×560 |
| `config-mca-chunk` | 配置文件 · MCA · 区块 | `config` | 820×560 |
| `config-image` | 配置文件 · 图片 | `config` | 820×560 |
| `config-hex` | 配置文件 · 十六进制 | `config` | 820×560 |
| `config-context` | 配置文件 · 右键 | `config` | 820×560 |
| `config-folder-context` | 配置文件 · 文件夹右键菜单 | `config` | 820×560 |
| `config-find-chunk` | 配置文件 · 查找实体 / 方块 | `config` | 820×560 |
| `config-bg` | 配置文件 · 背景图 | `config` | 820×560 |

### 服务器实例

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `server-instance` | 服务器实例 | `server_instance` | 860×500 |
| `server-instance-base` | 服务器实例 · 基础文件 | `server_instance` | 860×500 |
| `server-instance-base-archive` | 服务器实例 · 基础文件 · 网络压缩包 | `server_instance` | 860×500 |
| `server-instance-mods` | 服务器实例 · 模组 | `server_instance` | 860×500 |
| `server-instance-mods-group` | 服务器实例 · 模组 · 分组 | `server_instance` | 860×500 |
| `server-instance-mod-meta` | 服务器实例 · 模组 · 元数据 | `server_instance` | 860×500 |
| `server-instance-packs` | 服务器实例 · 资源包 | `server_instance` | 860×500 |
| `server-instance-packs-group` | 服务器实例 · 资源包 · 分组 | `server_instance` | 860×500 |
| `server-instance-configs` | 服务器实例 · 配置 | `server_instance` | 860×500 |
| `server-instance-once` | 服务器实例 · 一次更新 | `server_instance` | 860×500 |
| `server-instance-once-edit` | 服务器实例 · 一次更新 · 编辑条目 | `server_instance` | 860×500 |
| `server-instance-once-add` | 服务器实例 · 一次更新 · 添加条目 | `server_instance` | 860×500 |
| `server-instance-start` | 服务器实例 · 启动 | `server_instance` | 860×500 |
| `server-instance-result` | 服务器实例 · 生成完成 | `server_instance` | 860×500 |
| `server-instance-progress` | 服务器实例 · 进度 | `server_instance` | 860×500 |
| `server-instance-bg` | 服务器实例 · 背景图 | `server_instance` | 860×500 |

### 服务器包

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `server-pack` | 服务器包 | `server_pack` | 760×520 |
| `server-pack-filled` | 服务器包 · 已填充 | `server_pack` | 760×520 |
| `server-pack-instances` | 服务器包 · 实例多选 | `server_pack` | 760×520 |
| `server-pack-java` | 服务器包 · Java | `server_pack` | 760×520 |
| `server-pack-progress` | 服务器包 · 进度 | `server_pack` | 760×520 |
| `server-pack-done` | 服务器包 · 完成 | `server_pack` | 760×520 |
| `server-pack-error` | 服务器包 · 错误 | `server_pack` | 760×520 |
| `server-pack-bg` | 服务器包 · 背景图 | `server_pack` | 760×520 |

### 实例云同步

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `cloud-no-server` | 实例云同步 · 未添加服务器 | `cloud` | 880×600 |
| `cloud-no-instance` | 实例云同步 · 没有实例 | `cloud` | 880×600 |
| `cloud-create` | 实例云同步 · 创建 / 绑定云端实例 | `cloud` | 880×600 |
| `cloud-instance` | 实例云同步 · 实例页签 | `cloud` | 880×600 |
| `cloud-worlds` | 实例云同步 · 存档页签 | `cloud` | 880×600 |
| `cloud-mods` | 实例云同步 · 模组页签 | `cloud` | 880×600 |
| `cloud-loading` | 实例云同步 · 连接中 | `cloud` | 880×600 |
| `cloud-instance-bg` | 实例云同步 · 实例 · 背景图 | `cloud` | 880×600 |

### OpenList / OneDrive 文件源

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `openlist-no-server` | 文件源 · 未添加来源 | `openlist` | 780×520 |
| `openlist-browse` | 文件源 · 目录浏览 | `openlist` | 780×520 |
| `openlist-menu` | 文件源 · 菜单 | `openlist` | 780×520 |
| `openlist-mkdir` | 文件源 · mkdir | `openlist` | 780×520 |
| `openlist-loading` | 文件源 · 读取中 | `openlist` | 780×520 |
| `openlist-empty` | 文件源 · 空目录 | `openlist` | 780×520 |
| `openlist-error` | 文件源 · 读取失败 | `openlist` | 780×520 |
| `openlist-onedrive` | 文件源 · OneDrive 来源 | `openlist` | 780×520 |
| `openlist-download` | 文件源 · 下载进度 | `openlist` | 780×520 |
| `openlist-browse-bg` | 文件源 · 浏览目录 · 背景图 | `openlist` | 780×520 |

### 帮助

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `help` | 帮助 | `help` | 640×480 |
| `help-licenses` | 帮助 · 开源许可 | `help` | 640×480 |
| `help-services` | 帮助 · 第三方服务与平台 | `help` | 640×480 |
| `help-bg` | 帮助 · 背景图 | `help` | 640×480 |

### 统计

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `stats` | 统计 | `stats` | 780×600 |
| `stats-other` | 统计 · 其他 | `stats` | 780×600 |
| `stats-single-day` | 统计 · 单日 | `stats` | 780×600 |
| `stats-empty` | 统计 · 无数据 | `stats` | 780×600 |
| `stats-report` | 统计 · 年度游玩报告 | `stats` | 780×600 |
| `stats-bg` | 统计 · 背景图 | `stats` | 780×600 |

### 控件

| 图片 | 画面 | 窗口 | 视口 |
| --- | --- | --- | --- |
| `control-buttons` | 控件 · 按钮 | `control` | 1000×620 |
| `control-inputs` | 控件 · 输入框 | `control` | 1000×360 |
| `control-selects` | 控件 · 下拉框 | `control` | 1000×380 |
| `control-select-open` | 控件 · 下拉框 · 展开 | `control` | 1000×600 |
| `control-switches` | 控件 · 开关 | `control` | 1000×300 |
| `control-segmented` | 控件 · 分段切换 | `control` | 1000×380 |
| `control-steppers` | 控件 · 数字步进器 | `control` | 1000×300 |
| `control-search` | 控件 · 搜索框 | `control` | 1000×300 |
| `control-form` | 控件 · 表单行 | `control` | 1000×520 |
| `control-date` | 控件 · 日期选择 | `control` | 1000×340 |
| `control-date-open` | 控件 · 日期选择 · 展开 | `control` | 1000×620 |
| `control-modal` | 控件 · 弹窗 | `control` | 1000×700 |
| `control-collapse` | 控件 · 折叠面板 | `control` | 1000×380 |
| `control-tabs` | 控件 · 图标页签 | `control` | 1000×400 |
| `control-icons` | 控件 · 图标 | `control` | 1100×580 |
| `control-placeholders` | 控件 · 占位符图标 | `control` | 1000×580 |
