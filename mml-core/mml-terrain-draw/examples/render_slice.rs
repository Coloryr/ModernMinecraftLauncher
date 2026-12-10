//! 命令行示例：从本地客户端 jar 提取原版地形生成器与贴图，渲染带天空的 2D 切片图到 `target/temp/`
//!
//! 运行：`cargo run -p mml-terrain-draw --example render_slice`
//! 可选环境变量：
//! - `MML_TEST_JAR`：指定客户端 jar 路径
//! - `MML_SLICE_SEED`：指定世界种子（支持整数或文本；未设置或留空时每次随机生成）
//! - `MML_SLICE_WIDTH`：切片宽度（默认 256）

use std::path::PathBuf;

use mml_terrain_draw::{
    RenderConfig, SliceConfig, TextureSource, WorldGenEngine, parse_world_seed, random_world_seed,
    render_slice,
};

fn locate_client_jar() -> PathBuf {
    if let Ok(p) = std::env::var("MML_TEST_JAR") {
        let path = PathBuf::from(p);
        if path.exists() {
            return path;
        }
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let candidate = root.join(
        "target/debug/mml/minecraft/libraries/net/minecraft/client/26.1.1/client-26.1.1.jar",
    );
    if candidate.exists() {
        return candidate;
    }
    root.join("target/debug/mml/minecraft/libraries/net/minecraft/client/1.19/client-1.19.jar")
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
    let width: usize = std::env::var("MML_SLICE_WIDTH")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(256);

    println!("加载客户端 jar: {}", jar_path.display());
    let engine = WorldGenEngine::from_jar(&jar_path).expect("加载 worldgen 失败");

    let slice_cfg = SliceConfig {
        seed,
        start_x: 0,
        z: 0,
        width,
        enable_ores: true,
        enable_trees: true,
        enable_aquifers: true,
    };
    let slice = engine.generate_slice(&slice_cfg).expect("生成地形切片失败");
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

    let render_cfg = RenderConfig::default();
    let img = render_slice(&slice, tex_source, &render_cfg).expect("渲染切片图失败");

    let out_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("target/temp/mml-terrain-draw-slice.png");
    img.save_png(&out_path).expect("保存 PNG 失败");
    println!(
        "输出切片图: {} ({}x{} px, Y={}..{})",
        out_path.display(),
        img.width,
        img.height,
        img.min_y,
        img.max_y
    );
}
