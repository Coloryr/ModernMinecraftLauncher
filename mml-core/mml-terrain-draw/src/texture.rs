//! 方块 2D 贴图加载与缓存
//!
//! 优先从 `mml-tex-draw` 的 `block2d`（或指定 `block2d` 目录）读取平面方块贴图，
//! 缺失时回退到客户端 jar 内部 `assets/minecraft/textures/block/` 与方块模型。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use mml_base::archives::BaseArchive;
use mml_tex_draw::block::decode_png;
use mml_tex_draw::model::bake_model;
use tiny_skia::Pixmap;

/// 原版默认水体颜色，用于给灰度水体贴图着色
const WATER_TINT: [u8; 3] = [63, 118, 228];

/// 方块贴图来源配置
#[derive(Debug, Clone)]
pub enum TextureSource {
    /// 仅从全局已初始化的 `mml-tex-draw` 查询 `block2d`
    MmlTexDraw,
    /// 从指定的 `block2d` 目录读取（同时也会先尝试 `mml-tex-draw`）
    Block2dDir(PathBuf),
    /// 仅从客户端 jar 内部读取模型与贴图
    ClientJar(PathBuf),
    /// 优先 `mml-tex-draw` / `block2d_dir`，缺失时回退客户端 jar
    Block2dWithJarFallback {
        /// 可选的 `block2d` 缓存目录
        block2d_dir: Option<PathBuf>,
        /// 客户端 jar 路径
        jar_path: PathBuf,
    },
}

/// 缓存缩放后的方块 RGBA 贴图（straight-alpha，`tile_size × tile_size × 4`）
pub struct TileCache {
    tile_size: u32,
    source: TextureSource,
    archive: Option<BaseArchive>,
    raw_cache: HashMap<String, Pixmap>,
    tiles: HashMap<String, Vec<u8>>,
}

impl TileCache {
    /// 按瓦片边长与图片来源创建贴图缓存
    ///
    /// - `tile_size`: 瓦片边长，单位像素，至少按 1 处理
    /// - `source`: 贴图来源配置
    ///
    /// # 返回值
    ///
    /// 成功返回空贴图缓存；来源需要客户端 jar 且打开失败时返回错误说明
    pub fn new(tile_size: u32, source: TextureSource) -> Result<Self, String> {
        let archive = match &source {
            TextureSource::ClientJar(p)
            | TextureSource::Block2dWithJarFallback { jar_path: p, .. } => {
                Some(BaseArchive::open_readonly(p).map_err(|e| format!("打开 jar 贴图源失败: {e:?}"))?)
            }
            TextureSource::MmlTexDraw | TextureSource::Block2dDir(_) => None,
        };

        Ok(Self {
            tile_size: tile_size.max(1),
            source,
            archive,
            raw_cache: HashMap::new(),
            tiles: HashMap::new(),
        })
    }

    /// 取指定方块 ID 的 `tile_size × tile_size` RGBA 像素；空气类返回 `None`
    ///
    /// - `block_id`: 方块 ID
    ///
    /// # 返回值
    ///
    /// straight-alpha RGBA 像素切片；`minecraft:air` 或 `minecraft:cave_air` 返回 `None`
    pub fn get_tile(&mut self, block_id: &str) -> Option<&[u8]> {
        if block_id == "minecraft:air" || block_id == "minecraft:cave_air" {
            return None;
        }
        if !self.tiles.contains_key(block_id) {
            let rgba = self.load_or_fallback(block_id);
            self.tiles.insert(block_id.to_string(), rgba);
        }
        self.tiles.get(block_id).map(|v| v.as_slice())
    }

    fn load_or_fallback(&mut self, block_id: &str) -> Vec<u8> {
        let mut rgba = self.load_raw(block_id);
        // 水体贴图是灰度且半透明，这里统一按原版水色着色并转为不透明，
        // 否则天空会从水面像素透上来，整片海发灰
        if block_id == "minecraft:water" {
            tint_water(&mut rgba, WATER_TINT);
        }
        rgba
    }

    fn load_raw(&mut self, block_id: &str) -> Vec<u8> {
        // 1. 优先尝试 mml-tex-draw 的 block2d
        if matches!(
            self.source,
            TextureSource::MmlTexDraw
                | TextureSource::Block2dDir(_)
                | TextureSource::Block2dWithJarFallback { .. }
        ) && let Some(rgba) = self.try_load_from_mml_tex_draw(block_id)
        {
            return rgba;
        }

        // 2. 尝试显式指定的 block2d 目录
        if let Some(dir) = self.block2d_dir_path()
            && let Some(rgba) = self.try_load_from_block2d_dir(&dir, block_id)
        {
            return rgba;
        }

        // 3. 回退到客户端 jar 原版贴图 / 模型
        if self.archive.is_some()
            && let Some(rgba) = self.try_load_from_jar(block_id)
        {
            return rgba;
        }

        // 4. 最终兜底纯色块（仅当所有来源都缺失时）
        solid_fallback_tile(block_id, self.tile_size)
    }

    fn block2d_dir_path(&self) -> Option<PathBuf> {
        match &self.source {
            TextureSource::Block2dDir(d) => Some(d.clone()),
            TextureSource::Block2dWithJarFallback { block2d_dir, .. } => block2d_dir.clone(),
            _ => None,
        }
    }

    fn try_load_from_mml_tex_draw(&self, block_id: &str) -> Option<Vec<u8>> {
        for face in ["side", "top", "bottom"] {
            if let Some(path) = mml_tex_draw::get_block_path_2d_face(block_id, face)
                && let Some(rgba) = decode_png_file_to_tile(&path, self.tile_size)
            {
                return Some(rgba);
            }
        }
        None
    }

    fn try_load_from_block2d_dir(&self, dir: &Path, block_id: &str) -> Option<Vec<u8>> {
        let base = block_id.replace(':', "_");
        for suffix in ["_2d.png", "_2d_top.png", "_2d_bottom.png"] {
            let path = dir.join(format!("{base}{suffix}"));
            if path.exists()
                && let Some(rgba) = decode_png_file_to_tile(&path, self.tile_size)
            {
                return Some(rgba);
            }
        }
        None
    }

    fn try_load_from_jar(&mut self, block_id: &str) -> Option<Vec<u8>> {
        let bare = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
        let archive = self.archive.as_ref()?;

        // 特殊方块贴图与群系染色处理
        match bare {
            "water" => {
                return load_jar_block_png(archive, "water_still", self.tile_size);
            }
            "lava" => {
                return load_jar_block_png(archive, "lava_still", self.tile_size);
            }
            "grass_block" => {
                let mut base = load_jar_block_png(archive, "grass_block_side", self.tile_size)?;
                if let Some(mut overlay) =
                    load_jar_block_png(archive, "grass_block_side_overlay", self.tile_size)
                {
                    tint_rgba(&mut overlay, [145, 189, 89]);
                    alpha_over_slice(&mut base, &overlay);
                }
                return Some(base);
            }
            "snow" => {
                // 顶层雪占下方 2/16 高度，其余保持透明以露出身后天空
                let snow = load_jar_block_png(archive, "snow", self.tile_size)?;
                let mut out = vec![0u8; (self.tile_size * self.tile_size * 4) as usize];
                let layer_h = (self.tile_size / 8).max(2);
                let start_y = self.tile_size - layer_h;
                let row_bytes = (self.tile_size * 4) as usize;
                for y in start_y..self.tile_size {
                    let off = y as usize * row_bytes;
                    out[off..off + row_bytes].copy_from_slice(&snow[off..off + row_bytes]);
                }
                return Some(out);
            }
            "cactus" => {
                return load_jar_block_png(archive, "cactus_side", self.tile_size);
            }
            "sandstone" => {
                return load_jar_block_png(archive, "sandstone", self.tile_size);
            }
            "red_sandstone" => {
                return load_jar_block_png(archive, "red_sandstone", self.tile_size);
            }
            "podzol" => {
                return load_jar_block_png(archive, "podzol_side", self.tile_size);
            }
            "mycelium" => {
                return load_jar_block_png(archive, "mycelium_side", self.tile_size);
            }
            _ => {}
        }

        // 1. 尝试直接从 textures/block/<name>.png 或 <name>_side.png 读取
        let direct = load_jar_block_png(archive, bare, self.tile_size)
            .or_else(|| load_jar_block_png(archive, &format!("{bare}_side"), self.tile_size));

        if let Some(mut rgba) = direct {
            if let Some(tint) = default_tint_for_block(bare) {
                tint_rgba(&mut rgba, tint);
            }
            return Some(rgba);
        }

        // 2. 回退通过 mml_tex_draw::model::bake_model 解析模型引用链
        let archive_clone = self.archive.as_ref()?;
        let model_rel = format!("block/{bare}");
        if let Some(baked) = bake_model(archive_clone, &model_rel, &mut self.raw_cache) {
            let quad = baked
                .model
                .quads
                .iter()
                .find(|q| q.normal[1].abs() <= 0.5)
                .or_else(|| baked.model.quads.first())?;
            let tex = baked.textures.get(&quad.tex)?;
            let mut rgba = pixmap_first_frame_to_tile(tex, self.tile_size);
            let tint = quad.color[0];
            if tint != [1.0, 1.0, 1.0, 1.0] {
                tint_rgba(
                    &mut rgba,
                    [
                        (tint[0] * 255.0).round() as u8,
                        (tint[1] * 255.0).round() as u8,
                        (tint[2] * 255.0).round() as u8,
                    ],
                );
            } else if let Some(t) = default_tint_for_block(bare) {
                tint_rgba(&mut rgba, t);
            }
            return Some(rgba);
        }

        None
    }
}

fn default_tint_for_block(bare: &str) -> Option<[u8; 3]> {
    match bare {
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves"
        | "mangrove_leaves" | "vine" => Some([119, 171, 47]),
        "birch_leaves" => Some([128, 167, 85]),
        "spruce_leaves" => Some([97, 153, 97]),
        "short_grass" | "tall_grass" | "fern" | "sugar_cane" => Some([145, 189, 89]),
        _ => None,
    }
}

fn load_jar_block_png(archive: &BaseArchive, tex_name: &str, tile_size: u32) -> Option<Vec<u8>> {
    let path = format!("assets/minecraft/textures/block/{tex_name}.png");
    let bytes = archive.read(&path).ok()?;
    let pixmap = decode_png(&bytes)?;
    Some(pixmap_first_frame_to_tile(&pixmap, tile_size))
}

fn decode_png_file_to_tile(path: &Path, tile_size: u32) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let pixmap = decode_png(&bytes)?;
    Some(pixmap_first_frame_to_tile(&pixmap, tile_size))
}

fn pixmap_first_frame_to_tile(tex: &Pixmap, tile_size: u32) -> Vec<u8> {
    let src_w = tex.width();
    let src_h = if tex.height() > src_w {
        src_w
    } else {
        tex.height()
    };
    let straight = premul_to_straight(tex.data(), src_w as usize * src_h as usize);
    scale_nearest(&straight, src_w, src_h, tile_size)
}

fn premul_to_straight(data: &[u8], pixel_count: usize) -> Vec<u8> {
    let len = (pixel_count * 4).min(data.len());
    let mut out = data[..len].to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            for c in px.iter_mut().take(3) {
                *c = ((f32::from(*c) * 255.0) / a as f32).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn scale_nearest(src: &[u8], src_w: u32, src_h: u32, dst_size: u32) -> Vec<u8> {
    if src_w == dst_size && src_h == dst_size {
        return src[..(dst_size * dst_size * 4) as usize].to_vec();
    }
    let mut dst = vec![0u8; (dst_size * dst_size * 4) as usize];
    for dy in 0..dst_size {
        let sy = (dy * src_h) / dst_size;
        for dx in 0..dst_size {
            let sx = (dx * src_w) / dst_size;
            let s_idx = ((sy * src_w + sx) * 4) as usize;
            let d_idx = ((dy * dst_size + dx) * 4) as usize;
            dst[d_idx..d_idx + 4].copy_from_slice(&src[s_idx..s_idx + 4]);
        }
    }
    dst
}

/// 把灰度水体贴图归一到原版水色的平均亮度并转为不透明
///
/// 水体贴图本身是灰阶，直接乘色会偏暗；这里先求平均亮度，
/// 再按每像素亮度相对均值缩放，让整片水既保留纹理细节又贴到目标蓝。
fn tint_water(rgba: &mut [u8], tint: [u8; 3]) {
    let mut sum = 0u64;
    let mut count = 0u64;
    for px in rgba.chunks_exact(4) {
        if px[3] == 0 {
            continue;
        }
        sum += (u64::from(px[0]) + u64::from(px[1]) + u64::from(px[2])) / 3;
        count += 1;
    }
    let mean = if count == 0 {
        128.0
    } else {
        sum as f32 / count as f32
    };
    for px in rgba.chunks_exact_mut(4) {
        let lum = (f32::from(px[0]) + f32::from(px[1]) + f32::from(px[2])) / 3.0;
        let k = if mean > 1.0 { lum / mean } else { 1.0 };
        px[0] = (f32::from(tint[0]) * k).round().clamp(0.0, 255.0) as u8;
        px[1] = (f32::from(tint[1]) * k).round().clamp(0.0, 255.0) as u8;
        px[2] = (f32::from(tint[2]) * k).round().clamp(0.0, 255.0) as u8;
        px[3] = 255;
    }
}

fn tint_rgba(rgba: &mut [u8], tint: [u8; 3]) {
    for px in rgba.chunks_exact_mut(4) {
        px[0] = ((px[0] as u16 * tint[0] as u16) / 255) as u8;
        px[1] = ((px[1] as u16 * tint[1] as u16) / 255) as u8;
        px[2] = ((px[2] as u16 * tint[2] as u16) / 255) as u8;
    }
}

fn alpha_over_slice(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let sa = s[3] as f32 / 255.0;
        if sa <= 0.0 {
            continue;
        }
        let da = d[3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        for i in 0..3 {
            let v = (s[i] as f32 * sa + d[i] as f32 * da * (1.0 - sa)) / out_a.max(1e-5);
            d[i] = v.round().clamp(0.0, 255.0) as u8;
        }
        d[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

fn solid_fallback_tile(block_id: &str, tile_size: u32) -> Vec<u8> {
    let rgb = match block_id {
        "minecraft:bedrock" => [38, 38, 42],
        "minecraft:deepslate" => [72, 72, 78],
        "minecraft:stone" => [125, 125, 125],
        "minecraft:grass_block" => [93, 161, 66],
        "minecraft:dirt" => [134, 96, 67],
        "minecraft:sand" => [219, 211, 160],
        "minecraft:water" => [51, 102, 204],
        "minecraft:lava" => [238, 85, 17],
        _ => [130, 130, 140],
    };
    let mut out = vec![0u8; (tile_size * tile_size * 4) as usize];
    for px in out.chunks_exact_mut(4) {
        px[0] = rgb[0];
        px[1] = rgb[1];
        px[2] = rgb[2];
        px[3] = 255;
    }
    out
}
