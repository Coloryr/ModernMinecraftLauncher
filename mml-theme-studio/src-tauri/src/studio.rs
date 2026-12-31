//! 编辑器状态：项目、构建任务、预览进程与配置
//!
//! 前端只发动作，不持有跨界面数据；任务的取消、预览子进程和最近项目都在这里。

use crate::{
    config::{self, Config, Theme},
    files::{self, SaveInput, SourceFile},
    messages::{Locale, MessageKey, StudioError, render},
    preview::{self, PreviewState, WindowMinSize, WorkerEvent},
    process::{self, Environment, LogFn, RunOptions, environment, no_log, run},
    project::{self, CreateProjectInput, Project, RecentProject, Template},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::process::Stdio;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tokio::{
    process::Command,
    sync::{Mutex, mpsc, watch},
};
use tokio_util::sync::CancellationToken;

/// 同时只允许一个长任务
struct Task {
    /// 取消信号
    cancel: CancellationToken,
    /// 任务结束通知
    done: watch::Sender<bool>,
}

/// 前端启动 / 重载时需要的状态
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioState {
    /// 当前项目，没有则为空
    pub project: Option<Project>,
    /// 界面语言
    pub locale: Locale,
    /// 界面配色
    pub theme: Theme,
    /// 最近项目，路径、显示名与类型都在这里算好，前端不再自己拆
    pub recent: Vec<RecentProject>,
    /// 外部工具环境
    pub environment: EnvironmentView,
    /// 预览可选的窗口 kind，顺序与启动器前端注册表一致
    pub window_kinds: Vec<&'static str>,
    /// 各预览窗口的最小客户区尺寸，按窗口 kind 索引
    pub window_min_sizes: BTreeMap<String, WindowMinSize>,
}

/// 外部工具环境，探测失败时只带错误文案
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentView {
    /// 满足要求时是 node 版本
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_version: Option<String>,
    /// git --version
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git: Option<String>,
    /// 探测失败的原因
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 编辑器共享状态
pub struct Studio {
    app: AppHandle,
    config_path: PathBuf,
    config: Mutex<Config>,
    project: Mutex<Option<Project>>,
    task: Mutex<Option<Task>>,
    preview: Mutex<PreviewState>,
    cache: PathBuf,
    environment_cache: Mutex<Option<Environment>>,
    dirty: AtomicBool,
    busy: AtomicBool,
    allow_close: AtomicBool,
    asking_close: AtomicBool,
}

impl Studio {
    /// 建立共享状态
    ///
    /// - `app`: 应用句柄
    /// - `config_path`: studio.json 路径
    /// - `config`: 启动时读到的配置
    /// - `cache`: 下载与预览临时目录
    ///
    /// # 返回值
    ///
    /// 共享状态实例，初始没有项目、任务与预览，各标志均为 false
    pub fn new(app: AppHandle, config_path: PathBuf, config: Config, cache: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            app,
            config_path,
            config: Mutex::new(config),
            project: Mutex::new(None),
            task: Mutex::new(None),
            preview: Mutex::new(PreviewState::default()),
            cache,
            environment_cache: Mutex::new(None),
            dirty: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            allow_close: AtomicBool::new(false),
            asking_close: AtomicBool::new(false),
        })
    }

    /// 是否有未保存修改
    ///
    /// # 返回值
    ///
    /// `true` 表示有尚未保存的修改
    pub fn dirty(&self) -> bool {
        self.dirty.load(Ordering::SeqCst)
    }

    /// 是否有长任务在跑
    ///
    /// # 返回值
    ///
    /// `true` 表示有长任务在运行
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    /// 是否允许关闭窗口
    ///
    /// # 返回值
    ///
    /// `true` 表示已允许关闭窗口
    pub fn allow_close(&self) -> bool {
        self.allow_close.load(Ordering::SeqCst)
    }

    /// 是否已经在弹关闭确认
    ///
    /// # 返回值
    ///
    /// `true` 表示正在弹关闭确认
    pub fn asking_close(&self) -> bool {
        self.asking_close.load(Ordering::SeqCst)
    }

    /// 设置关闭确认状态
    ///
    /// - `value`: 是否正在弹关闭确认
    pub fn set_asking_close(&self, value: bool) {
        self.asking_close.store(value, Ordering::SeqCst);
    }

    /// 放行关闭
    ///
    /// - `value`: 是否允许关闭窗口
    pub fn set_allow_close(&self, value: bool) {
        self.allow_close.store(value, Ordering::SeqCst);
    }

    /// 标记未保存修改
    ///
    /// - `value`: 是否有未保存修改
    pub fn set_dirty(&self, value: bool) {
        self.dirty.store(value, Ordering::SeqCst);
    }

    /// 当前语言
    ///
    /// # 返回值
    ///
    /// 当前界面语言
    pub async fn locale(&self) -> Locale {
        self.config.lock().await.locale
    }

    /// 写一行原始输出
    ///
    /// - `text`: 原样写入输出面板的文本
    pub fn log_raw(&self, text: &str) {
        let _ = self.app.emit("studio-log", text);
    }

    /// 广播忙状态
    fn emit_busy(&self, value: bool) {
        let _ = self.app.emit("studio-busy", value);
    }

    /// 广播预览地址，空串表示已停止
    fn emit_preview(&self, url: &str) {
        let _ = self.app.emit("studio-preview", url);
    }

    /// 写一条 i18n 日志
    async fn message(&self, key: MessageKey, values: &[(&'static str, String)]) {
        let locale = self.locale().await;
        self.log_raw(&format!("{}\n", render(locale, key, values)));
    }

    /// 广播当前步骤，状态栏据此显示正在做什么；空串表示回到就绪
    fn emit_step(&self, text: &str) {
        let _ = self.app.emit("studio-step", text);
    }

    /// 记一条进度文案，同时把它顶到状态栏
    async fn step(&self, key: MessageKey) {
        let text = render(self.locale().await, key, &[]);
        self.emit_step(&text);
        self.log_raw(&format!("{text}\n"));
    }

    /// 日志回调：给 project / process 用
    fn log_sink(&self) -> LogFn {
        let app = self.app.clone();
        Arc::new(move |text: &str| {
            let _ = app.emit("studio-log", text);
        })
    }

    /// 启动前的忙碌检查
    ///
    /// # 返回值
    ///
    /// 本次任务的取消令牌
    ///
    /// 已有长任务时返回 Busy 错误
    pub async fn begin_task(&self) -> Result<CancellationToken, StudioError> {
        let mut task = self.task.lock().await;
        if task.is_some() {
            return Err(StudioError::new(MessageKey::Busy));
        }
        let cancel = CancellationToken::new();
        let (done, _) = watch::channel(false);
        *task = Some(Task {
            cancel: cancel.clone(),
            done,
        });
        drop(task);
        self.busy.store(true, Ordering::SeqCst);
        self.emit_busy(true);
        Ok(cancel)
    }

    /// 任务结束，释放忙状态
    pub async fn end_task(&self) {
        let mut task = self.task.lock().await;
        if let Some(task) = task.take() {
            let _ = task.done.send(true);
        }
        self.emit_step("");
        self.busy.store(false, Ordering::SeqCst);
        self.emit_busy(false);
    }

    /// 取消当前任务并等它收尾
    pub async fn cancel(&self) {
        let (cancel, mut done) = {
            let task = self.task.lock().await;
            match task.as_ref() {
                Some(task) => (task.cancel.clone(), task.done.subscribe()),
                None => return,
            }
        };
        cancel.cancel();
        let _ = tokio::time::timeout(Duration::from_secs(30), done.wait_for(|value| *value)).await;
    }

    /// 当前项目
    ///
    /// # 返回值
    ///
    /// 当前项目；尚未打开时为 `None`
    pub async fn project(&self) -> Option<Project> {
        self.project.lock().await.clone()
    }

    /// 取当前项目，没有则报错
    async fn require_project(&self) -> Result<Project, StudioError> {
        self.project()
            .await
            .ok_or_else(|| StudioError::new(MessageKey::InvalidProject))
    }

    /// 切换项目并记入最近列表
    ///
    /// - `project`: 要切换到的项目
    ///
    /// # 返回值
    ///
    /// 成功返回 `Ok(())`；保存配置失败时返回错误，内存中已完成切换
    pub async fn select_project(&self, project: Project) -> Result<(), StudioError> {
        self.stop_preview().await;
        *self.project.lock().await = Some(project.clone());
        {
            let mut config = self.config.lock().await;
            config.recent.retain(|path| path != &project.root);
            config.recent.insert(0, project.root.clone());
            config.recent.truncate(8);
        }
        self.save_config().await
    }

    /// 落盘配置
    async fn save_config(&self) -> Result<(), StudioError> {
        let config = self.config.lock().await.clone();
        config::save(&self.config_path, &config).await
    }

    /// 启动状态
    ///
    /// # 返回值
    ///
    /// 当前项目、语言、配色、最近项目、外部环境与预览窗口信息的快照；外部环境探测失败时 `error` 字段带本地化文案
    pub async fn state(&self) -> StudioState {
        let config = self.config.lock().await.clone();
        let project = self.project().await;
        let environment = match self.environment().await {
            Ok(env) => EnvironmentView {
                node_version: Some(env.node_version),
                git: Some(env.git),
                error: None,
            },
            Err(error) => EnvironmentView {
                node_version: None,
                git: None,
                error: Some(error.text(config.locale)),
            },
        };
        let mut recent = Vec::with_capacity(config.recent.len());
        for path in &config.recent {
            recent.push(project::recent_project(path).await);
        }
        StudioState {
            project,
            locale: config.locale,
            theme: config.theme,
            recent,
            environment,
            window_kinds: preview::WINDOW_KINDS.to_vec(),
            window_min_sizes: preview::min_sizes(),
        }
    }

    /// 外部工具环境，探测一次后缓存
    async fn environment(&self) -> Result<Environment, StudioError> {
        if let Some(environment) = self.environment_cache.lock().await.clone() {
            return Ok(environment);
        }
        let environment = environment().await?;
        *self.environment_cache.lock().await = Some(environment.clone());
        Ok(environment)
    }

    /// 选择目录
    ///
    /// - `kind`: source / parent / project
    ///
    /// # 返回值
    ///
    /// 所选目录清理后的路径；用户取消时为 `None`，对话框失败时返回错误
    pub async fn pick(&self, kind: String) -> Result<Option<String>, StudioError> {
        let locale = self.locale().await;
        let key = match kind.as_str() {
            "source" => MessageKey::ChooseRepo,
            "parent" => MessageKey::ChooseParent,
            _ => MessageKey::ChooseProject,
        };
        let app = self.app.clone();
        let title = render(locale, key, &[]);
        let folder = tokio::task::spawn_blocking(move || {
            let mut dialog = app.dialog().file().set_title(title);
            if let Some(window) = app.get_webview_window("main") {
                dialog = dialog.set_parent(&window);
            }
            dialog.blocking_pick_folder()
        })
        .await
        .map_err(|error| StudioError::raw(error.to_string()))?;
        Ok(folder
            .and_then(|folder| folder.into_path().ok())
            .map(|path| files::clean_path(path).to_string_lossy().into_owned()))
    }

    /// 创建项目
    ///
    /// - `input`: 新建项目请求
    /// - `cancel`: 取消信号
    ///
    /// # 返回值
    ///
    /// 成功返回新建并选中的项目；下载、复制或保存配置失败时返回错误
    pub async fn create(
        &self,
        input: CreateProjectInput,
        cancel: &CancellationToken,
    ) -> Result<Project, StudioError> {
        self.step(MessageKey::Downloading).await;
        let project = project::create_project(input, &self.cache, cancel, &self.log_sink()).await?;
        self.select_project(project.clone()).await?;
        self.message(MessageKey::Created, &[("path", project.root.clone())])
            .await;
        Ok(project)
    }

    /// 打开项目
    ///
    /// - `root`: 项目根目录
    ///
    /// # 返回值
    ///
    /// 成功返回打开并选中的项目；有长任务在跑或目录不是合法项目时返回错误
    pub async fn open(&self, root: &str) -> Result<Project, StudioError> {
        if self.busy() {
            return Err(StudioError::new(MessageKey::Busy));
        }
        let project = project::open_project(Path::new(root)).await?;
        self.select_project(project.clone()).await?;
        Ok(project)
    }

    /// 文件树
    ///
    /// # 返回值
    ///
    /// 可编辑文件的相对路径列表，已按路径排序；没有项目或读取失败时返回错误
    pub async fn files(&self) -> Result<Vec<String>, StudioError> {
        let project = self.require_project().await?;
        files::list_files(Path::new(&project.root)).await
    }

    /// 读文件
    ///
    /// - `path`: 相对项目根目录的文件路径
    ///
    /// # 返回值
    ///
    /// 成功返回文件文本与 hash；没有项目、路径非法或不是可编辑文本文件时返回错误
    pub async fn read(&self, path: &str) -> Result<SourceFile, StudioError> {
        let project = self.require_project().await?;
        files::read_text(Path::new(&project.root), path).await
    }

    /// 保存文件
    ///
    /// - `input`: 保存请求
    ///
    /// # 返回值
    ///
    /// 成功返回写回后的文件文本与 hash；没有项目、校验失败或文件被外部修改时返回错误
    pub async fn save(&self, input: SaveInput) -> Result<SourceFile, StudioError> {
        let project = self.require_project().await?;
        let path = input.path.clone();
        let file = files::save_text(Path::new(&project.root), input).await?;
        self.message(MessageKey::FileSaved, &[("path", path)]).await;
        Ok(file)
    }

    /// 安装依赖
    ///
    /// - `cancel`: 取消信号
    ///
    /// # 返回值
    ///
    /// 成功返回 `Ok(())`；没有项目、环境缺失或 npm 失败时返回错误
    pub async fn install(&self, cancel: &CancellationToken) -> Result<(), StudioError> {
        self.stop_preview().await;
        self.step(MessageKey::Installing).await;
        let project = self.require_project().await?;
        project::install_project(&project, cancel, &self.log_sink()).await?;
        self.message(MessageKey::Installed, &[]).await;
        Ok(())
    }

    /// 构建 ZIP
    ///
    /// - `cancel`: 取消信号
    ///
    /// # 返回值
    ///
    /// 成功返回本次新生成的 ZIP 路径列表；没有项目、构建失败或没有产出 ZIP 时返回错误
    pub async fn build(&self, cancel: &CancellationToken) -> Result<Vec<String>, StudioError> {
        self.step(MessageKey::Building).await;
        let project = self.require_project().await?;
        let artifacts = project::build_project(&project, cancel, &self.log_sink()).await?;
        for path in &artifacts {
            let key = if path.ends_with(".json") {
                MessageKey::ManifestBuilt
            } else {
                MessageKey::Built
            };
            self.message(key, &[("path", path.clone())]).await;
        }
        Ok(artifacts)
    }

    /// 读取项目 SDK 里的控件与变量清单
    ///
    /// # 返回值
    ///
    /// 控件与变量清单的 JSON；HTML 模板返回空清单，超时或缺少开发契约时返回错误
    pub async fn catalog(&self) -> Result<Value, StudioError> {
        let project = self.require_project().await?;
        // 两个 HTML 模板没有 SDK，也没有可列的控件清单
        if matches!(project.template, Template::Html | Template::HomeHtml) {
            return Ok(json!({ "controls": [], "variables": [] }));
        }
        let environment = self.environment().await?;
        let worker = runtime_dir(&self.app).join("preview/catalog.mjs");
        let node = environment.node.to_string_lossy().into_owned();
        let args = vec![worker.to_string_lossy().into_owned(), project.root.clone()];
        // 清单脚本不在任务里跑，没有取消入口，必须自己兜住超时；
        // 超时丢下 future 会顺带杀掉子进程
        let output = tokio::time::timeout(
            Duration::from_secs(60),
            run(
                &node,
                &args,
                RunOptions {
                    cwd: Some(Path::new(&project.root)),
                    log: no_log(),
                    cancel: None,
                },
            ),
        )
        .await
        .map_err(|_| StudioError::new(MessageKey::CatalogTimeout))?
        .map_err(|_| StudioError::new(MessageKey::MissingSdk))?;
        serde_json::from_str(&output).map_err(|_| StudioError::new(MessageKey::MissingSdk))
    }

    /// 在文件管理器里打开项目目录
    ///
    /// # 返回值
    ///
    /// 成功返回空串；没有项目时返回错误，启动文件管理器失败不报错
    pub async fn reveal(&self) -> Result<String, StudioError> {
        let project = self.require_project().await?;
        let path = Path::new(&project.root);
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer").arg(path).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(path).spawn();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open").arg(path).spawn();
        }
        Ok(String::new())
    }

    /// 在外部编辑器中打开项目
    ///
    /// 依次尝试 VS Code、Cursor；都没有时退回文件管理器
    ///
    /// # 返回值
    ///
    /// 实际使用的编辑器名；退回文件管理器时是 `folder`
    ///
    /// 没有项目或启动编辑器失败时返回错误
    pub async fn open_editor(&self) -> Result<String, StudioError> {
        let project = self.require_project().await?;
        let root = Path::new(&project.root);
        for (program, label) in [("code", "VS Code"), ("cursor", "Cursor")] {
            if process::which(program).await.is_none() {
                continue;
            }
            spawn_editor(program, root)?;
            self.message(MessageKey::EditorOpened, &[("editor", label.to_string())])
                .await;
            return Ok(label.to_string());
        }
        self.reveal().await?;
        self.message(MessageKey::EditorMissing, &[]).await;
        Ok(String::from("folder"))
    }

    /// 切换界面语言
    ///
    /// - `value`: 界面语言，`zh-CN` 或 `en-US`
    ///
    /// # 返回值
    ///
    /// 成功返回实际生效的语言；取值非法或写入配置失败时返回错误
    pub async fn set_locale(&self, value: &str) -> Result<Locale, StudioError> {
        let locale =
            Locale::parse(value).ok_or_else(|| StudioError::new(MessageKey::InvalidProject))?;
        self.config.lock().await.locale = locale;
        if let Some(window) = self.app.get_webview_window("main") {
            let _ = window.set_title(&render(locale, MessageKey::Title, &[]));
        }
        self.save_config().await?;
        Ok(locale)
    }

    /// 切换界面配色，同时改原生标题栏
    ///
    /// - `value`: 界面配色，`Dark` 或 `Light`
    ///
    /// # 返回值
    ///
    /// 成功返回实际生效的配色；取值非法或写入配置失败时返回错误
    pub async fn set_theme(&self, value: &str) -> Result<Theme, StudioError> {
        let theme =
            Theme::parse(value).ok_or_else(|| StudioError::new(MessageKey::InvalidTheme))?;
        self.config.lock().await.theme = theme;
        if let Some(window) = self.app.get_webview_window("main") {
            // 个别平台不支持动态改原生标题栏主题，失败也不该拖垮配色切换
            let _ = window.set_theme(Some(theme.native()));
            let _ = window.set_background_color(Some(theme.color()));
        }
        self.save_config().await?;
        Ok(theme)
    }

    /// 启动预览
    ///
    /// - `cancel`: 取消信号
    ///
    /// # 返回值
    ///
    /// 成功返回预览访问地址；启动失败、等待就绪超时或任务被取消时返回错误
    pub async fn start_preview(
        self: &Arc<Self>,
        cancel: &CancellationToken,
    ) -> Result<String, StudioError> {
        self.stop_preview().await;
        self.step(MessageKey::Preparing).await;
        let environment = self.environment().await?;
        let project = self.require_project().await?;
        tokio::fs::create_dir_all(&self.cache).await?;
        let cache = self.cache.join(format!("preview-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&cache).await?;
        let worker = runtime_dir(&self.app).join("preview/worker.mjs");
        let locale = self.locale().await;

        let mut command = Command::new(&environment.node);
        command
            .arg(&worker)
            .arg(&project.root)
            .arg(project.template.as_str())
            .arg(&cache)
            .arg(locale.as_str())
            .current_dir(&project.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        process::configure(&mut command);
        let mut child = command
            .spawn()
            .map_err(|error| StudioError::raw(format!("node: {error}")))?;
        let pid = child
            .id()
            .ok_or_else(|| StudioError::raw("node: missing pid"))?;
        process::registry().add(pid);
        // 先登记 pid：worker 在报告就绪前后退出时，退出回调能认出这是当前这次预览
        self.preview.lock().await.pid = Some(pid);
        // tokio 的 wait 会顺手丢掉 stdin；这里自己拿着，父进程活着时管道就不算断，
        // worker 也不会把"启动成功"误判成"父进程没了"。
        let stdin = child.stdin.take();

        let (tx, mut rx) = mpsc::channel::<WorkerEvent>(16);
        let log = self.log_sink();
        if let Some(stdout) = child.stdout.take() {
            process::spawn_line_reader(stdout, log.clone(), tx.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            process::spawn_line_reader(stderr, log, tx.clone());
        }
        drop(tx);

        let monitor = Arc::clone(self);
        tokio::spawn(async move {
            let status = child.wait().await;
            drop(stdin);
            process::registry().remove(pid);
            monitor.on_preview_exit(pid, status).await;
        });

        let ready = async {
            tokio::select! {
                _ = cancel.cancelled() => Err(StudioError::new(MessageKey::Cancelled)),
                message = rx.recv() => match message {
                    Some(WorkerEvent::Ready(url)) => Ok(url),
                    Some(WorkerEvent::Failed(error)) => {
                        if !error.is_empty() {
                            self.log_raw(&format!("{error}\n"));
                        }
                        Err(StudioError::new(MessageKey::PreviewFailed))
                    }
                    None => Err(StudioError::new(MessageKey::PreviewFailed)),
                },
            }
        };
        let url = match tokio::time::timeout(Duration::from_secs(120), ready).await {
            Ok(Ok(url)) if !cancel.is_cancelled() => url,
            Ok(Ok(_)) => {
                process::kill_tree(pid).await;
                return Err(StudioError::new(MessageKey::Cancelled));
            }
            Ok(Err(error)) => {
                process::kill_tree(pid).await;
                return Err(error);
            }
            Err(_) => {
                process::kill_tree(pid).await;
                return Err(StudioError::new(MessageKey::PreviewFailed));
            }
        };

        let mut preview = self.preview.lock().await;
        // 报告就绪与进程退出可能只差几毫秒，退出回调已经把 pid 清掉时不再对外报地址
        if preview.pid != Some(pid) {
            drop(preview);
            process::kill_tree(pid).await;
            return Err(StudioError::new(MessageKey::PreviewFailed));
        }
        preview.url = url.clone();
        // 持锁广播，避免退出回调的"空地址"被这次广播盖回去
        self.emit_preview(&url);

        drop(preview);
        self.message(MessageKey::PreviewReady, &[("url", url.clone())])
            .await;
        Ok(url)
    }

    /// 停止预览
    pub async fn stop_preview(&self) {
        let pid = {
            let mut preview = self.preview.lock().await;
            preview.url.clear();
            preview.pid.take()
        };
        if let Some(pid) = pid {
            process::kill_tree(pid).await;
        }
        self.emit_preview("");
    }

    /// 预览 worker 退出后清掉状态
    async fn on_preview_exit(&self, pid: u32, _status: std::io::Result<std::process::ExitStatus>) {
        let mut preview = self.preview.lock().await;
        if preview.pid != Some(pid) {
            return;
        }
        preview.pid = None;
        preview.url.clear();
        drop(preview);
        self.emit_preview("");
    }

    /// 应用退出前同步回收预览与子进程
    pub fn shutdown_blocking(&self) {
        process::registry().kill_all();
    }
}

/// 启动外部编辑器并立即返回，不等它退出
///
/// - `program`: PATH 里的命令名，如 `code`
/// - `root`: 项目根目录
fn spawn_editor(program: &str, root: &Path) -> Result<(), StudioError> {
    // Windows 上 code / cursor 是 .cmd，必须交给 cmd 解析
    #[cfg(windows)]
    let result = process::spawn_detached(
        "cmd",
        &[
            "/C".to_string(),
            program.to_string(),
            root.to_string_lossy().into_owned(),
        ],
    );
    #[cfg(not(windows))]
    let result = process::spawn_detached(program, &[root.to_string_lossy().into_owned()]);
    result.map_err(|error| StudioError::raw(error.to_string()))
}

/// 预览脚本所在目录：开发时用仓库，分发时用资源目录
fn runtime_dir(app: &AppHandle) -> PathBuf {
    if let Ok(directory) = app.path().resource_dir()
        && directory.join("preview/worker.mjs").is_file()
    {
        return directory;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}
