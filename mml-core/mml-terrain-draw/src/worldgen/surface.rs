//! 原版 Minecraft `SurfaceRules` 地表规则求值器
//!
//! 直接反序列化 `overworld.json` 的 `surface_rule` 树并按列执行，
//! 生成基岩层、深板岩过渡层、泥土/草方块/沙子/陶瓦/积雪等原版地层。

use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;

use super::biome::is_cold_enough_to_snow;
use super::noise::NormalNoise;
use super::random::{XoroshiroPositionalRandomFactory, XoroshiroRandomSource};

/// 垂直锚点
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum VerticalAnchorJson {
    Absolute { absolute: i32 },
    AboveBottom { above_bottom: i32 },
    BelowTop { below_top: i32 },
}

impl VerticalAnchorJson {
    /// 解析为世界绝对 Y 坐标
    #[inline]
    pub fn resolve(&self, min_y: i32, height: i32) -> i32 {
        match *self {
            Self::Absolute { absolute } => absolute,
            Self::AboveBottom { above_bottom } => min_y + above_bottom,
            Self::BelowTop { below_top } => min_y + height - 1 - below_top,
        }
    }
}

/// 方块状态 JSON
#[derive(Debug, Clone, Deserialize)]
pub struct RuleBlockStateJson {
    #[serde(rename = "Name")]
    pub name: String,
}

/// `surface_rule` 规则节点 JSON
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum SurfaceRuleJson {
    #[serde(rename = "minecraft:sequence")]
    Sequence { sequence: Vec<SurfaceRuleJson> },
    #[serde(rename = "minecraft:condition")]
    Condition {
        if_true: SurfaceConditionJson,
        then_run: Box<SurfaceRuleJson>,
    },
    #[serde(rename = "minecraft:block")]
    Block { result_state: RuleBlockStateJson },
    #[serde(rename = "minecraft:bandlands")]
    Bandlands {},
}

/// `surface_rule` 条件节点 JSON
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum SurfaceConditionJson {
    #[serde(rename = "minecraft:vertical_gradient")]
    VerticalGradient {
        random_name: String,
        true_at_and_below: VerticalAnchorJson,
        false_at_and_above: VerticalAnchorJson,
    },
    #[serde(rename = "minecraft:above_preliminary_surface")]
    AbovePreliminarySurface {},
    #[serde(rename = "minecraft:stone_depth")]
    StoneDepth {
        offset: i32,
        add_surface_depth: bool,
        secondary_depth_range: i32,
        surface_type: String,
    },
    #[serde(rename = "minecraft:biome")]
    Biome { biome_is: Vec<String> },
    #[serde(rename = "minecraft:y_above")]
    YAbove {
        anchor: VerticalAnchorJson,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    #[serde(rename = "minecraft:noise_threshold")]
    NoiseThreshold {
        noise: String,
        min_threshold: f64,
        max_threshold: f64,
    },
    #[serde(rename = "minecraft:water")]
    Water {
        offset: i32,
        surface_depth_multiplier: i32,
        add_stone_depth: bool,
    },
    #[serde(rename = "minecraft:temperature")]
    Temperature {},
    #[serde(rename = "minecraft:steep")]
    Steep {},
    #[serde(rename = "minecraft:hole")]
    Hole {},
    #[serde(rename = "minecraft:not")]
    Not { invert: Box<SurfaceConditionJson> },
}

/// 编译后的原版地表系统（含噪声、随机工厂、恶地陶瓦带与编译后规则树）
pub struct SurfaceSystem {
    root_rule: SurfaceRuleJson,
    min_y: i32,
    height: i32,
    noises: HashMap<String, Arc<NormalNoise>>,
    surface_noise: Option<Arc<NormalNoise>>,
    surface_secondary_noise: Option<Arc<NormalNoise>>,
    clay_bands_offset_noise: Option<Arc<NormalNoise>>,
    clay_bands: Vec<&'static str>,
    random_factories: HashMap<String, XoroshiroPositionalRandomFactory>,
}

impl SurfaceSystem {
    /// 从 `overworld.json` 的 `surface_rule`、噪声映射与根随机工厂构建
    pub fn compile(
        rule_val: &serde_json::Value,
        min_y: i32,
        height: i32,
        noises: &HashMap<String, Arc<NormalNoise>>,
        base_factory: &XoroshiroPositionalRandomFactory,
    ) -> Result<Self, String> {
        let root_rule: SurfaceRuleJson = serde_json::from_value(rule_val.clone())
            .map_err(|e| format!("解析 surface_rule 失败: {e}"))?;

        let mut random_factories = HashMap::new();
        collect_random_names(&root_rule, base_factory, &mut random_factories);

        let clay_bands_rng = base_factory.from_hash_of("minecraft:clay_bands");
        let clay_bands = generate_clay_bands(clay_bands_rng);

        Ok(Self {
            root_rule,
            min_y,
            height,
            noises: noises.clone(),
            surface_noise: noises.get("minecraft:surface").cloned(),
            surface_secondary_noise: noises.get("minecraft:surface_secondary").cloned(),
            clay_bands_offset_noise: noises.get("minecraft:clay_bands_offset").cloned(),
            clay_bands,
            random_factories,
        })
    }

    /// 计算给定水平坐标 `(x, z)` 的表层泥土/沙子厚度（照 `SurfaceSystem.getSurfaceDepth`）
    pub fn surface_depth(&self, x: i32, z: i32) -> i32 {
        let Some(sn) = &self.surface_noise else {
            return 3;
        };
        let v = sn.get_value(x as f64, 0.0, z as f64);
        (v * 2.75 + 3.0 + (x as f64 * 0.25).sin() * 0.0 + 0.0) as i32
    }

    /// 计算 `secondary_depth_range` 扰动（照 `SurfaceSystem.getSurfaceSecondary`）
    pub fn surface_secondary(&self, x: i32, z: i32) -> f64 {
        self.surface_secondary_noise
            .as_ref()
            .map(|n| n.get_value(x as f64, 0.0, z as f64))
            .unwrap_or(0.0)
    }

    /// 取恶地分层陶瓦方块 ID
    pub fn bandlands_block(&self, x: i32, y: i32, z: i32) -> &'static str {
        let offset = self
            .clay_bands_offset_noise
            .as_ref()
            .map(|n| (n.get_value(x as f64, 0.0, z as f64) * 4.0).round() as i32)
            .unwrap_or(0);
        let len = self.clay_bands.len() as i32;
        let idx = (((y + offset) % len) + len) % len;
        self.clay_bands[idx as usize]
    }

    /// 在指定方块上下文下按规则树求值最终替换方块
    pub fn try_apply<'a>(&'a self, ctx: &SurfaceContext<'a>) -> Option<&'a str> {
        self.eval_rule(&self.root_rule, ctx)
    }

    fn eval_rule<'a>(
        &'a self,
        rule: &'a SurfaceRuleJson,
        ctx: &SurfaceContext<'a>,
    ) -> Option<&'a str> {
        match rule {
            SurfaceRuleJson::Sequence { sequence } => {
                for item in sequence {
                    if let Some(block) = self.eval_rule(item, ctx) {
                        return Some(block);
                    }
                }
                None
            }
            SurfaceRuleJson::Condition { if_true, then_run } => {
                if self.eval_cond(if_true, ctx) {
                    self.eval_rule(then_run, ctx)
                } else {
                    None
                }
            }
            SurfaceRuleJson::Block { result_state } => Some(result_state.name.as_str()),
            SurfaceRuleJson::Bandlands {} => Some(self.bandlands_block(ctx.x, ctx.y, ctx.z)),
        }
    }

    fn eval_cond(&self, cond: &SurfaceConditionJson, ctx: &SurfaceContext<'_>) -> bool {
        match cond {
            SurfaceConditionJson::VerticalGradient {
                random_name,
                true_at_and_below,
                false_at_and_above,
            } => {
                let y_true = true_at_and_below.resolve(self.min_y, self.height);
                let y_false = false_at_and_above.resolve(self.min_y, self.height);
                if ctx.y <= y_true {
                    return true;
                }
                if ctx.y >= y_false {
                    return false;
                }
                let p = (y_false - ctx.y) as f64 / (y_false - y_true) as f64;
                let Some(factory) = self.random_factories.get(random_name) else {
                    return false;
                };
                let mut rng = factory.at(ctx.x, ctx.y, ctx.z);
                (rng.next_float() as f64) < p
            }
            SurfaceConditionJson::AbovePreliminarySurface {} => {
                ctx.y >= ctx.preliminary_surface_level
            }
            SurfaceConditionJson::StoneDepth {
                offset,
                add_surface_depth,
                secondary_depth_range,
                surface_type,
            } => {
                let depth = if surface_type == "ceiling" {
                    ctx.stone_depth_below
                } else {
                    ctx.stone_depth_above
                };
                let mut threshold = 1 + *offset;
                if *add_surface_depth {
                    threshold += ctx.surface_depth;
                }
                if *secondary_depth_range != 0 {
                    let s = ctx.surface_secondary.clamp(-1.0, 1.0);
                    let extra = ((s + 1.0) * 0.5 * (*secondary_depth_range as f64)) as i32;
                    threshold += extra;
                }
                depth <= threshold
            }
            SurfaceConditionJson::Biome { biome_is } => {
                biome_is.iter().any(|b| b == ctx.biome)
            }
            SurfaceConditionJson::YAbove {
                anchor,
                surface_depth_multiplier,
                add_stone_depth,
            } => {
                let base_y = anchor.resolve(self.min_y, self.height);
                let stone_off = if *add_stone_depth {
                    ctx.stone_depth_above
                } else {
                    0
                };
                ctx.y + stone_off >= base_y + ctx.surface_depth * *surface_depth_multiplier
            }
            SurfaceConditionJson::NoiseThreshold {
                noise,
                min_threshold,
                max_threshold,
            } => {
                let Some(n) = self.noises.get(noise) else {
                    return false;
                };
                let v = n.get_value(ctx.x as f64, 0.0, ctx.z as f64);
                v >= *min_threshold && v <= *max_threshold
            }
            SurfaceConditionJson::Water {
                offset,
                surface_depth_multiplier,
                add_stone_depth,
            } => {
                if ctx.water_height == i32::MIN {
                    return true;
                }
                let stone_off = if *add_stone_depth {
                    ctx.stone_depth_above
                } else {
                    0
                };
                ctx.y + stone_off
                    >= ctx.water_height + *offset + ctx.surface_depth * *surface_depth_multiplier
            }
            SurfaceConditionJson::Temperature {} => is_cold_enough_to_snow(ctx.biome, ctx.y),
            SurfaceConditionJson::Steep {} => ctx.is_steep,
            SurfaceConditionJson::Hole {} => ctx.surface_depth <= 0,
            SurfaceConditionJson::Not { invert } => !self.eval_cond(invert, ctx),
        }
    }
}

/// 地表规则单格求值上下文
pub struct SurfaceContext<'a> {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub biome: &'a str,
    pub preliminary_surface_level: i32,
    pub stone_depth_above: i32,
    pub stone_depth_below: i32,
    pub water_height: i32,
    pub surface_depth: i32,
    pub surface_secondary: f64,
    pub is_steep: bool,
}

fn collect_random_names(
    rule: &SurfaceRuleJson,
    base: &XoroshiroPositionalRandomFactory,
    out: &mut HashMap<String, XoroshiroPositionalRandomFactory>,
) {
    match rule {
        SurfaceRuleJson::Sequence { sequence } => {
            for r in sequence {
                collect_random_names(r, base, out);
            }
        }
        SurfaceRuleJson::Condition { if_true, then_run } => {
            collect_cond_randoms(if_true, base, out);
            collect_random_names(then_run, base, out);
        }
        SurfaceRuleJson::Block { .. } | SurfaceRuleJson::Bandlands {} => {}
    }
}

fn collect_cond_randoms(
    cond: &SurfaceConditionJson,
    base: &XoroshiroPositionalRandomFactory,
    out: &mut HashMap<String, XoroshiroPositionalRandomFactory>,
) {
    match cond {
        SurfaceConditionJson::VerticalGradient { random_name, .. } => {
            out.entry(random_name.clone())
                .or_insert_with(|| base.from_hash_of(random_name).fork_positional());
        }
        SurfaceConditionJson::Not { invert } => collect_cond_randoms(invert, base, out),
        _ => {}
    }
}

/// 按原版 `SurfaceSystem.generateBands` 生成 192 格循环恶地陶瓦带
fn generate_clay_bands(mut rng: XoroshiroRandomSource) -> Vec<&'static str> {
    let mut bands = vec!["minecraft:terracotta"; 192];

    let mut i = 0usize;
    while i < bands.len() {
        i += rng.next_int_bound(5) as usize + 1;
        if i < bands.len() {
            bands[i] = "minecraft:orange_terracotta";
        }
        i += 1;
    }

    make_bands(&mut rng, &mut bands, 1, "minecraft:yellow_terracotta");
    make_bands(&mut rng, &mut bands, 2, "minecraft:brown_terracotta");
    make_bands(&mut rng, &mut bands, 1, "minecraft:red_terracotta");

    let white_count = rng.next_int_bound(7) + 9;
    let mut pos = 0usize;
    for _ in 0..white_count {
        pos += rng.next_int_bound(16) as usize + 4;
        if pos >= bands.len() {
            break;
        }
        bands[pos] = "minecraft:white_terracotta";
        if pos >= 1 && rng.next_int_bound(2) == 0 {
            bands[pos - 1] = "minecraft:light_gray_terracotta";
        }
        if pos + 1 < bands.len() && rng.next_int_bound(2) == 0 {
            bands[pos + 1] = "minecraft:light_gray_terracotta";
        }
        pos += 1;
    }

    bands
}

fn make_bands(
    rng: &mut XoroshiroRandomSource,
    bands: &mut [&'static str],
    base_width: usize,
    block: &'static str,
) {
    let count = rng.next_int_bound(10) + 6;
    for _ in 0..count {
        let width = base_width + rng.next_int_bound(3) as usize;
        let start = rng.next_int_bound(bands.len() as i32) as usize;
        for j in 0..width {
            if start + j < bands.len() {
                bands[start + j] = block;
            }
        }
    }
}
