//! 原版 Minecraft 数据驱动世界生成模块
//!
//! 拆分随机数、噪声、密度函数、群系划分、地表规则与 2D 切片生成管线。

pub mod biome;
pub mod density;
pub mod noise;
pub mod random;
pub mod slice;
pub mod surface;

pub use self::slice::{SliceConfig, TerrainSlice, WorldGenEngine};
