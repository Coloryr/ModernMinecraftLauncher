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
//! - `MML_SLICE_ZS`：要渲染哪些 Z 层，逗号分隔，可写负数（默认 0..10）
//! - `MML_SLICE_FILL`：向 ±Z 各取几层回填洞穴空洞（0 = 不回填）

use std::path::PathBuf;

use mml_terrain_draw::{
    BackSlice, RenderConfig, SliceConfig, TerrainSlice, TextureSource, WorldGenEngine,
    parse_world_seed, random_world_seed, render_slice, render_slice_stack,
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

    // 目标画布：年度报告的 2 倍画布 2160×4120
    const TARGET_W: u32 = 2160;
    const TARGET_H: u32 = 4120;

    println!("加载客户端 jar: {}", jar_path.display());
    let engine = WorldGenEngine::from_jar(&jar_path).expect("加载 worldgen 失败");

    let seed_env = std::env::var("MML_SLICE_SEED")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let (seed, seed_raw) = match seed_env {
        Some(raw) => (parse_world_seed(&raw), raw),
        None => {
            // 没指定种子时随机抽一批候选，挑一块"陆地 + 池塘 + 林子"的横切面
            let picked = pick_scenic_seed(&engine, 93);
            match picked {
                Some((s, score)) => (s, format!("{s} (随机挑选 {score:.1})")),
                None => {
                    let s = random_world_seed();
                    (s, format!("{s} (随机)"))
                }
            }
        }
    };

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
    let margin = std::env::var("MML_SLICE_SKY")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .map(|v| v as i32)
        .unwrap_or(RenderConfig::default().sky_top_margin as i32);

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

    // MML_SLICE_SKY：最高地形之上保留的天空格数，报告海报需要更宽的天
    let sky_margin: u32 = std::env::var("MML_SLICE_SKY")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(RenderConfig::default().sky_top_margin);
    let render_cfg = RenderConfig {
        tile_size,
        sky_top_margin: sky_margin,
        ..Default::default()
    };

    // 默认从 Z=0 渲染到 Z=10 供挑选；MML_SLICE_ZS="0,3" 可只渲染指定层
    let z_list: Vec<i32> = std::env::var("MML_SLICE_ZS")
        .ok()
        .map(|raw| {
            raw.split(',')
                .filter_map(|part| part.trim().parse::<i32>().ok())
                .collect()
        })
        .filter(|list: &Vec<i32>| !list.is_empty())
        .unwrap_or_else(|| (0..=10).collect());
    // MML_SLICE_FILL：向 ±Z 各取几层回填主切面上的洞穴空洞（0 = 关闭）
    let fill_depth: i32 = std::env::var("MML_SLICE_FILL")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let total = z_list.len();
    for (index, &depth) in z_list.iter().enumerate() {
        let front = if depth == 0 {
            slice.clone()
        } else {
            engine
                .generate_slice(&SliceConfig {
                    width,
                    z: depth,
                    ..base_cfg.clone()
                })
                .expect("生成主切面失败")
        };
        // 邻层按距离由近到远交替取 +Z / -Z，谁近用谁
        let mut back: Vec<BackSlice> = Vec::with_capacity(fill_depth as usize * 2);
        for n in 1..=fill_depth {
            for offset in [n, -n] {
                let plane_z = depth + offset;
                let plane = if plane_z == 0 {
                    slice.clone()
                } else {
                    engine
                        .generate_slice(&SliceConfig {
                            width,
                            z: plane_z,
                            ..base_cfg.clone()
                        })
                        .expect("生成邻层切片失败")
                };
                back.push(BackSlice {
                    z_offset: offset,
                    slice: plane,
                });
            }
        }
        let img = if back.is_empty() {
            render_slice(&front, tex_source.clone(), &render_cfg)
        } else {
            render_slice_stack(&front, &back, tex_source.clone(), &render_cfg)
        }
        .expect("渲染切片图失败");
        if depth == 0 {
            println!("出图宽度: {} px（{} 格 × {} px）", img.width, width, tile_size);
        }
        let out_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("target/temp")
            .join(format!("mml-terrain-draw-slice-z{depth}.png"));
        img.save_png(&out_path).expect("保存 PNG 失败");
        println!(
            "第 {}/{} 张（Z={depth}）: {} ({}x{} px, Y={}..{})",
            index + 1,
            total,
            out_path.display(),
            img.width,
            img.height,
            img.min_y,
            img.max_y
        );
    }
}

/// 从 1..=200 号种子里挑一个构图适合当报告底图的横切面
///
/// 要求陆地为主、水面整段落在画面中间、起伏不超过 7 格；
/// 评分偏向树多、水面宽，返回 (种子, 得分)。
/// - `engine`: 已加载的生成引擎
/// - `cols`: 切片横向格数，与自动适配后的列数保持一致
fn pick_scenic_seed(engine: &WorldGenEngine, cols: usize) -> Option<(i64, f64)> {
    let mut best: Option<(i64, f64)> = None;
    for seed in 1..=200i64 {
        let config = SliceConfig {
            seed,
            start_x: 0,
            z: 0,
            width: cols,
            enable_ores: false,
            enable_trees: true,
            enable_aquifers: false,
        };
        let Ok(slice) = engine.generate_slice(&config) else {
            continue;
        };
        let sea = slice.sea_level;
        let wet: Vec<usize> = (0..cols).filter(|&c| slice.surface_y[c] < sea).collect();
        if wet.is_empty() || wet.iter().any(|&c| c < 2 || c + 2 >= cols) {
            continue;
        }
        let land_ys: Vec<i32> = slice
            .surface_y
            .iter()
            .copied()
            .filter(|&y| y >= sea)
            .collect();
        if land_ys.is_empty() {
            continue;
        }
        let land_ratio = (cols - wet.len()) as f64 / cols as f64;
        let relief = land_ys.iter().max()? - land_ys.iter().min()?;
        if !(0.6..=0.92).contains(&land_ratio) || relief > 7 {
            continue;
        }
        let trunks = (0..cols)
            .filter(|&c| slice.block_at(c, slice.surface_y[c] + 1).ends_with("_log"))
            .count();
        let score = trunks as f64 * 1.5 + wet.len().min(30) as f64 * 0.4 - relief as f64;
        if best.is_none_or(|(_, known)| score > known) {
            best = Some((seed, score));
        }
    }
    best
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
