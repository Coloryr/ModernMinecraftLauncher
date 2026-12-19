//! 原版主世界多噪声群系划分
//!
//! 照搬 Minecraft `OverworldBiomeBuilder` 的六维气候分区：
//! `(temperature, humidity, continentalness, erosion, weirdness, depth)`。

/// 根据原版六维气候噪声值分类主世界群系 ID
///
/// - `temperature`: 温度噪声值
/// - `humidity`: 湿度噪声值
/// - `continentalness`: 大陆性噪声值
/// - `erosion`: 侵蚀度噪声值
/// - `weirdness`: 奇异性噪声值
/// - `depth`: 深度噪声值
///
/// # 返回值
///
/// 分类得到的主世界群系 ID，如 `minecraft:plains`
pub fn classify_overworld_biome(
    temperature: f64,
    humidity: f64,
    continentalness: f64,
    erosion: f64,
    weirdness: f64,
    depth: f64,
) -> &'static str {
    // 地下洞穴群系
    if depth > 0.2 {
        if humidity > 0.7 {
            return "minecraft:lush_caves";
        }
        if continentalness > 0.8 {
            return "minecraft:dripstone_caves";
        }
        if depth > 0.9 && erosion < -0.225 {
            return "minecraft:deep_dark";
        }
    }

    let t = temp_band(temperature);
    let h = humid_band(humidity);

    // 海洋与蘑菇岛
    if continentalness < -0.19 {
        if continentalness < -1.05 {
            return "minecraft:mushroom_fields";
        }
        if continentalness < -0.455 {
            return deep_ocean_biome(t);
        }
        return ocean_biome(t);
    }

    // 海岸过渡带
    if continentalness < -0.11 {
        return pick_shore_biome(t, h, erosion, weirdness);
    }

    // 河流判定（ridges 接近 0，即 weirdness 接近 0）
    let pv = peaks_and_valleys(weirdness);
    if pv < -0.85 && continentalness >= -0.11 {
        return if t == 0 {
            "minecraft:frozen_river"
        } else {
            "minecraft:river"
        };
    }

    // 高峰 / 山脊
    if pv > 0.2 && erosion < 0.05 {
        return pick_peak_biome(t, h, erosion, weirdness);
    }

    // 低侵蚀高原 / 山坡
    if erosion < -0.375 {
        return pick_high_biome(t, h, weirdness);
    }

    // 高侵蚀平地 / 沼泽
    if erosion > 0.45 && continentalness < 0.03 {
        if t == 1 || t == 2 {
            return "minecraft:swamp";
        }
        if t >= 3 && h >= 3 {
            return "minecraft:mangrove_swamp";
        }
    }

    // 风袭丘陵（高奇异性 + 负侵蚀）
    if erosion < -0.22 && pv > 0.05 && t <= 2 {
        return if h >= 3 {
            "minecraft:windswept_forest"
        } else if weirdness < 0.0 {
            "minecraft:windswept_gravelly_hills"
        } else {
            "minecraft:windswept_hills"
        };
    }

    pick_middle_biome(t, h, weirdness)
}

#[inline]
fn peaks_and_valleys(weirdness: f64) -> f64 {
    1.0 - (3.0 * weirdness.abs() - 2.0).abs()
}

#[inline]
fn temp_band(v: f64) -> usize {
    if v < -0.45 {
        0
    } else if v < -0.15 {
        1
    } else if v < 0.20 {
        2
    } else if v < 0.55 {
        3
    } else {
        4
    }
}

#[inline]
fn humid_band(v: f64) -> usize {
    if v < -0.35 {
        0
    } else if v < -0.10 {
        1
    } else if v < 0.10 {
        2
    } else if v < 0.30 {
        3
    } else {
        4
    }
}

fn ocean_biome(t: usize) -> &'static str {
    match t {
        0 => "minecraft:frozen_ocean",
        1 => "minecraft:cold_ocean",
        2 => "minecraft:ocean",
        3 => "minecraft:lukewarm_ocean",
        _ => "minecraft:warm_ocean",
    }
}

fn deep_ocean_biome(t: usize) -> &'static str {
    match t {
        0 => "minecraft:deep_frozen_ocean",
        1 => "minecraft:deep_cold_ocean",
        2 => "minecraft:deep_ocean",
        _ => "minecraft:deep_lukewarm_ocean",
    }
}

fn pick_shore_biome(t: usize, h: usize, erosion: f64, weirdness: f64) -> &'static str {
    if erosion < -0.22 {
        return "minecraft:stony_shore";
    }
    if t == 0 {
        return "minecraft:snowy_beach";
    }
    if t == 4 && h <= 1 && weirdness > 0.0 {
        return "minecraft:badlands";
    }
    "minecraft:beach"
}

fn pick_peak_biome(t: usize, h: usize, erosion: f64, weirdness: f64) -> &'static str {
    if t == 0 {
        return if weirdness > 0.0 {
            "minecraft:frozen_peaks"
        } else {
            "minecraft:jagged_peaks"
        };
    }
    if t <= 2 && erosion < -0.35 {
        return if weirdness > 0.0 {
            "minecraft:jagged_peaks"
        } else {
            "minecraft:stony_peaks"
        };
    }
    if t == 4 {
        return if h <= 1 {
            "minecraft:eroded_badlands"
        } else {
            "minecraft:stony_peaks"
        };
    }
    if h >= 3 && t == 1 {
        return "minecraft:grove";
    }
    "minecraft:stony_peaks"
}

fn pick_high_biome(t: usize, h: usize, weirdness: f64) -> &'static str {
    match t {
        0 => {
            if h >= 2 {
                "minecraft:grove"
            } else {
                "minecraft:snowy_slopes"
            }
        }
        1 => {
            if h >= 3 {
                "minecraft:grove"
            } else if weirdness > 0.0 {
                "minecraft:cherry_grove"
            } else {
                "minecraft:meadow"
            }
        }
        2 => {
            if weirdness > 0.25 {
                "minecraft:cherry_grove"
            } else if h >= 3 {
                "minecraft:forest"
            } else {
                "minecraft:meadow"
            }
        }
        3 => {
            if h <= 1 {
                "minecraft:savanna_plateau"
            } else {
                "minecraft:forest"
            }
        }
        _ => {
            if h <= 1 {
                "minecraft:badlands"
            } else if h == 2 {
                "minecraft:wooded_badlands"
            } else {
                "minecraft:jungle"
            }
        }
    }
}

fn pick_middle_biome(t: usize, h: usize, weirdness: f64) -> &'static str {
    match t {
        0 => match h {
            0..=1 => {
                if weirdness > 0.35 {
                    "minecraft:ice_spikes"
                } else {
                    "minecraft:snowy_plains"
                }
            }
            2..=3 => "minecraft:snowy_taiga",
            _ => "minecraft:snowy_taiga",
        },
        1 => match h {
            0..=1 => "minecraft:plains",
            2 => "minecraft:taiga",
            3 => "minecraft:taiga",
            _ => {
                if weirdness > 0.0 {
                    "minecraft:old_growth_spruce_taiga"
                } else {
                    "minecraft:old_growth_pine_taiga"
                }
            }
        },
        2 => match h {
            0 => "minecraft:plains",
            1 => {
                if weirdness > 0.0 {
                    "minecraft:sunflower_plains"
                } else {
                    "minecraft:plains"
                }
            }
            2 => {
                if weirdness > 0.0 {
                    "minecraft:flower_forest"
                } else {
                    "minecraft:forest"
                }
            }
            3 => "minecraft:birch_forest",
            _ => "minecraft:dark_forest",
        },
        3 => match h {
            0..=1 => "minecraft:savanna",
            2 => "minecraft:forest",
            3 => "minecraft:sparse_jungle",
            _ => "minecraft:jungle",
        },
        _ => match h {
            0..=1 => "minecraft:desert",
            2 => {
                if weirdness > 0.0 {
                    "minecraft:badlands"
                } else {
                    "minecraft:desert"
                }
            }
            3 => "minecraft:sparse_jungle",
            _ => "minecraft:bamboo_jungle",
        },
    }
}

/// 返回群系基础温度，用于原版地表 `minecraft:temperature` 条件与草/叶染色
///
/// - `biome_id`: 群系 ID
///
/// # 返回值
///
/// 群系基础温度；未知群系为 0.5
pub fn biome_base_temperature(biome_id: &str) -> f32 {
    match biome_id {
        "minecraft:snowy_plains"
        | "minecraft:ice_spikes"
        | "minecraft:frozen_ocean"
        | "minecraft:deep_frozen_ocean"
        | "minecraft:frozen_river" => 0.0,
        "minecraft:snowy_taiga"
        | "minecraft:snowy_beach"
        | "minecraft:grove"
        | "minecraft:snowy_slopes"
        | "minecraft:frozen_peaks"
        | "minecraft:jagged_peaks" => -0.5,
        "minecraft:taiga"
        | "minecraft:old_growth_spruce_taiga"
        | "minecraft:old_growth_pine_taiga"
        | "minecraft:windswept_hills"
        | "minecraft:windswept_gravelly_hills"
        | "minecraft:windswept_forest"
        | "minecraft:stony_shore" => 0.25,
        "minecraft:meadow" | "minecraft:cherry_grove" => 0.5,
        "minecraft:birch_forest" | "minecraft:old_growth_birch_forest" => 0.6,
        "minecraft:forest" | "minecraft:flower_forest" | "minecraft:dark_forest" => 0.7,
        "minecraft:plains"
        | "minecraft:sunflower_plains"
        | "minecraft:river"
        | "minecraft:beach"
        | "minecraft:swamp"
        | "minecraft:mangrove_swamp" => 0.8,
        "minecraft:jungle"
        | "minecraft:sparse_jungle"
        | "minecraft:bamboo_jungle" => 0.95,
        "minecraft:stony_peaks" => 1.0,
        "minecraft:savanna" | "minecraft:savanna_plateau" => 2.0,
        "minecraft:desert"
        | "minecraft:badlands"
        | "minecraft:eroded_badlands"
        | "minecraft:wooded_badlands" => 2.0,
        _ => 0.5,
    }
}

/// 判定给定群系与 Y 高度是否满足原版降雪寒冷条件（`adjustedTemperature < 0.15`）
///
/// - `biome_id`: 群系 ID
/// - `y`: 方块 Y 坐标
///
/// # 返回值
///
/// `true` 表示按高度修正后的群系温度低于 0.15，满足降雪条件
pub fn is_cold_enough_to_snow(biome_id: &str, y: i32) -> bool {
    let base = biome_base_temperature(biome_id);
    let adjusted = if y > 80 {
        base - ((y - 80) as f32) * 0.001_666_7
    } else {
        base
    };
    adjusted < 0.15
}
