//! 原版 2D 地形切片生成管线
//!
//! 组合 `NoiseRouter`、`OverworldBiomeBuilder`、`SurfaceRules`、
//! 含水层、原版矿脉与群系树木植被，在固定 `Z` 切面上生成 `(X, Y)` 二维方块网格。

use std::collections::HashMap;
use std::path::Path;

use mml_base::archives::BaseArchive;
use rayon::prelude::*;

use super::biome::classify_overworld_biome;
use super::density::{ColumnCache, CompiledNoiseRouter, WorldgenDataPack};
use super::random::{LegacyRandomSource, mth_get_seed, random_world_seed};
use super::surface::{SurfaceContext, SurfaceSystem};

/// 2D 切片生成参数
#[derive(Debug, Clone)]
pub struct SliceConfig {
    /// 64 位世界种子
    pub seed: i64,
    /// 切片起始世界 X 坐标
    pub start_x: i32,
    /// 切片所处的世界 Z 坐标（固定切面）
    pub z: i32,
    /// 切片横向宽度，单位方块
    pub width: usize,
    /// 是否生成矿脉与矿石
    pub enable_ores: bool,
    /// 是否生成地表树木与植被
    pub enable_trees: bool,
    /// 是否启用地下含水层与熔岩
    pub enable_aquifers: bool,
}

impl Default for SliceConfig {
    /// 生成带全新随机种子的默认切片参数
    fn default() -> Self {
        Self::with_seed(random_world_seed())
    }
}

impl SliceConfig {
    /// 按指定世界种子构建默认切片参数
    ///
    /// - `seed`: 64 位世界种子
    ///
    /// # 返回值
    ///
    /// 起始 X 与 Z 为 0、宽 256、矿脉/树木/含水层全开的切片参数
    pub fn with_seed(seed: i64) -> Self {
        Self {
            seed,
            start_x: 0,
            z: 0,
            width: 256,
            enable_ores: true,
            enable_trees: true,
            enable_aquifers: true,
        }
    }
}

/// 生成完成的 2D 原版地形切片结果
#[derive(Debug, Clone)]
pub struct TerrainSlice {
    /// 世界种子
    pub seed: i64,
    /// 起始世界 X
    pub start_x: i32,
    /// 固定世界 Z
    pub z: i32,
    /// 横向宽度（方块数）
    pub width: usize,
    /// 纵向最低 Y（主世界为 -64）
    pub min_y: i32,
    /// 纵向总高度（主世界为 384）
    pub height: usize,
    /// 海平面 Y（主世界为 63）
    pub sea_level: i32,
    /// 方块调色板（索引 0 固定为 `minecraft:air`）
    pub palette: Vec<String>,
    /// 方块调色板下标网格，索引为 `(y - min_y) * width + col`
    pub blocks: Vec<u16>,
    /// 每列地表最高实体方块 Y（不含树叶/树干/草花）
    pub surface_y: Vec<i32>,
    /// 每列对应的地表群系 ID
    pub biomes: Vec<String>,
    /// 生成耗时，单位毫秒
    pub elapsed_ms: f64,
}

impl TerrainSlice {
    /// 构造调色板与坐标查表，返回 `(y, col)` 处方块 ID
    ///
    /// - `col`: 列下标
    /// - `y`: 世界 Y 坐标
    ///
    /// # 返回值
    ///
    /// 该处方块 ID；列或高度越界时为 `minecraft:air`
    #[inline]
    pub fn block_at(&self, col: usize, y: i32) -> &str {
        if col >= self.width || y < self.min_y || y >= self.min_y + self.height as i32 {
            return "minecraft:air";
        }
        let idx = (y - self.min_y) as usize * self.width + col;
        let pal_id = self.blocks[idx] as usize;
        self.palette
            .get(pal_id)
            .map(|s| s.as_str())
            .unwrap_or("minecraft:air")
    }
}

/// 每列临时元信息，供矿脉生成阶段查询地表群系
struct ColumnMeta {
    prelim_surface: i32,
    surface_biome: &'static str,
    underground_biome: &'static str,
    surface_depth: i32,
    surface_secondary: f64,
}

impl HasBiomeName for ColumnMeta {
    fn biome_name(&self) -> &str {
        self.surface_biome
    }
}

/// 原版世界生成引擎，持有从客户端 jar 读取的 worldgen JSON 配置
pub struct WorldGenEngine {
    pack: WorldgenDataPack,
}

impl WorldGenEngine {
    /// 从客户端 jar 文件路径初始化引擎
    ///
    /// - `jar_path`: 客户端 jar 文件路径
    ///
    /// # 返回值
    ///
    /// 成功返回加载好 worldgen 配置的引擎；打开 jar 或加载数据包失败时返回错误说明
    pub fn from_jar<P: AsRef<Path>>(jar_path: P) -> Result<Self, String> {
        let archive = BaseArchive::open_readonly(jar_path.as_ref())
            .map_err(|e| format!("打开客户端 jar 失败: {e:?}"))?;
        Self::from_archive(&archive)
    }

    /// 从已打开的客户端 jar 归档初始化引擎
    ///
    /// - `archive`: 已打开的客户端 jar 归档
    ///
    /// # 返回值
    ///
    /// 成功返回加载好 worldgen 配置的引擎；加载数据包失败时返回错误说明
    pub fn from_archive(archive: &BaseArchive) -> Result<Self, String> {
        let pack = WorldgenDataPack::load_from_archive(archive)?;
        Ok(Self { pack })
    }

    /// 获取已加载的原始配置包引用
    ///
    /// # 返回值
    ///
    /// 已加载配置包的共享引用
    pub fn data_pack(&self) -> &WorldgenDataPack {
        &self.pack
    }

    /// 生成一张 2D 原版主世界地形切片
    ///
    /// - `config`: 切片范围与功能开关，横向宽度限制在 `16..=4096`
    ///
    /// # 返回值
    ///
    /// 成功返回生成的 `TerrainSlice`；编译噪声路由或地表规则失败时返回错误说明
    pub fn generate_slice(&self, config: &SliceConfig) -> Result<TerrainSlice, String> {
        let t0 = std::time::Instant::now();
        let width = config.width.clamp(16, 4096);
        let min_y = self.pack.overworld.noise.min_y;
        let height = self.pack.overworld.noise.height as usize;
        let max_y = min_y + height as i32 - 1;
        let sea_level = self.pack.overworld.sea_level;

        let router = CompiledNoiseRouter::compile(&self.pack, config.seed)?;
        // 新版数据只有材质规则，老版只有内联 surface_rule
        let surface_sys = match &self.pack.material_rule {
            Some(rule) => SurfaceSystem::compile_with_root(
                rule.clone(),
                min_y,
                height as i32,
                &router.noises,
                &router.positional_factory,
            )?,
            None => {
                let rule = self
                    .pack
                    .overworld
                    .surface_rule
                    .as_ref()
                    .ok_or_else(|| "overworld.json 既没有材质规则也没有 surface_rule".to_string())?;
                SurfaceSystem::compile(
                    rule,
                    min_y,
                    height as i32,
                    &router.noises,
                    &router.positional_factory,
                )?
            }
        };

        // 1. 按 4×8 噪声单元并行采样 `final_density`（匹配原版 NoiseChunk 插值粒度）
        let cell_w = (self.pack.overworld.noise.size_horizontal.max(1) * 4) as usize; // 4
        let cell_h = (self.pack.overworld.noise.size_vertical.max(1) * 4) as usize; // 8
        let nx_cells = width.div_ceil(cell_w) + 1;
        let ny_cells = height.div_ceil(cell_h) + 1;

        let density_cols: Vec<Vec<f64>> = (0..nx_cells)
            .into_par_iter()
            .map(|cx| {
                let wx = config.start_x + (cx * cell_w) as i32;
                let mut cache = ColumnCache::new(router.nodes.len());
                cache.prepare_column(wx, config.z);
                let mut col_vals = Vec::with_capacity(ny_cells);
                for cy in 0..ny_cells {
                    let wy = (min_y + (cy * cell_h) as i32).min(max_y + 1);
                    col_vals.push(router.eval(router.final_density, wx, wy, config.z, &mut cache));
                }
                col_vals
            })
            .collect();

        // 2. 并行采样每列的气候、preliminary_surface_level 与原版地表信息
        let col_metas: Vec<ColumnMeta> = (0..width)
            .into_par_iter()
            .map(|col| {
                let wx = config.start_x + col as i32;
                let mut cache = ColumnCache::new(router.nodes.len());
                cache.prepare_column(wx, config.z);

                let prelim_surface = router
                    .eval(router.preliminary_surface_level, wx, 0, config.z, &mut cache)
                    .floor() as i32;
                let temp = router.eval(router.temperature, wx, sea_level, config.z, &mut cache);
                let humid = router.eval(router.vegetation, wx, sea_level, config.z, &mut cache);
                let cont = router.eval(router.continents, wx, sea_level, config.z, &mut cache);
                let erosion = router.eval(router.erosion, wx, sea_level, config.z, &mut cache);
                let weird = router.eval(router.ridges, wx, sea_level, config.z, &mut cache);

                let surface_biome =
                    classify_overworld_biome(temp, humid, cont, erosion, weird, 0.0);
                let underground_biome =
                    classify_overworld_biome(temp, humid, cont, erosion, weird, 0.5);

                ColumnMeta {
                    prelim_surface,
                    surface_biome,
                    underground_biome,
                    surface_depth: surface_sys.surface_depth(wx, config.z),
                    surface_secondary: surface_sys.surface_secondary(wx, config.z),
                }
            })
            .collect();

        // 3. 构建全局方块调色板与主网格
        let mut palette = Vec::with_capacity(64);
        let mut pal_map: HashMap<String, u16> = HashMap::new();
        let mut intern = |name: &str| -> u16 {
            if let Some(&id) = pal_map.get(name) {
                return id;
            }
            let id = palette.len() as u16;
            palette.push(name.to_string());
            pal_map.insert(name.to_string(), id);
            id
        };

        let id_air = intern("minecraft:air");
        let id_cave_air = intern("minecraft:cave_air");
        let id_stone = intern(self.pack.overworld.default_block.name());
        let id_water = intern(self.pack.overworld.default_fluid.name());
        let id_lava = intern("minecraft:lava");

        let mut grid = vec![id_air; width * height];
        let mut surface_y = vec![min_y; width];

        // 3a. 插值密度的实体判定、流体填充、矿脉矿化
        for col in 0..width {
            let wx = config.start_x + col as i32;
            let cx = col / cell_w;
            let tx = (col % cell_w) as f64 / cell_w as f64;
            let prelim = col_metas[col].prelim_surface;
            let mut cache = ColumnCache::new(router.nodes.len());
            cache.prepare_column(wx, config.z);

            let mut top_solid = min_y;
            for row in 0..height {
                let y = min_y + row as i32;
                let cy = row / cell_h;
                let ty = (row % cell_h) as f64 / cell_h as f64;

                let d00 = density_cols[cx][cy];
                let d10 = density_cols[cx + 1][cy];
                let d01 = density_cols[cx][cy + 1];
                let d11 = density_cols[cx + 1][cy + 1];

                let d0 = d00 + tx * (d10 - d00);
                let d1 = d01 + tx * (d11 - d01);
                let density = d0 + ty * (d1 - d0);

                let idx = row * width + col;
                if density > 0.0 {
                    // 原版 OreVeinifier（大型铜矿脉/铁矿脉）
                    let mut block_id = id_stone;
                    if let (Some(vein_toggle), Some(vein_ridged), Some(vein_gap)) = (
                        router.vein_toggle,
                        router.vein_ridged,
                        router.vein_gap,
                    ) && self.pack.overworld.ore_veins_enabled
                        && config.enable_ores
                        && (-60..=50).contains(&y)
                    {
                        let vt = router.eval(vein_toggle, wx, y, config.z, &mut cache);
                        if vt.abs() > 0.4 {
                            let vr = router.eval(vein_ridged, wx, y, config.z, &mut cache);
                            if vr < 0.0 {
                                let vg = router.eval(vein_gap, wx, y, config.z, &mut cache);
                                if vg > -0.3 {
                                    if vt > 0.0 && y > 0 {
                                        block_id = if vg > 0.1 {
                                            intern("minecraft:copper_ore")
                                        } else {
                                            intern("minecraft:granite")
                                        };
                                    } else if vt < 0.0 && y <= -8 {
                                        block_id = if vg > 0.1 {
                                            intern("minecraft:deepslate_iron_ore")
                                        } else {
                                            intern("minecraft:tuff")
                                        };
                                    }
                                }
                            }
                        }
                    }
                    grid[idx] = block_id;
                    top_solid = y;
                } else if y <= sea_level && y >= prelim - 2 {
                    grid[idx] = id_water;
                } else if y < prelim {
                    // 地下洞穴空间：深层熔岩或局部含水层
                    if config.enable_aquifers && y <= -54 {
                        grid[idx] = id_lava;
                    } else if config.enable_aquifers && y < 40 {
                        // 新版数据把含水层通道放进 aquifers 里；没有就当作没有水
                        let flooded = router
                            .fluid_level_floodedness
                            .map(|id| router.eval(id, wx, y, config.z, &mut cache))
                            .unwrap_or(0.0);
                        if flooded > 0.48 {
                            let lava_n = router
                                .lava
                                .map(|id| router.eval(id, wx, y, config.z, &mut cache))
                                .unwrap_or(0.0);
                            grid[idx] = if lava_n > 0.3 && y < 0 {
                                id_lava
                            } else {
                                id_water
                            };
                        } else {
                            grid[idx] = id_cave_air;
                        }
                    } else {
                        grid[idx] = id_cave_air;
                    }
                }
            }
            surface_y[col] = top_solid;
        }

        // 4. 原版 SurfaceRules 地表规则替换（按列自顶向下与自底向上统计深度）
        for col in 0..width {
            let wx = config.start_x + col as i32;
            let meta = &col_metas[col];

            let prev_top = if col > 0 {
                surface_y[col - 1]
            } else {
                surface_y[col]
            };
            let next_top = if col + 1 < width {
                surface_y[col + 1]
            } else {
                surface_y[col]
            };
            let is_steep = (surface_y[col] - prev_top).abs() >= 3
                || (surface_y[col] - next_top).abs() >= 3;

            let mut stone_depth_above = vec![0i32; height];
            let mut stone_depth_below = vec![0i32; height];
            let mut water_heights = vec![i32::MIN; height];

            let mut run_above = 0i32;
            let mut last_water = i32::MIN;
            for row in (0..height).rev() {
                let b = grid[row * width + col];
                if b == id_air || b == id_cave_air {
                    run_above = 0;
                    last_water = i32::MIN;
                } else if b == id_water || b == id_lava {
                    run_above = 0;
                    if b == id_water {
                        last_water = (min_y + row as i32) + 1;
                    }
                } else {
                    run_above += 1;
                    stone_depth_above[row] = run_above;
                    water_heights[row] = last_water;
                }
            }

            let mut run_below = 0i32;
            for row in 0..height {
                let b = grid[row * width + col];
                if b == id_air || b == id_cave_air || b == id_water || b == id_lava {
                    run_below = 0;
                } else {
                    run_below += 1;
                    stone_depth_below[row] = run_below;
                }
            }

            for row in 0..height {
                let idx = row * width + col;
                if grid[idx] != id_stone {
                    continue;
                }
                let y = min_y + row as i32;
                let biome = if y < meta.prelim_surface - 6 && stone_depth_above[row] <= 4 {
                    meta.underground_biome
                } else {
                    meta.surface_biome
                };
                let ctx = SurfaceContext {
                    x: wx,
                    y,
                    z: config.z,
                    biome,
                    preliminary_surface_level: meta.prelim_surface,
                    stone_depth_above: stone_depth_above[row],
                    stone_depth_below: stone_depth_below[row],
                    water_height: water_heights[row],
                    surface_depth: meta.surface_depth,
                    surface_secondary: meta.surface_secondary,
                    is_steep,
                };
                if let Some(replaced) = surface_sys.try_apply(&ctx) {
                    grid[idx] = intern(replaced);
                }
            }
        }

        // 预计算调色板查找辅助，避免后续矿脉/植被阶段频繁哈希
        let id_deepslate = intern("minecraft:deepslate");
        let id_tuff = intern("minecraft:tuff");
        let id_granite = intern("minecraft:granite");
        let id_diorite = intern("minecraft:diorite");
        let id_andesite = intern("minecraft:andesite");

        let is_stone_host = |id: u16| -> bool {
            id == id_stone || id == id_granite || id == id_diorite || id == id_andesite
        };
        let is_deepslate_host = |id: u16| -> bool { id == id_deepslate || id == id_tuff };

        // 5. 按区块确定性放置主世界矿脉（遵循 1.18+ 原版高度分布与暴露空气丢弃概率）
        if config.enable_ores {
            let min_chunk_x = (config.start_x - 16).div_euclid(16);
            let max_chunk_x = (config.start_x + width as i32 + 16).div_euclid(16);
            let chunk_z = config.z.div_euclid(16);

            let ore_ids = OreIds {
                coal: (intern("minecraft:coal_ore"), intern("minecraft:deepslate_coal_ore")),
                copper: (intern("minecraft:copper_ore"), intern("minecraft:deepslate_copper_ore")),
                iron: (intern("minecraft:iron_ore"), intern("minecraft:deepslate_iron_ore")),
                gold: (intern("minecraft:gold_ore"), intern("minecraft:deepslate_gold_ore")),
                redstone: (intern("minecraft:redstone_ore"), intern("minecraft:deepslate_redstone_ore")),
                lapis: (intern("minecraft:lapis_ore"), intern("minecraft:deepslate_lapis_ore")),
                diamond: (intern("minecraft:diamond_ore"), intern("minecraft:deepslate_diamond_ore")),
                emerald: (intern("minecraft:emerald_ore"), intern("minecraft:deepslate_emerald_ore")),
            };

            for cx in min_chunk_x..=max_chunk_x {
                let mut rng = LegacyRandomSource::set_decoration_seed(
                    config.seed,
                    cx * 16,
                    chunk_z * 16,
                );

                // 煤炭 0..240 (peak 96)
                for _ in 0..6 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = sample_triangular(&mut rng, 0, 240, 96);
                    let size = 5 + rng.next_int_bound(7) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.coal, 0.0, false, max_y,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
                // 铜矿 -16..112 (peak 48)
                for _ in 0..4 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = sample_triangular(&mut rng, -16, 112, 48);
                    let size = 4 + rng.next_int_bound(6) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.copper, 0.0, false, 112,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
                // 铁矿 -24..56 (peak 16) + 山地高空铁矿 80..240
                for _ in 0..5 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = sample_triangular(&mut rng, -24, 56, 16);
                    let size = 4 + rng.next_int_bound(5) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.iron, 0.0, false, 56,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
                for _ in 0..5 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = 80 + rng.next_int_bound(160);
                    let size = 4 + rng.next_int_bound(5) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.iron, 0.0, false, max_y,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
                // 金矿 -64..32 (peak -16)
                for _ in 0..2 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = sample_triangular(&mut rng, -64, 32, -16);
                    let size = 3 + rng.next_int_bound(4) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.gold, 0.5, false, 32,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
                // 青金石 -64..64 (peak 0)
                for _ in 0..2 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = sample_triangular(&mut rng, -64, 64, 0);
                    let size = 3 + rng.next_int_bound(4) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.lapis, 0.0, false, 64,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
                // 红石 -63..15
                for _ in 0..4 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = sample_triangular(&mut rng, -63, 15, -58);
                    let size = 4 + rng.next_int_bound(4) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.redstone, 0.0, false, 15,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
                // 钻石 -63..16（深层偏向且暴露空气 50% 丢弃）
                for _ in 0..3 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = (-63.0 + rng.next_double().powf(1.8) * 79.0).round() as i32;
                    let size = 2 + rng.next_int_bound(5) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.diamond, 0.5, false, 16,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
                // 绿宝石 -16..240（仅山地/山峰群系）
                for _ in 0..5 {
                    let wx = cx * 16 + rng.next_int_bound(16);
                    let wy = sample_triangular(&mut rng, -16, 240, 160);
                    let size = 1 + rng.next_int_bound(2) as usize;
                    place_ore_vein(
                        wx, wy, size, ore_ids.emerald, 0.0, true, max_y,
                        config.start_x, width, min_y, height, &col_metas,
                        &mut grid, &mut rng, is_stone_host, is_deepslate_host,
                    );
                }
            }
        }

        // 6. 按列确定性地表树木与植被（支持跨边界裁切，横向滑动保持一致）
        if config.enable_trees {
            let tree_pad = 6i32;
            let id_grass = intern("minecraft:grass_block");
            let id_podzol = intern("minecraft:podzol");
            let id_sand = intern("minecraft:sand");
            let id_red_sand = intern("minecraft:red_sand");
            let id_snow_block = intern("minecraft:snow_block");

            let flora_ids = FloraIds {
                oak_log: intern("minecraft:oak_log"),
                oak_leaves: intern("minecraft:oak_leaves"),
                birch_log: intern("minecraft:birch_log"),
                birch_leaves: intern("minecraft:birch_leaves"),
                spruce_log: intern("minecraft:spruce_log"),
                spruce_leaves: intern("minecraft:spruce_leaves"),
                jungle_log: intern("minecraft:jungle_log"),
                jungle_leaves: intern("minecraft:jungle_leaves"),
                acacia_log: intern("minecraft:acacia_log"),
                acacia_leaves: intern("minecraft:acacia_leaves"),
                dark_oak_log: intern("minecraft:dark_oak_log"),
                dark_oak_leaves: intern("minecraft:dark_oak_leaves"),
                cherry_log: intern("minecraft:cherry_log"),
                cherry_leaves: intern("minecraft:cherry_leaves"),
                cactus: intern("minecraft:cactus"),
                short_grass: intern("minecraft:short_grass"),
                poppy: intern("minecraft:poppy"),
                dandelion: intern("minecraft:dandelion"),
                dead_bush: intern("minecraft:dead_bush"),
                snow: intern("minecraft:snow"),
                kelp: intern("minecraft:kelp"),
                seagrass: intern("minecraft:seagrass"),
            };

            let mut col_cache = ColumnCache::new(router.nodes.len());

            for wx in (config.start_x - tree_pad)..(config.start_x + width as i32 + tree_pad) {
                let col_opt = usize::try_from(wx - config.start_x)
                    .ok()
                    .filter(|&c| c < width);

                let (sy, biome) = if let Some(col) = col_opt {
                    (surface_y[col], col_metas[col].surface_biome)
                } else {
                    col_cache.prepare_column(wx, config.z);
                    let prelim = router
                        .eval(router.preliminary_surface_level, wx, 0, config.z, &mut col_cache)
                        .floor() as i32;
                    let temp = router.eval(router.temperature, wx, sea_level, config.z, &mut col_cache);
                    let humid = router.eval(router.vegetation, wx, sea_level, config.z, &mut col_cache);
                    let cont = router.eval(router.continents, wx, sea_level, config.z, &mut col_cache);
                    let erosion = router.eval(router.erosion, wx, sea_level, config.z, &mut col_cache);
                    let weird = router.eval(router.ridges, wx, sea_level, config.z, &mut col_cache);
                    (prelim, classify_overworld_biome(temp, humid, cont, erosion, weird, 0.0))
                };

                let mut rng = LegacyRandomSource::new(
                    config.seed ^ mth_get_seed(wx, 17, config.z),
                );

                // 水下海带 / 海草
                if let Some(col) = col_opt
                    && sy < sea_level - 1
                {
                    let row_above = (sy + 1 - min_y) as usize;
                    if row_above < height && grid[row_above * width + col] == id_water {
                        if rng.next_double() < 0.14 {
                            let max_h = (sea_level - sy - 1).min(2 + rng.next_int_bound(6));
                            for k in 1..=max_h {
                                let r = (sy + k - min_y) as usize;
                                if r < height && grid[r * width + col] == id_water {
                                    grid[r * width + col] = flora_ids.kelp;
                                }
                            }
                        } else if rng.next_double() < 0.18 {
                            grid[row_above * width + col] = flora_ids.seagrass;
                        }
                    }
                    continue;
                }

                if sy < sea_level {
                    continue;
                }

                let tree_chance = biome_tree_chance(biome);
                let score = pos_unit_hash(config.seed, wx, config.z);
                if tree_chance > 0.0 && score < tree_chance {
                    let mut is_local_min = true;
                    for d in -4i32..=4 {
                        if d == 0 {
                            continue;
                        }
                        let other = pos_unit_hash(config.seed, wx + d, config.z);
                        if other < tree_chance && (other < score || (other == score && d < 0)) {
                            is_local_min = false;
                            break;
                        }
                    }
                    if is_local_min {
                        let ok_ground = match col_opt {
                            Some(col) => {
                                let g = grid[(sy - min_y) as usize * width + col];
                                g == id_grass || g == id_podzol || g == id_sand || g == id_red_sand
                            }
                            None => true,
                        };
                        if ok_ground {
                            place_biome_tree(
                                wx,
                                sy,
                                biome,
                                &flora_ids,
                                config.start_x,
                                width,
                                min_y,
                                height,
                                id_air,
                                &mut grid,
                                &mut rng,
                            );
                            continue;
                        }
                    }
                }

                // 地表草花与积雪层
                let Some(col) = col_opt else {
                    continue;
                };
                if sy + 1 > max_y {
                    continue;
                }
                let g = grid[(sy - min_y) as usize * width + col];
                let above_idx = (sy + 1 - min_y) as usize * width + col;
                if grid[above_idx] != id_air {
                    continue;
                }
                if super::biome::is_cold_enough_to_snow(biome, sy) && g != id_snow_block {
                    grid[above_idx] = flora_ids.snow;
                } else if g == id_sand || g == id_red_sand {
                    if (biome.contains("desert") || biome.contains("badlands"))
                        && rng.next_double() < 0.03
                    {
                        grid[above_idx] = flora_ids.dead_bush;
                    }
                } else if g == id_grass || g == id_podzol {
                    let r = rng.next_double();
                    if r < 0.14 {
                        grid[above_idx] = flora_ids.short_grass;
                    } else if r < 0.165 {
                        grid[above_idx] = if rng.next_int_bound(2) == 0 {
                            flora_ids.poppy
                        } else {
                            flora_ids.dandelion
                        };
                    }
                }
            }
        }

        let biomes = col_metas
            .into_iter()
            .map(|m| m.surface_biome.to_string())
            .collect();

        Ok(TerrainSlice {
            seed: config.seed,
            start_x: config.start_x,
            z: config.z,
            width,
            min_y,
            height,
            sea_level,
            palette,
            blocks: grid,
            surface_y,
            biomes,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        })
    }
}

struct OreIds {
    coal: (u16, u16),
    copper: (u16, u16),
    iron: (u16, u16),
    gold: (u16, u16),
    redstone: (u16, u16),
    lapis: (u16, u16),
    diamond: (u16, u16),
    emerald: (u16, u16),
}

struct FloraIds {
    oak_log: u16,
    oak_leaves: u16,
    birch_log: u16,
    birch_leaves: u16,
    spruce_log: u16,
    spruce_leaves: u16,
    jungle_log: u16,
    jungle_leaves: u16,
    acacia_log: u16,
    acacia_leaves: u16,
    dark_oak_log: u16,
    dark_oak_leaves: u16,
    cherry_log: u16,
    cherry_leaves: u16,
    cactus: u16,
    short_grass: u16,
    poppy: u16,
    dandelion: u16,
    dead_bush: u16,
    snow: u16,
    kelp: u16,
    seagrass: u16,
}

fn sample_triangular(rng: &mut LegacyRandomSource, min_v: i32, max_v: i32, peak: i32) -> i32 {
    let u = rng.next_double();
    let span = (max_v - min_v) as f64;
    let c = (peak - min_v) as f64 / span;
    if u < c {
        (min_v as f64 + (u * span * (peak - min_v) as f64).sqrt()).round() as i32
    } else {
        (max_v as f64 - ((1.0 - u) * span * (max_v - peak) as f64).sqrt()).round() as i32
    }
}

#[allow(clippy::too_many_arguments)]
fn place_ore_vein<M>(
    start_wx: i32,
    start_wy: i32,
    size: usize,
    pair: (u16, u16),
    discard_air_chance: f64,
    mountain_only: bool,
    max_ore_y: i32,
    slice_start_x: i32,
    width: usize,
    min_y: i32,
    height: usize,
    col_metas: &[M],
    grid: &mut [u16],
    rng: &mut LegacyRandomSource,
    is_stone: impl Fn(u16) -> bool,
    is_deepslate: impl Fn(u16) -> bool,
) where
    M: HasBiomeName,
{
    let mut wx = start_wx;
    let mut wy = start_wy;
    for _ in 0..size {
        if let Ok(col) = usize::try_from(wx - slice_start_x)
            && col < width
            && wy > min_y
            && wy <= max_ore_y
            && wy < min_y + height as i32
        {
            let b = col_metas[col].biome_name();
            let is_mtn = b.contains("peaks")
                || b.contains("slopes")
                || b.contains("grove")
                || b.contains("windswept");
            if !mountain_only || is_mtn {
                let row = (wy - min_y) as usize;
                let idx = row * width + col;
                let cur = grid[idx];
                let stone_ok = is_stone(cur);
                let ds_ok = is_deepslate(cur);
                if stone_ok || ds_ok {
                    let mut exposed = false;
                    if discard_air_chance > 0.0 {
                        let air = 0u16;
                        let cave_air = 1u16;
                        let check = |r: usize, c: usize| -> bool {
                            let id = grid[r * width + c];
                            id == air || id == cave_air
                        };
                        if (row + 1 < height && check(row + 1, col))
                            || (row > 0 && check(row - 1, col))
                            || (col > 0 && check(row, col - 1))
                            || (col + 1 < width && check(row, col + 1))
                        {
                            exposed = true;
                        }
                    }
                    if !exposed || rng.next_double() >= discard_air_chance {
                        grid[idx] = if ds_ok { pair.1 } else { pair.0 };
                    }
                }
            }
        }
        match rng.next_int_bound(4) {
            0 => wx += 1,
            1 => wx -= 1,
            2 => wy += 1,
            _ => wy -= 1,
        }
    }
}

trait HasBiomeName {
    fn biome_name(&self) -> &str;
}

fn pos_unit_hash(seed: i64, x: i32, z: i32) -> f64 {
    let mut h = (seed as u64)
        ^ (x as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (z as i64 as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    (h >> 11) as f64 / ((1u64 << 53) as f64)
}

fn biome_tree_chance(biome: &str) -> f64 {
    match biome {
        "minecraft:forest" | "minecraft:flower_forest" | "minecraft:dark_forest" => 0.16,
        "minecraft:birch_forest" => 0.14,
        "minecraft:taiga"
        | "minecraft:snowy_taiga"
        | "minecraft:old_growth_spruce_taiga"
        | "minecraft:old_growth_pine_taiga"
        | "minecraft:grove" => 0.15,
        "minecraft:jungle" | "minecraft:bamboo_jungle" => 0.18,
        "minecraft:sparse_jungle" => 0.06,
        "minecraft:cherry_grove" => 0.10,
        "minecraft:savanna" | "minecraft:savanna_plateau" => 0.055,
        "minecraft:swamp" | "minecraft:mangrove_swamp" => 0.09,
        "minecraft:windswept_forest" => 0.09,
        "minecraft:desert" => 0.045,
        "minecraft:plains" | "minecraft:sunflower_plains" | "minecraft:meadow" => 0.018,
        "minecraft:snowy_plains" => 0.02,
        _ => 0.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn place_biome_tree(
    center_wx: i32,
    base_y: i32,
    biome: &str,
    ids: &FloraIds,
    start_x: i32,
    width: usize,
    min_y: i32,
    height: usize,
    id_air: u16,
    grid: &mut [u16],
    rng: &mut LegacyRandomSource,
) {
    let set_if_air = |wx: i32, wy: i32, block: u16, grid: &mut [u16]| {
        if let Ok(col) = usize::try_from(wx - start_x)
            && col < width
            && wy >= min_y
            && wy < min_y + height as i32
        {
            let idx = (wy - min_y) as usize * width + col;
            if grid[idx] == id_air {
                grid[idx] = block;
            }
        }
    };

    if biome == "minecraft:desert" {
        let h = 2 + rng.next_int_bound(3);
        for dy in 1..=h {
            set_if_air(center_wx, base_y + dy, ids.cactus, grid);
        }
        return;
    }

    let (log, leaves, kind) = match biome {
        "minecraft:birch_forest" => (ids.birch_log, ids.birch_leaves, "birch"),
        "minecraft:taiga"
        | "minecraft:snowy_taiga"
        | "minecraft:old_growth_spruce_taiga"
        | "minecraft:old_growth_pine_taiga"
        | "minecraft:grove" => (ids.spruce_log, ids.spruce_leaves, "spruce"),
        "minecraft:jungle" | "minecraft:sparse_jungle" | "minecraft:bamboo_jungle" => {
            (ids.jungle_log, ids.jungle_leaves, "tall")
        }
        "minecraft:savanna" | "minecraft:savanna_plateau" => {
            (ids.acacia_log, ids.acacia_leaves, "acacia")
        }
        "minecraft:dark_oak" | "minecraft:dark_forest" => {
            (ids.dark_oak_log, ids.dark_oak_leaves, "round")
        }
        "minecraft:cherry_grove" => (ids.cherry_log, ids.cherry_leaves, "round"),
        _ => (ids.oak_log, ids.oak_leaves, "round"),
    };

    if kind == "spruce" {
        let h = 6 + rng.next_int_bound(4);
        for dy in 1..=h {
            set_if_air(center_wx, base_y + dy, log, grid);
        }
        set_if_air(center_wx, base_y + h + 1, leaves, grid);
        for dy in 2..=h {
            let from_top = h + 1 - dy;
            let rad = if from_top % 2 == 0 {
                (1 + from_top / 2).min(3)
            } else {
                (from_top / 2).min(2)
            };
            for dx in -rad..=rad {
                if dx != 0 {
                    set_if_air(center_wx + dx, base_y + dy, leaves, grid);
                }
            }
        }
        return;
    }

    if kind == "acacia" {
        let h = 5 + rng.next_int_bound(3);
        let lean = if rng.next_int_bound(2) == 0 { 1 } else { -1 };
        let bend = h / 2;
        for dy in 1..=h {
            let wx = if dy > bend {
                center_wx + lean
            } else {
                center_wx
            };
            set_if_air(wx, base_y + dy, log, grid);
        }
        let cx = center_wx + lean;
        let cy = base_y + h;
        for dx in -3..=3 {
            set_if_air(cx + dx, cy, leaves, grid);
        }
        for dx in -2..=2 {
            set_if_air(cx + dx, cy + 1, leaves, grid);
        }
        return;
    }

    let h = match kind {
        "tall" => 6 + rng.next_int_bound(4),
        "birch" => 5 + rng.next_int_bound(3),
        _ => 4 + rng.next_int_bound(3),
    };
    for dy in 1..=h {
        set_if_air(center_wx, base_y + dy, log, grid);
    }

    // 树冠按原版轮廓：下三层满宽、顶端收一格，树干露出两格
    let canopy_r: i32 = if kind == "tall" { 3 } else { 2 };
    let rows: [i32; 4] = [canopy_r, canopy_r, canopy_r, 1];
    let bottom = base_y + h - 2;
    for (index, &r) in rows.iter().enumerate() {
        let y = bottom + index as i32;
        for dx in -r..=r {
            // 最外层按概率缺一格，边缘不全是直线
            if r == canopy_r && dx.abs() == r && rng.next_int_bound(6) == 0 {
                continue;
            }
            set_if_air(center_wx + dx, y, leaves, grid);
        }
    }
}
