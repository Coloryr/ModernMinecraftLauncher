//! 方块渲染：图标表、数据、渲染管线
//!
//! # 子模块
//!
//! | 模块 | 用途 |
//! |------|------|
//! | [`icons`] | 创造模式图标表：方块 ID、分类、渲染规格 |
//! | [`obj`] | 渲染结果数据结构 BlocksObj 与 ItemsObj |
//! | [`skin`] | 皮肤方块注册 |
pub mod icons;
pub mod obj;
pub mod skin;

pub mod render;

/// 输出图片边长，单位像素
pub(crate) const BLOCK_SIZE: i32 = 256;

/// 游戏帧率，单位刻每秒；APNG 帧延迟按 刻数 / FRAME_RATE 换算成秒
pub(crate) const FRAME_RATE: u16 = 20;

/// 平原群系染色色，与 wiki 物品图标一致：草与树叶等灰度贴图按 tintindex 取它
pub(crate) const GRASS_TINT: [u8; 3] = [145, 189, 89]; // #91BD59
/// 树叶染色色，取平原群系色
pub(crate) const FOLIAGE_TINT: [u8; 3] = [119, 171, 47]; // #77AB2F
/// 白桦树叶染色色，游戏内不随群系变化
pub(crate) const BIRCH_TINT: [u8; 3] = [128, 167, 85]; // #80A755
/// 云杉树叶染色色，游戏内不随群系变化
pub(crate) const SPRUCE_TINT: [u8; 3] = [97, 153, 97]; // #619961

pub use self::render::*;
pub(crate) use self::render::{fit_composite, mml_tex_draw_id, render_baked, to_straight_rgba};

#[cfg(test)]
pub(crate) use self::render::{AnimTimeline, ApngFrame, encode_apng};

#[cfg(test)]
mod icon_table_tests {
    use std::collections::{HashMap, HashSet};

    use crate::block::icons::{BLOCK_ICONS, IconSpec, SpecialForm, special_form};

    /// 固定表完整性：方块 ID 唯一、分类非空、各规格内容非空
    #[test]
    fn icon_table_consistent() {
        assert!(BLOCK_ICONS.len() > 800, "表应覆盖全部创造栏方块");
        let mut seen = HashSet::new();
        for (id, cat, spec) in BLOCK_ICONS {
            assert!(seen.insert(*id), "重复方块ID：{id}");
            assert!(!cat.is_empty(), "{id} 分类为空");
            match spec {
                IconSpec::Model(rel) | IconSpec::IsoModel(rel) => {
                    assert!(!rel.is_empty(), "{id} 模型名为空")
                }
                IconSpec::Composite(parts) => assert!(!parts.is_empty(), "{id} composite无part"),
                // 头颅：贴图路径非空；带帽子层的贴图必须是 humanoidHeadLayer 的 64×64
                IconSpec::Head(tex, _) => assert!(!tex.is_empty(), "{id} 头颅贴图为空"),
                // Form形态：ID必须以形态后缀结尾，内层规格不能是Skip/Form
                IconSpec::Form(form, inner) => {
                    assert!(
                        id.ends_with(&format!("_{}", form.suffix())),
                        "{id} 形态后缀与SpecialForm不符"
                    );
                    assert!(
                        matches!(
                            inner,
                            IconSpec::Model(_) | IconSpec::IsoModel(_) | IconSpec::Composite(_)
                        ),
                        "{id} Form内层规格非法"
                    );
                }
                // 流体：贴图相对路径非空
                IconSpec::Cube(tex) => assert!(!tex.is_empty(), "{id} 流体贴图为空"),
                IconSpec::Skip => {}
            }
        }
    }

    /// 抽查关键行：渲染规格与分类应与游戏创造栏一致
    #[test]
    fn icon_table_spot_checks() {
        let table: HashMap<&str, (&str, &IconSpec)> = BLOCK_ICONS
            .iter()
            .map(|(id, cat, spec)| (*id, (*cat, spec)))
            .collect();
        assert!(matches!(
            table["minecraft:stone"].1,
            IconSpec::Model("block/stone")
        ));
        assert_eq!(table["minecraft:stone"].0, "buildingBlocks");
        assert!(matches!(
            table["minecraft:white_bed"].1,
            IconSpec::Composite(_)
        ));
        // special 实体渲染跳过
        assert!(matches!(table["minecraft:chest"].1, IconSpec::Skip));
        // 头颅走手工立方体几何：骷髅头单层、玩家头带帽子层
        assert!(matches!(
            table["minecraft:skeleton_skull"].1,
            IconSpec::Head(_, false)
        ));
        assert!(matches!(
            table["minecraft:player_head"].1,
            IconSpec::Head(_, true)
        ));
        // 原木在游戏的建筑方块栏
        assert_eq!(table["minecraft:oak_log"].0, "buildingBlocks");
        assert_eq!(table["minecraft:grass_block"].0, "natural");
    }

    /// 特殊形态：基础ID应能查到形态，且对应"基础ID_后缀"图标确实在表里
    #[test]
    fn special_form_lookup() {
        assert_eq!(special_form("minecraft:furnace"), Some(SpecialForm::Lit));
        assert_eq!(
            special_form("minecraft:redstone_lamp"),
            Some(SpecialForm::Lit)
        );
        assert_eq!(
            special_form("minecraft:oak_button"),
            Some(SpecialForm::Pressed)
        );
        assert_eq!(
            special_form("minecraft:oak_pressure_plate"),
            Some(SpecialForm::Down)
        );
        assert_eq!(special_form("minecraft:oak_door"), Some(SpecialForm::Open));
        assert_eq!(
            special_form("minecraft:piston"),
            Some(SpecialForm::Extended)
        );
        assert_eq!(special_form("minecraft:vault"), Some(SpecialForm::Active));
        assert_eq!(special_form("minecraft:campfire"), Some(SpecialForm::Off));
        // 无特殊形态的方块
        assert_eq!(special_form("minecraft:stone"), None);
        assert_eq!(special_form("minecraft:oak_stairs"), None);

        // 每个查到的形态都应有对应后缀图标，且图标ID后缀与形态匹配
        for (id, cat, _) in BLOCK_ICONS {
            if let Some(form) = special_form(id) {
                let alt = format!("{id}_{}", form.suffix());
                let hit = BLOCK_ICONS
                    .iter()
                    .any(|(name, _, spec)| *name == alt && matches!(spec, IconSpec::Form(..)));
                assert!(hit, "形态图标缺失：{alt}（{cat}）");
            }
        }
    }
}

#[cfg(test)]
mod sprite_tests {
    use super::*;

    use tiny_skia::Pixmap;

    /// 构造竖排动画条带，n 帧 16x16，每帧灰度渐变便于区分
    fn anim_strip(frames: usize) -> Pixmap {
        let mut data = vec![0u8; 16 * 16 * frames * 4];
        for (i, px_chunk) in data.chunks_exact_mut(4).enumerate() {
            // 每帧整体一种不透明颜色，帧间可区分，去重不会合并
            let frame = (i / (16 * 16)) as u8;
            px_chunk.copy_from_slice(&[frame * 60, 128, 64, 255]);
        }

        Pixmap::from_vec(
            data,
            tiny_skia::IntSize::from_wh(16, 16 * frames as u32).unwrap(),
        )
        .unwrap()
    }

    /// 动画条带时间线逐帧取图与 APNG 编码，render_baked 的核心环节
    #[test]
    fn sprite_apng_smoke() {
        let strip = anim_strip(4);
        let meta = AnimMeta {
            frametime: 20,
            interpolate: true,
            frames: None,
        };
        // 逐步定位失败环节
        let tl = AnimTimeline::build(&strip, &meta);
        assert!(tl.is_some(), "timeline构建失败");
        let tl = tl.unwrap();
        assert_eq!(tl.total_ticks(), 80, "total_ticks应=80");
        let mut frames = Vec::new();
        for k in (0..tl.total_ticks()).step_by(20) {
            let bm = tl.frame_at(k).expect("frame_at应成功");
            let crate::model::BitmapRgba {
                data: px,
                width: w,
                height: h,
                ..
            } = crate::model::bitmap_rgba(&bm).expect("位图读出应成功");
            assert_eq!((w, h), (16, 16));
            frames.push(ApngFrame {
                rgba: px,
                ticks: 20,
            });
        }
        let data = encode_apng(16, frames);
        assert!(data.is_some(), "APNG应成功");
        // 16×16纯色帧压缩后很小，仅验证编码产物有效
        assert!(data.unwrap().len() > 100, "APNG应有实际内容");
    }
}
