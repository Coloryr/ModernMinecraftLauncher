//! 原版 Minecraft 数据驱动 `DensityFunction` AST 与 `NoiseRouter`
//!
//! 直接从客户端 jar 的 `data/minecraft/worldgen/` 加载：
//! - `noise_settings/overworld.json`
//! - `density_function/**/*.json`
//! - `noise/*.json`
//! 并按当前世界种子编译为可高速求值的原版密度图。

use std::collections::HashMap;
use std::sync::Arc;

use mml_base::archives::BaseArchive;
use serde::Deserialize;

use super::noise::{BlendedNoise, NormalNoise};
use super::random::{XoroshiroPositionalRandomFactory, XoroshiroRandomSource};

/// 密度函数节点 ID（在 `NoiseRouter` 节点池中的索引）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DfId(pub usize);

/// 客户端 jar 中的原始世界生成配置包（可跨多个种子复用，无需重复读 jar）
#[derive(Debug, Clone)]
pub struct WorldgenDataPack {
    /// 主世界 noise_settings
    pub overworld: NoiseSettingsJson,
    /// `noise/*.json` 参数表，键如 `minecraft:continentalness`
    pub noises: HashMap<String, NoiseParamsJson>,
    /// `density_function/*.json` 节点表，键如 `minecraft:overworld/sloped_cheese`
    pub density_functions: HashMap<String, DfJson>,
    /// 新版材质规则展开后的规则树；老版数据只看 `surface_rule`
    pub material_rule: Option<super::surface::SurfaceRuleJson>,
}

impl WorldgenDataPack {
    /// 从已打开的客户端 jar 归档按需加载主世界全部 worldgen JSON
    ///
    /// - `archive`: 已打开的客户端 jar 归档
    ///
    /// # 返回值
    ///
    /// 成功返回加载好的主世界数据包；读取或解析 JSON、展开材质规则失败时返回错误说明
    pub fn load_from_archive(archive: &BaseArchive) -> Result<Self, String> {
        let ov_bytes = archive
            .read("data/minecraft/worldgen/noise_settings/overworld.json")
            .map_err(|e| format!("读取 overworld.json 失败: {e:?}"))?;
        let overworld: NoiseSettingsJson = serde_json::from_slice(&ov_bytes)
            .map_err(|e| format!("解析 overworld.json 失败: {e}"))?;

        let mut noises = HashMap::new();
        let mut density_functions = HashMap::new();

        // 从已知引用出发做递归按需加载，无需遍历全量条目
        let router = &overworld.noise_router;
        let mut df_queue: Vec<DfJson> = [
            router.barrier.as_ref(),
            router.fluid_level_floodedness.as_ref(),
            router.fluid_level_spread.as_ref(),
            router.lava.as_ref(),
            router.temperature.as_ref(),
            router.vegetation.as_ref(),
            router.continents.as_ref(),
            router.erosion.as_ref(),
            router.depth.as_ref(),
            router.ridges.as_ref(),
            router.preliminary_surface_level.as_ref(),
            router.final_density.as_ref(),
            router.vein_toggle.as_ref(),
            router.vein_ridged.as_ref(),
            router.vein_gap.as_ref(),
        ]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
        // 新版把含水层参数单独放一块，里面的密度函数也要按需加载
        if let Some(aquifers) = &overworld.aquifers {
            for node in [
                &aquifers.barrier,
                &aquifers.fluid_level_floodedness,
                &aquifers.fluid_level_spread,
                &aquifers.lava,
                &aquifers.surface_level,
            ] {
                df_queue.push(node.clone());
            }
        }

        while let Some(node) = df_queue.pop() {
            collect_refs_and_load(
                &node,
                archive,
                &mut noises,
                &mut density_functions,
                &mut df_queue,
            )?;
        }

        // SurfaceRule 与表面层额外用到的原版噪声
        for extra_noise in [
            "minecraft:surface",
            "minecraft:surface_secondary",
            "minecraft:clay_bands_offset",
            "minecraft:badlands_surface",
            "minecraft:iceberg_surface",
            "minecraft:iceberg_pillar",
            "minecraft:iceberg_pillar_roof",
            "minecraft:calcite",
            "minecraft:gravel",
            "minecraft:packed_ice",
            "minecraft:ice",
            "minecraft:soul_sand_layer",
            "minecraft:gravel_layer",
            "minecraft:patch",
            "minecraft:netherrack",
            "minecraft:nether_wart",
            "minecraft:nether_state_selector",
        ] {
            ensure_noise(extra_noise, archive, &mut noises)?;
        }

        // 新版材质规则：在这里就展开成规则树，切片阶段直接拿来求值
        let material_rule = match &overworld.material_rule {
            Some(id) => Some(super::surface::MaterialRuleLoader::new(archive).load_rule(id)?),
            None => None,
        };

        Ok(Self {
            overworld,
            noises,
            density_functions,
            material_rule,
        })
    }
}

fn resource_to_path(kind: &str, id: &str) -> Option<String> {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    Some(format!("data/{ns}/worldgen/{kind}/{path}.json"))
}

fn ensure_noise(
    id: &str,
    archive: &BaseArchive,
    noises: &mut HashMap<String, NoiseParamsJson>,
) -> Result<(), String> {
    if noises.contains_key(id) {
        return Ok(());
    }
    let Some(path) = resource_to_path("noise", id) else {
        return Ok(());
    };
    if let Ok(bytes) = archive.read(&path) {
        let parsed: NoiseParamsJson = serde_json::from_slice(&bytes)
            .map_err(|e| format!("解析噪声 {id} 失败: {e}"))?;
        noises.insert(id.to_string(), parsed);
    }
    Ok(())
}

fn ensure_df(
    id: &str,
    archive: &BaseArchive,
    dfs: &mut HashMap<String, DfJson>,
    queue: &mut Vec<DfJson>,
) -> Result<(), String> {
    if dfs.contains_key(id) {
        return Ok(());
    }
    let path = resource_to_path("density_function", id)
        .ok_or_else(|| format!("无效的 density_function ID: {id}"))?;
    let bytes = archive
        .read(&path)
        .map_err(|e| format!("读取 density_function {id} ({path}) 失败: {e:?}"))?;
    let parsed: DfJson = serde_json::from_slice(&bytes)
        .map_err(|e| format!("解析 density_function {id} 失败: {e}"))?;
    dfs.insert(id.to_string(), parsed.clone());
    queue.push(parsed);
    Ok(())
}

fn collect_refs_and_load(
    node: &DfJson,
    archive: &BaseArchive,
    noises: &mut HashMap<String, NoiseParamsJson>,
    dfs: &mut HashMap<String, DfJson>,
    queue: &mut Vec<DfJson>,
) -> Result<(), String> {
    match node {
        DfJson::Constant(_) => {}
        DfJson::Reference(id) => {
            ensure_df(id, archive, dfs, queue)?;
        }
        DfJson::Object(obj) => match obj.as_ref() {
            DfObjectJson::Abs { argument }
            | DfObjectJson::Square { argument }
            | DfObjectJson::Cube { argument }
            | DfObjectJson::HalfNegative { argument }
            | DfObjectJson::QuarterNegative { argument }
            | DfObjectJson::Squeeze { argument }
            | DfObjectJson::Invert { argument }
            | DfObjectJson::Negate { argument }
            | DfObjectJson::BlendDensity { argument }
            | DfObjectJson::FlatCache { argument }
            | DfObjectJson::Cache2d { argument }
            | DfObjectJson::CacheOnce { argument }
            | DfObjectJson::Interpolated { argument } => {
                collect_refs_and_load(argument, archive, noises, dfs, queue)?;
            }
            DfObjectJson::Cache { input } | DfObjectJson::Upscale { input } => {
                collect_refs_and_load(input, archive, noises, dfs, queue)?;
            }
            DfObjectJson::Lerp {
                alpha,
                first,
                second,
            } => {
                collect_refs_and_load(alpha, archive, noises, dfs, queue)?;
                collect_refs_and_load(first, archive, noises, dfs, queue)?;
                collect_refs_and_load(second, archive, noises, dfs, queue)?;
            }
            DfObjectJson::IntervalSelect { input, functions } => {
                collect_refs_and_load(input, archive, noises, dfs, queue)?;
                for item in functions {
                    collect_refs_and_load(item, archive, noises, dfs, queue)?;
                }
            }
            DfObjectJson::Add { argument1, argument2 }
            | DfObjectJson::Sub { argument1, argument2 }
            | DfObjectJson::Mul { argument1, argument2 }
            | DfObjectJson::Div { argument1, argument2 }
            | DfObjectJson::Min { argument1, argument2 }
            | DfObjectJson::Max { argument1, argument2 } => {
                collect_refs_and_load(argument1, archive, noises, dfs, queue)?;
                collect_refs_and_load(argument2, archive, noises, dfs, queue)?;
            }
            DfObjectJson::Clamp { input, .. } => {
                collect_refs_and_load(input, archive, noises, dfs, queue)?;
            }
            DfObjectJson::RangeChoice {
                input,
                when_in_range,
                when_out_of_range,
                ..
            } => {
                collect_refs_and_load(input, archive, noises, dfs, queue)?;
                collect_refs_and_load(when_in_range, archive, noises, dfs, queue)?;
                collect_refs_and_load(when_out_of_range, archive, noises, dfs, queue)?;
            }
            DfObjectJson::Noise { noise, .. } => {
                ensure_noise(noise, archive, noises)?;
            }
            DfObjectJson::ShiftA { argument } | DfObjectJson::ShiftB { argument } => {
                ensure_noise(argument, archive, noises)?;
            }
            DfObjectJson::ShiftedNoise {
                noise,
                shift_x,
                shift_y,
                shift_z,
                ..
            } => {
                ensure_noise(noise, archive, noises)?;
                collect_refs_and_load(shift_x, archive, noises, dfs, queue)?;
                collect_refs_and_load(shift_y, archive, noises, dfs, queue)?;
                collect_refs_and_load(shift_z, archive, noises, dfs, queue)?;
            }
            DfObjectJson::WeirdScaledSampler { input, noise, .. } => {
                ensure_noise(noise, archive, noises)?;
                collect_refs_and_load(input, archive, noises, dfs, queue)?;
            }
            DfObjectJson::Spline { spline } => {
                collect_spline_refs(spline, archive, noises, dfs, queue)?;
            }
            DfObjectJson::FindTopSurface {
                density,
                upper_bound,
                ..
            } => {
                collect_refs_and_load(density, archive, noises, dfs, queue)?;
                collect_refs_and_load(upper_bound, archive, noises, dfs, queue)?;
            }
            DfObjectJson::OldBlendedNoise { .. }
            | DfObjectJson::YClampedGradient { .. }
            | DfObjectJson::Gradient { .. }
            | DfObjectJson::BlendAlpha {}
            | DfObjectJson::BlendOffset {}
            | DfObjectJson::Beardifier {}
            | DfObjectJson::EndIslands {} => {}
        },
    }
    Ok(())
}

fn collect_spline_refs(
    spline: &SplineJson,
    archive: &BaseArchive,
    noises: &mut HashMap<String, NoiseParamsJson>,
    dfs: &mut HashMap<String, DfJson>,
    queue: &mut Vec<DfJson>,
) -> Result<(), String> {
    collect_refs_and_load(&spline.coordinate, archive, noises, dfs, queue)?;
    for pt in &spline.points {
        if let SplineValueJson::Spline(nested) = &pt.value {
            collect_spline_refs(nested, archive, noises, dfs, queue)?;
        }
    }
    Ok(())
}

/// 噪声 JSON 参数：老版是 `firstOctave` + `amplitudes`，新版拆成基准振幅与倍频修饰
#[derive(Debug, Clone, Deserialize)]
pub struct NoiseParamsJson {
    /// 老版起始倍频
    #[serde(rename = "firstOctave", default)]
    pub first_octave: Option<i32>,
    /// 老版各倍频振幅
    #[serde(default)]
    pub amplitudes: Option<Vec<f64>>,
    /// 新版起始倍频
    #[serde(rename = "base_octave", default)]
    pub base_octave: Option<i32>,
    /// 新版倍频振幅修饰，按基准振幅缩放
    #[serde(default)]
    pub amplitude_modifiers: Option<Vec<f64>>,
    /// 新版基准振幅
    #[serde(default)]
    pub base_amplitude: Option<f64>,
    /// 新版倍频层数
    #[serde(default)]
    pub octave_count: Option<usize>,
}

impl NoiseParamsJson {
    /// 起始倍频：新版叫 `base_octave`
    ///
    /// # 返回值
    ///
    /// 起始倍频；老版 `firstOctave` 优先，否则取新版 `base_octave`，都没有时为 0
    pub fn first_octave(&self) -> i32 {
        self.first_octave
            .or(self.base_octave)
            .unwrap_or(0)
    }

    /// 各倍频振幅：新版把基准振幅拆了出来，这里乘回去
    ///
    /// # 返回值
    ///
    /// 倍频振幅列表；老版直接返回 `amplitudes`，新版按 `octave_count` 截取 `amplitude_modifiers` 后乘 `base_amplitude`
    pub fn amplitudes(&self) -> Vec<f64> {
        if let Some(list) = &self.amplitudes {
            return list.clone();
        }
        // 只写 base_octave / base_amplitude 的噪声只有一个倍频，振幅就是基准振幅
        let modifiers = self
            .amplitude_modifiers
            .clone()
            .unwrap_or_else(|| vec![1.0]);
        let count = self.octave_count.unwrap_or(modifiers.len()).min(modifiers.len());
        let base = self.base_amplitude.unwrap_or(1.0);
        modifiers.into_iter().take(count).map(|m| m * base).collect()
    }
}

/// 维度形状参数
#[derive(Debug, Clone, Deserialize)]
pub struct NoiseShapeJson {
    /// 最低 Y 坐标（主世界为 -64）
    pub min_y: i32,
    /// 总高度（主世界为 384）
    pub height: i32,
    /// 水平噪声单元大小（1 代表 4 格）；新版数据不写，缺省 1
    #[serde(default = "default_size_horizontal")]
    pub size_horizontal: i32,
    /// 垂直噪声单元大小（2 代表 8 格）；新版数据不写，缺省 2
    #[serde(default = "default_size_vertical")]
    pub size_vertical: i32,
}

/// 水平噪声单元大小的缺省值
fn default_size_horizontal() -> i32 {
    1
}

/// 垂直噪声单元大小的缺省值
fn default_size_vertical() -> i32 {
    2
}

/// 开关字段的缺省值：新版数据不再写这两个开关，缺省都开着
fn default_true() -> bool {
    true
}

/// 默认固体方块：26.4 的 overworld.json 不写这个字段
fn default_block_state() -> BlockStateJson {
    BlockStateJson::Plain("minecraft:stone".to_string())
}

/// 默认流体：缺省是水
fn default_fluid_state() -> BlockStateJson {
    BlockStateJson::Plain("minecraft:water".to_string())
}

/// 方块状态 JSON：新版直接写方块 ID，老版是带 `Name` 的对象
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum BlockStateJson {
    /// 纯方块 ID
    Plain(String),
    /// 带 `Name` 的对象
    Object {
        /// 方块 ID，如 `minecraft:stone`
        #[serde(rename = "Name")]
        name: String,
    },
}

impl BlockStateJson {
    /// 取方块 ID
    ///
    /// # 返回值
    ///
    /// 方块 ID 字符串引用
    pub fn name(&self) -> &str {
        match self {
            Self::Plain(name) => name,
            Self::Object { name } => name,
        }
    }
}

/// 含水层参数：新版从 `noise_router` 拆出来单独一块
#[derive(Debug, Clone, Deserialize)]
pub struct AquifersJson {
    pub barrier: DfJson,
    pub fluid_level_floodedness: DfJson,
    pub fluid_level_spread: DfJson,
    pub lava: DfJson,
    pub surface_level: DfJson,
}

/// `noise_settings/*.json` 顶层结构，新旧格式字段都收下
#[derive(Debug, Clone, Deserialize)]
pub struct NoiseSettingsJson {
    pub noise: NoiseShapeJson,
    pub sea_level: i32,
    /// 默认固体方块；26.4 起不再写这个字段，缺省是石头
    #[serde(default = "default_block_state")]
    pub default_block: BlockStateJson,
    /// 默认流体；缺省是水
    #[serde(default = "default_fluid_state")]
    pub default_fluid: BlockStateJson,
    #[serde(default = "default_true")]
    pub aquifers_enabled: bool,
    #[serde(default = "default_true")]
    pub ore_veins_enabled: bool,
    pub noise_router: NoiseRouterJson,
    /// 新版含水层参数
    #[serde(default)]
    pub aquifers: Option<AquifersJson>,
    /// 老版内联地表规则
    #[serde(default)]
    pub surface_rule: Option<serde_json::Value>,
    /// 新版地表材质规则引用，如 `minecraft:overworld`
    #[serde(default)]
    pub material_rule: Option<String>,
}

/// `noise_router` 的通道：新旧格式字段集合不同，全部按可选收
#[derive(Debug, Clone, Deserialize)]
pub struct NoiseRouterJson {
    #[serde(default)]
    pub barrier: Option<DfJson>,
    #[serde(default)]
    pub fluid_level_floodedness: Option<DfJson>,
    #[serde(default)]
    pub fluid_level_spread: Option<DfJson>,
    #[serde(default)]
    pub lava: Option<DfJson>,
    #[serde(default)]
    pub temperature: Option<DfJson>,
    #[serde(default)]
    pub vegetation: Option<DfJson>,
    #[serde(default)]
    pub continents: Option<DfJson>,
    #[serde(default)]
    pub erosion: Option<DfJson>,
    #[serde(default)]
    pub depth: Option<DfJson>,
    #[serde(default)]
    pub ridges: Option<DfJson>,
    #[serde(default)]
    pub preliminary_surface_level: Option<DfJson>,
    #[serde(default)]
    pub final_density: Option<DfJson>,
    #[serde(default)]
    pub vein_toggle: Option<DfJson>,
    #[serde(default)]
    pub vein_ridged: Option<DfJson>,
    #[serde(default)]
    pub vein_gap: Option<DfJson>,
}

/// 密度函数 JSON 表达
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum DfJson {
    Constant(f64),
    Reference(String),
    Object(Box<DfObjectJson>),
}

/// 密度函数对象变体
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum DfObjectJson {
    #[serde(rename = "minecraft:abs")]
    Abs {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:square")]
    Square {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:cube")]
    Cube {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:half_negative")]
    HalfNegative {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:quarter_negative")]
    QuarterNegative {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:squeeze")]
    Squeeze {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:invert")]
    Invert {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:negate")]
    Negate {
        #[serde(alias = "input", alias = "argument")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:add")]
    Add {
        #[serde(alias = "left")]
        argument1: DfJson,
        #[serde(alias = "right")]
        argument2: DfJson,
    },
    #[serde(rename = "minecraft:sub")]
    Sub {
        #[serde(alias = "left")]
        argument1: DfJson,
        #[serde(alias = "right")]
        argument2: DfJson,
    },
    #[serde(rename = "minecraft:mul")]
    Mul {
        #[serde(alias = "left")]
        argument1: DfJson,
        #[serde(alias = "right")]
        argument2: DfJson,
    },
    #[serde(rename = "minecraft:div")]
    Div {
        #[serde(alias = "left")]
        argument1: DfJson,
        #[serde(alias = "right")]
        argument2: DfJson,
    },
    #[serde(rename = "minecraft:min")]
    Min {
        #[serde(alias = "left")]
        argument1: DfJson,
        #[serde(alias = "right")]
        argument2: DfJson,
    },
    #[serde(rename = "minecraft:max")]
    Max {
        #[serde(alias = "left")]
        argument1: DfJson,
        #[serde(alias = "right")]
        argument2: DfJson,
    },
    #[serde(rename = "minecraft:clamp")]
    Clamp {
        input: DfJson,
        min: f64,
        max: f64,
    },
    #[serde(rename = "minecraft:lerp")]
    Lerp {
        alpha: DfJson,
        first: DfJson,
        second: DfJson,
    },
    #[serde(rename = "minecraft:interval_select")]
    IntervalSelect {
        input: DfJson,
        functions: Vec<DfJson>,
    },
    #[serde(rename = "minecraft:gradient")]
    Gradient {
        axis: String,
        from_coordinate: f64,
        to_coordinate: f64,
        from_value: f64,
        to_value: f64,
    },
    #[serde(rename = "minecraft:y_clamped_gradient")]
    YClampedGradient {
        from_y: i32,
        to_y: i32,
        from_value: f64,
        to_value: f64,
    },
    #[serde(rename = "minecraft:range_choice")]
    RangeChoice {
        input: DfJson,
        min_inclusive: f64,
        max_exclusive: f64,
        when_in_range: DfJson,
        when_out_of_range: DfJson,
    },
    #[serde(rename = "minecraft:noise")]
    Noise {
        noise: String,
        xz_scale: f64,
        y_scale: f64,
    },
    #[serde(rename = "minecraft:shift_a")]
    ShiftA {
        #[serde(alias = "noise")]
        argument: String,
    },
    #[serde(rename = "minecraft:shift_b")]
    ShiftB {
        #[serde(alias = "noise")]
        argument: String,
    },
    #[serde(rename = "minecraft:shifted_noise")]
    ShiftedNoise {
        noise: String,
        xz_scale: f64,
        y_scale: f64,
        shift_x: DfJson,
        shift_y: DfJson,
        shift_z: DfJson,
    },
    #[serde(rename = "minecraft:weird_scaled_sampler")]
    WeirdScaledSampler {
        input: DfJson,
        noise: String,
        rarity_value_mapper: String,
    },
    #[serde(rename = "minecraft:old_blended_noise")]
    OldBlendedNoise {
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    },
    #[serde(rename = "minecraft:spline")]
    Spline { spline: SplineJson },
    #[serde(rename = "minecraft:find_top_surface")]
    FindTopSurface {
        density: DfJson,
        upper_bound: DfJson,
        lower_bound: i32,
        cell_height: i32,
    },
    #[serde(rename = "minecraft:blend_alpha")]
    BlendAlpha {},
    #[serde(rename = "minecraft:blend_offset")]
    BlendOffset {},
    #[serde(rename = "minecraft:blend_density")]
    BlendDensity {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:beardifier")]
    Beardifier {},
    #[serde(rename = "minecraft:cache")]
    Cache {
        #[serde(alias = "argument")]
        input: DfJson,
    },
    #[serde(rename = "minecraft:flat_cache")]
    FlatCache {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:cache_2d")]
    Cache2d {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:cache_once")]
    CacheOnce {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    #[serde(rename = "minecraft:interpolated")]
    Interpolated {
        #[serde(alias = "input")]
        argument: DfJson,
    },
    /// 26.4 起的低分辨率升采样节点，切片管线自己按 4×8 插值，这里直接透传
    #[serde(rename = "minecraft:upscale")]
    Upscale {
        #[serde(alias = "argument")]
        input: DfJson,
    },
    #[serde(rename = "minecraft:end_islands")]
    EndIslands {},
}

/// 三次样条节点
#[derive(Debug, Clone, Deserialize)]
pub struct SplineJson {
    pub coordinate: DfJson,
    pub points: Vec<SplinePointJson>,
}

/// 样条控制点
#[derive(Debug, Clone, Deserialize)]
pub struct SplinePointJson {
    pub location: f64,
    pub value: SplineValueJson,
    pub derivative: f64,
}

/// 样条点值：标量或嵌套子样条
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SplineValueJson {
    Const(f64),
    Spline(Box<SplineJson>),
}

/// 编译后的 Hermite 样条
#[derive(Debug, Clone)]
pub struct CompiledSpline {
    pub coordinate: DfId,
    pub locations: Vec<f64>,
    pub values: Vec<CompiledSplineVal>,
    pub derivatives: Vec<f64>,
}

/// 编译后的样条点值
#[derive(Debug, Clone)]
pub enum CompiledSplineVal {
    Const(f64),
    Nested(Box<CompiledSpline>),
}

/// 编译后的密度函数节点
#[derive(Debug, Clone)]
pub enum DfNode {
    Constant(f64),
    Abs(DfId),
    Square(DfId),
    Cube(DfId),
    HalfNegative(DfId),
    QuarterNegative(DfId),
    Squeeze(DfId),
    Invert(DfId),
    Add(DfId, DfId),
    Mul(DfId, DfId),
    Min(DfId, DfId),
    Max(DfId, DfId),
    Sub(DfId, DfId),
    Div(DfId, DfId),
    Negate(DfId),
    Lerp {
        alpha: DfId,
        first: DfId,
        second: DfId,
    },
    IntervalSelect {
        input: DfId,
        functions: Vec<DfId>,
    },
    Gradient {
        axis: u8,
        from_coordinate: f64,
        to_coordinate: f64,
        from_value: f64,
        to_value: f64,
    },
    Clamp(DfId, f64, f64),
    YClampedGradient {
        from_y: i32,
        to_y: i32,
        from_value: f64,
        to_value: f64,
    },
    RangeChoice {
        input: DfId,
        min_inclusive: f64,
        max_exclusive: f64,
        when_in_range: DfId,
        when_out_of_range: DfId,
    },
    Noise {
        noise: Arc<NormalNoise>,
        xz_scale: f64,
        y_scale: f64,
    },
    ShiftA {
        noise: Arc<NormalNoise>,
    },
    ShiftB {
        noise: Arc<NormalNoise>,
    },
    ShiftedNoise {
        noise: Arc<NormalNoise>,
        xz_scale: f64,
        y_scale: f64,
        shift_x: DfId,
        shift_y: DfId,
        shift_z: DfId,
    },
    WeirdScaledSampler {
        input: DfId,
        noise: Arc<NormalNoise>,
        is_type_2: bool,
    },
    OldBlendedNoise(Arc<BlendedNoise>),
    Spline(CompiledSpline),
    FindTopSurface {
        density: DfId,
        upper_bound: DfId,
        lower_bound: i32,
        cell_height: i32,
    },
    FlatCache(DfId),
    Cache2d(DfId),
    Interpolated(DfId),
}

/// 已绑定世界种子的编译后原版 `NoiseRouter`
pub struct CompiledNoiseRouter {
    /// 全部密度函数节点池
    pub nodes: Vec<DfNode>,
    /// 按名称缓存的噪声实例
    pub noises: HashMap<String, Arc<NormalNoise>>,
    /// 根工厂（由世界种子派生），供 SurfaceRule / 矿脉 / 含水层复用
    pub positional_factory: XoroshiroPositionalRandomFactory,
    pub aquifer_random: XoroshiroPositionalRandomFactory,
    pub ore_random: XoroshiroPositionalRandomFactory,

    /// 含水层屏障；新版数据里有，老版在 noise_router 里
    pub barrier: Option<DfId>,
    /// 含水层淹没度
    pub fluid_level_floodedness: Option<DfId>,
    /// 含水层水位扩张
    pub fluid_level_spread: Option<DfId>,
    /// 含水层熔岩判定
    pub lava: Option<DfId>,
    pub temperature: DfId,
    pub vegetation: DfId,
    pub continents: DfId,
    pub erosion: DfId,
    pub depth: DfId,
    pub ridges: DfId,
    pub preliminary_surface_level: DfId,
    pub final_density: DfId,
    /// 矿脉三通道；新版数据已没有，相关地形改用材质规则里的矿脉节点
    pub vein_toggle: Option<DfId>,
    pub vein_ridged: Option<DfId>,
    pub vein_gap: Option<DfId>,
}

/// 按列复用的 2D 缓存，避免同一 `(x, z)` 列重复计算 `flat_cache` / `cache_2d`
pub struct ColumnCache {
    pub x: i32,
    pub z: i32,
    /// `flat_cache` 对应的四分之一块坐标 `(x >> 2, z >> 2)`
    pub quart_x: i32,
    pub quart_z: i32,
    values: Vec<f64>,
    valid: Vec<bool>,
}

impl ColumnCache {
    /// 创建列缓存
    ///
    /// - `node_count`: 密度函数节点总数，决定缓存长度
    ///
    /// # 返回值
    ///
    /// 初始坐标无效、所有缓存项都未命中的列缓存
    pub fn new(node_count: usize) -> Self {
        Self {
            x: i32::MIN,
            z: i32::MIN,
            quart_x: i32::MIN,
            quart_z: i32::MIN,
            values: vec![0.0; node_count],
            valid: vec![false; node_count],
        }
    }

    /// 切换到新的 `(x, z)` 列时重置 2D 缓存标志
    ///
    /// - `x`: 列的世界 X 坐标
    /// - `z`: 列的世界 Z 坐标
    #[inline]
    pub fn prepare_column(&mut self, x: i32, z: i32) {
        if self.x != x || self.z != z {
            self.x = x;
            self.z = z;
            self.quart_x = (x >> 2) * 4;
            self.quart_z = (z >> 2) * 4;
            self.valid.fill(false);
        }
    }
}

struct Compiler<'a> {
    pack: &'a WorldgenDataPack,
    positional_factory: XoroshiroPositionalRandomFactory,
    nodes: Vec<DfNode>,
    noises: HashMap<String, Arc<NormalNoise>>,
    ref_cache: HashMap<String, DfId>,
}

impl<'a> Compiler<'a> {
    fn get_noise(&mut self, id: &str) -> Result<Arc<NormalNoise>, String> {
        if let Some(n) = self.noises.get(id) {
            return Ok(n.clone());
        }
        let params = self
            .pack
            .noises
            .get(id)
            .ok_or_else(|| format!("缺少噪声参数: {id}"))?;
        let mut rng = self.positional_factory.from_hash_of(id);
        let noise = Arc::new(NormalNoise::create(
            &mut rng,
            params.first_octave(),
            &params.amplitudes(),
        ));
        self.noises.insert(id.to_string(), noise.clone());
        Ok(noise)
    }

    fn push(&mut self, node: DfNode) -> DfId {
        let id = DfId(self.nodes.len());
        self.nodes.push(node);
        id
    }

    fn compile_df(&mut self, df: &DfJson) -> Result<DfId, String> {
        match df {
            DfJson::Constant(v) => Ok(self.push(DfNode::Constant(*v))),
            DfJson::Reference(id) => {
                if let Some(&cached) = self.ref_cache.get(id) {
                    return Ok(cached);
                }
                let target = self
                    .pack
                    .density_functions
                    .get(id)
                    .ok_or_else(|| format!("缺少 density_function: {id}"))?;
                let compiled = self.compile_df(target)?;
                self.ref_cache.insert(id.clone(), compiled);
                Ok(compiled)
            }
            DfJson::Object(obj) => match obj.as_ref() {
                DfObjectJson::Abs { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::Abs(a)))
                }
                DfObjectJson::Square { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::Square(a)))
                }
                DfObjectJson::Cube { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::Cube(a)))
                }
                DfObjectJson::HalfNegative { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::HalfNegative(a)))
                }
                DfObjectJson::QuarterNegative { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::QuarterNegative(a)))
                }
                DfObjectJson::Squeeze { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::Squeeze(a)))
                }
                DfObjectJson::Invert { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::Invert(a)))
                }
                DfObjectJson::Add { argument1, argument2 } => {
                    let a = self.compile_df(argument1)?;
                    let b = self.compile_df(argument2)?;
                    Ok(self.push(DfNode::Add(a, b)))
                }
                DfObjectJson::Mul { argument1, argument2 } => {
                    let a = self.compile_df(argument1)?;
                    let b = self.compile_df(argument2)?;
                    Ok(self.push(DfNode::Mul(a, b)))
                }
                DfObjectJson::Min { argument1, argument2 } => {
                    let a = self.compile_df(argument1)?;
                    let b = self.compile_df(argument2)?;
                    Ok(self.push(DfNode::Min(a, b)))
                }
                DfObjectJson::Max { argument1, argument2 } => {
                    let a = self.compile_df(argument1)?;
                    let b = self.compile_df(argument2)?;
                    Ok(self.push(DfNode::Max(a, b)))
                }
                DfObjectJson::Sub { argument1, argument2 } => {
                    let a = self.compile_df(argument1)?;
                    let b = self.compile_df(argument2)?;
                    Ok(self.push(DfNode::Sub(a, b)))
                }
                DfObjectJson::Div { argument1, argument2 } => {
                    let a = self.compile_df(argument1)?;
                    let b = self.compile_df(argument2)?;
                    Ok(self.push(DfNode::Div(a, b)))
                }
                DfObjectJson::Negate { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::Negate(a)))
                }
                DfObjectJson::Lerp {
                    alpha,
                    first,
                    second,
                } => {
                    let a = self.compile_df(alpha)?;
                    let f = self.compile_df(first)?;
                    let s = self.compile_df(second)?;
                    Ok(self.push(DfNode::Lerp {
                        alpha: a,
                        first: f,
                        second: s,
                    }))
                }
                DfObjectJson::IntervalSelect { input, functions } => {
                    let i = self.compile_df(input)?;
                    let mut ids = Vec::with_capacity(functions.len());
                    for item in functions {
                        ids.push(self.compile_df(item)?);
                    }
                    Ok(self.push(DfNode::IntervalSelect {
                        input: i,
                        functions: ids,
                    }))
                }
                DfObjectJson::Gradient {
                    axis,
                    from_coordinate,
                    to_coordinate,
                    from_value,
                    to_value,
                } => {
                    let axis = match axis.as_str() {
                        "x" => 0u8,
                        "z" => 2u8,
                        _ => 1u8,
                    };
                    Ok(self.push(DfNode::Gradient {
                        axis,
                        from_coordinate: *from_coordinate,
                        to_coordinate: *to_coordinate,
                        from_value: *from_value,
                        to_value: *to_value,
                    }))
                }
                DfObjectJson::Cache { input } | DfObjectJson::Upscale { input } => {
                    self.compile_df(input)
                }
                DfObjectJson::Beardifier {} => Ok(self.push(DfNode::Constant(0.0))),
                DfObjectJson::Clamp { input, min, max } => {
                    let a = self.compile_df(input)?;
                    Ok(self.push(DfNode::Clamp(a, *min, *max)))
                }
                DfObjectJson::YClampedGradient {
                    from_y,
                    to_y,
                    from_value,
                    to_value,
                } => Ok(self.push(DfNode::YClampedGradient {
                    from_y: *from_y,
                    to_y: *to_y,
                    from_value: *from_value,
                    to_value: *to_value,
                })),
                DfObjectJson::RangeChoice {
                    input,
                    min_inclusive,
                    max_exclusive,
                    when_in_range,
                    when_out_of_range,
                } => {
                    let inp = self.compile_df(input)?;
                    let in_r = self.compile_df(when_in_range)?;
                    let out_r = self.compile_df(when_out_of_range)?;
                    Ok(self.push(DfNode::RangeChoice {
                        input: inp,
                        min_inclusive: *min_inclusive,
                        max_exclusive: *max_exclusive,
                        when_in_range: in_r,
                        when_out_of_range: out_r,
                    }))
                }
                DfObjectJson::Noise {
                    noise,
                    xz_scale,
                    y_scale,
                } => {
                    let n = self.get_noise(noise)?;
                    Ok(self.push(DfNode::Noise {
                        noise: n,
                        xz_scale: *xz_scale,
                        y_scale: *y_scale,
                    }))
                }
                DfObjectJson::ShiftA { argument } => {
                    let n = self.get_noise(argument)?;
                    Ok(self.push(DfNode::ShiftA { noise: n }))
                }
                DfObjectJson::ShiftB { argument } => {
                    let n = self.get_noise(argument)?;
                    Ok(self.push(DfNode::ShiftB { noise: n }))
                }
                DfObjectJson::ShiftedNoise {
                    noise,
                    xz_scale,
                    y_scale,
                    shift_x,
                    shift_y,
                    shift_z,
                } => {
                    let n = self.get_noise(noise)?;
                    let sx = self.compile_df(shift_x)?;
                    let sy = self.compile_df(shift_y)?;
                    let sz = self.compile_df(shift_z)?;
                    Ok(self.push(DfNode::ShiftedNoise {
                        noise: n,
                        xz_scale: *xz_scale,
                        y_scale: *y_scale,
                        shift_x: sx,
                        shift_y: sy,
                        shift_z: sz,
                    }))
                }
                DfObjectJson::WeirdScaledSampler {
                    input,
                    noise,
                    rarity_value_mapper,
                } => {
                    let inp = self.compile_df(input)?;
                    let n = self.get_noise(noise)?;
                    Ok(self.push(DfNode::WeirdScaledSampler {
                        input: inp,
                        noise: n,
                        is_type_2: rarity_value_mapper == "type_2",
                    }))
                }
                DfObjectJson::OldBlendedNoise {
                    xz_scale,
                    y_scale,
                    xz_factor,
                    y_factor,
                    smear_scale_multiplier,
                } => {
                    let mut rng = self.positional_factory.from_hash_of("minecraft:terrain");
                    let bn = Arc::new(BlendedNoise::new(
                        &mut rng,
                        *xz_scale,
                        *y_scale,
                        *xz_factor,
                        *y_factor,
                        *smear_scale_multiplier,
                    ));
                    Ok(self.push(DfNode::OldBlendedNoise(bn)))
                }
                DfObjectJson::Spline { spline } => {
                    let compiled = self.compile_spline(spline)?;
                    Ok(self.push(DfNode::Spline(compiled)))
                }
                DfObjectJson::FindTopSurface {
                    density,
                    upper_bound,
                    lower_bound,
                    cell_height,
                } => {
                    let d = self.compile_df(density)?;
                    let u = self.compile_df(upper_bound)?;
                    Ok(self.push(DfNode::FindTopSurface {
                        density: d,
                        upper_bound: u,
                        lower_bound: *lower_bound,
                        cell_height: *cell_height,
                    }))
                }
                DfObjectJson::BlendAlpha {} => Ok(self.push(DfNode::Constant(1.0))),
                DfObjectJson::BlendOffset {} | DfObjectJson::EndIslands {} => {
                    Ok(self.push(DfNode::Constant(0.0)))
                }
                DfObjectJson::BlendDensity { argument }
                | DfObjectJson::CacheOnce { argument } => self.compile_df(argument),
                DfObjectJson::FlatCache { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::FlatCache(a)))
                }
                DfObjectJson::Cache2d { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::Cache2d(a)))
                }
                DfObjectJson::Interpolated { argument } => {
                    let a = self.compile_df(argument)?;
                    Ok(self.push(DfNode::Interpolated(a)))
                }
            },
        }
    }

    fn compile_spline(&mut self, spline: &SplineJson) -> Result<CompiledSpline, String> {
        let coord = self.compile_df(&spline.coordinate)?;
        let mut locations = Vec::with_capacity(spline.points.len());
        let mut values = Vec::with_capacity(spline.points.len());
        let mut derivatives = Vec::with_capacity(spline.points.len());

        for pt in &spline.points {
            locations.push(pt.location);
            derivatives.push(pt.derivative);
            match &pt.value {
                SplineValueJson::Const(v) => values.push(CompiledSplineVal::Const(*v)),
                SplineValueJson::Spline(sub) => {
                    values.push(CompiledSplineVal::Nested(Box::new(self.compile_spline(sub)?)));
                }
            }
        }
        Ok(CompiledSpline {
            coordinate: coord,
            locations,
            values,
            derivatives,
        })
    }
}

impl CompiledNoiseRouter {
    /// 按世界种子编译整套原版 `NoiseRouter`
    ///
    /// - `pack`: 已加载的世界生成配置包
    /// - `world_seed`: 64 位世界种子
    ///
    /// # 返回值
    ///
    /// 成功返回绑定该种子的噪声路由器；缺少通道、噪声参数或密度函数等编译失败时返回错误说明
    pub fn compile(pack: &WorldgenDataPack, world_seed: i64) -> Result<Self, String> {
        let mut root_rng = XoroshiroRandomSource::new(world_seed);
        let positional_factory = root_rng.fork_positional();

        let mut aquifer_rng = positional_factory.from_hash_of("minecraft:aquifer");
        let aquifer_random = aquifer_rng.fork_positional();

        let mut ore_rng = positional_factory.from_hash_of("minecraft:ore");
        let ore_random = ore_rng.fork_positional();

        let mut compiler = Compiler {
            pack,
            positional_factory,
            nodes: Vec::with_capacity(512),
            noises: HashMap::new(),
            ref_cache: HashMap::new(),
        };

        // 预先实例化 SurfaceRule 等需要按名查表的噪声
        for id in pack.noises.keys() {
            let _ = compiler.get_noise(id);
        }

        let nr = &pack.overworld.noise_router;
        let aquifers = pack.overworld.aquifers.as_ref();
        // 含水层通道：新版从 noise_router 挪到了 aquifers，两处都认
        let barrier = nr
            .barrier
            .as_ref()
            .or(aquifers.map(|a| &a.barrier))
            .map(|node| compiler.compile_df(node))
            .transpose()?;
        let fluid_level_floodedness = nr
            .fluid_level_floodedness
            .as_ref()
            .or(aquifers.map(|a| &a.fluid_level_floodedness))
            .map(|node| compiler.compile_df(node))
            .transpose()?;
        let fluid_level_spread = nr
            .fluid_level_spread
            .as_ref()
            .or(aquifers.map(|a| &a.fluid_level_spread))
            .map(|node| compiler.compile_df(node))
            .transpose()?;
        let lava = nr
            .lava
            .as_ref()
            .or(aquifers.map(|a| &a.lava))
            .map(|node| compiler.compile_df(node))
            .transpose()?;
        let required = |node: &Option<DfJson>, name: &str| -> Result<DfJson, String> {
            node.clone()
                .ok_or_else(|| format!("noise_router 缺少 {name} 通道"))
        };
        let temperature = compiler.compile_df(&required(&nr.temperature, "temperature")?)?;
        let vegetation = compiler.compile_df(&required(&nr.vegetation, "vegetation")?)?;
        let continents = compiler.compile_df(&required(&nr.continents, "continents")?)?;
        let erosion = compiler.compile_df(&required(&nr.erosion, "erosion")?)?;
        let depth = compiler.compile_df(&required(&nr.depth, "depth")?)?;
        let ridges = compiler.compile_df(&required(&nr.ridges, "ridges")?)?;
        // 新版把 preliminary_surface_level 挪到了 aquifers.surface_level
        let prelim_node = nr
            .preliminary_surface_level
            .clone()
            .or_else(|| aquifers.map(|a| a.surface_level.clone()));
        let preliminary_surface_level = compiler.compile_df(
            &prelim_node.ok_or_else(|| "noise_router 缺少 preliminary_surface_level 通道".to_string())?,
        )?;
        let final_density = compiler.compile_df(&required(&nr.final_density, "final_density")?)?;
        let vein_toggle = nr
            .vein_toggle
            .as_ref()
            .map(|node| compiler.compile_df(node))
            .transpose()?;
        let vein_ridged = nr
            .vein_ridged
            .as_ref()
            .map(|node| compiler.compile_df(node))
            .transpose()?;
        let vein_gap = nr
            .vein_gap
            .as_ref()
            .map(|node| compiler.compile_df(node))
            .transpose()?;

        Ok(Self {
            nodes: compiler.nodes,
            noises: compiler.noises,
            positional_factory,
            aquifer_random,
            ore_random,
            barrier,
            fluid_level_floodedness,
            fluid_level_spread,
            lava,
            temperature,
            vegetation,
            continents,
            erosion,
            depth,
            ridges,
            preliminary_surface_level,
            final_density,
            vein_toggle,
            vein_ridged,
            vein_gap,
        })
    }

    /// 求值指定密度函数节点，带同列 2D 缓存
    ///
    /// - `id`: 要求值的密度函数节点
    /// - `x`: 求值点 X 坐标
    /// - `y`: 求值点 Y 坐标
    /// - `z`: 求值点 Z 坐标
    /// - `cache`: 当前列的 2D 缓存
    ///
    /// # 返回值
    ///
    /// 该节点在 `(x, y, z)` 处的密度值
    pub fn eval(&self, id: DfId, x: i32, y: i32, z: i32, cache: &mut ColumnCache) -> f64 {
        match &self.nodes[id.0] {
            DfNode::Constant(v) => *v,
            DfNode::Abs(a) => self.eval(*a, x, y, z, cache).abs(),
            DfNode::Square(a) => {
                let v = self.eval(*a, x, y, z, cache);
                v * v
            }
            DfNode::Cube(a) => {
                let v = self.eval(*a, x, y, z, cache);
                v * v * v
            }
            DfNode::HalfNegative(a) => {
                let v = self.eval(*a, x, y, z, cache);
                if v > 0.0 { v } else { v * 0.5 }
            }
            DfNode::QuarterNegative(a) => {
                let v = self.eval(*a, x, y, z, cache);
                if v > 0.0 { v } else { v * 0.25 }
            }
            DfNode::Squeeze(a) => {
                let v = self.eval(*a, x, y, z, cache).clamp(-1.0, 1.0);
                v / 2.0 - (v * v * v) / 24.0
            }
            DfNode::Invert(a) => 1.0 / self.eval(*a, x, y, z, cache),
            DfNode::Add(a, b) => self.eval(*a, x, y, z, cache) + self.eval(*b, x, y, z, cache),
            DfNode::Mul(a, b) => {
                let va = self.eval(*a, x, y, z, cache);
                if va == 0.0 {
                    0.0
                } else {
                    va * self.eval(*b, x, y, z, cache)
                }
            }
            DfNode::Min(a, b) => {
                let va = self.eval(*a, x, y, z, cache);
                let vb = self.eval(*b, x, y, z, cache);
                va.min(vb)
            }
            DfNode::Max(a, b) => {
                let va = self.eval(*a, x, y, z, cache);
                let vb = self.eval(*b, x, y, z, cache);
                va.max(vb)
            }
            DfNode::Sub(a, b) => self.eval(*a, x, y, z, cache) - self.eval(*b, x, y, z, cache),
            DfNode::Div(a, b) => {
                let vb = self.eval(*b, x, y, z, cache);
                if vb == 0.0 {
                    0.0
                } else {
                    self.eval(*a, x, y, z, cache) / vb
                }
            }
            DfNode::Negate(a) => -self.eval(*a, x, y, z, cache),
            DfNode::Lerp {
                alpha,
                first,
                second,
            } => {
                let t = self.eval(*alpha, x, y, z, cache);
                let f = self.eval(*first, x, y, z, cache);
                let s = self.eval(*second, x, y, z, cache);
                f + t * (s - f)
            }
            DfNode::IntervalSelect { input, functions } => {
                if functions.is_empty() {
                    return 0.0;
                }
                let v = self.eval(*input, x, y, z, cache).floor() as i64;
                let idx = v.clamp(0, functions.len() as i64 - 1) as usize;
                self.eval(functions[idx], x, y, z, cache)
            }
            DfNode::Gradient {
                axis,
                from_coordinate,
                to_coordinate,
                from_value,
                to_value,
            } => {
                let coord = match axis {
                    0 => x as f64,
                    2 => z as f64,
                    _ => y as f64,
                };
                if coord <= *from_coordinate {
                    *from_value
                } else if coord >= *to_coordinate {
                    *to_value
                } else if (*to_coordinate - *from_coordinate).abs() < f64::EPSILON {
                    *from_value
                } else {
                    let t = (coord - *from_coordinate) / (*to_coordinate - *from_coordinate);
                    from_value + t * (to_value - from_value)
                }
            }
            DfNode::Clamp(a, lo, hi) => self.eval(*a, x, y, z, cache).clamp(*lo, *hi),
            DfNode::YClampedGradient {
                from_y,
                to_y,
                from_value,
                to_value,
            } => {
                if y <= *from_y {
                    *from_value
                } else if y >= *to_y {
                    *to_value
                } else {
                    let t = (y - *from_y) as f64 / (*to_y - *from_y) as f64;
                    from_value + t * (to_value - from_value)
                }
            }
            DfNode::RangeChoice {
                input,
                min_inclusive,
                max_exclusive,
                when_in_range,
                when_out_of_range,
            } => {
                let v = self.eval(*input, x, y, z, cache);
                if v >= *min_inclusive && v < *max_exclusive {
                    self.eval(*when_in_range, x, y, z, cache)
                } else {
                    self.eval(*when_out_of_range, x, y, z, cache)
                }
            }
            DfNode::Noise {
                noise,
                xz_scale,
                y_scale,
            } => noise.get_value(
                (x as f64) * *xz_scale,
                (y as f64) * *y_scale,
                (z as f64) * *xz_scale,
            ),
            DfNode::ShiftA { noise } => {
                noise.get_value((x as f64) * 0.25, 0.0, (z as f64) * 0.25) * 4.0
            }
            DfNode::ShiftB { noise } => {
                noise.get_value((z as f64) * 0.25, (x as f64) * 0.25, 0.0) * 4.0
            }
            DfNode::ShiftedNoise {
                noise,
                xz_scale,
                y_scale,
                shift_x,
                shift_y,
                shift_z,
            } => {
                let sx = (x as f64) + self.eval(*shift_x, x, y, z, cache);
                let sy = (y as f64) + self.eval(*shift_y, x, y, z, cache);
                let sz = (z as f64) + self.eval(*shift_z, x, y, z, cache);
                noise.get_value(sx * *xz_scale, sy * *y_scale, sz * *xz_scale)
            }
            DfNode::WeirdScaledSampler {
                input,
                noise,
                is_type_2,
            } => {
                let v = self.eval(*input, x, y, z, cache);
                let rarity = if *is_type_2 {
                    if v < -0.75 {
                        0.5
                    } else if v < -0.5 {
                        0.75
                    } else if v < 0.5 {
                        1.0
                    } else if v < 0.75 {
                        2.0
                    } else {
                        3.0
                    }
                } else if v < -0.5 {
                    0.75
                } else if v < 0.0 {
                    1.0
                } else if v < 0.5 {
                    1.5
                } else {
                    2.0
                };
                rarity
                    * noise
                        .get_value((x as f64) / rarity, (y as f64) / rarity, (z as f64) / rarity)
                        .abs()
            }
            DfNode::OldBlendedNoise(bn) => bn.compute(x, y, z),
            DfNode::Spline(sp) => self.eval_spline(sp, x, y, z, cache),
            DfNode::FindTopSurface {
                density,
                upper_bound,
                lower_bound,
                cell_height,
            } => {
                let hi = self.eval(*upper_bound, x, y, z, cache).floor() as i32;
                let lo = *lower_bound;
                let step = (*cell_height).max(1);
                let aligned_hi = (hi / step) * step;
                let mut cy = aligned_hi;
                while cy >= lo {
                    if self.eval(*density, x, cy, z, cache) > 0.0 {
                        return cy as f64;
                    }
                    cy -= step;
                }
                lo as f64
            }
            DfNode::FlatCache(inner) => {
                if cache.x == x && cache.z == z && cache.valid[id.0] {
                    return cache.values[id.0];
                }
                let qx = (x >> 2) * 4;
                let qz = (z >> 2) * 4;
                let v = self.eval(*inner, qx, 0, qz, cache);
                if cache.x == x && cache.z == z {
                    cache.values[id.0] = v;
                    cache.valid[id.0] = true;
                }
                v
            }
            DfNode::Cache2d(inner) => {
                if cache.x == x && cache.z == z && cache.valid[id.0] {
                    return cache.values[id.0];
                }
                let v = self.eval(*inner, x, y, z, cache);
                if cache.x == x && cache.z == z {
                    cache.values[id.0] = v;
                    cache.valid[id.0] = true;
                }
                v
            }
            DfNode::Interpolated(inner) => self.eval(*inner, x, y, z, cache),
        }
    }

    fn eval_spline(
        &self,
        sp: &CompiledSpline,
        x: i32,
        y: i32,
        z: i32,
        cache: &mut ColumnCache,
    ) -> f64 {
        let c = self.eval(sp.coordinate, x, y, z, cache);
        let locs = &sp.locations;
        let len = locs.len();
        if len == 0 {
            return 0.0;
        }
        let eval_val = |idx: usize, cache: &mut ColumnCache| -> f64 {
            match &sp.values[idx] {
                CompiledSplineVal::Const(v) => *v,
                CompiledSplineVal::Nested(sub) => self.eval_spline(sub, x, y, z, cache),
            }
        };

        if c < locs[0] {
            let v0 = eval_val(0, cache);
            return v0 + sp.derivatives[0] * (c - locs[0]);
        }
        if c >= locs[len - 1] {
            let v_last = eval_val(len - 1, cache);
            return v_last + sp.derivatives[len - 1] * (c - locs[len - 1]);
        }

        // 二分查找区间 [i, i+1]
        let idx = locs.partition_point(|&loc| loc <= c).saturating_sub(1);
        let x0 = locs[idx];
        let x1 = locs[idx + 1];
        let dx = x1 - x0;
        if dx <= 0.0 {
            return eval_val(idx, cache);
        }
        let t = (c - x0) / dx;
        let y0 = eval_val(idx, cache);
        let y1 = eval_val(idx + 1, cache);
        let d0 = sp.derivatives[idx] * dx - (y1 - y0);
        let d1 = -sp.derivatives[idx + 1] * dx + (y1 - y0);
        // Hermite 三次插值，等价原版 CubicSpline.Multipoint
        let inv = 1.0 - t;
        inv * y0 + t * y1 + t * inv * (inv * d0 + t * d1)
    }
}

