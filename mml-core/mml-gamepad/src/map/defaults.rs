//! 内置默认映射
//!
//! 键位与摇杆的默认规则，以及动作字符串解析。

use crate::reader::axis_index;

use super::*;

/// 建一条按钮绑定
pub(super) fn button_rule(button: Button, action: &str) -> ButtonRule {
    ButtonRule {
        button,
        modifier: None,
        action: action.to_string(),
        mode: ButtonMode::Normal,
    }
}

/// 建一条连发模式的按钮绑定
pub(super) fn repeat_rule(button: Button, action: &str) -> ButtonRule {
    ButtonRule {
        button,
        modifier: None,
        action: action.to_string(),
        mode: ButtonMode::Repeat,
    }
}

/// 建一条轴绑定
pub(super) fn axis_rule(axis: Axis, from: f32, to: f32, action: &str) -> AxisRule {
    AxisRule {
        axis,
        from,
        to,
        action: action.to_string(),
    }
}

/// 摇杆对应的轴与速度
pub(super) fn stick_rule(stick: Stick, speed: f32) -> StickRule {
    StickRule {
        axes: stick_axes(stick),
        speed,
        stick,
    }
}

/// 摇杆对应的两个轴在状态数组中的下标
pub(super) fn stick_axes(stick: Stick) -> StickAxes {
    let (x, y) = match stick {
        Stick::Left => (Axis::LeftStickX, Axis::LeftStickY),
        Stick::Right => (Axis::RightStickX, Axis::RightStickY),
    };
    StickAxes {
        x: axis_index(x).expect("手柄轴表应包含左右摇杆"),
        y: axis_index(y).expect("手柄轴表应包含左右摇杆"),
    }
}

/// 轴所属的摇杆；十字键不归属任何摇杆
pub(super) fn stick_of_axis(axis: Axis) -> Option<Stick> {
    match axis {
        Axis::LeftStickX | Axis::LeftStickY | Axis::LeftZ => Some(Stick::Left),
        Axis::RightStickX | Axis::RightStickY | Axis::RightZ => Some(Stick::Right),
        Axis::DPadX | Axis::DPadY => None,
    }
}

/// 解析配置里的动作字符串，`+` 连接表示按顺序输出
///
/// 例：`LeftAlt+E` 先按住 LeftAlt 再按 E，松开时反序。
pub(super) fn parse_combo(text: &str) -> Result<Combo, String> {
    let mut steps = Vec::new();
    for part in text.split('+') {
        let part = part.trim();
        if part.is_empty() {
            return Err(format!("动作里有空项：{text}"));
        }
        let action = parse_action(part)?;
        if steps.contains(&action) {
            return Err(format!("动作重复：{text}"));
        }
        steps.push(action);
    }
    if steps.is_empty() {
        return Err(format!("动作为空：{text}"));
    }
    Ok(Combo { steps })
}

/// 按规则编号取动作序列
///
/// - `map`: 编译后的映射
/// - `id`: 按钮与轴共用的规则编号
pub(crate) fn combo_of(map: &CompiledMap, id: usize) -> Option<&Combo> {
    map.buttons
        .iter()
        .chain(map.cursor_buttons.iter())
        .find(|rule| rule.id == id)
        .map(|rule| &rule.combo)
        .or_else(|| {
            map.axes
                .iter()
                .find(|rule| rule.id == id)
                .map(|rule| &rule.combo)
        })
}

/// 解析配置里的动作字符串
pub(super) fn parse_action(text: &str) -> Result<Action, String> {
    if let Some(name) = text.strip_prefix("Scroll") {
        return match name {
            "Up" => Ok(Action::Scroll(1)),
            "Down" => Ok(Action::Scroll(-1)),
            _ => Err(format!("未知滚轮动作：{text}")),
        };
    }
    if let Some(name) = text.strip_prefix("Mouse") {
        let button = match name {
            "Left" => 0,
            "Right" => 1,
            "Middle" => 2,
            "4" => 3,
            "5" => 4,
            "6" => 5,
            "7" => 6,
            "8" => 7,
            _ => return Err(format!("未知鼠标按键：{text}")),
        };
        return Ok(Action::Mouse(button));
    }
    key_code(text)
        .map(Action::Key)
        .ok_or_else(|| format!("未知按键：{text}"))
}

/// 键名转 GLFW 键码，大小写不敏感
pub(super) fn key_code(name: &str) -> Option<i32> {
    if name.len() == 1 {
        let ch = name.chars().next()?;
        if ch.is_ascii_alphabetic() {
            return Some(i32::from(ch.to_ascii_uppercase() as u8));
        }
        if ch.is_ascii_digit() {
            return Some(i32::from(ch as u8));
        }
    }

    let upper = name.to_ascii_uppercase();

    if let Some(number) = upper
        .strip_prefix('F')
        .and_then(|rest| rest.parse::<u32>().ok())
    {
        if (1..=25).contains(&number) {
            return Some(289 + number as i32);
        }
    }

    if let Some(rest) = upper.strip_prefix("KP") {
        if let Ok(number) = rest.parse::<u32>() {
            if number <= 9 {
                return Some(320 + number as i32);
            }
        }
        return match rest {
            "DECIMAL" => Some(330),
            "DIVIDE" => Some(331),
            "MULTIPLY" => Some(332),
            "SUBTRACT" => Some(333),
            "ADD" => Some(334),
            "ENTER" => Some(335),
            "EQUAL" => Some(336),
            _ => None,
        };
    }

    let code = match upper.as_str() {
        "SPACE" => 32,
        "APOSTROPHE" => 39,
        "COMMA" => 44,
        "MINUS" => 45,
        "PERIOD" => 46,
        "SLASH" => 47,
        "SEMICOLON" => 59,
        "EQUAL" => 61,
        "LEFTBRACKET" => 91,
        "BACKSLASH" => 92,
        "RIGHTBRACKET" => 93,
        "GRAVE" | "BACKTICK" => 96,
        "ESCAPE" | "ESC" => 256,
        "ENTER" | "RETURN" => 257,
        "TAB" => 258,
        "BACKSPACE" => 259,
        "INSERT" => 260,
        "DELETE" => 261,
        "RIGHT" => 262,
        "LEFT" => 263,
        "DOWN" => 264,
        "UP" => 265,
        "PAGEUP" => 266,
        "PAGEDOWN" => 267,
        "HOME" => 268,
        "END" => 269,
        "CAPSLOCK" => 280,
        "SCROLLLOCK" => 281,
        "NUMLOCK" => 282,
        "PRINTSCREEN" => 283,
        "PAUSE" => 284,
        "LEFTSHIFT" | "SHIFT" => 340,
        "LEFTCONTROL" | "LEFTCTRL" | "CONTROL" | "CTRL" => 341,
        "LEFTALT" | "ALT" => 342,
        "LEFTSUPER" | "SUPER" | "WIN" => 343,
        "RIGHTSHIFT" => 344,
        "RIGHTCONTROL" | "RIGHTCTRL" => 345,
        "RIGHTALT" => 346,
        "RIGHTSUPER" => 347,
        "MENU" => 348,
        _ => return None,
    };
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::Path;

    /// 界面上列出的动作名都能被解析
    #[test]
    fn action_names_parse() {
        let names = action_names();
        assert!(names.len() > 40);
        for name in names {
            assert!(parse_action(&name).is_ok(), "{name}");
        }
    }

    /// 内置默认映射可编译，关键绑定落在预期位置
    #[test]
    fn default_map_compiles() {
        let map = GamepadConfig::default().compile().unwrap();
        assert!(!map.buttons.is_empty());
        assert_eq!(map.mouse.deadzone, 0.15);

        // 面键默认走鼠标：A 是左键，X 是空格
        let south = button_index(Button::South).unwrap();
        assert!(
            map.buttons
                .iter()
                .any(|rule| rule.index == south && rule.combo.steps.contains(&Action::Mouse(0)))
        );
        let north = button_index(Button::North).unwrap();
        assert!(
            map.buttons
                .iter()
                .any(|rule| rule.index == north && rule.combo.steps.contains(&Action::Key(32)))
        );
        assert!(!map.cursor_buttons.is_empty());
    }

    /// 键名、鼠标键、滚轮都能解析
    #[test]
    fn parse_actions() {
        assert_eq!(parse_action("W"), Ok(Action::Key(87)));
        assert_eq!(parse_action("space"), Ok(Action::Key(32)));
        assert_eq!(parse_action("F5"), Ok(Action::Key(294)));
        assert_eq!(parse_action("LeftShift"), Ok(Action::Key(340)));
        assert_eq!(parse_action("MouseLeft"), Ok(Action::Mouse(0)));
        assert_eq!(parse_action("MouseRight"), Ok(Action::Mouse(1)));
        assert_eq!(parse_action("ScrollUp"), Ok(Action::Scroll(1)));
        assert_eq!(parse_action("ScrollDown"), Ok(Action::Scroll(-1)));
        assert!(parse_action("Nope").is_err());
        assert!(parse_action("Mouse9").is_err());
    }

    /// 区间判定不要求起点小于终点
    #[test]
    fn range_hit() {
        assert!(in_range(-0.5, -1.0, -0.35));
        assert!(!in_range(-0.2, -1.0, -0.35));
        assert!(in_range(-0.5, -0.35, -1.0));
        assert!(!in_range(0.0, 0.35, 1.0));
    }

    /// 默认配置写出的 JSON 用大驼峰，读回来还能编译
    #[test]
    fn config_roundtrip() {
        let text = serde_json::to_string_pretty(&GamepadConfig::default()).unwrap();
        assert!(text.contains("\"Selected\""));
        assert!(text.contains("\"Buttons\""));
        assert!(text.contains("\"CursorStick\""));

        let config: GamepadConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(config.buttons.len(), GamepadConfig::default().buttons.len());
        assert!(config.compile().is_ok());
    }

    /// 分离开关默认打开，写进 JSON；旧配置读出来会与游戏内那套共用按钮
    #[test]
    fn separate_cursor_defaults_on() {
        let config = GamepadConfig::default();
        assert!(config.separate_cursor);
        let text = serde_json::to_string_pretty(&config).unwrap();
        assert!(text.contains("\"SeparateCursor\": true"));

        let mut legacy: GamepadConfig =
            serde_json::from_str(r#"{"Buttons":[{"Button":"south","Action":"Space"}]}"#).unwrap();
        assert!(legacy.separate_cursor);
        assert!(legacy.cursor_buttons.is_none());
        legacy.normalize();
        assert_eq!(legacy.cursor_buttons.as_ref().unwrap().len(), 1);
        assert!(legacy.compile().is_ok());
    }

    /// 修饰键不能和按钮相同
    #[test]
    fn modifier_cannot_match_button() {
        let mut config = GamepadConfig::default();
        config.buttons[0].modifier = Some(Button::South);
        assert!(config.compile().is_err());
    }

    /// 修饰键为空时不写进 JSON，设置后能读回来
    #[test]
    fn modifier_roundtrip() {
        let mut config = GamepadConfig::default();
        config.buttons[0].modifier = Some(Button::LeftTrigger);
        let text = serde_json::to_string_pretty(&config).unwrap();
        assert!(text.contains("\"Modifier\": \"leftTrigger\""));
        let back: GamepadConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(back.buttons[0].modifier, Some(Button::LeftTrigger));

        let plain = GamepadConfig::default();
        let text = serde_json::to_string_pretty(&plain).unwrap();
        assert!(!text.contains("\"Modifier\""));
    }

    /// 动作写错时整份配置编译失败
    #[test]
    fn invalid_action_is_rejected() {
        let mut config = GamepadConfig::default();
        config.buttons.push(ButtonRule {
            button: Button::South,
            modifier: None,
            action: String::from("Nope"),
            mode: ButtonMode::Normal,
        });
        assert!(config.compile().is_err());
    }

    /// 写一份配置到文件
    fn write_config(path: &Path, config: &GamepadConfig) {
        let text = serde_json::to_string_pretty(config).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// 配置名拦住路径分隔符与隐藏文件名
    #[test]
    fn names_are_validated() {
        assert!(valid_name("default"));
        assert!(valid_name("我的配置"));
        assert!(!valid_name(""));
        assert!(!valid_name("../x"));
        assert!(!valid_name("a/b"));
        assert!(!valid_name(".hidden"));
    }

    /// 写出的默认配置带 Selected，能直接生效
    #[test]
    fn write_default_selects_profile() {
        let dir = mml_testutil::temp_dir().join(format!("gamepad_default_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let file = write_default(&dir).unwrap();
        let config = load_file(&file).unwrap();
        assert!(config.selected);
        assert!(config.compile().is_ok());
    }

    /// 目录里标记 Selected 的那份生效，坏文件只记错误
    #[test]
    fn scan_picks_selected_profile() {
        let dir = mml_testutil::temp_dir().join(format!("gamepad_scan_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut first = GamepadConfig::default();
        first.selected = false;
        write_config(&dir.join("a.json"), &first);
        let mut second = GamepadConfig::default();
        second.selected = true;
        write_config(&dir.join("b.json"), &second);
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        // 旧读取选项不能因 serde(default) 被当成第三份有效映射。
        std::fs::write(dir.join("reader.json"), r#"{"XInput":true}"#).unwrap();

        let scan = scan(&dir);
        assert_eq!(scan.profiles.len(), 2);
        assert_eq!(scan.errors.len(), 1);
        let picked = pick(&scan.profiles).unwrap();
        assert!(picked.path.ends_with("b.json"));
    }

    /// 都没标记 Selected 时取文件名排序第一份
    #[test]
    fn scan_falls_back_to_first_file() {
        let dir = mml_testutil::temp_dir().join(format!("gamepad_order_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut config = GamepadConfig::default();
        config.selected = false;
        write_config(&dir.join("b.json"), &config);
        write_config(&dir.join("a.json"), &config);

        let scan = scan(&dir);
        let picked = pick(&scan.profiles).unwrap();
        assert!(picked.path.ends_with("a.json"));
    }

    /// 目录签名随文件修改时间变化
    #[test]
    fn signature_changes_with_file() {
        let dir = mml_testutil::temp_dir().join(format!("gamepad_sig_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(signature(&dir).is_empty());

        write_config(&dir.join("a.json"), &GamepadConfig::default());
        let first = signature(&dir);
        assert!(!first.is_empty());
        assert_eq!(first, signature(&dir));
    }

    /// 组合动作保留书写顺序，松开时反序
    #[test]
    fn combo_keeps_press_and_release_order() {
        let combo = parse_combo("LeftAlt+E").unwrap();
        assert_eq!(
            combo.press().collect::<Vec<_>>(),
            vec![Action::Key(342), Action::Key(69)]
        );
        assert_eq!(
            combo.release().collect::<Vec<_>>(),
            vec![Action::Key(69), Action::Key(342)]
        );
        // 空项与重复都要拒绝
        assert!(parse_combo("LeftAlt+").is_err());
        assert!(parse_combo("E+E").is_err());
    }

    /// 标点、CapsLock、Win、Menu 这些键也要能绑，列表里的名字必须全部可解析
    #[test]
    fn every_action_name_parses() {
        for name in action_names() {
            assert!(parse_action(&name).is_ok(), "{name} 解析失败");
        }
        assert_eq!(parse_action("Grave"), Ok(Action::Key(96)));
        assert_eq!(parse_action("CapsLock"), Ok(Action::Key(280)));
        assert_eq!(parse_action("LeftBracket"), Ok(Action::Key(91)));
        assert_eq!(parse_action("LeftSuper"), Ok(Action::Key(343)));
        assert_eq!(parse_action("Menu"), Ok(Action::Key(348)));
    }

    /// 旧配置里没有 Mode 字段时按普通处理
    #[test]
    fn missing_mode_defaults_to_normal() {
        let text = "{\"Button\":\"south\",\"Action\":\"Space\"}";
        let rule: ButtonRule = serde_json::from_str(text).unwrap();
        assert_eq!(rule.mode, ButtonMode::Normal);
    }

    /// 游戏内手柄默认关，编译后原样带给转发线程
    #[test]
    fn enabled_defaults_to_false() {
        let config = GamepadConfig::default();
        assert!(!config.enabled);
        assert!(!config.compile().unwrap().enabled);

        let mut on = GamepadConfig::default();
        on.enabled = true;
        assert!(on.compile().unwrap().enabled);
    }
}
