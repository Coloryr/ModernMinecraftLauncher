//! 地形背景图：用 mml-terrain-draw 现算一张原版主世界切片
//!
//! 窗口背景（实验性功能，每个窗口一张）与年度报告底图共用这条链路。
//! 生成结果按用途缓存在内存里，同一窗口再打开不再重算；
//! 客户端 jar 取库目录里版本最高的一份，没有就返回 `err.terrainUnavailable`。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use base64::Engine;
use mml_terrain_draw::{
    BackSlice, RenderConfig, SliceConfig, TextureSource, WorldGenEngine, random_world_coord,
    random_world_seed, render_slice_stack,
};

use crate::err_keys;

/// 生成结果缓存，键是用途，值是 PNG 的 dataURL
static CACHE: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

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

/// 清掉窗口地形背景的全部缓存
///
/// 地形背景开关变化后清一次，让各窗口重新生成，别拿旧开关时的图。
pub(crate) fn clear_cache() {
    if let Ok(mut cache) = CACHE.lock() {
        cache.clear();
    }
}

/// 用途对应的世界种子：同一用途固定，不同窗口各不相同
fn seed_of(kind: &str) -> i64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in kind.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash & 0x7fff_ffff_ffff_ffff) as i64
}

/// 生成指定用途的地形背景图，返回 PNG 的 dataURL
///
/// - `kind`: 用途，窗口 kind 或 `report`
///
/// 窗口背景按 kind 固定、结果进缓存；`report` 的底图每次重新随机世界种子与切片原点，不进缓存。
///
/// # 返回值
///
/// 命中缓存或刚算好的 dataURL；没有客户端 jar、切片生成或渲染失败时返回错误键
fn generate(kind: &str) -> Result<String, String> {
    // 报告底图每次都重算：种子与坐标都是随机的，缓存下来就永远是同一张了
    let fixed = kind != "report";
    if fixed
        && let Ok(cache) = CACHE.lock()
        && let Some(hit) = cache.get(kind)
    {
        return Ok(hit.clone());
    }

    let jar = client_jar().ok_or_else(|| err_keys::TERRAIN_UNAVAILABLE.to_string())?;
    let (width_px, height_px, sky) = layout(kind);
    // 报告每次同时随机世界种子与切片原点；窗口背景仍按 kind 固定
    let (seed, start_x, z) = if fixed {
        (seed_of(kind), 0, 0)
    } else {
        (
            random_world_seed(),
            random_world_coord(),
            random_world_coord(),
        )
    };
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
    let top = probe.surface_y.iter().copied().max().unwrap_or(probe.sea_level) + 10;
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
    let png = image.to_png_bytes()?;
    let url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    );

    if fixed
        && let Ok(mut cache) = CACHE.lock()
    {
        cache.insert(kind.to_string(), url.clone());
    }
    Ok(url)
}

/// 取某个用途的地形背景图
///
/// 窗口背景先补齐客户端 jar 与缺失的方块贴图，再生成二十来张切片（放阻塞线程池跑），按用途缓存；
/// `report` 每次重新生成（世界种子与切片坐标随机），所以报告窗口每打开一次是一张新的底图。
///
/// - `kind`: 用途，窗口 kind 或 `report`
///
/// # 返回值
///
/// PNG 的 dataURL，直接能塞进 `background-image`；生成不了时返回错误键
#[gui_macros::ipc_group("settings")]
#[gui_macros::command]
pub async fn settings_terrain_bg(kind: String) -> Result<String, String> {
    if kind != "report" {
        // 前端可能在内核 load 完成前就挂载：等 load-done 后的重试，别在这里碰还没初始化的路径
        if !mml_core::get_state() {
            return Err(err_keys::TERRAIN_UNAVAILABLE.to_string());
        }
        prepare_assets().await?;
    }
    tauri::async_runtime::spawn_blocking(move || generate(&kind))
        .await
        .map_err(|err| err.to_string())?
}
