//! 手柄读取
//!
//! SDL 上下文、控制器句柄与事件泵始终留在读取线程，不初始化视频子系统。
//! 对外保持原来的按钮 / 轴顺序与 Y 轴向上为正的口径，供状态查询与转发线程使用。

use std::{
    collections::BTreeMap,
    sync::{LazyLock, Once, RwLock},
    thread,
    time::Duration,
};

use mml_names::i18_items::info_type::InfoType;
use sdl3::{
    GamepadSubsystem,
    event::Event,
    gamepad::{Axis as SdlAxis, Button as SdlButton, Gamepad},
    joystick::JoystickId,
};

use crate::map::{Axis, Button, PadLayout};

/// 支持的按钮数，保留 C / Z 与模拟扳机的原有槽位
pub(crate) const BUTTON_COUNT: usize = 19;
/// 支持的轴数，包含由十字键合成的两根轴
pub(crate) const AXIS_COUNT: usize = 8;

/// 对外按钮顺序，映射与转发线程按此索引
const BUTTONS: [Button; BUTTON_COUNT] = [
    Button::South,
    Button::East,
    Button::North,
    Button::West,
    Button::C,
    Button::Z,
    Button::LeftTrigger,
    Button::LeftTrigger2,
    Button::RightTrigger,
    Button::RightTrigger2,
    Button::Select,
    Button::Start,
    Button::Mode,
    Button::LeftThumb,
    Button::RightThumb,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
];

/// 对外轴顺序，保持已有配置的索引不变
const AXES: [Axis; AXIS_COUNT] = [
    Axis::LeftStickX,
    Axis::LeftStickY,
    Axis::LeftZ,
    Axis::RightStickX,
    Axis::RightStickY,
    Axis::RightZ,
    Axis::DPadX,
    Axis::DPadY,
];

/// SDL 标准按钮与原有配置枚举的对应关系
const SDL_BUTTONS: [(SdlButton, Button); 15] = [
    (SdlButton::South, Button::South),
    (SdlButton::East, Button::East),
    (SdlButton::North, Button::North),
    (SdlButton::West, Button::West),
    // 肩键是纯数字的那两颗，对应 LeftTrigger2 / RightTrigger2；
    // LeftTrigger / RightTrigger 留给扳机的模拟量，见 set_axis
    (SdlButton::LeftShoulder, Button::LeftTrigger2),
    (SdlButton::RightShoulder, Button::RightTrigger2),
    (SdlButton::Back, Button::Select),
    (SdlButton::Start, Button::Start),
    (SdlButton::Guide, Button::Mode),
    (SdlButton::LeftStick, Button::LeftThumb),
    (SdlButton::RightStick, Button::RightThumb),
    (SdlButton::DPadUp, Button::DPadUp),
    (SdlButton::DPadDown, Button::DPadDown),
    (SdlButton::DPadLeft, Button::DPadLeft),
    (SdlButton::DPadRight, Button::DPadRight),
];

/// 连接时读取的模拟轴
const SDL_AXES: [SdlAxis; 6] = [
    SdlAxis::LeftX,
    SdlAxis::LeftY,
    SdlAxis::RightX,
    SdlAxis::RightY,
    SdlAxis::TriggerLeft,
    SdlAxis::TriggerRight,
];

/// SDL 能识别、但不在原有固定按钮表内的按键
const EXTRA_BUTTONS: [SdlButton; 11] = [
    SdlButton::Misc1,
    SdlButton::Misc2,
    SdlButton::Misc3,
    SdlButton::Misc4,
    SdlButton::Misc5,
    SdlButton::Misc6,
    SdlButton::LeftPaddle1,
    SdlButton::RightPaddle1,
    SdlButton::LeftPaddle2,
    SdlButton::RightPaddle2,
    SdlButton::Touchpad,
];

/// 已连接手柄的状态，键为 SDL 实例编号
static PADS: LazyLock<RwLock<BTreeMap<u64, Pad>>> = LazyLock::new(|| RwLock::new(BTreeMap::new()));
/// 读取线程只启动一次
static INIT: Once = Once::new();

/// 单个手柄的当前值
struct Pad {
    /// 系统给出的名称
    name: String,
    /// 自动认出的外观，认不出时由界面回落到配置
    layout: Option<PadLayout>,
    /// 与 BUTTONS 同序，取值 0 到 1
    buttons: [f32; BUTTON_COUNT],
    /// 与 AXES 同序，摇杆取值 -1 到 1，扳机取值 0 到 1
    axes: [f32; AXIS_COUNT],
    /// 按第一次按下的顺序追加，松开后保留编号
    extras: Vec<ExtraButton>,
}

impl Pad {
    /// 建立空状态
    fn empty(name: String, layout: Option<PadLayout>) -> Self {
        Self {
            name,
            layout,
            buttons: [0.0; BUTTON_COUNT],
            axes: [0.0; AXIS_COUNT],
            extras: Vec::new(),
        }
    }

    /// 连接时采样，避免漏掉打开设备前已按住的按钮
    fn from_controller(controller: &Gamepad, vendor: Option<u16>) -> Self {
        let name = controller.name().unwrap_or_default();
        let mut pad = Self::empty(name.clone(), detect_layout(&name, vendor));
        for (button, _) in SDL_BUTTONS {
            pad.set_button(button, controller.button(button));
        }
        for button in EXTRA_BUTTONS {
            if controller.button(button) {
                pad.set_button(button, true);
            }
        }
        for axis in SDL_AXES {
            pad.set_axis(axis, controller.axis(axis));
        }
        pad
    }

    /// 更新标准按钮与额外按钮，并同步十字键轴
    fn set_button(&mut self, button: SdlButton, pressed: bool) {
        let value = u8::from(pressed) as f32;
        if let Some((_, mapped)) = SDL_BUTTONS.iter().find(|(item, _)| *item == button) {
            self.buttons[button_index(*mapped).unwrap()] = value;
            self.axes[axis_index(Axis::DPadX).unwrap()] = self.buttons
                [button_index(Button::DPadRight).unwrap()]
                - self.buttons[button_index(Button::DPadLeft).unwrap()];
            self.axes[axis_index(Axis::DPadY).unwrap()] = self.buttons
                [button_index(Button::DPadUp).unwrap()]
                - self.buttons[button_index(Button::DPadDown).unwrap()];
        } else {
            let code = button as u32;
            match self.extras.iter_mut().find(|item| item.code == code) {
                Some(item) => item.value = value,
                None if pressed => self.extras.push(ExtraButton { code, value }),
                None => {}
            }
        }
    }

    /// 归一化 SDL 轴值，模拟扳机同时更新按钮槽位
    fn set_axis(&mut self, axis: SdlAxis, raw: i16) {
        let value = (raw as f32 / i16::MAX as f32).clamp(-1.0, 1.0);
        let (mapped, value) = match axis {
            SdlAxis::LeftX => (Axis::LeftStickX, value),
            SdlAxis::LeftY => (Axis::LeftStickY, -value),
            SdlAxis::RightX => (Axis::RightStickX, value),
            SdlAxis::RightY => (Axis::RightStickY, -value),
            SdlAxis::TriggerLeft => {
                let value = value.max(0.0);
                self.buttons[button_index(Button::LeftTrigger).unwrap()] = value;
                (Axis::LeftZ, value)
            }
            SdlAxis::TriggerRight => {
                let value = value.max(0.0);
                self.buttons[button_index(Button::RightTrigger).unwrap()] = value;
                (Axis::RightZ, value)
            }
        };
        self.axes[axis_index(mapped).unwrap()] = value;
    }

    /// 转成对外快照
    fn snapshot(&self, id: u64) -> PadState {
        PadState {
            id,
            name: self.name.clone(),
            buttons: BUTTONS
                .iter()
                .enumerate()
                .map(|(index, button)| ButtonValue {
                    button: *button,
                    value: self.buttons[index],
                })
                .collect(),
            axes: AXES
                .iter()
                .enumerate()
                .map(|(index, axis)| AxisValue {
                    axis: *axis,
                    value: self.axes[index],
                })
                .collect(),
            extras: self.extras.clone(),
        }
    }
}

/// 从手柄身份猜外观
///
/// 只影响界面上的按钮记号与状态图，猜错也能在设置里手动改。
///
/// - `name`: SDL 给的手柄名
/// - `vendor`: 厂商号，取不到时为 `None`
///
/// # 返回值
///
/// 认得出是 Xbox 还是 PlayStation 时返回对应外观；认不出返回 `None`
fn detect_layout(name: &str, vendor: Option<u16>) -> Option<PadLayout> {
    let name = name.to_lowercase();
    // 蓝牙手柄的名字普遍带 "wireless controller"，先认 Xbox，免得把 Xbox 判成索尼
    if vendor == Some(0x045E) || name.contains("xbox") {
        return Some(PadLayout::Xbox);
    }
    // 索尼：DualShock / DualSense，Windows 上常报成通用的 "Wireless Controller"
    if vendor == Some(0x054C)
        || name.contains("dualsense")
        || name.contains("dualshock")
        || name.contains("playstation")
        || name.contains("sony")
        || name.contains("wireless controller")
    {
        return Some(PadLayout::Playstation);
    }
    None
}

/// 已连接的手柄
#[derive(Debug, Clone)]
pub struct PadInfo {
    /// 运行期间的编号，重连后可能变化
    pub id: u64,
    /// 系统给出的手柄名称
    pub name: String,
    /// 自动认出的外观；认不出时为 `None`
    pub layout: Option<PadLayout>,
}

/// 一个按钮的当前值
#[derive(Debug, Clone, Copy)]
pub struct ButtonValue {
    /// 按钮
    pub button: Button,
    /// 按下程度，0.0 到 1.0；普通按钮只有 0 和 1
    pub value: f32,
}

/// 一个轴的当前值
#[derive(Debug, Clone, Copy)]
pub struct AxisValue {
    /// 轴
    pub axis: Axis,
    /// 轴的值，-1.0 到 1.0
    pub value: f32,
}

/// 固定按钮表里没有的按键
#[derive(Debug, Clone, Copy)]
pub struct ExtraButton {
    /// 底层编号，界面上直接显示
    pub code: u32,
    /// 按下程度，0.0 到 1.0
    pub value: f32,
}

/// 手柄状态快照
#[derive(Debug, Clone)]
pub struct PadState {
    /// 运行期间的编号
    pub id: u64,
    /// 系统给出的手柄名称
    pub name: String,
    /// 全部按钮的当前值
    pub buttons: Vec<ButtonValue>,
    /// 全部轴的当前值
    pub axes: Vec<AxisValue>,
    /// 固定表里没有的按键，按第一次按下的顺序
    pub extras: Vec<ExtraButton>,
}

/// 启动读取线程，只启动一次；进程退出时线程随进程结束
pub(crate) fn start() {
    INIT.call_once(|| {
        let _ = thread::Builder::new()
            .name("Mml Gamepad".to_string())
            .spawn(run);
    });
}

/// 初始化失败时保留空列表，不影响启动器其它功能
fn run() {
    if let Err(error) = read_events() {
        mml_log::warn_type(InfoType::GamepadInitFailed { error });
    }
}

/// 在同一线程内初始化、持有和释放所有 SDL 对象
fn read_events() -> Result<(), String> {
    // 游戏在前台时启动器仍需读取；提示必须在手柄子系统初始化前设置。
    sdl3::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
    let sdl = sdl3::init().map_err(|error| error.to_string())?;
    let subsystem = sdl.gamepad().map_err(|error| error.to_string())?;
    let mut events = sdl.event_pump().map_err(|error| error.to_string())?;
    let mut controllers = BTreeMap::new();

    for id in subsystem.gamepads().map_err(|error| error.to_string())? {
        open_controller(&subsystem, &mut controllers, id);
    }

    loop {
        for event in events.poll_iter() {
            match event {
                Event::GamepadAdded { which, .. } => {
                    open_controller(&subsystem, &mut controllers, which);
                }
                Event::GamepadRemoved { which, .. } => {
                    controllers.remove(&which);
                    let removed = PADS.write().unwrap().remove(&pad_id(which));
                    if let Some(pad) = removed {
                        mml_log::info_type(InfoType::GamepadDisconnected { name: pad.name });
                    }
                }
                Event::GamepadButtonDown { which, button, .. } => {
                    if let Some(pad) = PADS.write().unwrap().get_mut(&pad_id(which)) {
                        pad.set_button(button, true);
                    }
                }
                Event::GamepadButtonUp { which, button, .. } => {
                    if let Some(pad) = PADS.write().unwrap().get_mut(&pad_id(which)) {
                        pad.set_button(button, false);
                    }
                }
                Event::GamepadAxisMotion {
                    which, axis, value, ..
                } => {
                    if let Some(pad) = PADS.write().unwrap().get_mut(&pad_id(which)) {
                        pad.set_axis(axis, value);
                    }
                }
                _ => {}
            }
        }
        // 每轮先排空事件，再短暂休眠，兼顾摇杆响应与空闲占用。
        thread::sleep(Duration::from_millis(8));
    }
}

/// SDL 的实例编号转成对外编号
fn pad_id(id: JoystickId) -> u64 {
    u64::from(u32::from(id))
}

/// 打开一只手柄；编号在 SDL3 里就是实例编号，初始枚举与新增事件都用它
fn open_controller(
    subsystem: &GamepadSubsystem,
    controllers: &mut BTreeMap<JoystickId, Gamepad>,
    id: JoystickId,
) {
    if !subsystem.is_gamepad(id) {
        return;
    }
    // 初始枚举与队列里的新增事件可能指向同一只手柄。
    if controllers.contains_key(&id) {
        return;
    }
    let controller = match subsystem.open(id) {
        Ok(controller) => controller,
        Err(error) => {
            mml_log::warn_type(InfoType::GamepadInitFailed {
                error: error.to_string(),
            });
            return;
        }
    };
    let pad = Pad::from_controller(&controller, subsystem.vendor_for_id(id));
    mml_log::info_type(InfoType::GamepadConnected {
        name: pad.name.clone(),
    });
    PADS.write().unwrap().insert(pad_id(id), pad);
    controllers.insert(id, controller);
}

/// 按钮在状态数组中的下标
pub(crate) fn button_index(button: Button) -> Option<usize> {
    BUTTONS.iter().position(|item| *item == button)
}

/// 轴在状态数组中的下标
pub(crate) fn axis_index(axis: Axis) -> Option<usize> {
    AXES.iter().position(|item| *item == axis)
}

/// 手柄的原始值，供转发线程按数组下标读取
pub(crate) struct PadValues {
    /// 与 BUTTONS 同序的按钮值
    pub(crate) buttons: [f32; BUTTON_COUNT],
    /// 与 AXES 同序的轴值
    pub(crate) axes: [f32; AXIS_COUNT],
}

/// 读取一个手柄的原始值
pub(crate) fn pad_values(id: u64) -> Option<PadValues> {
    PADS.read().unwrap().get(&id).map(|pad| PadValues {
        buttons: pad.buttons,
        axes: pad.axes,
    })
}

/// 取第一个已连接手柄的编号
pub(crate) fn first_pad_id() -> Option<u64> {
    PADS.read().unwrap().keys().next().copied()
}

/// 按名字找已连接手柄的编号
///
/// - `name`: 手柄名，不区分大小写
///
/// # 返回值
///
/// 找到时返回编号；同名取编号最小的那个，没连接返回 None
pub(crate) fn pad_id_by_name(name: &str) -> Option<u64> {
    PADS.read()
        .unwrap()
        .iter()
        .filter(|(_, pad)| pad.name.eq_ignore_ascii_case(name))
        .map(|(id, _)| *id)
        .min()
}

/// 列出当前已连接的手柄
///
/// # 返回值
///
/// 按编号升序返回；没有手柄时为空列表
pub fn pads() -> Vec<PadInfo> {
    PADS.read()
        .unwrap()
        .iter()
        .map(|(id, pad)| PadInfo {
            id: *id,
            name: pad.name.clone(),
            layout: pad.layout,
        })
        .collect()
}

/// 读取一个手柄的当前状态
///
/// - `id`: pads 返回的编号
///
/// # 返回值
///
/// 手柄已连接时返回快照，找不到返回 None
pub fn pad_state(id: u64) -> Option<PadState> {
    PADS.read().unwrap().get(&id).map(|pad| pad.snapshot(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 按钮 / 轴表与状态数组一一对应，且没有重复项
    #[test]
    fn button_and_axis_tables_match() {
        for (index, button) in BUTTONS.iter().enumerate() {
            assert!(!BUTTONS[..index].contains(button));
        }
        for (index, axis) in AXES.iter().enumerate() {
            assert!(!AXES[..index].contains(axis));
        }
        for (index, (button, mapped)) in SDL_BUTTONS.iter().enumerate() {
            assert!(!SDL_BUTTONS[..index].iter().any(|(item, _)| item == button));
            assert!(button_index(*mapped).is_some());
        }
        for (index, axis) in SDL_AXES.iter().enumerate() {
            assert!(!SDL_AXES[..index].contains(axis));
        }
        assert_eq!(BUTTONS.len(), BUTTON_COUNT);
        assert_eq!(AXES.len(), AXIS_COUNT);
    }

    /// 没有手柄时列表为空，查询不存在的编号返回 None
    #[test]
    fn empty_state() {
        assert!(pads().is_empty());
        assert!(pad_state(1).is_none());
    }

    /// 快照按顺序带上全部按钮 / 轴，并保留设置的值
    #[test]
    fn snapshot_keeps_values() {
        let mut pad = Pad::empty(String::from("test pad"), None);
        pad.set_button(SdlButton::South, true);
        pad.set_axis(SdlAxis::LeftX, -i16::MAX);

        let state = pad.snapshot(7);
        assert_eq!(state.id, 7);
        assert_eq!(state.name, "test pad");
        assert_eq!(state.buttons.len(), BUTTON_COUNT);
        assert_eq!(state.axes.len(), AXIS_COUNT);
        // 固定表里的按钮走 buttons，不进额外按键列表
        assert!(state.extras.is_empty());
        assert_eq!(
            state
                .buttons
                .iter()
                .find(|item| item.button == Button::South)
                .map(|item| item.value),
            Some(1.0)
        );
        assert_eq!(
            state
                .axes
                .iter()
                .find(|item| item.axis == Axis::LeftStickX)
                .map(|item| item.value),
            Some(-1.0)
        );
    }

    /// 固定表以外的按键按第一次出现的顺序往后追加，松开后仍留在列表里
    #[test]
    fn extras_append_in_first_seen_order() {
        let mut pad = Pad::empty(String::from("test pad"), None);
        // 初始松开事件不能让未用过的额外按钮提前出现在界面上。
        pad.set_button(SdlButton::LeftPaddle1, false);
        assert!(pad.extras.is_empty());
        pad.set_button(SdlButton::RightPaddle1, true);
        pad.set_button(SdlButton::LeftPaddle1, true);
        // 松开第一颗：值归零，但它仍在原来的位置
        pad.set_button(SdlButton::RightPaddle1, false);

        let state = pad.snapshot(1);
        let codes: Vec<u32> = state.extras.iter().map(|item| item.code).collect();
        assert_eq!(
            codes,
            vec![
                SdlButton::RightPaddle1 as u32,
                SdlButton::LeftPaddle1 as u32
            ]
        );
        assert_eq!(state.extras[0].value, 0.0);
        assert_eq!(state.extras[1].value, 1.0);
    }

    /// SDL 的屏幕坐标方向要转换成原有配置的向上为正，极值不得越界
    #[test]
    fn sticks_keep_existing_directions_and_ranges() {
        let mut pad = Pad::empty(String::from("test pad"), None);
        for (sdl, axis, sign) in [
            (SdlAxis::LeftX, Axis::LeftStickX, 1.0),
            (SdlAxis::LeftY, Axis::LeftStickY, -1.0),
            (SdlAxis::RightX, Axis::RightStickX, 1.0),
            (SdlAxis::RightY, Axis::RightStickY, -1.0),
        ] {
            for (raw, expected) in [
                (i16::MIN, -1.0),
                (0, 0.0),
                (i16::MAX, 1.0),
                (16384, 16384.0 / 32767.0),
            ] {
                pad.set_axis(sdl, raw);
                assert_eq!(pad.axes[axis_index(axis).unwrap()], expected * sign);
            }
        }
    }

    /// 肩键与模拟扳机不能互相覆盖，扳机释放必须同时清空按钮和轴
    #[test]
    fn triggers_update_both_axis_and_button() {
        let mut pad = Pad::empty(String::from("test pad"), None);
        for (sdl, axis, button, shoulder, shoulder_button) in [
            (
                SdlAxis::TriggerLeft,
                Axis::LeftZ,
                Button::LeftTrigger,
                SdlButton::LeftShoulder,
                Button::LeftTrigger2,
            ),
            (
                SdlAxis::TriggerRight,
                Axis::RightZ,
                Button::RightTrigger,
                SdlButton::RightShoulder,
                Button::RightTrigger2,
            ),
        ] {
            pad.set_button(shoulder, true);
            for (raw, expected) in [
                (i16::MAX, 1.0),
                (16384, 16384.0 / 32767.0),
                (0, 0.0),
                (i16::MIN, 0.0),
            ] {
                pad.set_axis(sdl, raw);
                assert_eq!(pad.axes[axis_index(axis).unwrap()], expected);
                assert_eq!(pad.buttons[button_index(button).unwrap()], expected);
                assert_eq!(pad.buttons[button_index(shoulder_button).unwrap()], 1.0);
            }
        }
    }

    /// 十字键要保留原来的轴绑定能力，松开一侧时仍反映另一侧的状态
    #[test]
    fn dpad_buttons_synthesize_axes() {
        let mut pad = Pad::empty(String::from("test pad"), None);
        for (positive, negative, axis) in [
            (SdlButton::DPadRight, SdlButton::DPadLeft, Axis::DPadX),
            (SdlButton::DPadUp, SdlButton::DPadDown, Axis::DPadY),
        ] {
            let index = axis_index(axis).unwrap();
            pad.set_button(positive, true);
            assert_eq!(pad.axes[index], 1.0);
            pad.set_button(negative, true);
            assert_eq!(pad.axes[index], 0.0);
            pad.set_button(positive, false);
            assert_eq!(pad.axes[index], -1.0);
            pad.set_button(negative, false);
            assert_eq!(pad.axes[index], 0.0);
        }
    }
}
