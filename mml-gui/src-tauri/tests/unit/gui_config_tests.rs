use super::*;

/// 删掉的「平铺」模式不能让旧配置读不出来：grid 并入 group，认不出的值落回 list
#[test]
fn view_mode_reads_legacy_grid_as_group() {
    for (raw, want) in [
        ("list", ViewMode::List),
        ("group", ViewMode::Group),
        ("grid", ViewMode::Group),
        ("whatever", ViewMode::List),
    ] {
        let cfg: MainWindowConfig =
            serde_json::from_str(&format!("{{\"ViewMode\":\"{raw}\"}}")).expect("旧配置要能读");
        assert_eq!(cfg.view_mode, want, "raw={raw}");
    }
}

/// 删掉的材质选项要收口，别让设置页那个下拉落到不存在的值上
#[test]
fn window_effect_normalizes_removed_options() {
    let mut config = GuiConfig::default();
    for (raw, want) in [
        ("auto", "none"),
        ("blur", "acrylic"),
        ("mica", "mica"),
        ("acrylic", "acrylic"),
        ("", "none"),
    ] {
        config.client.window_effect = raw.to_string();
        normalize_window_effect(&mut config);
        assert_eq!(config.client.window_effect, want, "raw={raw}");
    }
}

/// 首次启动按系统语言选界面语言：只有中文与英文两套，其余语言落英文
#[test]
fn system_locale_maps_to_supported_languages() {
    for (raw, want) in [
        ("zh-CN", Lang::zh_cn),
        ("zh-TW", Lang::zh_cn),
        ("ZH-HANS", Lang::zh_cn),
        ("en-US", Lang::en_us),
        ("ja-JP", Lang::en_us),
        ("", Lang::en_us),
    ] {
        assert_eq!(lang_of_locale(raw), want, "raw={raw}");
    }
}

/// 顶部栏三态开关：没写的字段落成 null（自动），显式值才落盘
#[test]
fn topbar_config_keeps_explicit_values_only() {
    let config = TopbarConfig {
        account: Some(false),
        stats: Some(true),
        ..Default::default()
    };
    let json = serde_json::to_string(&config).expect("序列化顶部栏开关");
    assert!(json.contains("\"Account\":false"), "{json}");
    assert!(json.contains("\"Stats\":true"), "{json}");
    assert!(!json.contains("\"Home\""), "没配的字段不落盘：{json}");

    let back: TopbarConfig =
        serde_json::from_str(r#"{"Collect":false,"Help":true}"#).expect("读配置");
    assert_eq!(back.collect, Some(false));
    assert_eq!(back.help, Some(true));
    assert_eq!(back.home, None, "没写的字段保持自动");
}
