//! 地形背景图：用 mml-terrain-draw 现算一张原版主世界切片
//!
//! 窗口背景与年度报告底图共用这条链路，但按画布尺寸分两个预渲染池：
//! 每次请求从就绪队列弹出最早就绪的图，后台在水位不足时按批续上；
//! 这样新开窗口直接拿预渲染图，不用先白一段时间等世界生成，重启后也复用 cache/terrain 里的库存。
//! 客户端 jar 取库目录里版本最高的一份，没有就返回 err.terrainUnavailable。

use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use base64::Engine;
use mml_terrain_draw::{
    BackSlice, RenderConfig, SliceConfig, TextureSource, WorldGenEngine, random_world_coord,
    random_world_seed, render_slice_stack,
};

use crate::err_keys;
use crate::log_text::LogText;

/// 窗口背景池一次补进缓存的张数
const WINDOW_POOL_BATCH: usize = 10;
/// 窗口背景就绪数降到这个水位（含）时触发下一批预渲染
const WINDOW_POOL_LOW_WATER: usize = 5;
/// 年度报告底图池一次补进缓存的张数：画幅大，批次比窗口背景小
const REPORT_POOL_BATCH: usize = 3;
/// 年度报告底图就绪数降到这个水位（含）时触发下一批预渲染
const REPORT_POOL_LOW_WATER: usize = 1;
/// 本地缓存目录名，位于 <运行目录>/cache 下
const CACHE_DIR: &str = "terrain";
/// PNG 文件头，用来挡掉空文件和写成别的格式的缓存
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
/// 临时文件序号，避免同一缓存目录里的并发写入撞名
static CACHE_TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 一个地形图预渲染池：按画布用途独立排队，互不消耗对方的库存
struct Pool {
    /// 传给渲染器的用途名，决定 layout：window 或 report
    kind: &'static str,
    /// 缓存文件名前缀，用来扫描并区分两个池
    prefix: &'static str,
    /// 水位不足时一次补进缓存的张数
    batch: usize,
    /// 就绪缓存降到这个数量（含）就触发补货
    low_water: usize,
    /// 运行期队列与后台任务状态
    state: Mutex<PoolState>,
}

impl Pool {
    /// 常量构造，供 static 初始化
    const fn new(kind: &'static str, prefix: &'static str, batch: usize, low_water: usize) -> Self {
        Self {
            kind,
            prefix,
            batch,
            low_water,
            state: Mutex::new(PoolState::new()),
        }
    }
}

/// 预渲染池的可变状态
struct PoolState {
    /// 是否已扫描过本地缓存
    initialized: bool,
    /// 从本地缓存扫出来、等待取用的图片路径，先进先出
    ready: VecDeque<PathBuf>,
    /// 是否已有后台补货任务在跑；同一池只让一个任务按批顺序渲染
    worker_running: bool,
    /// 最近一次生成或落盘失败的原因
    last_error: Option<String>,
    /// 下一个缓存文件序号；重启后接着已有最大序号递增
    next_seq: u64,
}

impl PoolState {
    /// 初始状态，首次使用时才扫描磁盘
    const fn new() -> Self {
        Self {
            initialized: false,
            ready: VecDeque::new(),
            worker_running: false,
            last_error: None,
            next_seq: 0,
        }
    }
}

/// 窗口背景池：所有非 report 窗口共用，库存按张消耗，低于水位自动再渲染 10 张
static WINDOW_POOL: Pool = Pool::new(
    "window",
    "window-",
    WINDOW_POOL_BATCH,
    WINDOW_POOL_LOW_WATER,
);
/// 年度报告底图池：每次打开报告取一张，补货批次 3 张
static REPORT_POOL: Pool = Pool::new(
    "report",
    "report-",
    REPORT_POOL_BATCH,
    REPORT_POOL_LOW_WATER,
);

/// 回填洞穴的邻层深度，正负各这么多层
const FILL_DEPTH: i32 = 8;

/// 用途对应的画布长宽与天空格数
///
/// - `kind`: 窗口 kind；`report` 表示年度报告底图
///
/// # 返回值
///
/// (画布宽, 画布高, 最高地形之上的天空格数)
fn layout(kind: &str) -> (u32, u32, u32) {
    if kind == "report" {
        (2160, 4120, 96)
    } else {
        (1600, 1000, 64)
    }
}

/// 库目录里版本号最高的客户端 jar
fn client_jar() -> Option<PathBuf> {
    let dir = mml_game::launcher_path::libraries_path::try_get_lib_dir()?
        .join("net")
        .join("minecraft")
        .join("client");
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let files: Vec<PathBuf> = if path.is_dir() {
            std::fs::read_dir(&path)
                .map(|items| items.flatten().map(|item| item.path()).collect())
                .unwrap_or_default()
        } else {
            vec![path]
        };
        for file in files {
            let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(version) = name
                .strip_prefix("client-")
                .and_then(|rest| rest.strip_suffix(".jar"))
            else {
                continue;
            };
            let key: Vec<u32> = version
                .split('.')
                .map(|part| part.parse().unwrap_or(0))
                .collect();
            if best.as_ref().is_none_or(|(known, _)| key > *known) {
                best = Some((key, file));
            }
        }
    }
    best.map(|(_, path)| path)
}

/// 多个窗口同时来取地形背景时，初始化只跑一轮
static PREPARE_LOCK: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));

/// 等内核中正在跑的一轮方块贴图渲染结束
async fn wait_block_render_idle() {
    while mml_tex_draw::is_loading() {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// 补齐地形背景生成所需的客户端 jar 与缺失的方块贴图
///
/// 贴图走 `mml_tex_draw::load_blocks(false)`：它按最新正式版补齐，缺 jar 会先下载。
/// 它碰到已有一轮渲染在跑会直接返回，所以这里等那一轮结束后重试。
///
/// # 返回值
///
/// 补齐成功返回 `Ok(())`；下载或渲染失败返回错误文案
async fn prepare_assets() -> Result<(), String> {
    let _guard = PREPARE_LOCK.lock().await;
    if client_jar().is_none() {
        ensure_client_jar().await?;
    }
    loop {
        wait_block_render_idle().await;
        let result = mml_tex_draw::load_blocks(None, false).await;
        if mml_tex_draw::is_loading() {
            wait_block_render_idle().await;
            continue;
        }
        result.map_err(|err| err.to_string())?;
        break;
    }
    Ok(())
}

/// 客户端 jar 被删掉但贴图缓存还在时，补下最新正式版的客户端 jar
///
/// # 返回值
///
/// 下载成功返回 `Ok(())`；版本清单 / 版本数据获取失败或下载未完成返回错误文案
async fn ensure_client_jar() -> Result<(), String> {
    use mml_game::launcher_path::version_path;

    let versions = version_path::get_version_obj_online()
        .await
        .map_err(|err| err.to_string())?;
    let last = versions.latest.release.clone();
    let Some(version) = versions.versions.iter().find(|item| item.id == last) else {
        return Err(err_keys::TERRAIN_UNAVAILABLE.to_string());
    };
    let game = version_path::add_game(version)
        .await
        .map_err(|err| err.to_string())?;
    let item = game.build_game_item();
    if !item.check_hash()
        && !mml_downloader::start_download_task_outcome(vec![item])
            .await
            .is_done()
    {
        return Err(err_keys::TERRAIN_UNAVAILABLE.to_string());
    }
    Ok(())
}

/// 渲染一张指定种子与切片坐标的地形背景图
///
/// - `kind`: 用途，决定画布尺寸与天空高度
/// - `jar`: 客户端 jar；既提供世界生成数据，也在方块贴图缺失时回退取贴图
/// - `seed` / `start_x` / `z`: 世界种子与切片原点
///
/// # 返回值
///
/// 渲染好的 PNG 字节；没有 jar、切片生成或渲染失败时返回错误键
fn render_png(
    kind: &str,
    jar: PathBuf,
    seed: i64,
    start_x: i32,
    z: i32,
) -> Result<Vec<u8>, String> {
    let (width_px, height_px, sky) = layout(kind);
    let engine = WorldGenEngine::from_jar(&jar)?;

    // 先探一次最高地形，按目标高度反推每格像素，再按目标宽度反推列数
    let probe = engine.generate_slice(&SliceConfig {
        seed,
        start_x,
        z,
        width: 64,
        enable_ores: false,
        enable_trees: true,
        enable_aquifers: false,
    })?;
    let top = probe
        .surface_y
        .iter()
        .copied()
        .max()
        .unwrap_or(probe.sea_level)
        + 10;
    let rows = (top + sky as i32 - probe.min_y + 1).max(1) as u32;
    let tile = (height_px / rows).max(2);
    let cols = ((width_px / tile).max(24) as usize).min(512);

    let base = SliceConfig {
        seed,
        start_x,
        z,
        width: cols,
        enable_ores: true,
        enable_trees: true,
        enable_aquifers: true,
    };
    let front = engine.generate_slice(&base)?;
    // 邻层按距离由近到远交替取 +Z / -Z，用最近的实体方块回填洞穴
    let mut back: Vec<BackSlice> = Vec::with_capacity(FILL_DEPTH as usize * 2);
    for n in 1..=FILL_DEPTH {
        for offset in [n, -n] {
            let slice = engine.generate_slice(&SliceConfig {
                z: z + offset,
                ..base.clone()
            })?;
            back.push(BackSlice {
                z_offset: offset,
                slice,
            });
        }
    }

    let config = RenderConfig {
        tile_size: tile,
        sky_top_margin: sky,
        ..Default::default()
    };
    let tex_source = TextureSource::Block2dWithJarFallback {
        block2d_dir: None,
        jar_path: jar,
    };
    let image = render_slice_stack(&front, &back, tex_source, &config)?;
    Ok(image.to_png_bytes()?)
}

/// 随机种子与切片原点渲染一张地形背景图
///
/// - kind: window 或 report，决定画布尺寸
///
/// # 返回值
///
/// PNG 字节；没有客户端 jar、切片生成或渲染失败时返回错误键
fn render_random_png(kind: &str) -> Result<Vec<u8>, String> {
    let jar = client_jar().ok_or_else(|| err_keys::TERRAIN_UNAVAILABLE.to_string())?;
    render_png(
        kind,
        jar,
        random_world_seed(),
        random_world_coord(),
        random_world_coord(),
    )
}

/// 地形缓存目录：<运行目录>/cache/terrain
fn cache_dir() -> PathBuf {
    mml_downloader::get_cache_path().join(CACHE_DIR)
}

/// 判断文件是否是带 PNG 文件头的可用缓存；没有文件、空文件、别的格式都不算
fn is_png_file(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 8];
    file.read_exact(&mut head).is_ok() && head == PNG_SIGNATURE
}

/// 把 PNG 写到本地缓存：先写同目录临时文件再改名，避免读方看到写了一半的图
fn write_cache_file(path: &Path, png: &[u8]) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err(String::from("缓存路径没有上级目录"));
    };
    std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    let seq = CACHE_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".terrain-{}-{seq}.tmp", std::process::id()));
    std::fs::write(&temp, png).map_err(|err| {
        let _ = std::fs::remove_file(&temp);
        err.to_string()
    })?;
    std::fs::rename(&temp, path).map_err(|err| {
        let _ = std::fs::remove_file(&temp);
        err.to_string()
    })
}

/// 把 PNG 字节包成可直接放进 CSS / img src 的 dataURL
fn png_data_url(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

/// 池里的第 seq 张缓存文件路径，序号定宽方便按 FCFS 扫描
fn pool_file(pool: &Pool, seq: u64) -> PathBuf {
    cache_dir().join(format!("{}{seq:08}.png", pool.prefix))
}

/// 首次使用池时扫描本地缓存：带完整 PNG 头的按序号进就绪队列，损坏的删掉
fn init_pool(pool: &Pool, state: &mut PoolState) {
    if state.initialized {
        return;
    }
    state.initialized = true;
    let Ok(entries) = std::fs::read_dir(cache_dir()) else {
        return;
    };
    let mut found: Vec<(u64, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(rest) = name.strip_prefix(pool.prefix) else {
            continue;
        };
        let Some(digits) = rest.strip_suffix(".png") else {
            continue;
        };
        let Ok(seq) = digits.parse::<u64>() else {
            continue;
        };
        if is_png_file(&path) {
            found.push((seq, path));
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
    found.sort_by_key(|(seq, _)| *seq);
    for (seq, path) in found {
        state.next_seq = state.next_seq.max(seq + 1);
        state.ready.push_back(path);
    }
}

/// 直接从就绪队列取一张可用的图；取走后立刻删掉该缓存文件，库存少一张
fn take_ready_png(pool: &Pool) -> Option<Vec<u8>> {
    let mut state = pool.state.lock().unwrap();
    init_pool(pool, &mut state);
    while let Some(path) = state.ready.pop_front() {
        match std::fs::read(&path) {
            Ok(bytes) if bytes.starts_with(&PNG_SIGNATURE) => {
                let _ = std::fs::remove_file(&path);
                return Some(bytes);
            }
            _ => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    None
}

/// 确保池子的就绪库存低于水位时有后台任务在按批补货
///
/// 已经有一个批次在跑时不重复启动，避免同池并发渲染多批。
fn ensure_pool_worker(pool: &'static Pool) -> bool {
    let spawn = {
        let mut state = pool.state.lock().unwrap();
        init_pool(pool, &mut state);
        if state.worker_running || state.ready.len() > pool.low_water {
            false
        } else {
            state.worker_running = true;
            state.last_error = None;
            true
        }
    };
    if spawn {
        tauri::async_runtime::spawn(run_pool_worker(pool));
    }
    spawn
}

/// 后台补货：水位不足时连续渲染一批写进缓存，消费得快就继续补下一批
async fn run_pool_worker(pool: &'static Pool) {
    loop {
        let mut failed = false;
        for _ in 0..pool.batch {
            let path = {
                let mut state = pool.state.lock().unwrap();
                let seq = state.next_seq;
                state.next_seq += 1;
                pool_file(pool, seq)
            };
            let kind = pool.kind;
            let rendered = tauri::async_runtime::spawn_blocking(move || render_random_png(kind))
                .await
                .map_err(|err| err.to_string())
                .and_then(|result| result);
            match rendered {
                Ok(png) => match write_cache_file(&path, &png) {
                    Ok(()) => {
                        let mut state = pool.state.lock().unwrap();
                        state.ready.push_back(path);
                    }
                    Err(err) => {
                        let _ = std::fs::remove_file(&path);
                        mml_log::error(
                            LogText::TerrainCacheSaveFailed {
                                path: path.to_string_lossy().to_string(),
                                error: err.clone(),
                            }
                            .text(),
                        );
                        let mut state = pool.state.lock().unwrap();
                        state.last_error = Some(err);
                        failed = true;
                    }
                },
                Err(err) => {
                    mml_log::error(LogText::TerrainPrefetchFailed { error: err.clone() }.text());
                    let mut state = pool.state.lock().unwrap();
                    state.last_error = Some(err);
                    failed = true;
                }
            }
        }
        let again = {
            let mut state = pool.state.lock().unwrap();
            // 这一批有失败就停下，别在后台空转重试；下一批由下次取图或启用时再触发
            if failed || state.ready.len() > pool.low_water {
                state.worker_running = false;
                false
            } else {
                true
            }
        };
        if !again {
            // 窗口池这一批成功补满后再预热报告池，避免冷启动时两个大池同时抢 CPU
            if !failed && pool.kind == "window" && terrain_enabled() {
                prefetch_pool(&REPORT_POOL);
            }
            return;
        }
    }
}

/// 当前是否开启了地形背景
fn terrain_enabled() -> bool {
    matches!(
        crate::gui_config::get().bg_mode,
        Some(crate::config::gui_config::BgMode::Terrain)
    )
}

/// 从一个池取一张 PNG：有库存直接弹队首；没有时等后台预渲染补上
///
/// 返回前会检查水位，取走一张后不足就立刻在后台续下一批。
async fn take_pool_png(pool: &'static Pool) -> Result<Vec<u8>, String> {
    let mut started = false;
    loop {
        if let Some(bytes) = take_ready_png(pool) {
            let _ = ensure_pool_worker(pool);
            return Ok(bytes);
        }
        if !started {
            started = true;
            let _ = ensure_pool_worker(pool);
        }
        let status = {
            let mut state = pool.state.lock().unwrap();
            init_pool(pool, &mut state);
            if !state.ready.is_empty() {
                None
            } else if !state.worker_running {
                Some(
                    state
                        .last_error
                        .clone()
                        .unwrap_or_else(|| err_keys::TERRAIN_UNAVAILABLE.to_string()),
                )
            } else {
                None
            }
        };
        if let Some(err) = status {
            return Err(err);
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

/// 立即检查池子的水位，不足就启动后台预渲染；已有完整库存时不重复生成
fn prefetch_pool(pool: &'static Pool) {
    {
        let mut state = pool.state.lock().unwrap();
        init_pool(pool, &mut state);
        if !state.worker_running {
            state.last_error = None;
        }
    }
    let _ = ensure_pool_worker(pool);
}

/// 地形背景开启时预热两个池：新窗口拿窗口池，年度报告拿报告池
pub(crate) fn prefetch_if_enabled() {
    if !terrain_enabled() {
        return;
    }
    prefetch_pool(&WINDOW_POOL);
    // 窗口池已经够用、没有后台任务时才顺手预热报告池；否则等窗口池这一批补完再续上
    let window_ready = {
        let mut state = WINDOW_POOL.state.lock().unwrap();
        init_pool(&WINDOW_POOL, &mut state);
        !state.worker_running && state.ready.len() > WINDOW_POOL.low_water
    };
    if window_ready {
        prefetch_pool(&REPORT_POOL);
    }
}

/// 取某个用途的地形背景图
///
/// 非 report 从窗口池的 FIFO 队列取一张，report 从报告池取一张；取走后库存
/// 低于水位会自动再渲染一批补进本地缓存。两个池都跨窗口共享，不按 kind 各算各的。
///
/// - kind: 窗口 kind，或 report
///
/// # 返回值
///
/// PNG 的 dataURL，直接能塞进 background-image；生成不了时返回错误键
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub async fn settings_terrain_bg(kind: String) -> Result<String, String> {
    if kind == "report" {
        return Ok(png_data_url(&take_pool_png(&REPORT_POOL).await?));
    }
    // 前端可能在内核 load 完成前就挂载：等 load-done 后的重试，别在这里碰还没初始化的路径
    if !mml_core::get_state() {
        return Err(err_keys::TERRAIN_UNAVAILABLE.to_string());
    }
    prepare_assets().await?;
    // 贴图补齐后若地形背景开着，顺手把窗口池补到水位以上，窗口池够用时再预热报告池
    prefetch_if_enabled();
    let png = take_pool_png(&WINDOW_POOL).await?;
    Ok(png_data_url(&png))
}
