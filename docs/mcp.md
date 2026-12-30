# 本地 MCP 服务

M²L 启动器内置一个本地 MCP（Model Context Protocol）服务，让支持 Streamable HTTP 的 AI 助手 / MCP 客户端查询启动器数据并执行常用操作。

服务**只绑定 127.0.0.1**，使用随机 Bearer 令牌鉴权；默认关闭，关闭启动器后自动停止。

## 开启

1. 打开「设置 → 实验性功能 → 本地 MCP 服务」。
2. 打开「启用本地 MCP 服务」开关。
3. 需要时修改「监听端口」（1024–65535，默认 47821），点「应用」。端口被占用时设置页会显示错误原因，改端口后重试即可。
4. 复制「服务地址」与「访问令牌」填进 MCP 客户端。

「重置令牌」会立刻生成新令牌并重启监听，旧令牌马上失效。

服务配置单独存在运行目录的 `mcp.json`（`Enabled` / `Port` / `Token`），不会随普通设置保存被覆盖。

## 连接客户端

- 地址：`http://127.0.0.1:47821/mcp`（端口以设置页为准）
- 传输：MCP Streamable HTTP（`POST /mcp`，JSON-RPC 2.0，响应 `application/json`）
- 鉴权：每个请求带 `Authorization: Bearer <访问令牌>`
- 协议版本：`2025-06-18`（兼容 `2025-03-26` / `2024-11-05` 的 initialize 握手）

支持 HTTP 头配置的客户端一般这样填（字段名以客户端文档为准）：

```json
{
  "mcpServers": {
    "mml": {
      "type": "http",
      "url": "http://127.0.0.1:47821/mcp",
      "headers": {
        "Authorization": "Bearer <访问令牌>"
      }
    }
  }
}
```

Claude Code 命令行可写成：

```bash
claude mcp add --transport http mml http://127.0.0.1:47821/mcp --header "Authorization: Bearer <访问令牌>"
```

## 复制提示词

「设置 → 启动器功能 → 本地 MCP 服务」标题右侧有「复制提示词」按钮：会复制一段给 AI 助手的使用说明（包含工具清单与工作约定：先读状态、写操作前先征得同意、失败先读日志等）。把它粘贴到已接入本 MCP 服务的助手对话开头即可，令牌不会被复制进去。

## 工具一览

| 工具 | 类型 | 说明 |
| --- | --- | --- |
| `mml_status` | 只读 | 核心是否加载、启动器版本 / 通道、实例总数、运行中实例 |
| `mml_list_instances` | 只读 | 全部实例摘要：UUID、名称、版本、加载器、分组、目录、运行 / 启动 / 占用状态等 |
| `mml_get_instance` | 只读 | 单个实例完整信息 + 启动参数（代理密码、环境变量值会打码） |
| `mml_list_groups` | 只读 | 所有分组 |
| `mml_list_java` | 只读 | 已注册的 Java |
| `mml_list_mods` | 只读 | 扫描实例模组目录：名称、modid、版本、文件、启用状态、加载器等 |
| `mml_read_log` | 只读 | 读最新日志或指定日志 / 崩溃报告的末尾若干行（默认 100 行，最多 2000 行） |
| `mml_analyze_log` | 只读 | 用启动器内置分析器分析日志 / 崩溃报告 |
| `mml_launch_instance` | 动作 | 用启动器当前选中的账户在后台启动实例；可选直接进存档、强制继续、自动进存档、执行启动前后命令 |
| `mml_stop_instance` | 动作 | 请求停止运行中的实例（异步退出，和主窗口停止按钮同一路径） |
| `mml_enable_mod` / `mml_disable_mod` | 写入 | 按 `mml_list_mods` 返回的模组 UUID 启用 / 禁用模组 |
| `mml_update_instance` | 写入 | 改名称、分组、自动进存档、游戏语言、渲染器、日志编码；只改传入字段 |
| `mml_update_instance_args` | 写入 | 局部修改启动参数：内存上下限、跟随全局内存、GC、自定义 GC 参数、Java / 自定义 Java 路径、主类、附加 JVM / 游戏参数 |
| `mml_search_modpacks` | 只读 | 在 CurseForge / Modrinth 搜索整合包，返回 projectId、名称、简介、下载量等 |
| `mml_get_modpack_files` | 只读 | 列出整合包项目的文件 / 版本，拿到 fileId |
| `mml_install_modpack` | 动作 | 在后台安装在线整合包（新建实例），重名时自动改名；用 mml_get_modpack_status 查进度 |
| `mml_get_modpack_status` | 只读 | 整合包安装 / 升级任务快照：进度、完成 / 失败状态、新实例 UUID |
| `mml_search_resources` | 只读 | 搜索在线资源：模组 / 资源包 / 光影包 / 存档 / 数据包，返回 projectId |
| `mml_get_resource_files` | 只读 | 列出资源项目的文件 / 版本，拿到 fileId |
| `mml_install_resource` | 动作 | 后台下载并安装资源到实例（数据包要传 world 存档目录名） |
| `mml_list_resources` | 只读 | 列出实例资源：mod / resourcepack / shaderpack / save / datapack / schematic / screenshot / server |
| `mml_set_resourcepack_enabled` | 写入 | 启用 / 禁用资源包 |
| `mml_select_shaderpack` | 写入 | 选择当前光影包（file 传 null 关闭光影） |
| `mml_toggle_datapack` | 写入 | 切换指定存档下某个数据包的启用状态 |
| `mml_delete_resource` | 写入 | 删除资源（进回收站）：模组 / 资源包 / 光影包 / 存档 / 数据包 / 结构 / 截图 |
| `mml_debug_launch` | 动作 | 调试启动：JVM 远程调试端口（JDWP）、RenderDoc 或 Nsight Graphics |
| `mml_get_runtime_log` | 只读 | 读取运行中实例的实时内存日志；用 since=上次 nextOffset 增量轮询 |
| `mml_upload_log` | 动作 | 上传实例日志（默认最近修改的日志）到 mclo.gs，返回公开链接 |
| `mml_upload_launcher_log` | 动作 | 上传启动器自身日志到 mclo.gs，返回公开链接 |
| `mml_get_feedback_info` | 只读 | GitHub Issues 地址、版本 / 通道、反馈指引 |

| `mml_list_modpacks` | 只读 | 不带关键词浏览在线整合包（同 `mml_search_modpacks` 的筛选参数） |
| `mml_get_modpack_detail` | 只读 | 整合包项目详情：简介、正文（截断 12000 字）、作者、标签、截图数量 |
| `mml_get_resource_detail` | 只读 | 在线资源项目详情：简介、正文（截断 12000 字）、作者、标签、截图数量 |
| `mml_get_java_download_types` | 只读 | 列出 Java 下载搜索源 |
| `mml_get_java_download_options` | 只读 | 某 Java 源可选的类型 / 主版本 / 系统 / 架构 / 发行版 |
| `mml_list_java_downloads` | 只读 | 按条件列出可下载的 Java 包，拿 `uuid` |
| `mml_start_java_download` | 动作 | 按包 `uuid` 后台下载、解压并注册 Java |
| `mml_get_java_download_status` | 只读 | Java 下载 / 安装任务状态（阶段、进度、错误） |
| `mml_cancel_java_download` | 动作 | 取消 Java 下载任务 |
| `mml_scan_java` | 动作 | 扫描系统 Java、注册并返回 Java 列表 |
| `mml_scan_java_dir` | 动作 | 扫描指定目录下的 Java 并注册 |
| `mml_add_java` | 写入 | 手动添加一个 Java 可执行文件 |
### 说明

- 启动需要启动器里已经选中账户；没有账户、实例已运行、账户被其它实例占用等情况会返回启动器原本的错误。
- `mml_launch_instance` 只是把启动任务交出去，立即返回；用 `mml_list_instances` 的 `running` / `launching` 字段确认后续状态。
- `mml_update_instance` / `mml_update_instance_args` 写回原配置，下次启动生效；实例正在启动准备中时会被拒绝。
- 首版未暴露删除实例、新建实例等破坏性工具。

## 安全

- 只接受回环 Host 与本地 Origin（防 DNS rebinding），其余请求 403。
- 缺少或错误令牌返回 401；令牌可在设置页随时重置。
- `mml_get_instance` 等只读结果中代理密码与环境变量值以 `***` 返回。
- 写入类工具会直接修改本地实例配置 / 模组文件，请只把地址和令牌交给可信的客户端。
