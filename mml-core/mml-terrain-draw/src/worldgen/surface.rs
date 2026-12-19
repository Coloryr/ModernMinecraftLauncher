//! 原版 Minecraft `SurfaceRules` 地表规则求值器
//!
//! 直接反序列化 `overworld.json` 的 `surface_rule` 树并按列执行，
//! 生成基岩层、深板岩过渡层、泥土/草方块/沙子/陶瓦/积雪等原版地层。

use std::collections::HashMap;
use std::sync::Arc;

use mml_base::archives::BaseArchive;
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
    ///
    /// - `min_y`: 维度最低 Y 坐标
    /// - `height`: 维度总高度
    ///
    /// # 返回值
    ///
    /// 锚点对应的世界绝对 Y 坐标
    #[inline]
    pub fn resolve(&self, min_y: i32, height: i32) -> i32 {
        match *self {
            Self::Absolute { absolute } => absolute,
            Self::AboveBottom { above_bottom } => min_y + above_bottom,
            Self::BelowTop { below_top } => min_y + height - 1 - below_top,
        }
    }
}

/// 方块状态 JSON：新版材质规则直接写方块 ID，老版 surface_rule 是带 `Name` 的对象
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum RuleBlockStateJson {
    /// 纯方块 ID
    Plain(String),
    /// 带 `Name` 的对象
    Object {
        /// 方块 ID，如 `minecraft:stone`
        #[serde(rename = "Name")]
        name: String,
    },
}

impl RuleBlockStateJson {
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

/// 群系判定字段：新版规则可以写单个 ID，也可以写数组
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum OneOrManyIds {
    /// 单个 ID
    One(String),
    /// 一组 ID
    Many(Vec<String>),
}

impl OneOrManyIds {
    /// 展开成切片，交给条件求值
    ///
    /// # 返回值
    ///
    /// 包含全部群系 ID 的切片
    pub fn as_slice(&self) -> &[String] {
        match self {
            Self::One(id) => std::slice::from_ref(id),
            Self::Many(list) => list,
        }
    }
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
    /// 大型矿脉：新版把铜 / 铁矿脉也做成了材质规则
    #[serde(rename = "minecraft:ore_vein")]
    OreVein {
        /// 矿脉形状密度函数
        density: String,
        /// 脉体边缘的填充块
        filler_block: String,
        /// 判断是否为缝隙的密度函数
        filler_gap: String,
        /// 矿石方块
        ore_block: String,
        /// 粗矿块
        raw_ore_block: String,
        /// 粗矿块出现概率，0 到 1
        #[serde(default)]
        raw_ore_chance: f64,
        /// 富集度密度函数
        richness: String,
    },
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
    Biome { biome_is: OneOrManyIds },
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
        /// 新版字段：按三维坐标采样噪声，而不是固定取 y=0
        #[serde(default)]
        is_3d: bool,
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
    ///
    /// - `rule_val`: `surface_rule` 的 JSON 值
    /// - `min_y`: 维度最低 Y 坐标
    /// - `height`: 维度总高度
    /// - `noises`: 已实例化的噪声表
    /// - `base_factory`: 根随机工厂
    ///
    /// # 返回值
    ///
    /// 成功返回编译好的地表系统；解析 `surface_rule` 失败时返回错误说明
    pub fn compile(
        rule_val: &serde_json::Value,
        min_y: i32,
        height: i32,
        noises: &HashMap<String, Arc<NormalNoise>>,
        base_factory: &XoroshiroPositionalRandomFactory,
    ) -> Result<Self, String> {
        let root_rule: SurfaceRuleJson = serde_json::from_value(rule_val.clone())
            .map_err(|e| format!("解析 surface_rule 失败: {e}"))?;
        Self::compile_with_root(root_rule, min_y, height, noises, base_factory)
    }

    /// 从已解析好的规则树编译地表系统
    ///
    /// - `root_rule`: 规则树，见 [`SurfaceRuleJson`]
    /// - `min_y`: 维度最低 Y 坐标
    /// - `height`: 维度总高度
    /// - `noises`: 已实例化的噪声表
    /// - `base_factory`: 根随机工厂
    ///
    /// # 返回值
    ///
    /// 成功返回构建好的地表系统；当前实现不会返回 `Err`
    pub fn compile_with_root(
        root_rule: SurfaceRuleJson,
        min_y: i32,
        height: i32,
        noises: &HashMap<String, Arc<NormalNoise>>,
        base_factory: &XoroshiroPositionalRandomFactory,
    ) -> Result<Self, String> {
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
    ///
    /// - `x`: 世界 X 坐标
    /// - `z`: 世界 Z 坐标
    ///
    /// # 返回值
    ///
    /// 表层厚度，单位方块；缺少 `minecraft:surface` 噪声时为 3
    pub fn surface_depth(&self, x: i32, z: i32) -> i32 {
        let Some(sn) = &self.surface_noise else {
            return 3;
        };
        let v = sn.get_value(x as f64, 0.0, z as f64);
        (v * 2.75 + 3.0 + (x as f64 * 0.25).sin() * 0.0 + 0.0) as i32
    }

    /// 计算 `secondary_depth_range` 扰动（照 `SurfaceSystem.getSurfaceSecondary`）
    ///
    /// - `x`: 世界 X 坐标
    /// - `z`: 世界 Z 坐标
    ///
    /// # 返回值
    ///
    /// 次级深度扰动值；缺少 `minecraft:surface_secondary` 噪声时为 0.0
    pub fn surface_secondary(&self, x: i32, z: i32) -> f64 {
        self.surface_secondary_noise
            .as_ref()
            .map(|n| n.get_value(x as f64, 0.0, z as f64))
            .unwrap_or(0.0)
    }

    /// 取恶地分层陶瓦方块 ID
    ///
    /// - `x`: 方块 X 坐标
    /// - `y`: 方块 Y 坐标
    /// - `z`: 方块 Z 坐标
    ///
    /// # 返回值
    ///
    /// 该高度对应的恶地陶瓦方块 ID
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
    ///
    /// - `ctx`: 当前方块的求值上下文
    ///
    /// # 返回值
    ///
    /// 规则命中的方块 ID；未命中或遇到矿脉节点时为 `None`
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
            SurfaceRuleJson::Block { result_state } => Some(result_state.name()),
            SurfaceRuleJson::Bandlands {} => Some(self.bandlands_block(ctx.x, ctx.y, ctx.z)),
            // 大型矿脉要按密度函数逐格判定，这里不做替换，交给切片管线自己的矿脉阶段
            SurfaceRuleJson::OreVein { .. } => None,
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
                biome_is.as_slice().iter().any(|b| b == ctx.biome)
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
                is_3d,
            } => {
                let Some(n) = self.noises.get(noise) else {
                    return false;
                };
                // 三维噪声按当前 Y 采样，二维的固定在 y=0（与原版一致）
                let sample_y = if *is_3d { ctx.y as f64 } else { 0.0 };
                let v = n.get_value(ctx.x as f64, sample_y, ctx.z as f64);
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
        SurfaceRuleJson::Block { .. }
        | SurfaceRuleJson::Bandlands {}
        | SurfaceRuleJson::OreVein { .. } => {}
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

/// 新版材质规则加载器
///
/// 新版数据把地表规则拆成 `material_rule/**.json` 与 `material_condition/*.json`，
/// 节点里可以直接写 ID 引用别的规则或条件；这里按需读文件、递归展开成 [`SurfaceRuleJson`] 树。
/// 老版内联的 `surface_rule` 仍然走 serde 反序列化。
pub struct MaterialRuleLoader<'a> {
    archive: &'a BaseArchive,
    /// 已展开的规则，键是带命名空间的 ID
    rules: HashMap<String, SurfaceRuleJson>,
    /// 已展开的条件
    conditions: HashMap<String, SurfaceConditionJson>,
    /// 正在展开的 ID，挡住循环引用
    stack: Vec<String>,
}

impl<'a> MaterialRuleLoader<'a> {
    /// 新建加载器
    ///
    /// - `archive`: 客户端 jar 归档
    ///
    /// # 返回值
    ///
    /// 规则与条件缓存为空的加载器
    pub fn new(archive: &'a BaseArchive) -> Self {
        Self {
            archive,
            rules: HashMap::new(),
            conditions: HashMap::new(),
            stack: Vec::new(),
        }
    }

    /// 加载一份材质规则，引用到的规则与条件会在这一步一并展开
    ///
    /// - `id`: 规则 ID，如 `minecraft:overworld`
    ///
    /// # 返回值
    ///
    /// 成功返回展开后的规则树，见 [`SurfaceRuleJson`]；读取或解析 JSON 失败、节点非法或引用成环时返回错误说明
    pub fn load_rule(&mut self, id: &str) -> Result<SurfaceRuleJson, String> {
        if let Some(rule) = self.rules.get(id) {
            return Ok(rule.clone());
        }
        let key = format!("rule:{id}");
        if self.stack.iter().any(|entry| entry == &key) {
            return Err(format!("材质规则循环引用: {id}"));
        }
        self.stack.push(key);
        let value = self.read_json("material_rule", id)?;
        let rule = self.parse_rule(&value)?;
        self.stack.pop();
        self.rules.insert(id.to_string(), rule.clone());
        Ok(rule)
    }

    fn read_json(&self, kind: &str, id: &str) -> Result<serde_json::Value, String> {
        let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
        let file = format!("data/{ns}/worldgen/{kind}/{path}.json");
        let bytes = self
            .archive
            .read(&file)
            .map_err(|e| format!("读取 {file} 失败: {e:?}"))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("解析 {file} 失败: {e}"))
    }

    fn parse_rule(&mut self, value: &serde_json::Value) -> Result<SurfaceRuleJson, String> {
        if let serde_json::Value::String(id) = value {
            return self.load_rule(id);
        }
        let map = value
            .as_object()
            .ok_or_else(|| "材质规则节点应为对象或 ID".to_string())?;
        let kind = map
            .get("type")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "材质规则缺少 type".to_string())?;
        match kind {
            "minecraft:sequence" => {
                let list = map
                    .get("sequence")
                    .and_then(serde_json::Value::as_array)
                    .ok_or_else(|| "sequence 规则缺少 sequence 数组".to_string())?;
                let mut sequence = Vec::with_capacity(list.len());
                for item in list {
                    sequence.push(self.parse_rule(item)?);
                }
                Ok(SurfaceRuleJson::Sequence { sequence })
            }
            "minecraft:condition" => {
                let if_true = self.parse_condition(
                    map.get("if_true")
                        .ok_or_else(|| "condition 规则缺少 if_true".to_string())?,
                )?;
                let then_run = self.parse_rule(
                    map.get("then_run")
                        .ok_or_else(|| "condition 规则缺少 then_run".to_string())?,
                )?;
                Ok(SurfaceRuleJson::Condition {
                    if_true,
                    then_run: Box::new(then_run),
                })
            }
            "minecraft:block" => Ok(SurfaceRuleJson::Block {
                result_state: parse_state(
                    map.get("result_state")
                        .ok_or_else(|| "block 规则缺少 result_state".to_string())?,
                )?,
            }),
            "minecraft:bandlands" => Ok(SurfaceRuleJson::Bandlands {}),
            "minecraft:ore_vein" => Ok(SurfaceRuleJson::OreVein {
                density: text_of(map, "density")?,
                filler_block: text_of(map, "filler_block")?,
                filler_gap: text_of(map, "filler_gap")?,
                ore_block: text_of(map, "ore_block")?,
                raw_ore_block: text_of(map, "raw_ore_block")?,
                raw_ore_chance: map
                    .get("raw_ore_chance")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0),
                richness: text_of(map, "richness")?,
            }),
            other => Err(format!("未知的材质规则类型: {other}")),
        }
    }

    fn load_condition(&mut self, id: &str) -> Result<SurfaceConditionJson, String> {
        if let Some(cond) = self.conditions.get(id) {
            return Ok(cond.clone());
        }
        let key = format!("cond:{id}");
        if self.stack.iter().any(|entry| entry == &key) {
            return Err(format!("材质条件循环引用: {id}"));
        }
        self.stack.push(key);
        let value = self.read_json("material_condition", id)?;
        let cond = self.parse_condition(&value)?;
        self.stack.pop();
        self.conditions.insert(id.to_string(), cond.clone());
        Ok(cond)
    }

    fn parse_condition(&mut self, value: &serde_json::Value) -> Result<SurfaceConditionJson, String> {
        if let serde_json::Value::String(id) = value {
            return self.load_condition(id);
        }
        let map = value
            .as_object()
            .ok_or_else(|| "材质条件应为对象或 ID".to_string())?;
        let kind = map
            .get("type")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "材质条件缺少 type".to_string())?;
        let cond = match kind {
            "minecraft:vertical_gradient" => SurfaceConditionJson::VerticalGradient {
                random_name: text_of(map, "random_name")?,
                true_at_and_below: parse_anchor(
                    map.get("true_at_and_below")
                        .ok_or_else(|| "vertical_gradient 缺少 true_at_and_below".to_string())?,
                )?,
                false_at_and_above: parse_anchor(
                    map.get("false_at_and_above")
                        .ok_or_else(|| "vertical_gradient 缺少 false_at_and_above".to_string())?,
                )?,
            },
            "minecraft:above_preliminary_surface" => SurfaceConditionJson::AbovePreliminarySurface {},
            "minecraft:stone_depth" => SurfaceConditionJson::StoneDepth {
                offset: int_of(map, "offset")?,
                add_surface_depth: bool_of(map, "add_surface_depth")?,
                secondary_depth_range: int_of(map, "secondary_depth_range")?,
                surface_type: text_of(map, "surface_type")?,
            },
            "minecraft:biome" => SurfaceConditionJson::Biome {
                biome_is: parse_ids(
                    map.get("biome_is")
                        .ok_or_else(|| "biome 条件缺少 biome_is".to_string())?,
                )?,
            },
            "minecraft:y_above" => SurfaceConditionJson::YAbove {
                anchor: parse_anchor(
                    map.get("anchor")
                        .ok_or_else(|| "y_above 缺少 anchor".to_string())?,
                )?,
                surface_depth_multiplier: int_of(map, "surface_depth_multiplier")?,
                add_stone_depth: bool_of(map, "add_stone_depth")?,
            },
            "minecraft:noise_threshold" => SurfaceConditionJson::NoiseThreshold {
                noise: text_of(map, "noise")?,
                min_threshold: float_of(map, "min_threshold")?,
                max_threshold: float_of(map, "max_threshold")?,
                is_3d: map
                    .get("is_3d")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            },
            "minecraft:water" => SurfaceConditionJson::Water {
                offset: int_of(map, "offset")?,
                surface_depth_multiplier: int_of(map, "surface_depth_multiplier")?,
                add_stone_depth: bool_of(map, "add_stone_depth")?,
            },
            "minecraft:temperature" => SurfaceConditionJson::Temperature {},
            "minecraft:steep" => SurfaceConditionJson::Steep {},
            "minecraft:hole" => SurfaceConditionJson::Hole {},
            "minecraft:not" => SurfaceConditionJson::Not {
                invert: Box::new(self.parse_condition(
                    map.get("invert")
                        .ok_or_else(|| "not 条件缺少 invert".to_string())?,
                )?),
            },
            other => return Err(format!("未知的材质条件类型: {other}")),
        };
        Ok(cond)
    }
}

/// 取字段为字符串
fn text_of(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Result<String, String> {
    map.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("材质节点缺少 {key}"))
}

/// 取字段为整数
fn int_of(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Result<i32, String> {
    map.get(key)
        .and_then(serde_json::Value::as_i64)
        .map(|v| v as i32)
        .ok_or_else(|| format!("材质节点缺少 {key}"))
}

/// 取字段为小数
fn float_of(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Result<f64, String> {
    map.get(key)
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| format!("材质节点缺少 {key}"))
}

/// 取字段为布尔
fn bool_of(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Result<bool, String> {
    map.get(key)
        .and_then(serde_json::Value::as_bool)
        .ok_or_else(|| format!("材质节点缺少 {key}"))
}

/// 解析方块状态：字符串或带 `Name` 的对象
fn parse_state(value: &serde_json::Value) -> Result<RuleBlockStateJson, String> {
    if let Some(name) = value.as_str() {
        return Ok(RuleBlockStateJson::Plain(name.to_string()));
    }
    let map = value
        .as_object()
        .ok_or_else(|| "result_state 应为方块 ID 或对象".to_string())?;
    Ok(RuleBlockStateJson::Object {
        name: text_of(map, "Name")?,
    })
}

/// 解析垂直锚点
fn parse_anchor(value: &serde_json::Value) -> Result<VerticalAnchorJson, String> {
    let map = value
        .as_object()
        .ok_or_else(|| "垂直锚点应为对象".to_string())?;
    if let Some(v) = map.get("absolute").and_then(serde_json::Value::as_i64) {
        return Ok(VerticalAnchorJson::Absolute { absolute: v as i32 });
    }
    if let Some(v) = map.get("above_bottom").and_then(serde_json::Value::as_i64) {
        return Ok(VerticalAnchorJson::AboveBottom { above_bottom: v as i32 });
    }
    if let Some(v) = map.get("below_top").and_then(serde_json::Value::as_i64) {
        return Ok(VerticalAnchorJson::BelowTop { below_top: v as i32 });
    }
    Err("垂直锚点缺少 absolute / above_bottom / below_top".to_string())
}

/// 解析群系列表：字符串或数组
fn parse_ids(value: &serde_json::Value) -> Result<OneOrManyIds, String> {
    if let Some(id) = value.as_str() {
        return Ok(OneOrManyIds::One(id.to_string()));
    }
    let list = value
        .as_array()
        .ok_or_else(|| "群系字段应为 ID 或数组".to_string())?;
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        out.push(
            item.as_str()
                .ok_or_else(|| "群系数组里应为 ID".to_string())?
                .to_string(),
        );
    }
    Ok(OneOrManyIds::Many(out))
}
