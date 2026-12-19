//! 原版 Minecraft 2D 地形切片生成与渲染模块
//!
//! 直接从 Minecraft 客户端 jar 读取 `data/minecraft/worldgen/` 原版配置，
//! 运行 `NoiseRouter`、`OverworldBiomeBuilder`、`SurfaceRules` 与含水层/矿脉生成 2D 地形剖面，
//! 优先使用 `mml-tex-draw` 的 `block2d` 平面贴图（缺失时回退客户端 jar 贴图），
//! 并绘制带渐变、太阳与云层的白天天空导出 PNG。

pub mod render;
pub mod texture;
pub mod worldgen;

pub use self::render::{BackSlice, RenderConfig, RenderedSliceImage, render_slice, render_slice_stack};
pub use self::texture::TextureSource;
pub use self::worldgen::random::{parse_world_seed, random_world_coord, random_world_seed};
pub use self::worldgen::{SliceConfig, TerrainSlice, WorldGenEngine};

/// 一步完成切片生成与 PNG 字节渲染
pub fn render_slice_to_png_bytes(
    engine: &WorldGenEngine,
    slice_config: &SliceConfig,
    tex_source: TextureSource,
    render_config: &RenderConfig,
) -> Result<Vec<u8>, String> {
    let slice = engine.generate_slice(slice_config)?;
    let image = render_slice(&slice, tex_source, render_config)?;
    image.to_png_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::noise::{ImprovedNoise, NormalNoise};
    use crate::worldgen::random::{XoroshiroRandomSource, seed_from_hash_of};
    use std::path::PathBuf;

    fn find_local_client_jar() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("MML_TEST_JAR") {
            let path = PathBuf::from(p);
            if path.exists() {
                return Some(path);
            }
        }
        // 调试数据目录与 tex-draw 的测试工具目录都可能放着客户端 jar，取版本最高的一份
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dirs = [
            root.join("target/debug/mml/minecraft/libraries/net/minecraft/client"),
            root.join("mml-core/mml-tex-draw/tests/out/tools"),
        ];
        let mut best: Option<(String, PathBuf)> = None;
        for dir in dirs {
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
                    let name = file.file_name()?.to_string_lossy().to_string();
                    if !name.starts_with("client-") || !name.ends_with(".jar") {
                        continue;
                    }
                    if best.as_ref().is_none_or(|(known, _)| name > *known) {
                        best = Some((name, file));
                    }
                }
            }
        }
        best.map(|(_, path)| path)
    }

    #[test]
    fn random_world_seed_produces_distinct_seeds() {
        let a = random_world_seed();
        let b = random_world_seed();
        let c = random_world_seed();
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_ne!(SliceConfig::default().seed, SliceConfig::default().seed);
    }

    #[test]
    fn random_world_coord_is_bounded_and_varies() {
        let coords: Vec<i32> = (0..32).map(|_| random_world_coord()).collect();
        assert!(coords.iter().all(|&v| v.abs() <= 29_000_000));
        assert!(coords.iter().any(|&v| v != coords[0]));
    }

    #[test]
    fn xoroshiro_and_md5_seed_are_deterministic() {
        let h1 = seed_from_hash_of("minecraft:continentalness");
        let h2 = seed_from_hash_of("minecraft:continentalness");
        assert_eq!(h1, h2);
        assert_ne!(h1, (0, 0));

        let mut r1 = XoroshiroRandomSource::new(123_456);
        let mut r2 = XoroshiroRandomSource::new(123_456);
        for _ in 0..16 {
            assert_eq!(r1.next_long(), r2.next_long());
        }

        let mut r3 = XoroshiroRandomSource::new(654_321);
        assert_ne!(
            XoroshiroRandomSource::new(123_456).next_long(),
            r3.next_long()
        );
    }

    #[test]
    fn noise_is_deterministic_and_bounded() {
        let mut r1 = XoroshiroRandomSource::new(99);
        let mut r2 = XoroshiroRandomSource::new(99);
        let imp1 = ImprovedNoise::new(&mut r1);
        let imp2 = ImprovedNoise::new(&mut r2);

        for i in 0..20 {
            let v1 = imp1.noise(i as f64 * 0.37, 1.5, -i as f64 * 0.21);
            let v2 = imp2.noise(i as f64 * 0.37, 1.5, -i as f64 * 0.21);
            assert_eq!(v1, v2);
            assert!(v1.abs() <= 2.0);
        }

        let mut nr1 = XoroshiroRandomSource::new(42);
        let nn = NormalNoise::create(&mut nr1, -5, &[1.0, 1.0, 2.0]);
        let val = nn.get_value(12.5, 64.0, -8.25);
        assert!(val.is_finite());
        assert!(val.abs() <= nn.max_value.max(2.0));
    }

    #[test]
    fn block2d_dir_is_used_as_primary_texture_source() {
        let dir = mml_testutil::temp_dir().join(format!("terrain-block2d-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        // 写一张 16x16 纯品红色 minecraft_stone_2d.png，验证渲染优先读取 block2d
        let mut src_rgba = vec![0u8; 16 * 16 * 4];
        for px in src_rgba.chunks_exact_mut(4) {
            px[0] = 211;
            px[1] = 45;
            px[2] = 177;
            px[3] = 255;
        }
        let png_path = dir.join("minecraft_stone_2d.png");
        {
            let file = std::fs::File::create(&png_path).unwrap();
            let mut enc = png::Encoder::new(file, 16, 16);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&src_rgba).unwrap();
        }

        let mut cache =
            crate::texture::TileCache::new(16, TextureSource::Block2dDir(dir.clone())).unwrap();
        let tile = cache.get_tile("minecraft:stone").unwrap();
        assert_eq!(&tile[0..4], &[211, 45, 177, 255]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn engine_generates_and_renders_vanilla_slice_from_jar() {
        let Some(jar) = find_local_client_jar() else {
            return;
        };
        let engine = WorldGenEngine::from_jar(&jar).expect("应成功加载客户端 jar worldgen");

        let cfg = SliceConfig {
            seed: 123_456,
            start_x: 0,
            z: 0,
            width: 64,
            enable_ores: true,
            enable_trees: true,
            enable_aquifers: true,
        };
        let slice_a = engine.generate_slice(&cfg).expect("切片生成不应失败");
        let slice_b = engine.generate_slice(&cfg).expect("同种子重复生成不应失败");
        assert_eq!(slice_a.blocks, slice_b.blocks);
        assert_eq!(slice_a.min_y, -64);

        let mut has_deepslate = false;
        let mut has_air = false;
        for col in 0..slice_a.width {
            assert_eq!(
                slice_a.block_at(col, -64),
                "minecraft:bedrock",
                "Y=-64 必须为基岩"
            );
            for y in slice_a.min_y..(slice_a.min_y + slice_a.height as i32) {
                let b = slice_a.block_at(col, y);
                if b == "minecraft:deepslate" {
                    has_deepslate = true;
                } else if b == "minecraft:air" {
                    has_air = true;
                }
            }
        }
        assert!(has_deepslate, "1.18+ 切片深层应包含深板岩");
        assert!(has_air, "切片上方应包含天空空气");

        let img = render_slice(
            &slice_a,
            TextureSource::ClientJar(jar),
            &RenderConfig {
                tile_size: 8,
                ..Default::default()
            },
        )
        .expect("渲染切片不应失败");
        assert_eq!(img.width, 64 * 8);
        assert!(img.height > 100 * 8);
        // 顶部天空区域应为蓝色系 (B > R)
        assert!(img.rgba[2] > img.rgba[0], "顶部应绘制蓝天天空");
        let png = img.to_png_bytes().expect("PNG 编码不应失败");
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
    }
}
