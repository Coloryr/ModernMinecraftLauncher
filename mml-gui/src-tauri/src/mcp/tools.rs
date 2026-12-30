//! 本地 MCP 工具集合
//!
//! 每个工具把参数经 JSON Schema 约束后调用内核 / GUI 既有命令实现；
//! 只读工具直接查询，写工具复用启动器原本的写盘路径，不另起一套配置格式。

use async_trait::async_trait;
use mml_mcp::{CallResult, ToolDefinition, ToolHandler};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::AppHandle;
use uuid::Uuid;

use crate::dtos::InstanceArgsDto;
use crate::err_keys;

/// 问题反馈地址，与前端 lib/links.ts 的 ISSUES_URL 一致
const FEEDBACK_URL: &str = "https://github.com/Coloryr/ModernMinecraftLauncher/issues";

/// 把启动器内核与窗口命令适配成 MCP 工具的处理器
pub struct GuiMcpHandler {
    /// 发启动 / 停止事件与实例变更广播用的应用句柄
    app: AppHandle,
}

impl GuiMcpHandler {
    /// 绑定应用句柄
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }

    /// 启动器当前状态：核心是否加载、版本、实例数量与运行中实例
    async fn status(&self) -> Result<Value, String> {
        let build = serde_json::to_value(crate::build_info::app_build_info()).map_err(|e| e.to_string())?;
        let instances = crate::windows::main::query::instance::main_get_instances();
        let running: Vec<&str> = instances
            .iter()
            .filter(|item| item.running)
            .map(|item| item.uuid.as_str())
            .collect();
        Ok(json!({
            "coreLoaded": mml_core::get_state(),
            "version": build.get("version").cloned().unwrap_or(Value::Null),
            "channel": build.get("channel").cloned().unwrap_or(Value::Null),
            "instanceCount": instances.len(),
            "runningCount": running.len(),
            "runningInstanceUuids": running,
        }))
    }

    /// 列出全部实例的摘要
    async fn list_instances(&self) -> Result<Value, String> {
        let list = crate::windows::main::query::instance::main_get_instances();
        let instances: Vec<Value> = list.iter().map(instance_summary).collect();
        Ok(json!({"count": instances.len(), "instances": instances}))
    }

    /// 读取单个实例的完整信息与启动参数（敏感字段打码）
    async fn get_instance(&self, uuid: &str) -> Result<Value, String> {
        let list = crate::windows::main::query::instance::main_get_instances();
        let found = list
            .iter()
            .find(|item| item.uuid == uuid)
            .ok_or_else(|| err_keys::GAME_NOT_FOUND.to_string())?;
        let info = serde_json::to_value(found).map_err(|e| e.to_string())?;
        let args = crate::windows::main::args::core_instance(uuid)
            .map(|core| {
                let obj = core.instance.read().unwrap();
                args_view(&crate::windows::main::args::args_from_core(&obj))
            })
            .unwrap_or(Value::Null);
        Ok(json!({"instance": info, "launchArgs": args}))
    }

    /// 列出所有分组
    async fn list_groups(&self) -> Result<Value, String> {
        let list = crate::windows::main::query::instance::main_get_groups();
        serde_json::to_value(list).map_err(|e| e.to_string())
    }

    /// 列出已注册的 Java
    async fn list_java(&self) -> Result<Value, String> {
        let list = crate::windows::main::query::instance::java_list();
        serde_json::to_value(list).map_err(|e| e.to_string())
    }

    /// 读取实例模组目录的扫描结果
    async fn list_mods(&self, uuid: &str) -> Result<Value, String> {
        let id = Uuid::parse_str(uuid).map_err(|_| err_keys::UUID.to_string())?;
        let instance = mml_game::get_instance(&id).ok_or_else(|| err_keys::GAME_NOT_FOUND.to_string())?;
        let setting = instance.read().unwrap().clone();
        let list = setting.read_mod(false, None).await;
        let mut enabled = 0usize;
        let mut mods = Vec::with_capacity(list.len());
        for item in &list {
            if !item.disable {
                enabled += 1;
            }
            let first = item.info.first();
            let file = item
                .file
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            mods.push(json!({
                "uuid": item.uuid.to_string(),
                "file": file,
                "name": first.map(|info| info.name.clone()).unwrap_or_default(),
                "modId": first.map(|info| info.mod_id.clone()).unwrap_or_default(),
                "version": first.and_then(|info| info.version.clone()),
                "author": first.map(|info| info.author.join(", ")).unwrap_or_default(),
                "loaders": first.map(|info| info.loaders.id().to_string()).unwrap_or_default(),
                "enabled": !item.disable,
                "failed": item.fail,
                "coremod": item.core,
                "nestedCount": item.jar_in_jar.len(),
            }));
        }
        Ok(json!({
            "total": list.len(),
            "enabled": enabled,
            "disabled": list.len() - enabled,
            "mods": mods,
        }))
    }

    /// 读取实例最新日志（或指定日志文件）的末尾若干行
    async fn read_log(&self, args: ReadLogArgs) -> Result<Value, String> {
        let files = crate::windows::log::read::log_get_files(args.uuid.clone())?;
        if files.is_empty() {
            return Ok(json!({"files": [], "lines": [], "totalLines": 0}));
        }
        let file = match args.file {
            Some(path) => path,
            None => newest_file(&files).ok_or_else(|| err_keys::FILE_NOT_FOUND.to_string())?,
        };
        let lines = crate::windows::log::read::log_read_file(args.uuid.clone(), file.clone())?;
        let total = lines.len();
        let take = args.tail.unwrap_or(100).clamp(1, 2000) as usize;
        let text: Vec<String> = lines
            .iter()
            .skip(total.saturating_sub(take))
            .map(|line| format!("{} [{}] {}", line.time, line.level, line.text))
            .collect();
        Ok(json!({
            "file": file,
            "availableFiles": files,
            "totalLines": total,
            "returnedLines": text.len(),
            "lines": text,
        }))
    }

    /// 用内核分析器分析指定 / 最新日志或崩溃报告
    async fn analyze_log(&self, args: ReadLogArgs) -> Result<Value, String> {
        let files = crate::windows::log::read::log_get_files(args.uuid.clone())?;
        if files.is_empty() {
            return Err("该实例还没有日志文件".to_string());
        }
        let file = match args.file {
            Some(path) => path,
            None => newest_file(&files).ok_or_else(|| err_keys::FILE_NOT_FOUND.to_string())?,
        };
        let report = crate::windows::log::read::log_analyze(args.uuid.clone(), file)?;
        serde_json::to_value(report).map_err(|e| e.to_string())
    }

    /// 按 UUID 找实例，切换启用中的模组；与资源管理窗口共用同一条命令实现
    async fn toggle_mod(&self, name: &str, args: UuidModArgs) -> Result<Value, String> {
        let result = match name {
            "mml_enable_mod" => {
                crate::windows::resource::mods::actions::resource_mod_enable(args.uuid.clone(), args.mod_uuid.clone()).await?
            }
            _ => {
                crate::windows::resource::mods::actions::resource_mod_disable(args.uuid.clone(), args.mod_uuid.clone()).await?
            }
        };
        serde_json::to_value(result).map_err(|e| e.to_string())
    }

    /// 启动指定实例：立即交给后台任务，与主窗口启动按钮共用 main_launch_game
    async fn launch(&self, args: LaunchArgs) -> Result<Value, String> {
        crate::windows::main::launch::main_launch_game(
            self.app.clone(),
            args.uuid.clone(),
            args.world,
            args.force,
            args.auto_save,
            None,
            None,
            args.run_commands,
            None,
            None,
            None,
        )
        .await?;
        Ok(json!({
            "accepted": true,
            "uuid": args.uuid,
            "note": "Game launch runs in the background; query mml_list_instances or mml_status for running/launching state.",
        }))
    }

    /// 请求停止实例；和主窗口停止按钮共用 main_stop_game
    async fn stop(&self, uuid: &str) -> Result<Value, String> {
        crate::windows::main::launch::main_stop_game(uuid.to_string())?;
        let running = Uuid::parse_str(uuid).map(|id| mml_game::is_running(&id)).unwrap_or(false);
        Ok(json!({"requested": true, "uuid": uuid, "running": running}))
    }

    /// 更新实例名称 / 分组 / 自动进存档 / 语言 / 渲染器 / 日志编码
    async fn update_instance(&self, args: UpdateInstanceArgs) -> Result<Value, String> {
        let id = Uuid::parse_str(&args.uuid).map_err(|_| err_keys::UUID.to_string())?;
        let instance = mml_game::get_instance(&id).ok_or_else(|| err_keys::GAME_NOT_FOUND.to_string())?;
        if crate::windows::main::launch_gate::is_launching(id) {
            return Err(err_keys::INSTANCE_BUSY.to_string());
        }
        if let Some(name) = &args.name {
            let name = name.trim();
            if !name.is_empty() && instance.read().unwrap().name != name {
                mml_game::rename_instance(&id, name).map_err(|e| e.to_string())?;
            }
        }
        if let Some(group) = &args.group {
            mml_game::move_group(vec![id], crate::windows_manager::parse_group_id(Some(group.clone())));
        }
        let mut obj = instance.write().unwrap();
        if let Some(value) = &args.auto_save {
            let value = value.trim();
            obj.auto_save = (!value.is_empty()).then(|| value.to_string());
        }
        if let Some(value) = &args.lang {
            let value = value.trim();
            let value = (!value.is_empty()).then_some(value);
            obj.set_minecraft_option("lang", value).map_err(|e| e.to_string())?;
        }
        if let Some(value) = &args.renderer {
            let value = crate::windows::main::instance::renderer_of(value);
            obj.set_minecraft_option(crate::windows::main::instance::RENDERER_KEY, Some(value))
                .map_err(|e| e.to_string())?;
        }
        if let Some(value) = &args.log_encoding {
            obj.encoding = match value.as_str() {
                "gbk" => mml_game::launcher::LogEncoding::GBK,
                _ => mml_game::launcher::LogEncoding::UTF8,
            };
        }
        obj.save();
        drop(obj);
        crate::windows::main::emit_instance_change(&self.app, "edit");
        Ok(json!({"updated": true, "uuid": args.uuid}))
    }

    /// 局部更新实例启动参数（内存 / GC / Java / JVM 参数等），其余字段保持原值
    async fn update_instance_args(&self, args: UpdateArgs) -> Result<Value, String> {
        let id = Uuid::parse_str(&args.uuid).map_err(|_| err_keys::UUID.to_string())?;
        let instance = mml_game::get_instance(&id).ok_or_else(|| err_keys::GAME_NOT_FOUND.to_string())?;
        if crate::windows::main::launch_gate::is_launching(id) {
            return Err(err_keys::INSTANCE_BUSY.to_string());
        }
        let mut obj = instance.write().unwrap();
        let mut current = crate::windows::main::args::args_from_core(&obj);
        if let Some(memory_inherit) = args.memory_inherit {
            current.memory_inherit = memory_inherit;
        }
        if let Some(memory) = args.memory {
            if memory < 0 {
                return Err("memory must be a positive number in MB".to_string());
            }
            current.memory = memory;
            if args.memory_inherit.is_none() {
                current.memory_inherit = false;
            }
        }
        if let Some(min_memory) = args.min_memory {
            if min_memory < 0 {
                return Err("minMemory must be a positive number in MB".to_string());
            }
            current.min_memory = min_memory;
            if args.memory_inherit.is_none() {
                current.memory_inherit = false;
            }
        }
        if let Some(gc) = args.gc {
            if !matches!(gc.as_str(), "auto" | "g1gc" | "zgc" | "none" | "custom") {
                return Err("gc must be auto, g1gc, zgc, none or custom".to_string());
            }
            current.gc = gc;
        }
        if let Some(value) = args.gc_custom {
            current.gc_custom = value;
        }
        if let Some(value) = args.java_name {
            current.java_name = value;
        }
        if let Some(value) = args.java_path {
            current.java_path = value;
        }
        if let Some(value) = args.main_class {
            current.main_class = value;
        }
        if let Some(value) = args.jvm_args {
            current.jvm_args = value;
        }
        if let Some(value) = args.game_args {
            current.game_args = value;
        }
        crate::windows::main::args::apply_args_to_core(&mut obj, &current);
        obj.save();
        let view = args_view(&crate::windows::main::args::args_from_core(&obj));
        drop(obj);
        crate::windows::main::emit_instance_change(&self.app, "edit");
        Ok(json!({"updated": true, "uuid": args.uuid, "launchArgs": view}))
    }

    // ==================== 在线整合包 ====================

    /// 搜索在线整合包
    async fn search_modpacks(&self, args: SearchModpacksArgs) -> Result<Value, String> {
        let page = args.page.unwrap_or(0);
        let source = normalize_source(args.source.as_deref().unwrap_or("curseforge"))?;
        let sort = args.sort.unwrap_or_else(|| default_sort(&source).to_string());
        let dto = crate::windows::add_modpack::search::list_projects(
            source.clone(),
            page,
            sort,
            args.category,
            args.query,
            args.version,
        )
        .await?;
        let items: Vec<Value> = dto.items.iter().map(project_item_view).collect();
        Ok(json!({
            "source": source,
            "page": page,
            "count": dto.count,
            "hasMore": (page as u64 + 1) * 20 < dto.count,
            "items": items,
        }))
    }

    /// 列出整合包项目的文件 / 版本，拿到可下载的 fileId
    async fn get_modpack_files(&self, args: ProjectFileArgs) -> Result<Value, String> {
        let source = normalize_source(&args.source)?;
        let page = args.page.unwrap_or(0);
        let dto = crate::windows::add_modpack::detail::add_modpack_file(
            source,
            args.project_id,
            page,
            args.version,
        )
        .await?;
        Ok(file_list_view(&dto, page))
    }

    /// 在后台安装在线整合包（无窗口重名确认：冲突时自动改名）
    async fn install_modpack(&self, args: InstallModpackArgs) -> Result<Value, String> {
        let source = normalize_source(&args.source)?;
        crate::windows::add_modpack::install::install_online(
            self.app.clone(),
            source.clone(),
            args.project_id.clone(),
            args.file_id.clone(),
            args.group,
            None,
        )
        .await?;
        Ok(json!({
            "accepted": true,
            "source": source,
            "projectId": args.project_id,
            "fileId": args.file_id,
            "note": "The modpack install task runs in the background. Poll mml_get_modpack_status for progress and the resulting instanceUuid."
        }))
    }

    /// 当前整合包安装 / 升级任务的状态
    async fn get_modpack_status(&self) -> Result<Value, String> {
        let status = crate::windows::add_modpack::install::add_modpack_status(self.app.clone()).await?;
        let tasks: Vec<Value> = status
            .tasks
            .iter()
            .map(|task| {
                json!({
                    "uuid": task.uuid,
                    "source": task.source,
                    "projectId": task.pid,
                    "fileId": task.fid,
                    "name": task.name,
                    "kind": task.kind,
                    "state": task.state,
                    "now": task.now,
                    "total": task.total,
                    "subText": task.sub_text,
                    "subNow": task.sub_now,
                    "subTotal": task.sub_total,
                    "done": task.done,
                    "failed": task.failed,
                    "cancelled": task.cancelled,
                    "error": task.error,
                    "instanceUuid": task.instance_uuid,
                })
            })
            .collect();
        Ok(json!({"windowOpen": status.window_open, "tasks": tasks}))
    }

    // ==================== 在线资源 ====================

    /// 搜索在线资源项目
    async fn search_resources(&self, args: SearchResourcesArgs) -> Result<Value, String> {
        let page = args.page.unwrap_or(0);
        let source = normalize_source(args.source.as_deref().unwrap_or("curseforge"))?;
        let file_type = normalize_file_type(&args.file_type)?;
        let sort = args.sort.unwrap_or_else(|| default_sort(&source).to_string());
        let dto = crate::windows::add_resource::list::search::add_resource_list(
            args.uuid.clone(),
            source.clone(),
            file_type.clone(),
            page,
            sort,
            args.category,
            args.query,
            args.version,
            args.loader,
        )
        .await?;
        let items: Vec<Value> = dto.items.iter().map(project_item_view).collect();
        Ok(json!({
            "uuid": args.uuid,
            "source": source,
            "fileType": file_type,
            "page": page,
            "count": dto.count,
            "hasMore": (page as u64 + 1) * 20 < dto.count,
            "items": items,
        }))
    }

    /// 列出资源项目的文件 / 版本
    async fn get_resource_files(&self, args: ResourceFileArgs) -> Result<Value, String> {
        let source = normalize_source(&args.source)?;
        let file_type = normalize_file_type(&args.file_type)?;
        let page = args.page.unwrap_or(0);
        let dto = crate::windows::add_resource::list::detail::add_resource_file(
            args.uuid,
            source,
            args.project_id,
            file_type,
            page,
            args.version,
            args.loader,
        )
        .await?;
        Ok(file_list_view(&dto, page))
    }

    /// 下载并安装资源到实例（立即返回，由启动器下载器在后台完成）
    async fn install_resource(&self, args: InstallResourceArgs) -> Result<Value, String> {
        let source = normalize_source(&args.source)?;
        let file_type = normalize_file_type(&args.file_type)?;
        crate::windows::add_resource::download::add_resource_download(
            self.app.clone(),
            args.uuid.clone(),
            source.clone(),
            args.project_id.clone(),
            args.file_id.clone(),
            file_type.clone(),
            args.world.clone(),
        )
        .await?;
        Ok(json!({
            "accepted": true,
            "uuid": args.uuid,
            "source": source,
            "fileType": file_type,
            "projectId": args.project_id,
            "fileId": args.file_id,
            "note": "Download runs in the background; use mml_list_resources to verify the installed entry after it finishes."
        }))
    }

    /// 列出实例的各类资源：模组、资源包、光影包、存档、数据包、结构、截图、服务器
    async fn list_resources(&self, args: ListResourcesArgs) -> Result<Value, String> {
        let kind = args.kind.trim().to_ascii_lowercase();
        match kind.as_str() {
            "mod" | "mods" => {
                let mods = self.list_mods(&args.uuid).await?;
                Ok(json!({
                    "kind": "mod",
                    "total": mods["total"],
                    "enabled": mods["enabled"],
                    "disabled": mods["disabled"],
                    "items": mods["mods"],
                }))
            }
            "resourcepack" | "resourcepacks" => {
                let lang = args.lang.unwrap_or_else(|| {
                    mml_names::get_lang(crate::gui_config::locale()).to_string()
                });
                let list = crate::windows::resource::packs::resource_list_resourcepacks(args.uuid.clone(), lang).await?;
                Ok(resource_list_view("resourcepack", &list)?)
            }
            "shaderpack" | "shaderpacks" | "shader" => {
                let list = crate::windows::resource::shaders::resource_list_shaderpacks(args.uuid.clone()).await?;
                Ok(resource_list_view("shaderpack", &list)?)
            }
            "save" | "saves" => {
                let list = crate::windows::resource::saves::resource_list_saves(args.uuid.clone()).await?;
                Ok(resource_list_view("save", &list)?)
            }
            "datapack" | "datapacks" => {
                let world = args
                    .world
                    .clone()
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| "world (save directory name) is required for datapacks; take it from mml_list_resources kind=save".to_string())?;
                let list = crate::windows::resource::datapacks::resource_list_datapacks(args.uuid.clone(), world).await?;
                Ok(resource_list_view("datapack", &list)?)
            }
            "schematic" | "schematics" => {
                let list = crate::windows::resource::schematics::resource_list_schematics(args.uuid.clone()).await?;
                Ok(resource_list_view("schematic", &list)?)
            }
            "screenshot" | "screenshots" => {
                let list = crate::windows::resource::screenshots::resource_list_screenshots(args.uuid.clone())?;
                Ok(resource_list_view("screenshot", &list)?)
            }
            "server" | "servers" => {
                let list = crate::windows::resource::servers::resource_list_servers(args.uuid.clone())?;
                Ok(resource_list_view("server", &list)?)
            }
            _ => Err("kind must be one of: mod, resourcepack, shaderpack, save, datapack, schematic, screenshot, server".to_string()),
        }
    }

    /// 启用 / 禁用资源包
    async fn set_resourcepack_enabled(&self, args: SetResourcepackEnabledArgs) -> Result<Value, String> {
        if args.enabled {
            crate::windows::resource::packs::resource_resourcepack_enable(args.uuid.clone(), args.file.clone()).await?;
        } else {
            crate::windows::resource::packs::resource_resourcepack_disable(args.uuid.clone(), args.file.clone()).await?;
        }
        Ok(json!({"updated": true, "file": args.file, "enabled": args.enabled}))
    }

    /// 选择当前光影包；file 为 null / 空串时关闭光影
    async fn select_shaderpack(&self, args: SelectShaderpackArgs) -> Result<Value, String> {
        let file = args.file.filter(|value| !value.is_empty());
        crate::windows::resource::shaders::resource_shader_set(args.uuid.clone(), file.clone()).await?;
        Ok(json!({"selected": file}))
    }

    /// 切换一个数据包的启用状态
    async fn toggle_datapack(&self, args: ToggleDatapackArgs) -> Result<Value, String> {
        crate::windows::resource::datapacks::resource_datapack_toggle(args.uuid.clone(), args.world.clone(), args.name.clone()).await?;
        Ok(json!({"toggled": true, "world": args.world, "name": args.name}))
    }

    /// 删除一个资源条目（模组 / 资源包 / 光影包 / 存档 / 数据包 / 结构 / 截图），文件进回收站
    async fn delete_resource(&self, args: DeleteResourceArgs) -> Result<Value, String> {
        let kind = args.kind.trim().to_ascii_lowercase();
        let uuid = args.uuid.clone();
        let target = args.target.clone();
        match kind.as_str() {
            "mod" => {
                crate::windows::resource::mods::actions::resource_delete_mod(uuid, target.clone()).await?;
            }
            "resourcepack" => {
                crate::windows::resource::packs::resource_delete_resourcepack(uuid, target.clone()).await?;
            }
            "shaderpack" => {
                crate::windows::resource::shaders::resource_delete_shaderpack(uuid, target.clone()).await?;
            }
            "screenshot" => {
                crate::windows::resource::screenshots::resource_delete_screenshot(uuid, target.clone()).await?;
            }
            "schematic" => {
                crate::windows::resource::schematics::resource_delete_schematic(uuid, target.clone()).await?;
            }
            "save" => {
                crate::windows::resource::saves::resource_delete_save(uuid, target.clone()).await?;
            }
            "datapack" => {
                let world = args
                    .world
                    .clone()
                    .ok_or_else(|| "world (save directory name) is required for deleting a datapack".to_string())?;
                crate::windows::resource::datapacks::resource_datapack_delete(uuid, world, target.clone()).await?;
            }
            _ => return Err("kind must be one of: mod, resourcepack, shaderpack, save, datapack, schematic, screenshot".to_string()),
        }
        Ok(json!({"deleted": true, "kind": kind, "target": target}))
    }

    // ==================== 调试启动 ====================

    /// 带调试选项启动实例：JVM 远程调试端口 / RenderDoc / Nsight Graphics
    async fn debug_launch(&self, args: DebugLaunchArgs) -> Result<Value, String> {
        let renderdoc = args.renderdoc.unwrap_or(false);
        let nsight = args.nsight.unwrap_or(false);
        if args.jvm_debug_port.is_none() && !renderdoc && !nsight {
            return Err("Specify jvmDebugPort, or renderdoc=true, or nsight=true".to_string());
        }
        if args.jvm_debug_port == Some(0) {
            return Err("jvmDebugPort must be between 1 and 65535".to_string());
        }
        if renderdoc && nsight {
            return Err("Enable only one of renderdoc and nsight".to_string());
        }
        crate::windows::main::launch::main_launch_game(
            self.app.clone(),
            args.uuid.clone(),
            args.world,
            args.force,
            args.auto_save,
            None,
            None,
            args.run_commands,
            if renderdoc { Some(true) } else { None },
            if nsight { Some(true) } else { None },
            args.jvm_debug_port,
        )
        .await?;
        Ok(json!({
            "accepted": true,
            "uuid": args.uuid,
            "jvmDebugPort": args.jvm_debug_port,
            "renderdoc": renderdoc,
            "nsight": nsight,
            "note": "Debug launch runs in the background; check mml_list_instances or mml_get_runtime_log."
        }))
    }

    // ==================== 实时日志与反馈 ====================

    /// 读取运行中实例的实时内存日志快照
    async fn get_runtime_log(&self, args: RuntimeLogArgs) -> Result<Value, String> {
        let id = Uuid::parse_str(&args.uuid).map_err(|_| err_keys::UUID.to_string())?;
        if mml_game::get_instance(&id).is_none() {
            return Err(err_keys::GAME_NOT_FOUND.to_string());
        }
        let lines = crate::windows::log::setting::log_get_runtime(args.uuid.clone());
        let total = lines.len();
        let start = match args.since {
            Some(since) => (since as usize).min(total),
            None => {
                let tail = args.tail.unwrap_or(100).clamp(1, 2000) as usize;
                total.saturating_sub(tail)
            }
        };
        let text: Vec<String> = lines[start..]
            .iter()
            .map(|line| format!("{} [{}] {}", line.time, line.level, line.text))
            .collect();
        Ok(json!({
            "running": mml_game::is_running(&id),
            "lineCount": total,
            "from": start,
            "nextOffset": total,
            "lines": text,
        }))
    }

    /// 上传实例日志到 mclo.gs 并返回分享地址
    async fn upload_log(&self, args: UploadLogArgs) -> Result<Value, String> {
        let file = match args.file {
            Some(file) => Some(file),
            None => {
                let files = crate::windows::log::read::log_get_files(args.uuid.clone())?;
                newest_file(&files)
            }
        };
        let url = crate::windows::log::setting::log_upload(args.uuid.clone(), file.clone()).await?;
        Ok(json!({
            "url": url,
            "file": file,
            "note": "Logs are uploaded to the public mclo.gs paste service. Remove personal information before sharing the link."
        }))
    }

    /// 上传启动器日志到 mclo.gs 并返回分享地址
    async fn upload_launcher_log(&self) -> Result<Value, String> {
        let url = crate::windows_manager::shell::launcher_log::window_upload_launcher_log().await?;
        Ok(json!({
            "url": url,
            "note": "Launcher log uploaded to the public mclo.gs paste service. Remove personal information before sharing the link."
        }))
    }

    /// 反馈所需信息：GitHub Issues 地址、启动器版本与日志上传提示
    async fn get_feedback_info(&self) -> Result<Value, String> {
        let build = serde_json::to_value(crate::build_info::app_build_info()).map_err(|e| e.to_string())?;
        Ok(json!({
            "issuesUrl": FEEDBACK_URL,
            "version": build.get("version").cloned().unwrap_or(Value::Null),
            "channel": build.get("channel").cloned().unwrap_or(Value::Null),
            "reportGuide": [
                "Describe what you were doing, what you expected, and what happened.",
                "Include the launcher version and platform shown above.",
                "Attach log links from mml_upload_log (instance log) or mml_upload_launcher_log (launcher log).",
                "List reproduction steps and any screenshots or error dialogs."
            ],
            "logUploadTools": ["mml_upload_log", "mml_upload_launcher_log"],
        }))
    }

    // ==================== 整合包浏览 / 项目详情 ====================

    /// 整合包 / 资源项目详情：简介、正文、作者、标签、截图数量
    async fn get_modpack_detail(&self, args: SourceProjectArgs) -> Result<Value, String> {
        let source = normalize_source(&args.source)?;
        let detail = crate::windows::add_modpack::detail::add_modpack_detail(source, args.project_id).await?;
        Ok(detail_view(&detail))
    }

    /// 在线资源项目详情：简介、正文、作者、标签、截图数量
    async fn get_resource_detail(&self, args: SourceProjectArgs) -> Result<Value, String> {
        let source = normalize_source(&args.source)?;
        let detail = crate::windows::add_resource::list::detail::add_resource_detail(source, args.project_id).await?;
        Ok(detail_view(&detail))
    }

    // ==================== Java：获取 / 下载 / 扫描 ====================

    /// 列出 Java 下载搜索源
    async fn java_download_types(&self) -> Result<Value, String> {
        let list = crate::windows::java_download::java_download_get_types();
        serde_json::to_value(list).map_err(|e| e.to_string())
    }

    /// 获取某个 Java 下载源的可选条件（类型 / 主版本 / 系统 / 架构 / 发行版）
    async fn java_download_options(&self, args: JavaSourceArgs) -> Result<Value, String> {
        let source = parse_java_type(&args.source)?;
        let options = crate::windows::java_download::java_download_get_options(source).await?;
        serde_json::to_value(options).map_err(|e| e.to_string())
    }

    /// 按条件列出可下载的 Java 包（uuid 供 mml_start_java_download 使用）
    async fn list_java_downloads(&self, args: JavaListArgs) -> Result<Value, String> {
        let source = parse_java_type(&args.source)?;
        let list = crate::windows::java_download::java_download_get_list(
            source,
            args.java_type,
            args.major,
            args.system,
            args.arch,
            args.distribution.unwrap_or_default(),
        )
        .await?;
        serde_json::to_value(list).map_err(|e| e.to_string())
    }

    /// 下载并安装一个 Java 包（下载 / 解压 / 注册在后台进行）
    async fn start_java_download(&self, args: UuidArgs) -> Result<Value, String> {
        crate::windows::java_download::java_download_start(self.app.clone(), args.uuid.clone()).await?;
        Ok(json!({
            "accepted": true,
            "uuid": args.uuid,
            "note": "Java download runs in the background; poll mml_get_java_download_status. Once registered it also appears in mml_list_java."
        }))
    }

    /// 当前 Java 下载 / 安装任务状态
    async fn get_java_download_status(&self) -> Result<Value, String> {
        let tasks = crate::windows::java_download::java_download_status();
        serde_json::to_value(tasks).map_err(|e| e.to_string())
    }

    /// 取消一个 Java 下载任务
    async fn cancel_java_download(&self, args: UuidArgs) -> Result<Value, String> {
        let cancelled = crate::windows::java_download::java_download_cancel(args.uuid.clone());
        Ok(json!({"cancelled": cancelled, "uuid": args.uuid}))
    }

    /// 扫描系统已安装的 Java 并注册到启动器
    async fn scan_java(&self) -> Result<Value, String> {
        let list = crate::windows::settings::java::settings_scan_java().await;
        serde_json::to_value(list).map_err(|e| e.to_string())
    }

    /// 扫描指定目录下的 Java 并注册
    async fn scan_java_dir(&self, args: ScanJavaDirArgs) -> Result<Value, String> {
        let list = crate::windows::settings::java::settings_scan_java_dir(args.path).await?;
        serde_json::to_value(list).map_err(|e| e.to_string())
    }

    /// 手动添加一个 Java 可执行文件
    async fn add_java(&self, args: AddJavaArgs) -> Result<Value, String> {
        let info = crate::windows::settings::java::settings_add_java(args.name, args.path)?;
        serde_json::to_value(info).map_err(|e| e.to_string())
    }

}

#[async_trait]
impl ToolHandler for GuiMcpHandler {
    fn tools(&self) -> Vec<ToolDefinition> {
        tool_defs()
    }

    async fn call(&self, name: &str, arguments: Value) -> CallResult {
        let outcome: Result<Value, String> = match name {
            "mml_status" => self.status().await,
            "mml_list_instances" => self.list_instances().await,
            "mml_get_instance" => match parse_args::<UuidArgs>(arguments) {
                Ok(args) => self.get_instance(&args.uuid).await,
                Err(error) => Err(error),
            },
            "mml_list_groups" => self.list_groups().await,
            "mml_list_java" => self.list_java().await,
            "mml_list_mods" => match parse_args::<UuidArgs>(arguments) {
                Ok(args) => self.list_mods(&args.uuid).await,
                Err(error) => Err(error),
            },
            "mml_read_log" => match parse_args::<ReadLogArgs>(arguments) {
                Ok(args) => self.read_log(args).await,
                Err(error) => Err(error),
            },
            "mml_analyze_log" => match parse_args::<ReadLogArgs>(arguments) {
                Ok(args) => self.analyze_log(args).await,
                Err(error) => Err(error),
            },
            "mml_launch_instance" => match parse_args::<LaunchArgs>(arguments) {
                Ok(args) => self.launch(args).await,
                Err(error) => Err(error),
            },
            "mml_stop_instance" => match parse_args::<UuidArgs>(arguments) {
                Ok(args) => self.stop(&args.uuid).await,
                Err(error) => Err(error),
            },
            "mml_enable_mod" | "mml_disable_mod" => match parse_args::<UuidModArgs>(arguments) {
                Ok(args) => self.toggle_mod(name, args).await,
                Err(error) => Err(error),
            },
            "mml_update_instance" => match parse_args::<UpdateInstanceArgs>(arguments) {
                Ok(args) => self.update_instance(args).await,
                Err(error) => Err(error),
            },
            "mml_update_instance_args" => match parse_args::<UpdateArgs>(arguments) {
                Ok(args) => self.update_instance_args(args).await,
                Err(error) => Err(error),
            },
            "mml_search_modpacks" => match parse_args::<SearchModpacksArgs>(arguments) {
                Ok(args) => self.search_modpacks(args).await,
                Err(error) => Err(error),
            },
            "mml_get_modpack_files" => match parse_args::<ProjectFileArgs>(arguments) {
                Ok(args) => self.get_modpack_files(args).await,
                Err(error) => Err(error),
            },
            "mml_install_modpack" => match parse_args::<InstallModpackArgs>(arguments) {
                Ok(args) => self.install_modpack(args).await,
                Err(error) => Err(error),
            },
            "mml_get_modpack_status" => self.get_modpack_status().await,
            "mml_search_resources" => match parse_args::<SearchResourcesArgs>(arguments) {
                Ok(args) => self.search_resources(args).await,
                Err(error) => Err(error),
            },
            "mml_get_resource_files" => match parse_args::<ResourceFileArgs>(arguments) {
                Ok(args) => self.get_resource_files(args).await,
                Err(error) => Err(error),
            },
            "mml_install_resource" => match parse_args::<InstallResourceArgs>(arguments) {
                Ok(args) => self.install_resource(args).await,
                Err(error) => Err(error),
            },
            "mml_list_resources" => match parse_args::<ListResourcesArgs>(arguments) {
                Ok(args) => self.list_resources(args).await,
                Err(error) => Err(error),
            },
            "mml_set_resourcepack_enabled" => match parse_args::<SetResourcepackEnabledArgs>(arguments) {
                Ok(args) => self.set_resourcepack_enabled(args).await,
                Err(error) => Err(error),
            },
            "mml_select_shaderpack" => match parse_args::<SelectShaderpackArgs>(arguments) {
                Ok(args) => self.select_shaderpack(args).await,
                Err(error) => Err(error),
            },
            "mml_toggle_datapack" => match parse_args::<ToggleDatapackArgs>(arguments) {
                Ok(args) => self.toggle_datapack(args).await,
                Err(error) => Err(error),
            },
            "mml_delete_resource" => match parse_args::<DeleteResourceArgs>(arguments) {
                Ok(args) => self.delete_resource(args).await,
                Err(error) => Err(error),
            },
            "mml_debug_launch" => match parse_args::<DebugLaunchArgs>(arguments) {
                Ok(args) => self.debug_launch(args).await,
                Err(error) => Err(error),
            },
            "mml_get_runtime_log" => match parse_args::<RuntimeLogArgs>(arguments) {
                Ok(args) => self.get_runtime_log(args).await,
                Err(error) => Err(error),
            },
            "mml_upload_log" => match parse_args::<UploadLogArgs>(arguments) {
                Ok(args) => self.upload_log(args).await,
                Err(error) => Err(error),
            },
            "mml_upload_launcher_log" => self.upload_launcher_log().await,
            "mml_get_feedback_info" => self.get_feedback_info().await,
            "mml_list_modpacks" => match parse_args::<SearchModpacksArgs>(arguments) {
                Ok(args) => self.search_modpacks(args).await,
                Err(error) => Err(error),
            },
            "mml_get_modpack_detail" => match parse_args::<SourceProjectArgs>(arguments) {
                Ok(args) => self.get_modpack_detail(args).await,
                Err(error) => Err(error),
            },
            "mml_get_resource_detail" => match parse_args::<SourceProjectArgs>(arguments) {
                Ok(args) => self.get_resource_detail(args).await,
                Err(error) => Err(error),
            },
            "mml_get_java_download_types" => self.java_download_types().await,
            "mml_get_java_download_options" => match parse_args::<JavaSourceArgs>(arguments) {
                Ok(args) => self.java_download_options(args).await,
                Err(error) => Err(error),
            },
            "mml_list_java_downloads" => match parse_args::<JavaListArgs>(arguments) {
                Ok(args) => self.list_java_downloads(args).await,
                Err(error) => Err(error),
            },
            "mml_start_java_download" => match parse_args::<UuidArgs>(arguments) {
                Ok(args) => self.start_java_download(args).await,
                Err(error) => Err(error),
            },
            "mml_get_java_download_status" => self.get_java_download_status().await,
            "mml_cancel_java_download" => match parse_args::<UuidArgs>(arguments) {
                Ok(args) => self.cancel_java_download(args).await,
                Err(error) => Err(error),
            },
            "mml_scan_java" => self.scan_java().await,
            "mml_scan_java_dir" => match parse_args::<ScanJavaDirArgs>(arguments) {
                Ok(args) => self.scan_java_dir(args).await,
                Err(error) => Err(error),
            },
            "mml_add_java" => match parse_args::<AddJavaArgs>(arguments) {
                Ok(args) => self.add_java(args).await,
                Err(error) => Err(error),
            },
            _ => Err(format!("Unknown tool: {name}")),
        };

        match outcome {
            Ok(value) => CallResult::ok(serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string())),
            Err(error) => CallResult::err(error),
        }
    }
}

/// 解析工具参数对象
fn parse_args<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|e| format!("Invalid arguments: {e}"))
}

/// 实例摘要字段
fn instance_summary(item: &crate::dtos::InstanceInfoDto) -> Value {
    json!({
        "uuid": item.uuid,
        "name": item.name,
        "version": item.version,
        "loader": item.loader,
        "loaderVersion": item.loader_version,
        "group": item.group,
        "dir": item.dir,
        "running": item.running,
        "launching": item.launching,
        "busy": item.busy,
        "modpackType": item.modpack_type,
        "autoSave": item.auto_save,
        "lang": item.lang,
        "renderer": item.renderer,
        "serverUrl": item.server_url,
    })
}

/// 启动参数视图：代理密码与环境变量值打码，避免进入模型上下文
fn args_view(args: &InstanceArgsDto) -> Value {
    let mut value = serde_json::to_value(args).unwrap_or(Value::Null);
    if let Some(obj) = value.as_object_mut() {
        obj.insert("proxyPass".to_string(), Value::String("***".to_string()));
        if let Some(Value::Array(list)) = obj.get_mut("envVars") {
            for item in list {
                if let Some(field) = item.as_object_mut() {
                    field.insert("value".to_string(), Value::String("***".to_string()));
                }
            }
        }
    }
    value
}

/// 从日志文件列表中取最近修改的一个
fn newest_file(files: &[String]) -> Option<String> {
    files
        .iter()
        .max_by_key(|path| std::fs::metadata(path).and_then(|meta| meta.modified()).ok())
        .cloned()
}


/// 规范化在线下载源为后端线串
fn normalize_source(source: &str) -> Result<String, String> {
    match source.trim().to_ascii_lowercase().as_str() {
        "curseforge" | "cf" => Ok("curseforge".to_string()),
        "modrinth" => Ok("modrinth".to_string()),
        _ => Err("source must be curseforge or modrinth".to_string()),
    }
}

/// 各下载源的默认排序方式：列出搜索时用
fn default_sort(source: &str) -> &'static str {
    match source {
        "modrinth" => "relevance",
        _ => "popularity",
    }
}

/// 规范化在线资源类型，兼容界面里的 dataPacks 拼写
fn normalize_file_type(value: &str) -> Result<String, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "mod" | "mods" => Ok("mod".to_string()),
        "resourcepack" | "resourcepacks" | "resource_pack" | "resource_packs" => Ok("resourcepack".to_string()),
        "shaderpack" | "shaderpacks" | "shader" | "shaders" => Ok("shaderpack".to_string()),
        "save" | "saves" | "world" => Ok("save".to_string()),
        "datapack" | "datapacks" | "data_pack" | "data_packs" => Ok("dataPacks".to_string()),
        _ => Err("fileType must be one of: mod, resourcepack, shaderpack, save, dataPacks".to_string()),
    }
}

/// 搜索结果里的项目摘要，去掉图标截图等大字段
fn project_item_view(item: &crate::dtos::ProjectItemDto) -> Value {
    json!({
        "projectId": item.source.pid,
        "name": item.name,
        "summary": item.summary.chars().take(400).collect::<String>(),
        "authors": item.authors.iter().map(|author| author.name.clone()).collect::<Vec<_>>(),
        "downloads": item.download_count,
        "date": item.date,
        "downloaded": item.download,
        "downloading": item.download_now,
        "url": item.url,
        "source": item.source.source,
        "fileType": item.source.file_type,
        "tags": item.tag.iter().map(|tag| tag.name.clone()).collect::<Vec<_>>(),
    })
}

/// 文件列表摘要：带上可下载的 fileId
fn file_list_view(dto: &crate::dtos::FileListDto, page: u32) -> Value {
    let files: Vec<Value> = dto
        .list
        .iter()
        .map(|item| {
            json!({
                "fileId": item.source.fid,
                "name": item.name,
                "downloads": item.download,
                "sizeBytes": item.size,
                "time": item.time,
                "using": item.is_download,
                "downloading": item.download_now,
                "downloaded": item.is_downloaded,
            })
        })
        .collect();
    json!({
        "projectName": dto.name,
        "count": dto.count,
        "page": page,
        "maxPage": dto.max_page,
        "files": files,
    })
}

/// 资源列表摘要：去掉每行的 base64 图标，避免撑爆模型上下文
fn resource_list_view<T: serde::Serialize>(kind: &str, list: &T) -> Result<Value, String> {
    let mut value = serde_json::to_value(list).map_err(|e| e.to_string())?;
    if let Some(array) = value.as_array_mut() {
        for item in array {
            if let Some(obj) = item.as_object_mut() {
                obj.remove("icon");
            }
        }
    }
    Ok(json!({"kind": kind, "items": value}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UuidArgs {
    uuid: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UuidModArgs {
    uuid: String,
    mod_uuid: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadLogArgs {
    uuid: String,
    /// 可选日志文件绝对路径；仅接受 log_get_files 返回的列表内路径
    file: Option<String>,
    /// 取末尾多少行，默认 100，范围 1..=2000
    tail: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchArgs {
    uuid: String,
    /// 要直接进入的存档目录名
    world: Option<String>,
    /// 账户占用时是否强制继续
    force: Option<bool>,
    /// 是否使用实例的自动进入存档配置
    auto_save: Option<bool>,
    /// 是否执行启动前 / 后命令
    run_commands: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInstanceArgs {
    uuid: String,
    /// 新显示名；改名会移动实例目录
    name: Option<String>,
    /// 目标分组 uuid；空串表示移到默认分组
    group: Option<String>,
    /// 自动进入的存档目录名；空串清除
    auto_save: Option<String>,
    /// 游戏内语言代码（zh_cn 等）；空串清除
    lang: Option<String>,
    /// 渲染器：default / opengl / vulkan
    renderer: Option<String>,
    /// 日志编码：utf8 / gbk
    log_encoding: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateArgs {
    uuid: String,
    /// 最大内存，单位 MB；不传 memoryInherit 时自动改为实例独立配置
    memory: Option<i64>,
    /// 最小内存，单位 MB
    min_memory: Option<i64>,
    /// 内存是否跟随全局；true 时会清掉实例单独设置
    memory_inherit: Option<bool>,
    /// GC：auto / g1gc / zgc / none / custom
    gc: Option<String>,
    /// 自定义 GC 参数（gc=custom 时使用）
    gc_custom: Option<String>,
    /// Java 名称；custom 时配合 javaPath
    java_name: Option<String>,
    /// 自定义 Java 可执行文件路径
    java_path: Option<String>,
    /// 自定义主类
    main_class: Option<String>,
    /// 附加 JVM 参数，整份替换
    jvm_args: Option<Vec<String>>,
    /// 附加游戏参数，整份替换
    game_args: Option<Vec<String>>,
}

/// 项目详情摘要：正文最多 12000 字，只给作者 / 标签名，不带图片地址
fn detail_view(detail: &crate::dtos::ProjectDetailDto) -> Value {
    let assistant = detail.body.as_deref().map(|body| body.chars().take(12000).collect::<String>());
    json!({
        "summary": detail.summary,
        "body": assistant,
        "bodyTruncated": detail.body.as_deref().is_some_and(|body| body.chars().count() > 12000),
        "authors": detail.authors.iter().map(|author| author.name.clone()).collect::<Vec<_>>(),
        "tags": detail.tag.iter().map(|tag| tag.name.clone()).collect::<Vec<_>>(),
        "screenshots": detail.screenshots.len(),
    })
}

/// 把用户传入的 Java 搜索源名称转成 JavaTypes（小写线串）
fn parse_java_type(source: &str) -> Result<crate::dtos::JavaTypes, String> {
    serde_json::from_value::<crate::dtos::JavaTypes>(Value::String(source.trim().to_ascii_lowercase()))
        .map_err(|_| "source must be one of: adoptium, zulu, openj9, foojay, liberica, custom".to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceProjectArgs {
    /// curseforge / modrinth
    source: String,
    project_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JavaSourceArgs {
    /// adoptium / zulu / openj9 / foojay / liberica / custom
    source: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JavaListArgs {
    /// adoptium / zulu / openj9 / foojay / liberica
    source: String,
    /// jdk / jre
    java_type: String,
    /// Main Java version, e.g. 21
    major: u32,
    /// windows / linux / mac etc.
    system: String,
    /// x64 / aarch64 etc.
    arch: String,
    /// Foojay distribution filter; empty or omitted = all
    distribution: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScanJavaDirArgs {
    /// Directory or executable file path to scan
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddJavaArgs {
    /// Java executable path (javaw.exe / java)
    path: String,
    /// Optional display name
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchModpacksArgs {
    /// 搜索词；不传则按热门浏览
    query: Option<String>,
    /// curseforge / modrinth，缺省 curseforge
    source: Option<String>,
    /// 页码，从 0 起
    page: Option<u32>,
    /// 排序；缺省 CurseForge 用 popularity，Modrinth 用 relevance
    sort: Option<String>,
    /// 游戏版本过滤
    version: Option<String>,
    /// 分类 ID 过滤
    category: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectFileArgs {
    source: String,
    project_id: String,
    page: Option<u32>,
    version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallModpackArgs {
    source: String,
    project_id: String,
    file_id: String,
    /// 目标分组 uuid；不传 = 默认分组
    group: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchResourcesArgs {
    uuid: String,
    /// 搜索词
    query: Option<String>,
    /// curseforge / modrinth，缺省 curseforge
    source: Option<String>,
    /// mod / resourcepack / shaderpack / save / dataPacks
    file_type: String,
    page: Option<u32>,
    sort: Option<String>,
    version: Option<String>,
    loader: Option<String>,
    category: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResourceFileArgs {
    uuid: String,
    source: String,
    project_id: String,
    file_type: String,
    page: Option<u32>,
    version: Option<String>,
    loader: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallResourceArgs {
    uuid: String,
    source: String,
    project_id: String,
    file_id: String,
    file_type: String,
    /// 数据包要装进的存档目录名；其他类型忽略
    world: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListResourcesArgs {
    uuid: String,
    /// mod / resourcepack / shaderpack / save / datapack / schematic / screenshot / server
    kind: String,
    /// 数据包所属存档的目录名，仅 kind=datapack 需要
    world: Option<String>,
    /// 资源包的语言代码，例如 zh_cn；缺省取启动器界面语言
    lang: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetResourcepackEnabledArgs {
    uuid: String,
    file: String,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectShaderpackArgs {
    uuid: String,
    /// 光影包文件名；null / 空串表示关闭光影
    file: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ToggleDatapackArgs {
    uuid: String,
    /// 存档目录名
    world: String,
    /// 数据包文件名
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteResourceArgs {
    uuid: String,
    /// mod / resourcepack / shaderpack / save / datapack / schematic / screenshot
    kind: String,
    /// 要删除的文件名 / 存档目录名；mod 传 modUuid
    target: String,
    /// 数据包删除时的存档目录名
    world: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DebugLaunchArgs {
    uuid: String,
    /// JVM 远程调试（JDWP）端口，1-65535
    jvm_debug_port: Option<u16>,
    /// 用 RenderDoc 图形调试启动
    renderdoc: Option<bool>,
    /// 用 Nsight Graphics 启动
    nsight: Option<bool>,
    world: Option<String>,
    force: Option<bool>,
    auto_save: Option<bool>,
    run_commands: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeLogArgs {
    uuid: String,
    /// 取末尾多少行，默认 100，范围 1-2000
    tail: Option<u32>,
    /// 从第几行（0 起）开始取；配合上次返回的 nextOffset 轮询新增日志
    since: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadLogArgs {
    uuid: String,
    /// 指定日志文件；缺省取最近修改的一份日志
    file: Option<String>,
}

fn schema(properties: Value, required: &[&str]) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("type".to_string(), Value::String("object".to_string()));
    obj.insert("properties".to_string(), properties);
    obj.insert("additionalProperties".to_string(), Value::Bool(false));
    if !required.is_empty() {
        obj.insert("required".to_string(), json!(required));
    }
    Value::Object(obj)
}

fn tool(name: &str, title: &str, description: &str, input_schema: Value) -> ToolDefinition {
    ToolDefinition {
        name: name.to_string(),
        title: Some(title.to_string()),
        description: description.to_string(),
        input_schema,
    }
}

fn tool_defs() -> Vec<ToolDefinition> {
    let uuid_schema = json!({
        "uuid": {"type": "string", "description": "Instance UUID (from mml_list_instances)"}
    });
    vec![
        tool("mml_status", "Launcher status", "Overall status: core loaded, launcher version/channel, instance count and running instances.", schema(json!({}), &[])),
        tool("mml_list_instances", "List instances", "List all instances with uuid, name, game version, loader, group, directory, running/launching/busy flags and saved settings summary.", schema(json!({}), &[])),
        tool("mml_get_instance", "Get instance detail", "Get one instance's full info plus its launch arguments (secrets masked).", schema(uuid_schema.clone(), &["uuid"])),
        tool("mml_list_groups", "List groups", "List all instance groups with uuid and name.", schema(json!({}), &[])),
        tool("mml_list_java", "List Java runtimes", "List Java installations registered in the launcher.", schema(json!({}), &[])),
        tool("mml_list_mods", "List mods", "Scan the instance's mods directory and list mods with uuid, name, modId, version, file, enabled state and loaders.", schema(uuid_schema.clone(), &["uuid"])),
        tool("mml_read_log", "Read log", "Read the tail of an instance log or crash report. Without file, uses the most recently modified log file.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "file": {"type": "string", "description": "Optional absolute log file path from mml_read_log's availableFiles / log file list"},
            "tail": {"type": "integer", "description": "Number of lines from the end (1-2000, default 100)"}
        }), &["uuid"])),
        tool("mml_analyze_log", "Analyze log/crash", "Run the launcher's crash/log analyzer on an instance log or crash report (by default the most recently modified file).", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "file": {"type": "string", "description": "Optional absolute log file path"}
        }), &["uuid"])),
        tool("mml_launch_instance", "Launch instance", "Start the instance in the background using the launcher's selected account (like the main window Launch button). Returns once the launch task is accepted; poll mml_list_instances for running state.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "world": {"type": "string", "description": "Optional world directory name to join after launch"},
            "force": {"type": "boolean", "description": "Continue even if the account is in use by another instance"},
            "autoSave": {"type": "boolean", "description": "Use the instance's auto-join save setting"},
            "runCommands": {"type": "boolean", "description": "Run configured pre/post launch commands"}
        }), &["uuid"])),
        tool("mml_stop_instance", "Stop instance", "Request the running instance to stop (like the Cancel/Stop button). The game exits asynchronously.", schema(uuid_schema.clone(), &["uuid"])),
        tool("mml_enable_mod", "Enable mod", "Re-enable a disabled mod in the instance's mods directory. Use the mod uuid from mml_list_mods.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "modUuid": {"type": "string", "description": "Mod uuid from mml_list_mods"}
        }), &["uuid", "modUuid"])),
        tool("mml_disable_mod", "Disable mod", "Disable a mod by renaming its file with the .disable suffix. Use the mod uuid from mml_list_mods.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "modUuid": {"type": "string", "description": "Mod uuid from mml_list_mods"}
        }), &["uuid", "modUuid"])),
        tool("mml_update_instance", "Update instance settings", "Update name, group, auto-join save, language, renderer or log encoding for an instance. Only provided fields change. Takes effect on the next launch.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "name": {"type": "string", "description": "New display name (also renames the instance directory)"},
            "group": {"type": "string", "description": "Target group UUID; empty string moves to the default group"},
            "autoSave": {"type": "string", "description": "World directory name to auto-join; empty string clears"},
            "lang": {"type": "string", "description": "In-game language code such as zh_cn; empty string clears"},
            "renderer": {"type": "string", "description": "default, opengl or vulkan"},
            "logEncoding": {"type": "string", "description": "utf8 or gbk"}
        }), &["uuid"])),
        tool("mml_update_instance_args", "Update launch arguments", "Partially update an instance's launch arguments (memory, GC, Java, main class, extra JVM/game args). Only provided fields change; other settings are preserved.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "memory": {"type": "integer", "description": "Max memory in MB"},
            "minMemory": {"type": "integer", "description": "Min memory in MB"},
            "memoryInherit": {"type": "boolean", "description": "Follow the launcher's global memory setting; true clears instance memory values"},
            "gc": {"type": "string", "description": "GC mode: auto, g1gc, zgc, none or custom"},
            "gcCustom": {"type": "string", "description": "Custom GC arguments used when gc=custom"},
            "javaName": {"type": "string", "description": "Registered Java name, or custom to use javaPath"},
            "javaPath": {"type": "string", "description": "Custom Java executable path"},
            "mainClass": {"type": "string", "description": "Custom main class"},
            "jvmArgs": {"type": "array", "items": {"type": "string"}, "description": "Extra JVM arguments (replaces the whole list)"},
            "gameArgs": {"type": "array", "items": {"type": "string"}, "description": "Extra game arguments (replaces the whole list)"}
        }), &["uuid"])),
        tool("mml_search_modpacks", "Search modpacks", "Search online modpacks on CurseForge or Modrinth. Returns projectId, name, summary, downloads, tags and url. Next call mml_get_modpack_files to pick a fileId, then mml_install_modpack.", schema(json!({
            "query": {"type": "string", "description": "Search keywords; omit to browse popular items"},
            "source": {"type": "string", "enum": ["curseforge", "modrinth"], "description": "Download source, default curseforge"},
            "page": {"type": "integer", "description": "0-based page, 20 results per page, default 0"},
            "sort": {"type": "string", "description": "CurseForge: popularity, featured, last_updated, name, total_downloads. Modrinth: relevance, downloads, follows, newest, updated. Default: popularity / relevance"},
            "version": {"type": "string", "description": "Optional Minecraft version filter, e.g. 1.21.1"},
            "category": {"type": "string", "description": "Optional category id filter"}
        }), &[])),
        tool("mml_get_modpack_files", "List modpack files", "List the downloadable files / versions of a modpack project. Each file has fileId to pass to mml_install_modpack.", schema(json!({
            "source": {"type": "string", "enum": ["curseforge", "modrinth"]},
            "projectId": {"type": "string", "description": "projectId from mml_search_modpacks"},
            "page": {"type": "integer", "description": "0-based page, default 0"},
            "version": {"type": "string", "description": "Optional Minecraft version filter"}
        }), &["source", "projectId"])),
        tool("mml_install_modpack", "Install modpack", "Start installing an online modpack as a new instance in the background. If the derived instance name already exists it is auto-renamed (no dialog). Progress and the new instanceUuid are available from mml_get_modpack_status.", schema(json!({
            "source": {"type": "string", "enum": ["curseforge", "modrinth"]},
            "projectId": {"type": "string", "description": "projectId from mml_search_modpacks"},
            "fileId": {"type": "string", "description": "fileId from mml_get_modpack_files"},
            "group": {"type": "string", "description": "Optional target group UUID; omit for the default group"}
        }), &["source", "projectId", "fileId"])),
        tool("mml_get_modpack_status", "Modpack install status", "Snapshot of all modpack install / upgrade tasks: state, progress, done/failed/cancelled flags, error and resulting instanceUuid.", schema(json!({}), &[])),
        tool("mml_search_resources", "Search resources", "Search online resources (mods, resource packs, shader packs, saves, data packs) for an instance on CurseForge or Modrinth. Results include projectId and available file metadata.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID used for installed/downloading marks and instance filter context"},
            "fileType": {"type": "string", "enum": ["mod", "resourcepack", "shaderpack", "save", "dataPacks"], "description": "Resource type to search"},
            "query": {"type": "string", "description": "Search keywords"},
            "source": {"type": "string", "enum": ["curseforge", "modrinth"], "description": "Download source, default curseforge"},
            "page": {"type": "integer", "description": "0-based page, 20 results per page, default 0"},
            "sort": {"type": "string", "description": "CurseForge: popularity, featured, last_updated, name, total_downloads. Modrinth: relevance, downloads, follows, newest, updated. Default: popularity / relevance"},
            "version": {"type": "string", "description": "Optional Minecraft version filter"},
            "loader": {"type": "string", "description": "Optional mod loader filter: normal, forge, fabric, quilt, neoforge, cleanroom"},
            "category": {"type": "string", "description": "Optional category id filter"}
        }), &["uuid", "fileType"])),
        tool("mml_get_resource_files", "List resource files", "List downloadable files / versions of a resource project. Each entry has fileId to pass to mml_install_resource.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "source": {"type": "string", "enum": ["curseforge", "modrinth"]},
            "projectId": {"type": "string", "description": "projectId from mml_search_resources"},
            "fileType": {"type": "string", "enum": ["mod", "resourcepack", "shaderpack", "save", "dataPacks"]},
            "page": {"type": "integer", "description": "0-based page, default 0"},
            "version": {"type": "string", "description": "Optional Minecraft version filter"},
            "loader": {"type": "string", "description": "Optional mod loader filter"}
        }), &["uuid", "source", "projectId", "fileType"])),
        tool("mml_install_resource", "Install resource", "Download and install an online resource into an instance (mods, resource packs, shader packs, saves, data packs). Returns once accepted; the launcher downloader completes it in the background. Data packs require world (save directory name).", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "source": {"type": "string", "enum": ["curseforge", "modrinth"]},
            "projectId": {"type": "string", "description": "projectId from mml_search_resources"},
            "fileId": {"type": "string", "description": "fileId from mml_get_resource_files"},
            "fileType": {"type": "string", "enum": ["mod", "resourcepack", "shaderpack", "save", "dataPacks"]},
            "world": {"type": "string", "description": "Save directory name; required for dataPacks only"}
        }), &["uuid", "source", "projectId", "fileId", "fileType"])),
        tool("mml_list_resources", "List instance resources", "List an instance's installed resources by kind: mod, resourcepack, shaderpack, save, datapack, schematic, screenshot or server. Datapacks need world (save directory name, from kind=save 'dir'). Icons are omitted.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "kind": {"type": "string", "enum": ["mod", "resourcepack", "shaderpack", "save", "datapack", "schematic", "screenshot", "server"]},
            "world": {"type": "string", "description": "Save directory name, required when kind=datapack"},
            "lang": {"type": "string", "description": "Language code for resource pack names, e.g. zh_cn; defaults to the launcher locale"}
        }), &["uuid", "kind"])),
        tool("mml_set_resourcepack_enabled", "Enable/disable resource pack", "Enable or disable an installed resource pack.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "file": {"type": "string", "description": "Resource pack file name from mml_list_resources kind=resourcepack"},
            "enabled": {"type": "boolean", "description": "true to enable, false to disable"}
        }), &["uuid", "file", "enabled"])),
        tool("mml_select_shaderpack", "Select shader pack", "Set the active shader pack (from mml_list_resources kind=shaderpack) or clear it with file=null.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "file": {"type": ["string", "null"], "description": "Shader pack file name; null or empty string disables shaders"}
        }), &["uuid"])),
        tool("mml_toggle_datapack", "Toggle data pack", "Toggle enabled state of an installed data pack in a save.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "world": {"type": "string", "description": "Save directory name"},
            "name": {"type": "string", "description": "Data pack file name from mml_list_resources kind=datapack"}
        }), &["uuid", "world", "name"])),
        tool("mml_delete_resource", "Delete resource", "Delete an installed resource (moves it to the recycle bin): kind mod (target=modUuid), resourcepack/shaderpack/schematic/screenshot (target=file name), save (target=save directory name), or datapack (target=name plus world).", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "kind": {"type": "string", "enum": ["mod", "resourcepack", "shaderpack", "save", "datapack", "schematic", "screenshot"]},
            "target": {"type": "string", "description": "modUuid for mod, file/dir name otherwise"},
            "world": {"type": "string", "description": "Save directory name; required when kind=datapack"}
        }), &["uuid", "kind", "target"])),
        tool("mml_debug_launch", "Debug launch", "Launch an instance with debugging enabled: JVM remote debugging port (JDWP), RenderDoc, or Nsight Graphics. Requires at least one of jvmDebugPort, renderdoc=true, nsight=true. Cannot combine renderdoc and nsight.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "jvmDebugPort": {"type": "integer", "minimum": 1, "maximum": 65535, "description": "JVM remote debugging (JDWP) port"},
            "renderdoc": {"type": "boolean", "description": "Launch with RenderDoc graphics debugging"},
            "nsight": {"type": "boolean", "description": "Launch with Nsight Graphics"},
            "world": {"type": "string", "description": "Optional world directory name to join"},
            "force": {"type": "boolean", "description": "Continue even if the account is in use by another instance"},
            "autoSave": {"type": "boolean", "description": "Use the instance auto-join save setting"},
            "runCommands": {"type": "boolean", "description": "Run configured pre/post launch commands"}
        }), &["uuid"])),
        tool("mml_get_runtime_log", "Get live runtime log", "Read the live in-memory log of an instance while it is running (game output lines). Use tail for the last N lines, or since=previous nextOffset to fetch only new lines while polling.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "tail": {"type": "integer", "description": "Number of trailing lines (1-2000, default 100)"},
            "since": {"type": "integer", "description": "0-based line index to read from; use nextOffset from the previous call to poll incrementally"}
        }), &["uuid"])),
        tool("mml_upload_log", "Upload instance log", "Upload an instance log (the most recently modified log file by default) to mclo.gs and return a public share URL. For bug reports / feedback.", schema(json!({
            "uuid": {"type": "string", "description": "Instance UUID"},
            "file": {"type": "string", "description": "Optional absolute log file path; defaults to the newest log file"}
        }), &["uuid"])),
        tool("mml_upload_launcher_log", "Upload launcher log", "Upload the launcher's own log (last lines) to mclo.gs and return a public share URL.", schema(json!({}), &[])),
        tool("mml_get_feedback_info", "Get feedback info", "Get the GitHub Issues URL, current launcher version/channel, and a guide for reporting bugs with log links from mml_upload_log / mml_upload_launcher_log.", schema(json!({}), &[])),

        tool("mml_list_modpacks", "List modpacks", "Browse online modpacks from CurseForge or Modrinth without a keyword (same options as mml_search_modpacks). Returns projectId, name, summary, downloads, tags, url. Use mml_get_modpack_detail for details and mml_get_modpack_files for downloadable files.", schema(json!({
            "query": {"type": "string", "description": "Optional search keywords"},
            "source": {"type": "string", "enum": ["curseforge", "modrinth"], "description": "Download source, default curseforge"},
            "page": {"type": "integer", "description": "0-based page, 20 results per page, default 0"},
            "sort": {"type": "string", "description": "Default: popularity (CurseForge) or relevance (Modrinth)"},
            "version": {"type": "string", "description": "Optional Minecraft version filter"},
            "category": {"type": "string", "description": "Optional category id filter"}
        }), &[])),
        tool("mml_get_modpack_detail", "Get modpack detail", "Get a modpack project's detail: summary, markdown body (truncated at 12000 chars), authors, tags and screenshot count.", schema(json!({
            "source": {"type": "string", "enum": ["curseforge", "modrinth"]},
            "projectId": {"type": "string", "description": "projectId from mml_list_modpacks / mml_search_modpacks"}
        }), &["source", "projectId"])),
        tool("mml_get_resource_detail", "Get resource detail", "Get an online resource project's detail: summary, markdown body (truncated at 12000 chars), authors, tags and screenshot count.", schema(json!({
            "source": {"type": "string", "enum": ["curseforge", "modrinth"]},
            "projectId": {"type": "string", "description": "projectId from mml_search_resources"}
        }), &["source", "projectId"])),
        tool("mml_get_java_download_types", "List Java download sources", "List Java download source ids: adoptium, zulu, openj9, foojay, liberica, custom.", schema(json!({}), &[])),
        tool("mml_get_java_download_options", "Get Java download options", "Get available javaType, major versions, systems, archs and distributions for a Java download source. Call this before mml_list_java_downloads.", schema(json!({
            "source": {"type": "string", "enum": ["adoptium", "zulu", "openj9", "foojay", "liberica", "custom"]}
        }), &["source"])),
        tool("mml_list_java_downloads", "List Java downloads", "List downloadable Java packages matching a source and filters. Each item has a uuid to pass to mml_start_java_download, name, javaVersion, filename and size bytes. Use mml_get_java_download_options first to get valid filter values.", schema(json!({
            "source": {"type": "string", "enum": ["adoptium", "zulu", "openj9", "foojay", "liberica"], "description": "Java download source"},
            "javaType": {"type": "string", "description": "jdk or jre"},
            "major": {"type": "integer", "description": "Java major version, e.g. 21"},
            "system": {"type": "string", "description": "Target OS, e.g. windows, linux, mac"},
            "arch": {"type": "string", "description": "Target arch, e.g. x64, aarch64"},
            "distribution": {"type": "string", "description": "Foojay distribution filter (e.g. temurin, zulu); empty = all, ignored by other sources"}
        }), &["source", "javaType", "major", "system", "arch"])),
        tool("mml_start_java_download", "Download Java", "Start downloading, extracting and registering a Java package in the background. Use the uuid returned by mml_list_java_downloads. Poll mml_get_java_download_status, then mml_list_java to confirm registration.", schema(json!({
            "uuid": {"type": "string", "description": "Java download item uuid from mml_list_java_downloads"}
        }), &["uuid"])),
        tool("mml_get_java_download_status", "Java download status", "Snapshot of all Java install tasks: id, name, stage (download / extract / probe / done / failed / cancelled), progress and error.", schema(json!({}), &[])),
        tool("mml_cancel_java_download", "Cancel Java download", "Cancel a running Java download task.", schema(json!({
            "uuid": {"type": "string", "description": "Java download item uuid"}
        }), &["uuid"])),
        tool("mml_scan_java", "Scan Java installations", "Scan the system for installed Java runtimes, register them in the launcher and return the full Java list.", schema(json!({}), &[])),
        tool("mml_scan_java_dir", "Scan Java directory", "Scan a specific directory for Java runtimes and register them.", schema(json!({
            "path": {"type": "string", "description": "Directory to scan (or a Java executable path)"}
        }), &["path"])),
        tool("mml_add_java", "Add Java runtime", "Register one Java executable manually.", schema(json!({
            "path": {"type": "string", "description": "Java executable path (java / javaw)"},
            "name": {"type": "string", "description": "Optional display name; derived from probe when omitted"}
        }), &["path"])),
    ]
}
