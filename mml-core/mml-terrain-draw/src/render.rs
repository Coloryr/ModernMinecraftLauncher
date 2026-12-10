//! 2D 原版地形切片图像渲染器
//!
//! 绘制完整的 Minecraft 白天天空（天顶至地平线渐变、像素太阳光晕、方块云层）、
//! 地下洞穴暗色岩壁背景与二维光照衰减，并将方块贴图拼合导出为 PNG。

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;

use crate::texture::{TextureSource, TileCache};
use crate::worldgen::TerrainSlice;

/// 图像渲染配置
#[derive(Debug, Clone)]
pub struct RenderConfig {
    /// 每个方块的像素边长（推荐 16，对应原版贴图分辨率）
    pub tile_size: u32,
    /// 是否绘制白天渐变天空
    pub draw_sky: bool,
    /// 是否绘制方块太阳与光晕
    pub draw_sun: bool,
    /// 是否绘制方块云层
    pub draw_clouds: bool,
    /// 是否计算地下洞穴二维光照阴影
    pub cave_lighting: bool,
    /// 自动裁切顶部过高的纯天空，并在最高地形/树冠上方保留的方块数
    pub auto_crop_sky: bool,
    /// 最高地形上方额外保留的天空行数（单位：方块）
    pub sky_top_margin: u32,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            tile_size: 16,
            draw_sky: true,
            draw_sun: true,
            draw_clouds: true,
            cave_lighting: true,
            auto_crop_sky: true,
            sky_top_margin: 28,
        }
    }
}

/// 渲染好的 RGBA 位图产物
#[derive(Debug, Clone)]
pub struct RenderedSliceImage {
    /// 图片宽度，单位像素
    pub width: u32,
    /// 图片高度，单位像素
    pub height: u32,
    /// 渲染覆盖的最低 Y
    pub min_y: i32,
    /// 渲染覆盖的最高 Y
    pub max_y: i32,
    /// straight-alpha RGBA8 像素数据
    pub rgba: Vec<u8>,
}

impl RenderedSliceImage {
    /// 编码为 PNG 字节
    pub fn to_png_bytes(&self) -> Result<Vec<u8>, String> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut encoder = png::Encoder::new(&mut cursor, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|e| format!("PNG 写头失败: {e}"))?;
            writer
                .write_image_data(&self.rgba)
                .map_err(|e| format!("PNG 写像素失败: {e}"))?;
        }
        Ok(cursor.into_inner())
    }

    /// 直接写入 PNG 文件到磁盘
    pub fn save_png<P: AsRef<Path>>(&self, path: P) -> Result<(), String> {
        let bytes = self.to_png_bytes()?;
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建输出目录失败: {e}"))?;
        }
        std::fs::write(path.as_ref(), bytes).map_err(|e| format!("写入 PNG 失败: {e}"))
    }
}

/// 将 `TerrainSlice` 渲染为带天空和原版贴图的 RGBA 位图
pub fn render_slice(
    slice: &TerrainSlice,
    tex_source: TextureSource,
    config: &RenderConfig,
) -> Result<RenderedSliceImage, String> {
    let tile_size = config.tile_size.max(1);
    let mut cache = TileCache::new(tile_size, tex_source)?;

    // 确定纵向可见 Y 区间：保留地表/树冠上方充足天空区域
    let max_possible_y = slice.min_y + slice.height as i32 - 1;
    let mut highest_non_air = slice.sea_level;
    for row in (0..slice.height).rev() {
        let y = slice.min_y + row as i32;
        let has_block = (0..slice.width).any(|col| {
            let b = slice.block_at(col, y);
            b != "minecraft:air" && b != "minecraft:cave_air"
        });
        if has_block {
            highest_non_air = y;
            break;
        }
    }

    let render_max_y = if config.auto_crop_sky {
        (highest_non_air + config.sky_top_margin as i32)
            .max(slice.sea_level + 48)
            .min(max_possible_y)
    } else {
        max_possible_y
    };
    let render_min_y = slice.min_y;
    let render_rows = (render_max_y - render_min_y + 1) as usize;

    let img_w = slice.width as u32 * tile_size;
    let img_h = render_rows as u32 * tile_size;
    let mut rgba = vec![0u8; (img_w * img_h * 4) as usize];

    // 1. 绘制天空渐变背景
    if config.draw_sky {
        paint_sky_gradient(&mut rgba, img_w, img_h);
        if config.draw_sun {
            paint_pixel_sun(&mut rgba, img_w, img_h, tile_size);
        }
        if config.draw_clouds {
            paint_mc_clouds(&mut rgba, img_w, img_h, tile_size, slice.seed, slice.start_x);
        }
    } else {
        for px in rgba.chunks_exact_mut(4) {
            px[0] = 16;
            px[1] = 18;
            px[2] = 24;
            px[3] = 255;
        }
    }

    // 2. 计算二维光照（天空光 + 熔岩/发光地衣光源）
    let light_grid = if config.cave_lighting {
        compute_2d_lighting(slice, render_min_y, render_max_y)
    } else {
        vec![15u8; slice.width * render_rows]
    };

    // 3. 逐格绘制地下背景墙、光照与方块贴图
    for r in 0..render_rows {
        let y = render_max_y - r as i32;
        let light_row = (y - render_min_y) as usize;
        let dst_y0 = r as u32 * tile_size;

        for col in 0..slice.width {
            let block_id = slice.block_at(col, y);
            let dst_x0 = col as u32 * tile_size;
            let l_val = light_grid[light_row * slice.width + col];
            let solid_factor = if config.cave_lighting {
                0.82 + (f32::from(l_val) / 15.0).powf(1.2) * 0.18
            } else {
                1.0
            };
            let cave_factor = if config.cave_lighting {
                0.55 + (f32::from(l_val) / 15.0) * 0.90
            } else {
                1.0
            };

            // 地下洞穴背景岩壁（在 cave_air 或地表以下镂空方块后方绘制深色石壁，不透出天空）
            let is_underground_void = block_id == "minecraft:cave_air"
                || (y < slice.surface_y[col] && is_transparent_block(block_id));
            if is_underground_void {
                let bg = if y <= 0 {
                    [18u8, 19, 24]
                } else {
                    [26u8, 28, 34]
                };
                let bg_lit = [
                    (f32::from(bg[0]) * cave_factor).round().clamp(0.0, 255.0) as u8,
                    (f32::from(bg[1]) * cave_factor).round().clamp(0.0, 255.0) as u8,
                    (f32::from(bg[2]) * cave_factor).round().clamp(0.0, 255.0) as u8,
                ];
                fill_rect(&mut rgba, img_w, dst_x0, dst_y0, tile_size, tile_size, bg_lit);
                if block_id == "minecraft:cave_air" {
                    continue;
                }
            }

            if block_id == "minecraft:air" {
                continue;
            }

            let is_underwater_plant =
                block_id == "minecraft:kelp" || block_id == "minecraft:seagrass";
            let water_depth_tint = if block_id == "minecraft:water" || is_underwater_plant {
                (1.0 - ((slice.sea_level - y).max(0) as f32) * 0.014).clamp(0.45, 1.0)
            } else {
                1.0
            };

            // 水下植物先垫一层水体底色，避免镂空像素透出天空
            if is_underwater_plant
                && let Some(water_tile) = cache.get_tile("minecraft:water").map(|t| t.to_vec())
            {
                blit_tile(
                    &mut rgba,
                    img_w,
                    dst_x0,
                    dst_y0,
                    tile_size,
                    &water_tile,
                    solid_factor * water_depth_tint,
                );
            }

            // 预取贴图并按光照混合贴图到目标区域
            let tile_copy = cache.get_tile(block_id).map(|t| t.to_vec());
            if let Some(tile) = tile_copy {
                let is_emissive = block_id == "minecraft:lava" || block_id == "minecraft:torch";
                let eff_factor = if is_emissive { 1.0 } else { solid_factor };
                blit_tile(
                    &mut rgba,
                    img_w,
                    dst_x0,
                    dst_y0,
                    tile_size,
                    &tile,
                    eff_factor * water_depth_tint,
                );
            }
        }
    }

    Ok(RenderedSliceImage {
        width: img_w,
        height: img_h,
        min_y: render_min_y,
        max_y: render_max_y,
        rgba,
    })
}

fn is_transparent_block(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:water"
            | "minecraft:ice"
            | "minecraft:snow"
            | "minecraft:oak_leaves"
            | "minecraft:birch_leaves"
            | "minecraft:spruce_leaves"
            | "minecraft:jungle_leaves"
            | "minecraft:acacia_leaves"
            | "minecraft:dark_oak_leaves"
            | "minecraft:cherry_leaves"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:poppy"
            | "minecraft:dandelion"
            | "minecraft:dead_bush"
            | "minecraft:cactus"
            | "minecraft:kelp"
            | "minecraft:seagrass"
    )
}

/// 绘制原版白天渐变天空（天顶 #5E8FEF → 地平线 #C2E0FF）
fn paint_sky_gradient(rgba: &mut [u8], w: u32, h: u32) {
    let top = [94.0f32, 143.0, 239.0];
    let mid = [138.0f32, 184.0, 250.0];
    let bot = [194.0f32, 224.0, 255.0];

    for y in 0..h {
        let t = (y as f32 / (h.max(2) - 1) as f32).clamp(0.0, 1.0);
        let (c0, c1, local_t) = if t < 0.45 {
            (top, mid, t / 0.45)
        } else {
            (mid, bot, (t - 0.45) / 0.55)
        };
        let r = (c0[0] + (c1[0] - c0[0]) * local_t).round() as u8;
        let g = (c0[1] + (c1[1] - c0[1]) * local_t).round() as u8;
        let b = (c0[2] + (c1[2] - c0[2]) * local_t).round() as u8;

        let row_start = (y * w * 4) as usize;
        for x in 0..w as usize {
            let idx = row_start + x * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }
}

/// 绘制原版风格方形太阳与柔和光晕
fn paint_pixel_sun(rgba: &mut [u8], w: u32, h: u32, tile_size: u32) {
    let sun_half = (tile_size * 3).max(14) as i32;
    let cx = (w as i32 * 4) / 5;
    let cy = ((h as i32) / 10).max(sun_half + 12);
    let halo_half = sun_half + (tile_size as i32 * 3);

    for y in (cy - halo_half).max(0)..(cy + halo_half).min(h as i32) {
        for x in (cx - halo_half).max(0)..(cx + halo_half).min(w as i32) {
            let dx = (x - cx).abs();
            let dy = (y - cy).abs();
            let cheb = dx.max(dy);
            let idx = ((y as u32 * w + x as u32) * 4) as usize;

            if cheb <= sun_half {
                let inner = cheb <= (sun_half * 2) / 3;
                rgba[idx] = 255;
                rgba[idx + 1] = if inner { 253 } else { 242 };
                rgba[idx + 2] = if inner { 228 } else { 165 };
            } else {
                let dist = ((dx * dx + dy * dy) as f32).sqrt();
                let max_d = halo_half as f32;
                if dist < max_d {
                    let alpha = (1.0 - dist / max_d).powf(2.2) * 0.42;
                    rgba[idx] = ((rgba[idx] as f32) * (1.0 - alpha) + 255.0 * alpha) as u8;
                    rgba[idx + 1] =
                        ((rgba[idx + 1] as f32) * (1.0 - alpha) + 244.0 * alpha) as u8;
                    rgba[idx + 2] =
                        ((rgba[idx + 2] as f32) * (1.0 - alpha) + 190.0 * alpha) as u8;
                }
            }
        }
    }
}

/// 绘制原版方块云（厚实云块配底部淡蓝阴影边，交错分布在上方天空）
fn paint_mc_clouds(rgba: &mut [u8], w: u32, h: u32, tile_size: u32, seed: i64, start_x: i32) {
    let band_ys = [
        ((h / 20).max(8), (tile_size * 2).max(16)),
        ((h / 9).max(36), (tile_size * 2 + tile_size / 2).max(20)),
        ((h / 6).max(68), (tile_size * 2).max(16)),
    ];

    for (band_idx, &(by, cloud_h)) in band_ys.iter().enumerate() {
        let mut cursor_x = ((band_idx as u32) * tile_size * 7) % (tile_size * 18).max(1);
        let mut step = 0i32;
        while cursor_x < w {
            let wx = (start_x >> 3) + step + (band_idx as i32) * 53;
            let mut h_val = (seed as u64)
                ^ (wx as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                ^ ((band_idx as u64 + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9));
            h_val = (h_val ^ (h_val >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);

            let len_blocks = 10 + (h_val % 17) as u32;
            let gap_blocks = 14 + ((h_val >> 8) % 24) as u32;
            let cloud_len = len_blocks * tile_size;

            if ((h_val >> 16) % 3) != 0 {
                for py in by..(by + cloud_h).min(h) {
                    let is_shadow = py >= by + cloud_h - (cloud_h / 4).max(2);
                    let alpha = if is_shadow { 0.78f32 } else { 0.90 };
                    let target = if is_shadow {
                        [214.0f32, 226.0, 244.0]
                    } else {
                        [252.0f32, 254.0, 255.0]
                    };
                    for px in cursor_x..(cursor_x + cloud_len).min(w) {
                        let idx = ((py * w + px) * 4) as usize;
                        rgba[idx] = (rgba[idx] as f32 * (1.0 - alpha) + target[0] * alpha) as u8;
                        rgba[idx + 1] =
                            (rgba[idx + 1] as f32 * (1.0 - alpha) + target[1] * alpha) as u8;
                        rgba[idx + 2] =
                            (rgba[idx + 2] as f32 * (1.0 - alpha) + target[2] * alpha) as u8;
                    }
                }
            }
            cursor_x += cloud_len + gap_blocks * tile_size;
            step += 1;
        }
    }
}

fn fill_rect(rgba: &mut [u8], img_w: u32, x0: u32, y0: u32, rw: u32, rh: u32, rgb: [u8; 3]) {
    for dy in 0..rh {
        let row_off = ((y0 + dy) * img_w + x0) as usize * 4;
        for dx in 0..rw as usize {
            let idx = row_off + dx * 4;
            rgba[idx] = rgb[0];
            rgba[idx + 1] = rgb[1];
            rgba[idx + 2] = rgb[2];
            rgba[idx + 3] = 255;
        }
    }
}

fn blit_tile(
    rgba: &mut [u8],
    img_w: u32,
    x0: u32,
    y0: u32,
    tile_size: u32,
    tile: &[u8],
    light_mul: f32,
) {
    for dy in 0..tile_size {
        let dst_row = ((y0 + dy) * img_w + x0) as usize * 4;
        let src_row = (dy * tile_size) as usize * 4;
        for dx in 0..tile_size as usize {
            let s_idx = src_row + dx * 4;
            let sa = tile[s_idx + 3] as f32 / 255.0;
            if sa <= 0.0 {
                continue;
            }
            let d_idx = dst_row + dx * 4;
            let sr = tile[s_idx] as f32 * light_mul;
            let sg = tile[s_idx + 1] as f32 * light_mul;
            let sb = tile[s_idx + 2] as f32 * light_mul;
            if sa >= 0.999 {
                rgba[d_idx] = sr.round().clamp(0.0, 255.0) as u8;
                rgba[d_idx + 1] = sg.round().clamp(0.0, 255.0) as u8;
                rgba[d_idx + 2] = sb.round().clamp(0.0, 255.0) as u8;
                rgba[d_idx + 3] = 255;
            } else {
                let inv = 1.0 - sa;
                rgba[d_idx] = (sr * sa + rgba[d_idx] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                rgba[d_idx + 1] =
                    (sg * sa + rgba[d_idx + 1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                rgba[d_idx + 2] =
                    (sb * sa + rgba[d_idx + 2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                rgba[d_idx + 3] = 255;
            }
        }
    }
}

/// 快速二维 BFS 天空光与熔岩发光传播
fn compute_2d_lighting(slice: &TerrainSlice, min_y: i32, max_y: i32) -> Vec<u8> {
    let w = slice.width;
    let rows = (max_y - min_y + 1) as usize;
    let mut light = vec![0u8; w * rows];
    let mut queue = VecDeque::new();

    for col in 0..w {
        let mut sky = 15u8;
        for r in (0..rows).rev() {
            let y = min_y + r as i32;
            let b = slice.block_at(col, y);
            let idx = r * w + col;
            if b == "minecraft:air" || b == "minecraft:snow" {
                light[idx] = sky;
                if sky > 1 {
                    queue.push_back((r, col));
                }
            } else if is_transparent_block(b) {
                let drop = if b == "minecraft:water" || b == "minecraft:kelp" || b == "minecraft:seagrass" {
                    2
                } else {
                    1
                };
                sky = sky.saturating_sub(drop);
                light[idx] = sky;
                if sky > 1 {
                    queue.push_back((r, col));
                }
            } else {
                sky = 0;
            }
            if b == "minecraft:lava" {
                light[idx] = 15;
                queue.push_back((r, col));
            }
        }
    }

    while let Some((r, c)) = queue.pop_front() {
        let cur = light[r * w + c];
        if cur <= 1 {
            continue;
        }
        let neighbors = [
            (r.wrapping_sub(1), c, r > 0),
            (r + 1, c, r + 1 < rows),
            (r, c.wrapping_sub(1), c > 0),
            (r, c + 1, c + 1 < w),
        ];
        for (nr, nc, ok) in neighbors {
            if !ok {
                continue;
            }
            let ny = min_y + nr as i32;
            let nb = slice.block_at(nc, ny);
            let trans = is_transparent_block(nb);
            let atten = if !trans {
                4
            } else if nb == "minecraft:water" {
                2
            } else {
                1
            };
            let next_l = cur.saturating_sub(atten);
            let n_idx = nr * w + nc;
            if next_l > light[n_idx] {
                light[n_idx] = next_l;
                if trans && next_l > 1 {
                    queue.push_back((nr, nc));
                }
            }
        }
    }

    light
}
