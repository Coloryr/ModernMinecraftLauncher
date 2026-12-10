//! 命令行示例：从本地客户端 jar 提取原版地形生成器与贴图，渲染带天空的 2D 切片图到 `target/temp/`
//!
//! 运行：`cargo run -p mml-terrain-draw --example render_slice`
//! 可选环境变量：
//! - `MML_TEST_JAR`：指定客户端 jar 路径
//! - `MML_SLICE_SEED`：指定世界种子（支持整数或文本；未设置或留空时每次随机生成）
//! 默认把整段世界（基岩到天空余量）缩进报告的 2 倍画布 2160×4120：
//! 先探一次最高地形，按整段高度反推每格像素，再按画布宽度反推横向格数。
//! - `MML_SLICE_TILE`：手动指定每格像素，指定后不再自动适配
//! - `MML_SLICE_WIDTH`：手动指定切片宽度，单位方块（配合 `MML_SLICE_TILE` 使用）

use std::path::PathBuf;

use mml_terrain_draw::{
    RenderConfig, SliceConfig, TerrainSlice, TextureSource, WorldGenEngine, parse_world_seed,
    random_world_seed, render_slice,
};

/// 从 `client-<版本>.jar` 里取版本号，用于挑最新的一份
fn jar_version(path: &std::path::Path) -> Option<Vec<u32>> {
    let stem = path.file_stem()?.to_str()?;
    let version = stem.strip_prefix("client-")?;
    Some(
        version
            .split('.')
            .map(|part| part.parse::<u32>().unwrap_or(0))
            .collect(),
    )
}

fn locate_client_jar() -> PathBuf {
    if let Ok(p) = std::env::var("MML_TEST_JAR") {
        let path = PathBuf::from(p);
        if path.exists() {
            return path;
        }
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    // 两处可能放着不同版本的客户端 jar：调试数据目录与 tex-draw 的测试工具目录
    let dirs = [
        root.join("target/debug/mml/minecraft/libraries/net/minecraft/client"),
        root.join("mml-core/mml-tex-draw/tests/out/tools"),
    ];
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let files: Vec<PathBuf> = if path.is_dir() {
                std::fs::read_dir(&path)
                    .map(|items| items.flatten().map(|item| item.path()).collect())
                    .unwrap_or_default()
            } else {
                vec![path]
            };
            for file in files {
                let Some(version) = jar_version(&file) else {
                    continue;
                };
                if best.as_ref().is_none_or(|(known, _)| version > *known) {
                    best = Some((version, file));
                }
            }
        }
    }
    best.map(|(_, path)| path)
        .unwrap_or_else(|| root.join("mml-core/mml-tex-draw/tests/out/tools/client-26.4.jar"))
}

fn main() {
    let jar_path = locate_client_jar();
    assert!(
        jar_path.exists(),
        "未找到客户端 jar: {}（可设置 MML_TEST_JAR）",
        jar_path.display()
    );

    let seed_env = std::env::var("MML_SLICE_SEED")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let (seed, seed_raw) = match seed_env {
        Some(raw) => (parse_world_seed(&raw), raw),
        None => {
            let s = random_world_seed();
            (s, format!("{s} (随机)"))
        }
    };
    // 目标画布：年度报告的 2 倍画布 2160×4120
    const TARGET_W: u32 = 2160;
    const TARGET_H: u32 = 4120;

    println!("加载客户端 jar: {}", jar_path.display());
    let engine = WorldGenEngine::from_jar(&jar_path).expect("加载 worldgen 失败");

    let base_cfg = SliceConfig {
        seed,
        start_x: 0,
        z: 0,
        // 探测用宽一点：取到的最高地形是上界，最终窄切片不会超出画布
        width: 512,
        enable_ores: true,
        enable_trees: true,
        enable_aquifers: true,
    };

    // 手动给每格像素时按老规矩走；否则把整段世界（基岩到天空余量）缩进目标高度
    let manual_tile = std::env::var("MML_SLICE_TILE")
        .ok()
        .and_then(|s| s.parse::<u32>().ok());
    let margin = RenderConfig::default().sky_top_margin as i32;

    let mut width: usize;
    let mut tile_size: u32;
    match manual_tile {
        Some(tile) => {
            width = std::env::var("MML_SLICE_WIDTH")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(36);
            tile_size = tile;
        }
        None => {
            // 先用 512 列探一次，量出整段世界大概多高，再按目标高度定每格像素
            let probe = engine.generate_slice(&base_cfg).expect("生成探测切片失败");
            let rows = (render_top(&probe, margin) - probe.min_y + 1).max(1) as u32;
            tile_size = (TARGET_H / rows).max(1);
            width = (TARGET_W / tile_size).max(1) as usize;
        }
    }

    let mut slice = engine.generate_slice(&SliceConfig {
        width,
        ..base_cfg.clone()
    })
    .expect("生成地形切片失败");

    // 自动模式按实际高度校正：地形比探测高就把每格缩小，重算横向格数再生成
    if manual_tile.is_none() {
        for _ in 0..3 {
            let rows = (render_top(&slice, margin) - slice.min_y + 1).max(1) as u32;
            let fitted = (TARGET_H / rows).max(1);
            if fitted >= tile_size {
                break;
            }
            tile_size = fitted;
            width = (TARGET_W / tile_size).max(1) as usize;
            slice = engine.generate_slice(&SliceConfig {
                width,
                ..base_cfg.clone()
            })
            .expect("生成地形切片失败");
        }
        println!(
            "整段世界 {} 格高：每格 {} px，横向 {} 格",
            render_top(&slice, margin) - slice.min_y + 1,
            tile_size,
            width
        );
    }
    println!(
        "切片生成完成: seed={seed} ({seed_raw}), {}x{}, 地表范围 Y={}..={}, 耗时 {:.1}ms",
        slice.width,
        slice.height,
        slice.surface_y.iter().min().copied().unwrap_or(0),
        slice.surface_y.iter().max().copied().unwrap_or(0),
        slice.elapsed_ms,
    );

    let block2d_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("target/debug/mml/block2d");

    let tex_source = TextureSource::Block2dWithJarFallback {
        block2d_dir: block2d_dir.exists().then_some(block2d_dir),
        jar_path,
    };

    let render_cfg = RenderConfig {
        tile_size,
        ..Default::default()
    };

    // 第一层（Z=0）与往后 10 层（Z=1..=10）各出一张图
    for depth in 0..=10 {
        let slice_at_z = if depth == 0 {
            slice.clone()
        } else {
            engine
                .generate_slice(&SliceConfig {
                    width,
                    z: depth,
                    ..base_cfg.clone()
                })
                .expect("生成后续切片失败")
        };
        let img =
            render_slice(&slice_at_z, tex_source.clone(), &render_cfg).expect("渲染切片图失败");
        if depth == 0 {
            println!("出图宽度: {} px（{} 格 × {} px）", img.width, width, tile_size);
        }
        let out_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("target/temp")
            .join(format!("mml-terrain-draw-slice-z{depth}.png"));
        img.save_png(&out_path).expect("保存 PNG 失败");
        println!(
            "第 {}/11 张（Z={depth}）: {} ({}x{} px, Y={}..{})",
            depth + 1,
            out_path.display(),
            img.width,
            img.height,
            img.min_y,
            img.max_y
        );
    }
}

/// 找切片里最高的非空气方块所在 Y
fn highest_non_air(slice: &TerrainSlice) -> i32 {
    for row in (0..slice.height).rev() {
        let y = slice.min_y + row as i32;
        let hit = (0..slice.width).any(|col| {
            let block = slice.block_at(col, y);
            block != "minecraft:air" && block != "minecraft:cave_air"
        });
        if hit {
            return y;
        }
    }
    slice.min_y
}

/// 渲染实际覆盖到的最高 Y：与 render_slice 的 auto_crop_sky 口径一致
fn render_top(slice: &TerrainSlice, margin: i32) -> i32 {
    let highest = highest_non_air(slice) + margin;
    let floor = slice.sea_level + 48;
    highest.max(floor).min(slice.min_y + slice.height as i32 - 1)
}
