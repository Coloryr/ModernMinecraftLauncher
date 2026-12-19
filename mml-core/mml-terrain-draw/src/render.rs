//! 2D 原版地形切片图像渲染器
//!
//! 绘制完整的 Minecraft 白天天空（天顶至地平线渐变、像素太阳光晕、方块云层）、
//! 地下洞穴暗色岩壁背景与二维光照衰减，并将方块贴图拼合导出为 PNG。

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;

use crate::texture::{TextureSource, TileCache};
use crate::worldgen::TerrainSlice;

/// 树叶镂空处垫的深绿，避免树冠透出天空
const LEAF_SHADE: [u8; 3] = [42, 64, 30];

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
    /// 最高地形上方额外保留的天空行数，单位方块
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
    ///
    /// # 返回值
    ///
    /// 成功返回 PNG 字节；写 PNG 头或像素失败时返回错误说明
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
    ///
    /// - `path`: 输出 PNG 路径，父目录不存在时会自动创建
    ///
    /// # 返回值
    ///
    /// 写入成功返回 `Ok(())`；编码 PNG、创建目录或写文件失败时返回错误说明
    pub fn save_png<P: AsRef<Path>>(&self, path: P) -> Result<(), String> {
        let bytes = self.to_png_bytes()?;
        if let Some(parent) = path.as_ref().parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建输出目录失败: {e}"))?;
        }
        std::fs::write(path.as_ref(), bytes).map_err(|e| format!("写入 PNG 失败: {e}"))
    }
}

/// 将 `TerrainSlice` 渲染为带天空和原版贴图的 RGBA 位图
///
/// 洞穴与地下镂空铺一层极暗的岩壁底纹，不做跨层补全。
///
/// - `slice`: 要渲染的地形切片
/// - `tex_source`: 贴图来源
/// - `config`: 渲染配置
///
/// # 返回值
///
/// 成功返回渲染好的位图；贴图源初始化失败时返回错误说明
pub fn render_slice(
    slice: &TerrainSlice,
    tex_source: TextureSource,
    config: &RenderConfig,
) -> Result<RenderedSliceImage, String> {
    render_impl(slice, &[], tex_source, config)
}

/// 回填空洞用的邻层切片
pub struct BackSlice {
    /// 相对主切面的 Z 偏移，正负都可，调用方按距离由近到远排好
    pub z_offset: i32,
    /// 该 Z 平面上的切片
    pub slice: TerrainSlice,
}

/// 把主切面与两侧的邻层合成为一张图
///
/// 主切面上的洞穴空洞用最近的实体方块补上，越远的层压得越暗，洞体有纵深；
/// 补不到时继续用极暗的岩壁底纹。
/// - `front`: 主切面
/// - `back`: 邻层，按 `z_offset` 绝对值由近到远排列
/// - `tex_source`: 贴图来源
/// - `config`: 渲染配置
///
/// # 返回值
///
/// 成功返回合成的位图；贴图源初始化失败时返回错误说明
pub fn render_slice_stack(
    front: &TerrainSlice,
    back: &[BackSlice],
    tex_source: TextureSource,
    config: &RenderConfig,
) -> Result<RenderedSliceImage, String> {
    render_impl(front, back, tex_source, config)
}

/// 渲染主流程：`back` 是主切面两侧的邻层，用来回填空洞
fn render_impl(
    slice: &TerrainSlice,
    back: &[BackSlice],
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

    // 天空只铺到地表线：渐变压缩在天空这一段，云和太阳也按这段高度排
    let sky_px = (((render_max_y - highest_non_air) as u32).max(1) * tile_size).min(img_h);

    // 1. 绘制天空渐变背景
    if config.draw_sky {
        paint_sky_gradient(&mut rgba, img_w, img_h, sky_px);
        // 太阳先画、云后画，云飘过时压在太阳前面，与原版一致
        if config.draw_sun {
            paint_pixel_sun(&mut rgba, img_w, sky_px, tile_size);
        }
        if config.draw_clouds {
            // 云给太阳让开一块，避免太阳被云边切掉一半
            let (cx, cy, _, halo) = sun_geometry(img_w, sky_px, tile_size);
            let sun_box = (
                (cx - halo).max(0),
                (cy - halo).max(0),
                (cx + halo).min(img_w as i32),
                (cy + halo).min(sky_px as i32),
            );
            paint_mc_clouds(
                &mut rgba,
                img_w,
                sky_px,
                tile_size,
                slice.seed,
                slice.start_x,
                sun_box,
            );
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

    // 洞壁底纹：深板岩贴图压到极暗，避免洞穴成为纯黑硬块
    let wall_tile = {
        let deepslate = cache.get_tile("minecraft:deepslate").map(<[u8]>::to_vec);
        match deepslate {
            Some(tile) => Some(tile),
            None => cache.get_tile("minecraft:stone").map(<[u8]>::to_vec),
        }
    };

    // 回填用到的最远距离；补不到实体方块的洞壁按再往后一层压暗
    let deepest = back
        .iter()
        .map(|entry| entry.z_offset.unsigned_abs() as usize)
        .max()
        .unwrap_or(0);

    // 回填预计算：每个空洞格沿 ±Z 找到的最近实体方块与距离
    let cell_count = slice.width * render_rows;
    let mut fill_dist = vec![u32::MAX; cell_count];
    let mut fill_block: Vec<Option<&str>> = vec![None; cell_count];
    if !back.is_empty() {
        let ceiling = deepest as u32 + 1;
        for r in 0..render_rows {
            let y = render_max_y - r as i32;
            for col in 0..slice.width {
                let block_id = slice.block_at(col, y);
                let is_void = block_id == "minecraft:cave_air"
                    || (y < slice.surface_y[col] && is_transparent_block(block_id));
                if !is_void {
                    continue;
                }
                let cell = r * slice.width + col;
                match find_fill(back, col, y) {
                    Some((block, distance)) => {
                        fill_block[cell] = Some(block);
                        fill_dist[cell] = distance;
                    }
                    None => fill_dist[cell] = ceiling,
                }
            }
        }
        // 保序松弛：相邻格距离最多差 1，回填亮度不会一格格跳十几档
        relax_fill_dist(&mut fill_dist, slice.width, render_rows);
    }

    // 每格亮度：空洞格按回填距离算、实体格按天光算；回填时逐像素插值用
    let mut shade_grid = vec![1.0f32; cell_count];
    for r in 0..render_rows {
        let y = render_max_y - r as i32;
        let light_row = (y - render_min_y) as usize;
        for col in 0..slice.width {
            let cell = r * slice.width + col;
            let level = light_grid[light_row * slice.width + col];
            let solid = if config.cave_lighting {
                0.82 + (f32::from(level) / 15.0).powf(1.2) * 0.18
            } else {
                1.0
            };
            shade_grid[cell] = if fill_dist[cell] == u32::MAX {
                solid
            } else {
                fill_shade(fill_dist[cell] as usize) * solid
            };
        }
    }
    if !back.is_empty() {
        // 明暗再糊两遍，回填边界在几个格子里淡进周围的岩体，不留硬边
        blur_shade(&mut shade_grid, slice.width, render_rows, 2);
        blur_shade(&mut shade_grid, slice.width, render_rows, 2);
    }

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
            // 地下洞穴与镂空：铺极暗的岩壁底纹，透出贴图细节而不是纯黑
            let is_cave_void = block_id == "minecraft:cave_air";
            let is_underground_void = is_cave_void
                || (y < slice.surface_y[col] && is_transparent_block(block_id));
            if is_underground_void {
                let cell = r * slice.width + col;
                if fill_dist[cell] != u32::MAX {
                    // 亮度逐像素插值，洞体是连续的光衰减而不是一格一档
                    let tile = fill_block[cell]
                        .and_then(|block| cache.get_tile(block).map(<[u8]>::to_vec))
                        .or_else(|| wall_tile.clone());
                    match tile {
                        Some(tile) => blit_tile_soft(
                            &mut rgba,
                            img_w,
                            dst_x0,
                            dst_y0,
                            tile_size,
                            &tile,
                            &shade_grid,
                            slice.width,
                            render_rows,
                            r,
                            col,
                        ),
                        None => fill_rect(
                            &mut rgba,
                            img_w,
                            dst_x0,
                            dst_y0,
                            tile_size,
                            tile_size,
                            [12, 14, 20],
                        ),
                    }
                } else {
                    // 没有邻层可用：退回极暗岩壁 + 天光衰减
                    let wall_light = 0.22 + (f32::from(l_val) / 15.0).powf(1.1) * 0.18;
                    match &wall_tile {
                        Some(tile) => blit_tile(
                            &mut rgba, img_w, dst_x0, dst_y0, tile_size, tile, wall_light,
                        ),
                        None => fill_rect(
                            &mut rgba,
                            img_w,
                            dst_x0,
                            dst_y0,
                            tile_size,
                            tile_size,
                            [12, 14, 20],
                        ),
                    }
                }
                if is_cave_void {
                    continue;
                }
            }

            if block_id == "minecraft:air" {
                continue;
            }

            // 树叶贴图带三成镂空，先垫一层深绿，镂空处读成叶影而不是天空
            if block_id.ends_with("_leaves") {
                fill_rect(&mut rgba, img_w, dst_x0, dst_y0, tile_size, tile_size, LEAF_SHADE);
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
                if !is_emissive && water_depth_tint >= 0.999 {
                    // 实体方块也读同一张亮度网格：洞壁的暗会顺着岩体糊开，边界不再是一格硬边
                    blit_tile_soft(
                        &mut rgba,
                        img_w,
                        dst_x0,
                        dst_y0,
                        tile_size,
                        &tile,
                        &shade_grid,
                        slice.width,
                        render_rows,
                        r,
                        col,
                    );
                } else {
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
    }

    Ok(RenderedSliceImage {
        width: img_w,
        height: img_h,
        min_y: render_min_y,
        max_y: render_max_y,
        rgba,
    })
}

/// 沿 ±Z 找最近的实体方块，返回方块 ID 与该层距离
fn find_fill<'a>(back: &'a [BackSlice], col: usize, y: i32) -> Option<(&'a str, u32)> {
    for entry in back {
        let block = entry.slice.block_at(col, y);
        if is_transparent_block(block) {
            continue;
        }
        return Some((block, entry.z_offset.unsigned_abs()));
    }
    None
}

/// 保序松弛：把空洞格的距离场压成相邻最多差 1
///
/// 不做这一步，洞体边缘的格子会从 1 跳到十几，亮度一刀切下去像断层。
fn relax_fill_dist(dist: &mut [u32], width: usize, rows: usize) {
    const NONE: u32 = u32::MAX;
    for r in 0..rows {
        for c in 0..width {
            let idx = r * width + c;
            if dist[idx] == NONE {
                continue;
            }
            let up = if r > 0 { dist[idx - width] } else { NONE };
            let left = if c > 0 { dist[idx - 1] } else { NONE };
            let near = up.min(left);
            if near != NONE && near + 1 < dist[idx] {
                dist[idx] = near + 1;
            }
        }
    }
    for r in (0..rows).rev() {
        for c in (0..width).rev() {
            let idx = r * width + c;
            if dist[idx] == NONE {
                continue;
            }
            let down = if r + 1 < rows { dist[idx + width] } else { NONE };
            let right = if c + 1 < width { dist[idx + 1] } else { NONE };
            let near = down.min(right);
            if near != NONE && near + 1 < dist[idx] {
                dist[idx] = near + 1;
            }
        }
    }
}

/// 第 depth 层（从 1 起）回填方块的亮度系数：每往后一层亮度降 10%
fn fill_shade(distance: usize) -> f32 {
    0.9f32.powi(distance as i32)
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
///
/// - `horizon_px`: 地表线所在像素行，渐变在这条线上收到地平线色
fn paint_sky_gradient(rgba: &mut [u8], w: u32, h: u32, horizon_px: u32) {
    let top = [94.0f32, 143.0, 239.0];
    let mid = [138.0f32, 184.0, 250.0];
    let bot = [194.0f32, 224.0, 255.0];
    let horizon = horizon_px.max(2) as f32;

    for y in 0..h {
        let t = (y as f32 / (horizon - 1.0)).clamp(0.0, 1.0);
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
///
/// - `sky_h`: 天空带的像素高度，太阳按这段高度定位，不会压到地表
fn paint_pixel_sun(rgba: &mut [u8], w: u32, sky_h: u32, tile_size: u32) {
    let (cx, cy, sun_half, halo_half) = sun_geometry(w, sky_h, tile_size);

    for y in (cy - halo_half).max(0)..(cy + halo_half).min(sky_h as i32) {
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

/// 太阳位置与尺寸，返回 (圆心 x, 圆心 y, 方形半径, 光晕半径)
///
/// 云层用同一个结果避开太阳，免得太阳被云切成一条边。
fn sun_geometry(w: u32, sky_h: u32, tile_size: u32) -> (i32, i32, i32, i32) {
    let sun_half = (tile_size * 3).max(14) as i32;
    let halo_half = sun_half + (tile_size as i32 * 4);
    let cx = (w as i32 * 4) / 5;
    // 落在天空带偏上处，留出光晕不超出天顶
    let cy = ((sky_h as i32) * 22 / 100).clamp(halo_half + 4, (sky_h as i32) - halo_half - 4);
    (cx, cy, sun_half, halo_half)
}

/// 绘制原版方块云
///
/// 原版云是 4 格厚、由 12 格见方的云块拼起来的。天空里只排两条云带、留足空档：
/// 云多了会压着整片天空，看着比原版还挤。
///
/// - `sky_h`: 天空带像素高度
fn paint_mc_clouds(
    rgba: &mut [u8],
    w: u32,
    sky_h: u32,
    tile_size: u32,
    seed: i64,
    start_x: i32,
    sun_box: (i32, i32, i32, i32),
) {
    let cloud_h = tile_size * 4;
    if sky_h <= cloud_h * 2 {
        return;
    }
    let bands = [(0.10f32, 4u32), (0.34, 3)];
    for (band_idx, &(frac, thick)) in bands.iter().enumerate() {
        let band_h = tile_size * thick;
        let by = (sky_h as f32 * frac) as u32;
        if by + band_h >= sky_h {
            continue;
        }
        let mut cursor = -((tile_size * 9) as i32);
        let mut step = 0u64;
        while cursor < w as i32 {
            let key = ((start_x >> 4) as u64) ^ ((band_idx as u64) << 32);
            let h_val = mix64((seed as u64) ^ key.wrapping_add(step));
            // 按画面宽度的百分比定长，同一套参数在窗口背景和报告底图上比例一致
            let len = (w * (12 + (h_val % 14) as u32) / 100).max(tile_size * 6);
            let gap = (w * (10 + ((h_val >> 17) % 12) as u32) / 100).max(tile_size * 6);
            // 上下错开一点，免得一条带里的云整齐排在一条线上
            let jitter = ((h_val >> 24) % 4) as u32 * tile_size / 2;
            let cy = (by + jitter).min(sky_h.saturating_sub(band_h + 1));

            // 一半的位置留成纯天空，云量不至于太满
            if (h_val >> 33) & 1 == 0 {
                let x0 = cursor.max(0) as u32;
                let x1 = (cursor + len as i32).clamp(0, w as i32) as u32;
                let hits_sun = x1 as i32 > sun_box.0
                    && (x0 as i32) < sun_box.2
                    && (cy + band_h) as i32 > sun_box.1
                    && (cy as i32) < sun_box.3;
                if x1 > x0 && !hits_sun {
                    paint_cloud_band(rgba, w, x0, x1, cy, cy + band_h, tile_size, h_val);
                }
            }
            cursor += (len + gap) as i32;
            step += 1;
        }
    }
}

/// 画一朵云：白色主体 + 底边一格淡蓝阴影 + 顶部错开的短云
fn paint_cloud_band(
    rgba: &mut [u8],
    w: u32,
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
    tile_size: u32,
    h_val: u64,
) {
    cloud_rect(rgba, w, x0, x1, y0, y1, 0.86, [250.0, 252.0, 255.0]);
    // 底边压暗一格，云才有厚度
    let bottom = y1.saturating_sub(tile_size).max(y0);
    cloud_rect(rgba, w, x0, x1, bottom, y1, 0.78, [214.0, 226.0, 245.0]);
    // 顶上再错开一格：两侧收进量各自随机，轮廓不是对称的长条
    let left_inset = tile_size * ((h_val >> 9) % 4) as u32;
    let right_inset = tile_size * ((h_val >> 17) % 4) as u32;
    if x1 > x0 + left_inset + right_inset + tile_size && y0 >= tile_size {
        cloud_rect(
            rgba,
            w,
            x0 + left_inset,
            x1 - right_inset,
            y0 - tile_size,
            y0,
            0.86,
            [250.0, 252.0, 255.0],
        );
    }
}

/// 在画布上按 alpha 混合一个矩形
fn cloud_rect(
    rgba: &mut [u8],
    w: u32,
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
    alpha: f32,
    rgb: [f32; 3],
) {
    for y in y0..y1 {
        let row = (y * w) as usize * 4;
        for x in x0..x1 {
            let idx = row + x as usize * 4;
            for c in 0..3 {
                rgba[idx + c] = (rgba[idx + c] as f32 * (1.0 - alpha) + rgb[c] * alpha) as u8;
            }
        }
    }
}

/// 64 位混合哈希：同一 (种子, 步进) 永远给同一个值
fn mix64(mut v: u64) -> u64 {
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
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
            blend_pixel(rgba, dst_row + dx * 4, tile, src_row + dx * 4, light_mul);
        }
    }
}

/// 贴一格贴图，亮度按周围格中心做双线性插值
///
/// 回填的洞壁亮度本来是一格一档，直接贴会在格子边界留 10% 的台阶；
/// 逐像素插值后亮度跨格连续，洞体看起来是柔和的光衰减。
#[allow(clippy::too_many_arguments)]
fn blit_tile_soft(
    rgba: &mut [u8],
    img_w: u32,
    x0: u32,
    y0: u32,
    tile_size: u32,
    tile: &[u8],
    shade: &[f32],
    grid_w: usize,
    grid_rows: usize,
    row: usize,
    col: usize,
) {
    let steps = tile_size.max(1) as f32;
    for dy in 0..tile_size {
        let ty = (dy as f32 + 0.5) / steps;
        let dst_row = ((y0 + dy) * img_w + x0) as usize * 4;
        let src_row = (dy * tile_size) as usize * 4;
        for dx in 0..tile_size as usize {
            let tx = (dx as f32 + 0.5) / steps;
            let light = bilinear_shade(shade, grid_w, grid_rows, row, col, tx, ty);
            blend_pixel(rgba, dst_row + dx * 4, tile, src_row + dx * 4, light);
        }
    }
}

/// 可分离盒式模糊，参数是半径，单位格子
fn blur_shade(shade: &mut [f32], width: usize, rows: usize, radius: usize) {
    if radius == 0 || width == 0 || rows == 0 {
        return;
    }
    let mut tmp = shade.to_vec();
    for r in 0..rows {
        for c in 0..width {
            let lo = c.saturating_sub(radius);
            let hi = (c + radius).min(width - 1);
            let mut sum = 0.0;
            for k in lo..=hi {
                sum += shade[r * width + k];
            }
            tmp[r * width + c] = sum / (hi - lo + 1) as f32;
        }
    }
    for c in 0..width {
        for r in 0..rows {
            let lo = r.saturating_sub(radius);
            let hi = (r + radius).min(rows - 1);
            let mut sum = 0.0;
            for k in lo..=hi {
                sum += tmp[k * width + c];
            }
            shade[r * width + c] = sum / (hi - lo + 1) as f32;
        }
    }
}

/// 在格 (row, col) 内按位置 (tx, ty) 取四邻格中心亮度的双线性插值
#[allow(clippy::too_many_arguments)]
fn bilinear_shade(
    shade: &[f32],
    grid_w: usize,
    grid_rows: usize,
    row: usize,
    col: usize,
    tx: f32,
    ty: f32,
) -> f32 {
    let left = col.saturating_sub(1);
    let right = (col + 1).min(grid_w - 1);
    let up = row.saturating_sub(1);
    let down = (row + 1).min(grid_rows - 1);

    let (c0, c1, ax) = if tx < 0.5 {
        (left, col, tx + 0.5)
    } else {
        (col, right, tx - 0.5)
    };
    let (r0, r1, ay) = if ty < 0.5 {
        (up, row, ty + 0.5)
    } else {
        (row, down, ty - 0.5)
    };

    let s00 = shade[r0 * grid_w + c0];
    let s01 = shade[r0 * grid_w + c1];
    let s10 = shade[r1 * grid_w + c0];
    let s11 = shade[r1 * grid_w + c1];
    let top = s00 + (s01 - s00) * ax;
    let bottom = s10 + (s11 - s10) * ax;
    top + (bottom - top) * ay
}

/// 把一格贴图的单个像素混到目标图上
#[inline]
fn blend_pixel(rgba: &mut [u8], d_idx: usize, tile: &[u8], s_idx: usize, light_mul: f32) {
    let sa = tile[s_idx + 3] as f32 / 255.0;
    if sa <= 0.0 {
        return;
    }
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
