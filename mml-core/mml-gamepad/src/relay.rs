//! 把手柄状态映射成键鼠消息，转发给运行中的游戏实例
//!
//! 每帧按映射规则算出应该按下的动作，只把变化发给游戏；摇杆位移按速度累计成
//! 整数像素再发。鼠标模式与游戏内模式由游戏上报的鼠标抓取状态决定：
//! 抓取时用游戏内那套按钮绑定、左摇杆走 WASD、右摇杆转视角；未抓取时用
//! 鼠标模式那套按钮（没单独配过就是同一套），左摇杆移光标，且不再触发
//! 左摇杆上的按键，避免翻背包时走动。
//!
//! 目标实例优先选已抓取鼠标的那个；只有一个游戏连接时直接用它。

use std::{
    collections::{BTreeMap, BTreeSet},
    thread,
    time::{Duration, Instant},
};

use uuid::Uuid;

use mml_names::i18_items::info_type::InfoType;

use crate::map::{self, Action, ButtonMode, ButtonRuleCompiled, CompiledMap, combo_of, in_range};
use crate::reader::{BUTTON_COUNT, PadValues, first_pad_id, pad_id_by_name, pad_values};

/// 转发间隔，约 60 帧每秒
const TICK: Duration = Duration::from_millis(16);
/// 检查映射文件变更的间隔
const RELOAD_CHECK: Duration = Duration::from_secs(1);
/// 按钮值达到该值按按下处理
const BUTTON_DOWN: f32 = 0.5;
/// 单帧时间上限，单位秒；进程被挂起后避免位移突跳
const MAX_DELTA: f64 = 0.1;
/// 连发模式的触发间隔
const REPEAT_INTERVAL: Duration = Duration::from_millis(120);

/// 一帧要做的动作
#[derive(Default)]
struct Frame {
    /// 该保持按下的规则编号
    active: BTreeSet<usize>,
    /// 该点一下的规则编号，连发模式用
    pulses: Vec<usize>,
}

/// 转发状态
struct Relay {
    /// 当前目标实例
    target: Option<Uuid>,
    /// 当前手柄编号
    pad: Option<u64>,
    /// 上次看到的鼠标抓取状态
    grabbed: Option<bool>,
    /// 当前按住的规则编号
    active: BTreeSet<usize>,
    /// 每个动作被几条规则同时按住；最后一条松开时才真的发抬起
    counts: BTreeMap<Action, usize>,
    /// 上一帧按下的规则编号，用来找按下 / 松开的边沿
    pressed: BTreeSet<usize>,
    /// 切换模式里当前保持按下的规则
    toggled: BTreeSet<usize>,
    /// 连发模式里每条规则的下次触发时间
    repeat_at: BTreeMap<usize, Instant>,
    /// 切目标、设备或模式时仍按住的按钮，松开后才允许触发
    blocked: [bool; BUTTON_COUNT],
    /// 累计的水平位移，单位像素
    acc_x: f64,
    /// 累计的垂直位移，单位像素
    acc_y: f64,
    /// 上次处理的是哪一版映射，见 [`map::generation`]
    generation: u64,
}

/// 启动转发线程
pub(super) fn start() {
    let _ = thread::Builder::new()
        .name("Mml Gamepad Relay".to_string())
        .spawn(run);
}

/// 转发线程主体
fn run() {
    let mut relay = Relay::new();
    let mut last = Instant::now();
    let mut reload_at = Instant::now();

    loop {
        thread::sleep(TICK);
        let now = Instant::now();
        let delta = (now - last).as_secs_f64().min(MAX_DELTA);
        last = now;

        if now >= reload_at {
            map::reload_if_changed();
            reload_at = now + RELOAD_CHECK;
        }

        relay.tick(delta);
    }
}

impl Relay {
    /// 空状态
    fn new() -> Self {
        Self {
            target: None,
            pad: None,
            grabbed: None,
            active: BTreeSet::new(),
            counts: BTreeMap::new(),
            pressed: BTreeSet::new(),
            toggled: BTreeSet::new(),
            repeat_at: BTreeMap::new(),
            blocked: [false; BUTTON_COUNT],
            acc_x: 0.0,
            acc_y: 0.0,
            generation: map::generation(),
        }
    }

    /// 挡掉切换瞬间还按着的那几颗按钮，松开后自动解除
    ///
    /// - `values`: 这一帧的手柄原始值
    ///
    /// # 返回值
    ///
    /// 挡掉之后的按钮值；轴原样带过去
    fn mask_blocked(&mut self, values: &PadValues) -> PadValues {
        let mut filtered = PadValues {
            buttons: values.buttons,
            axes: values.axes,
        };
        for (index, blocked) in self.blocked.iter_mut().enumerate() {
            *blocked &= values.buttons[index] >= BUTTON_DOWN;
            if *blocked {
                filtered.buttons[index] = 0.0;
            }
        }
        filtered
    }

    /// 换了一份映射就先松开所有动作
    ///
    /// 规则编号按列表下标排，配置一改（包括拨「鼠标模式单独绑定」）整套编号都会重排：
    /// 还按旧编号去新表里查动作，会解错键，或者根本解不掉。
    fn sync_generation(&mut self) {
        let generation = map::generation();
        if self.generation == generation {
            return;
        }
        self.release_all();
        self.generation = generation;
    }

    /// 鼠标抓取状态变了：松开旧模式按住的动作，挡住此刻还按着的按钮
    ///
    /// 挡住的那几颗要等松开才生效，免得在菜单里按住的方向键 / 确认键过一帧
    /// 就当成另一套模式的动作发出去。
    ///
    /// - `grabbed`: 新的抓取状态
    /// - `values`: 这一帧的手柄原始值
    fn on_mode_change(&mut self, grabbed: bool, values: &PadValues) {
        self.release_all();
        self.grabbed = Some(grabbed);
        self.blocked = values.buttons.map(|value| value >= BUTTON_DOWN);
    }

    /// 走一帧
    ///
    /// - `delta`: 距上一帧的时间，单位秒
    fn tick(&mut self, delta: f64) {
        let target = target_instance();
        let map = map::current();
        // 选了手柄就按名字找，没选或那台没连上时回落到第一个
        let pad = target.and_then(|_| {
            map.device
                .as_deref()
                .and_then(pad_id_by_name)
                .or_else(first_pad_id)
        });
        let values = pad.and_then(pad_values);
        self.forward(target, pad, values.as_ref(), &map, delta);
    }

    /// 使用同一条转发链路处理设备快照，便于脱离物理驱动验证输入
    fn forward(
        &mut self,
        target: Option<Uuid>,
        pad: Option<u64>,
        values: Option<&PadValues>,
        map: &CompiledMap,
        delta: f64,
    ) {        // 游戏内手柄关着时什么都不发，并松开可能还按住的键
        if !map.enabled {
            self.release_all();
            self.pad = None;
            return;
        }

        // 换表检查排在目标切换之前：松开旧动作时发的还是老实例
        self.sync_generation();

        if target != self.target {
            self.release_all();
            self.target = target;
            if let Some(uuid) = target {
                mml_log::info_type(InfoType::GamepadForwardStart {
                    uuid: uuid.to_string(),
                });
            }
        }
        let Some(uuid) = self.target else {
            self.pad = None;
            return;
        };

        let Some(pad) = pad else {
            self.release_all();
            self.pad = None;
            return;
        };
        if self.pad != Some(pad) {
            self.release_all();
            self.pad = Some(pad);
        }
        let Some(values) = values else {
            self.release_all();
            self.pad = None;
            return;
        };

        let grabbed = mml_ipc::get_mouse_state(uuid).unwrap_or(false);
        if self.grabbed != Some(grabbed) {
            self.on_mode_change(grabbed, values);
        }

        let filtered = self.mask_blocked(values);
        let buttons = map.buttons_for(grabbed);
        let frame = self.step(map, buttons, Instant::now(), &desired_rules(map, &filtered, grabbed));
        let released: Vec<usize> = self.active.difference(&frame.active).copied().collect();
        for id in released {
            self.release_rule(uuid, map, id);
        }
        let pressed: Vec<usize> = frame.active.difference(&self.active).copied().collect();
        for id in pressed {
            self.press_rule(uuid, map, id);
        }
        self.active = frame.active;
        // 连发：按间隔点一下，按下与抬起在同一帧里成对发出
        for id in frame.pulses {
            self.press_rule(uuid, map, id);
            self.release_rule(uuid, map, id);
        }

        let rule = if grabbed {
            map.mouse.turn
        } else {
            map.mouse.cursor
        };
        let mut x = values.axes[rule.axes.x];
        let mut y = values.axes[rule.axes.y];
        if x.abs() < map.mouse.deadzone {
            x = 0.0;
        }
        if y.abs() < map.mouse.deadzone {
            y = 0.0;
        }
        let delta = delta.clamp(0.0, MAX_DELTA);
        self.acc_x += f64::from(x) * f64::from(rule.speed) * delta;
        // 读取层的 Y 轴向上为正，鼠标位移向下为正，这里取反
        self.acc_y -= f64::from(y) * f64::from(rule.speed) * delta;
        let dx = self.acc_x.trunc();
        let dy = self.acc_y.trunc();
        if dx != 0.0 || dy != 0.0 {
            mml_ipc::send_mouse_move(uuid, dx, dy);
            self.acc_x -= dx;
            self.acc_y -= dy;
        }
    }

    /**
     * 根据这一帧按下的规则算出实际生效的规则
     *
     * 普通规则按下即生效；切换规则在按下边沿翻转保持状态；连发规则不进常驻集合，
     * 而是按间隔给出"点一下"。
     *
     * - `map`: 编译后的映射
     * - `buttons`: 这一帧生效的那套按钮规则
     * - `now`: 这一帧的时间，连发按它算间隔
     * - `pressed`: 这一帧原始命中的规则编号
     */
    fn step(
        &mut self,
        map: &CompiledMap,
        buttons: &[ButtonRuleCompiled],
        now: Instant,
        pressed: &BTreeSet<usize>,
    ) -> Frame {
        let mut frame = Frame::default();
        for rule in buttons {
            let down = pressed.contains(&rule.id);
            match rule.mode {
                ButtonMode::Normal => {
                    if down {
                        frame.active.insert(rule.id);
                    }
                }
                ButtonMode::Toggle => {
                    // 只在按下的那一帧翻转，按住不放不会来回跳
                    if down && !self.pressed.contains(&rule.id) {
                        if !self.toggled.remove(&rule.id) {
                            self.toggled.insert(rule.id);
                        }
                    }
                    if self.toggled.contains(&rule.id) {
                        frame.active.insert(rule.id);
                    }
                }
                ButtonMode::Repeat => {
                    if down {
                        let due = self.repeat_at.entry(rule.id).or_insert(now);
                        if now >= *due {
                            frame.pulses.push(rule.id);
                            self.repeat_at.insert(rule.id, now + REPEAT_INTERVAL);
                        }
                    } else {
                        self.repeat_at.remove(&rule.id);
                    }
                }
            }
        }
        // 轴规则没有触发方式，命中即生效
        for rule in &map.axes {
            if pressed.contains(&rule.id) {
                frame.active.insert(rule.id);
            }
        }
        self.pressed = pressed.clone();
        frame
    }


    /// 按下一条规则：按序列顺序逐条按下
    ///
    /// - `uuid`: 目标实例
    /// - `map`: 编译后的映射
    /// - `id`: 规则编号
    fn press_rule(&mut self, uuid: Uuid, map: &CompiledMap, id: usize) {
        let Some(combo) = combo_of(map, id) else {
            return;
        };
        for action in combo.press() {
            self.press(uuid, action);
        }
    }

    /// 松开一条规则：按按下顺序的反序逐条松开
    ///
    /// - `uuid`: 目标实例
    /// - `map`: 编译后的映射
    /// - `id`: 规则编号
    fn release_rule(&mut self, uuid: Uuid, map: &CompiledMap, id: usize) {
        let Some(combo) = combo_of(map, id) else {
            return;
        };
        for action in combo.release() {
            self.release(uuid, action);
        }
    }

    /// 按下某个动作，同一个动作被多条规则同时按住时只发一次
    fn press(&mut self, uuid: Uuid, action: Action) {
        let count = self.counts.entry(action).or_insert(0);
        if *count == 0 {
            send_action(uuid, action, true);
        }
        *count += 1;
    }

    /// 松开某个动作，计数归零时才真的发抬起
    fn release(&mut self, uuid: Uuid, action: Action) {
        let Some(count) = self.counts.get_mut(&action) else {
            return;
        };
        if *count > 1 {
            *count -= 1;
            return;
        }
        self.counts.remove(&action);
        send_action(uuid, action, false);
    }

    /// 松开全部已按下的动作，并清掉位移累计
    fn release_all(&mut self) {
        if let Some(uuid) = self.target {
            for action in self.counts.keys() {
                send_action(uuid, *action, false);
            }
        }
        self.active.clear();
        self.counts.clear();
        self.pressed.clear();
        self.toggled.clear();
        self.repeat_at.clear();
        self.grabbed = None;
        self.blocked.fill(false);
        self.acc_x = 0.0;
        self.acc_y = 0.0;
    }
}

/// 选一个转发目标
///
/// 优先已抓取鼠标的实例；多开且都没有抓取时取编号最小的
fn target_instance() -> Option<Uuid> {
    let uuids = mml_ipc::get_game_uuids();
    match uuids.len() {
        0 => None,
        1 => uuids.first().copied(),
        _ => uuids
            .iter()
            .copied()
            .find(|uuid| mml_ipc::get_mouse_state(*uuid) == Some(true))
            .or_else(|| uuids.first().copied()),
    }
}

/// 按映射算出这一帧命中的规则编号
fn desired_rules(map: &CompiledMap, values: &PadValues, grabbed: bool) -> BTreeSet<usize> {
    let mut rules = BTreeSet::new();

    let buttons = map.buttons_for(grabbed);
    // 组合键优先：同一按钮上带修饰键的规则命中时，不触发它不带修饰的绑定
    let mut combo = [false; BUTTON_COUNT];
    for rule in buttons {
        if values.buttons[rule.index] < BUTTON_DOWN {
            continue;
        }
        if let Some(modifier) = rule.modifier
            && values.buttons[modifier] >= BUTTON_DOWN
        {
            combo[rule.index] = true;
        }
    }

    for rule in buttons {
        if values.buttons[rule.index] < BUTTON_DOWN {
            continue;
        }
        match rule.modifier {
            Some(modifier) => {
                if values.buttons[modifier] >= BUTTON_DOWN {
                    rules.insert(rule.id);
                }
            }
            None => {
                if !combo[rule.index] {
                    rules.insert(rule.id);
                }
            }
        }
    }

    for rule in &map.axes {
        // 光标模式不触发光标摇杆上的按键，避免翻背包时走动
        if !grabbed && rule.stick == Some(map.mouse.cursor.stick) {
            continue;
        }
        if in_range(values.axes[rule.index], rule.from, rule.to) {
            rules.insert(rule.id);
        }
    }

    rules
}

/// 测试用：把命中的规则展开成动作集合，忽略顺序与重复计数
#[cfg(test)]
fn desired_actions(
    map: &CompiledMap,
    values: &PadValues,
    grabbed: bool,
) -> std::collections::HashSet<Action> {
    desired_rules(map, values, grabbed)
        .into_iter()
        .filter_map(|id| combo_of(map, id))
        .flat_map(|combo| combo.press())
        .collect()
}

/// 发一个动作的按下或抬起
fn send_action(uuid: Uuid, action: Action, down: bool) {
    match action {
        Action::Key(key) => {
            mml_ipc::send_key(uuid, key, down);
        }
        Action::Mouse(button) => {
            mml_ipc::send_mouse_button(uuid, button, down);
        }
        // 滚轮没有抬起，按下时发一格
        Action::Scroll(amount) => {
            if down {
                mml_ipc::send_mouse_scroll(uuid, amount);
            }
        }
    }
}

#[cfg(test)]
mod bridge_tests {
    //! 真实 TCP 转发验证；直接提供设备快照，不启动驱动或发送系统输入。

    use super::*;
    use crate::map::{Axis, Button, GamepadConfig};
    use crate::reader::{AXIS_COUNT, axis_index, button_index};
    use std::{
        io::{Read, Write},
        net::TcpStream,
    };

    #[derive(Debug, PartialEq)]
    enum Message {
        Key(i32, bool),
        Mouse(i32, bool),
        Scroll(i32),
        Move(f64, f64),
    }

    fn integer(stream: &mut TcpStream) -> i32 {
        let mut bytes = [0; 4];
        stream.read_exact(&mut bytes).unwrap();
        i32::from_be_bytes(bytes)
    }

    fn report(stream: &mut TcpStream, kind: i32, uuid: Uuid, grabbed: Option<bool>) {
        let id = uuid.to_string();
        stream.write_all(&kind.to_be_bytes()).unwrap();
        stream.write_all(&(id.len() as i32).to_be_bytes()).unwrap();
        stream.write_all(id.as_bytes()).unwrap();
        if let Some(value) = grabbed {
            stream.write_all(&[u8::from(value)]).unwrap();
        }
    }

    fn wait_state(uuid: Uuid, grabbed: bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while mml_ipc::get_mouse_state(uuid) != Some(grabbed) {
            assert!(Instant::now() < deadline, "game state report timed out");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn connect(port: u16, uuid: Uuid, grabbed: bool) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        // 挑战应答：读挑战串，用密钥算 HMAC-SHA256 发回，等「验证结果」
        assert_eq!(integer(&mut stream), 14);
        let length = usize::try_from(integer(&mut stream)).unwrap();
        assert!(length < 1024);
        let mut nonce = vec![0; length];
        stream.read_exact(&mut nonce).unwrap();
        let proof = mml_base::hash_helper::gen_hmac_sha256(
            mml_ipc::get_auth_key().unwrap(),
            &String::from_utf8(nonce).unwrap(),
        );
        stream.write_all(&15i32.to_be_bytes()).unwrap();
        stream
            .write_all(&(proof.len() as i32).to_be_bytes())
            .unwrap();
        stream.write_all(proof.as_bytes()).unwrap();
        assert_eq!(integer(&mut stream), 16);
        report(&mut stream, 9, uuid, None);
        report(&mut stream, 1, uuid, Some(grabbed));
        wait_state(uuid, grabbed);
        stream
    }

    fn receive(stream: &mut TcpStream) -> Message {
        match integer(stream) {
            5 => {
                let mut bytes = [0; 16];
                stream.read_exact(&mut bytes).unwrap();
                Message::Move(
                    f64::from_be_bytes(bytes[..8].try_into().unwrap()),
                    f64::from_be_bytes(bytes[8..].try_into().unwrap()),
                )
            }
            kind @ (6 | 7) => {
                let code = integer(stream);
                let mut down = [0];
                stream.read_exact(&mut down).unwrap();
                if kind == 7 {
                    Message::Key(code, down[0] != 0)
                } else {
                    Message::Mouse(code, down[0] != 0)
                }
            }
            8 => Message::Scroll(integer(stream)),
            kind => panic!("unexpected message type {kind}"),
        }
    }

    fn quiet(stream: &mut TcpStream) {
        stream
            .set_read_timeout(Some(Duration::from_millis(60)))
            .unwrap();
        let mut byte = [0];
        let error = stream.read(&mut byte).unwrap_err();
        assert!(matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ));
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
    }

    /// 建一条普通按钮绑定
    fn rule(button: Button, action: &str) -> crate::map::ButtonRule {
        crate::map::ButtonRule {
            button,
            modifier: None,
            action: action.to_string(),
            mode: crate::map::ButtonMode::Normal,
        }
    }

    fn frame(relay: &mut Relay, values: &PadValues, map: &CompiledMap) {
        relay.forward(target_instance(), Some(1), Some(values), map, 0.016);
    }

    #[test]
    fn tcp_relay_releases_on_mode_device_target_changes_and_reconnect() {
        let log = mml_testutil::temp_path(format!("gamepad-bridge-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&log).unwrap();
        mml_log::start(log).unwrap();
        let port = mml_ipc::init(None).unwrap().unwrap();
        let uuid = Uuid::from_u128(1);
        let other_uuid = Uuid::from_u128(2);
        let mut stream = connect(port, uuid, true);
        let mut other = connect(port, other_uuid, false);
        assert!(mml_ipc::is_game_connected(uuid));
        assert_eq!(target_instance(), Some(uuid));
        // 转发默认是关的，这里显式打开；按钮也显式给三条，免得跟着默认映射漂
        let mut config = GamepadConfig::default();
        config.enabled = true;
        config.separate_cursor = false;
        config.buttons = vec![
            rule(Button::South, "Space"),
            rule(Button::LeftTrigger, "MouseLeft"),
            rule(Button::DPadUp, "ScrollUp"),
        ];
        // 速度也钉住：默认值一改，位移断言就差出十几像素
        config.mouse.cursor_speed = 700.0;
        config.mouse.turn_speed = 900.0;
        let map = config.compile().unwrap();
        let mut relay = Relay::new();
        let mut values = PadValues {
            buttons: [0.0; BUTTON_COUNT],
            axes: [0.0; AXIS_COUNT],
        };
        frame(&mut relay, &values, &map);
        values.axes[axis_index(Axis::LeftStickY).unwrap()] = 1.0;
        values.axes[axis_index(Axis::RightStickX).unwrap()] = 1.0;
        for button in [Button::South, Button::LeftTrigger, Button::DPadUp] {
            values.buttons[button_index(button).unwrap()] = 1.0;
        }
        frame(&mut relay, &values, &map);
        let messages: Vec<_> = (0..5).map(|_| receive(&mut stream)).collect();
        for expected in [
            Message::Key(87, true),
            Message::Key(32, true),
            Message::Mouse(0, true),
            Message::Scroll(1),
            Message::Move(14.0, 0.0),
        ] {
            assert!(messages.contains(&expected), "{messages:?}");
        }
        frame(&mut relay, &values, &map);
        assert_eq!(receive(&mut stream), Message::Move(14.0, 0.0));
        quiet(&mut stream);
        quiet(&mut other);

        report(&mut stream, 1, uuid, Some(false));
        wait_state(uuid, false);
        values.axes.fill(0.0);
        frame(&mut relay, &values, &map);
        let released: Vec<_> = (0..3).map(|_| receive(&mut stream)).collect();
        for expected in [
            Message::Key(87, false),
            Message::Key(32, false),
            Message::Mouse(0, false),
        ] {
            assert!(released.contains(&expected), "{released:?}");
        }
        frame(&mut relay, &values, &map);
        quiet(&mut stream);
        values.buttons.fill(0.0);
        frame(&mut relay, &values, &map);
        values.buttons[button_index(Button::LeftTrigger).unwrap()] = 1.0;
        frame(&mut relay, &values, &map);
        assert_eq!(receive(&mut stream), Message::Mouse(0, true));

        relay.forward(Some(uuid), None, None, &map, 0.016);
        assert_eq!(receive(&mut stream), Message::Mouse(0, false));
        frame(&mut relay, &values, &map);
        quiet(&mut stream);
        values.buttons.fill(0.0);
        frame(&mut relay, &values, &map);
        values.buttons[button_index(Button::LeftTrigger).unwrap()] = 1.0;
        frame(&mut relay, &values, &map);
        assert_eq!(receive(&mut stream), Message::Mouse(0, true));

        drop(stream);
        let deadline = Instant::now() + Duration::from_secs(3);
        while mml_ipc::is_game_connected(uuid) {
            assert!(
                Instant::now() < deadline,
                "closed game channel still appears connected"
            );
            thread::sleep(Duration::from_millis(5));
        }
        assert!(!mml_ipc::send_mouse_button(uuid, 0, false));
        relay.forward(None, None, None, &map, 0.016);
        assert!(relay.active.is_empty());
        let mut stream = connect(port, uuid, true);
        values.axes[axis_index(Axis::LeftStickY).unwrap()] = 1.0;
        frame(&mut relay, &values, &map);
        assert_eq!(receive(&mut stream), Message::Key(87, true));
        quiet(&mut stream);
        values.axes.fill(0.0);
        values.buttons.fill(0.0);
        frame(&mut relay, &values, &map);
        assert_eq!(receive(&mut stream), Message::Key(87, false));
        values.buttons[button_index(Button::LeftTrigger).unwrap()] = 1.0;
        frame(&mut relay, &values, &map);
        assert_eq!(receive(&mut stream), Message::Mouse(0, true));
        quiet(&mut other);

        report(&mut other, 1, other_uuid, Some(true));
        wait_state(other_uuid, true);
        report(&mut stream, 1, uuid, Some(false));
        wait_state(uuid, false);
        assert_eq!(target_instance(), Some(other_uuid));
        frame(&mut relay, &values, &map);
        assert_eq!(receive(&mut stream), Message::Mouse(0, false));
        quiet(&mut other);
        values.buttons.fill(0.0);
        frame(&mut relay, &values, &map);
        values.buttons[button_index(Button::South).unwrap()] = 1.0;
        frame(&mut relay, &values, &map);
        assert_eq!(receive(&mut other), Message::Key(32, true));
        relay.release_all();
        assert_eq!(receive(&mut other), Message::Key(32, false));
        quiet(&mut stream);
        quiet(&mut other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{Axis, Button};
    use crate::reader::{AXIS_COUNT, BUTTON_COUNT, axis_index, button_index};

    /// 空的手柄值
    fn empty_values() -> PadValues {
        PadValues {
            buttons: [0.0; BUTTON_COUNT],
            axes: [0.0; AXIS_COUNT],
        }
    }

    /// 按钮按下映射成对应按键
    #[test]
    fn button_press_maps_to_key() {
        let map = map::GamepadConfig::default().compile().unwrap();
        let mut values = empty_values();
        // 默认映射里 X / north 是空格
        values.buttons[button_index(Button::North).unwrap()] = 1.0;

        assert!(desired_actions(&map, &values, true).contains(&Action::Key(32)));
    }

    /// 光标模式下左摇杆不触发 WASD，转动模式下触发
    #[test]
    fn cursor_mode_skips_stick_keys() {
        let map = map::GamepadConfig::default().compile().unwrap();
        let mut values = empty_values();
        values.axes[axis_index(Axis::LeftStickY).unwrap()] = 1.0;

        // 向上推是 W，光标模式下不触发
        assert!(desired_actions(&map, &values, true).contains(&Action::Key(87)));
        assert!(!desired_actions(&map, &values, true).contains(&Action::Key(83)));
        assert!(!desired_actions(&map, &values, false).contains(&Action::Key(87)));
    }

    /// 左摇杆向下推是 S
    #[test]
    fn stick_down_maps_to_back() {
        let map = map::GamepadConfig::default().compile().unwrap();
        let mut values = empty_values();
        values.axes[axis_index(Axis::LeftStickY).unwrap()] = -1.0;

        let actions = desired_actions(&map, &values, true);
        assert!(actions.contains(&Action::Key(83)));
        assert!(!actions.contains(&Action::Key(87)));
    }

    /// 按住修饰键时组合键生效，同按钮的普通绑定被压住
    #[test]
    fn modifier_combo_overrides_plain_binding() {
        let mut config = map::GamepadConfig::default();
        // 默认已有 South → MouseLeft，再加一条 RightTrigger + South → F
        // 修饰键用 RT 而不是 LT：LT 自己也绑着鼠标左键，会把断言搅浑
        config.buttons.push(map::ButtonRule {
            button: Button::South,
            modifier: Some(Button::RightTrigger),
            action: String::from("F"),
            mode: map::ButtonMode::Normal,
        });
        let map = config.compile().unwrap();

        let mut values = empty_values();
        values.buttons[button_index(Button::South).unwrap()] = 1.0;

        // 只按 A：左键
        let plain = desired_actions(&map, &values, true);
        assert!(plain.contains(&Action::Mouse(0)));
        assert!(!plain.contains(&Action::Key(70)));

        // 按住 RT 再按 A：F 生效，左键被压住
        values.buttons[button_index(Button::RightTrigger).unwrap()] = 1.0;
        let combo = desired_actions(&map, &values, true);
        assert!(combo.contains(&Action::Key(70)));
        assert!(!combo.contains(&Action::Mouse(0)));
    }

    /// 左肩键映射成滚轮向上
    #[test]
    fn shoulder_maps_to_scroll() {
        let map = map::GamepadConfig::default().compile().unwrap();
        let mut values = empty_values();
        values.buttons[button_index(Button::LeftTrigger2).unwrap()] = 1.0;

        assert!(desired_actions(&map, &values, true).contains(&Action::Scroll(1)));
    }

    /// 组合规则命中后按书写顺序给出步骤，松开时反序
    #[test]
    fn combo_rule_keeps_order() {
        let mut config = map::GamepadConfig::default();
        // 只留这一条规则，免得默认绑定（LT 就是 MouseLeft）混进来
        config.buttons.clear();
        config.axes.clear();
        config.buttons.push(map::ButtonRule {
            button: Button::DPadLeft,
            modifier: Some(Button::LeftTrigger),
            action: String::from("LeftAlt+E"),
            mode: map::ButtonMode::Normal,
        });
        let map = config.compile().unwrap();

        let mut values = empty_values();
        values.buttons[button_index(Button::LeftTrigger).unwrap()] = 1.0;
        values.buttons[button_index(Button::DPadLeft).unwrap()] = 1.0;

        let rules = desired_rules(&map, &values, true);
        assert_eq!(rules.len(), 1);
        let combo = combo_of(&map, *rules.iter().next().unwrap()).unwrap();
        assert_eq!(
            combo.press().collect::<Vec<_>>(),
            vec![Action::Key(342), Action::Key(69)]
        );
        assert_eq!(
            combo.release().collect::<Vec<_>>(),
            vec![Action::Key(69), Action::Key(342)]
        );
    }

    /// 切换模式：按一次保持按下，再按一次松开
    #[test]
    fn toggle_mode_holds_until_next_press() {
        let mut config = map::GamepadConfig::default();
        config.buttons.clear();
        config.axes.clear();
        config.buttons.push(map::ButtonRule {
            button: Button::South,
            modifier: None,
            action: String::from("Space"),
            mode: ButtonMode::Toggle,
        });
        let map = config.compile().unwrap();
        let id = map.buttons[0].id;
        let mut relay = Relay::new();
        let mut down = BTreeSet::new();
        down.insert(id);

        // 第一帧按下：进入保持
        let frame = relay.step(&map, &map.buttons, Instant::now(), &down);
        assert!(frame.active.contains(&id));
        // 松开后仍然保持
        let frame = relay.step(&map, &map.buttons, Instant::now(), &BTreeSet::new());
        assert!(frame.active.contains(&id));
        // 再按一次才松开
        let frame = relay.step(&map, &map.buttons, Instant::now(), &down);
        assert!(!frame.active.contains(&id));
    }

    /// 循环按下：按住期间按间隔给出一次点击
    #[test]
    fn repeat_mode_pulses_on_interval() {
        let mut config = map::GamepadConfig::default();
        config.buttons.clear();
        config.axes.clear();
        config.buttons.push(map::ButtonRule {
            button: Button::South,
            modifier: None,
            action: String::from("Space"),
            mode: ButtonMode::Repeat,
        });
        let map = config.compile().unwrap();
        let id = map.buttons[0].id;
        let mut relay = Relay::new();
        let mut down = BTreeSet::new();
        down.insert(id);

        let start = Instant::now();
        assert_eq!(
            relay.step(&map, &map.buttons, start, &down).pulses,
            vec![id]
        );
        // 间隔没到不重复触发
        assert!(
            relay
                .step(&map, &map.buttons, start + Duration::from_millis(10), &down)
                .pulses
                .is_empty()
        );
        // 到了就再来一次
        assert_eq!(
            relay
                .step(&map, &map.buttons, start + REPEAT_INTERVAL, &down)
                .pulses,
            vec![id]
        );
    }

    /// 鼠标模式与游戏内模式各用一套按钮绑定
    #[test]
    fn cursor_mode_uses_its_own_buttons() {
        let mut config = map::GamepadConfig::default();
        config.buttons.clear();
        config.axes.clear();
        config.buttons.push(map::ButtonRule {
            button: Button::South,
            modifier: None,
            action: String::from("Space"),
            mode: map::ButtonMode::Normal,
        });
        config.cursor_buttons = Some(vec![map::ButtonRule {
            button: Button::South,
            modifier: None,
            action: String::from("MouseLeft"),
            mode: map::ButtonMode::Normal,
        }]);
        let map = config.compile().unwrap();

        let mut values = empty_values();
        values.buttons[button_index(Button::South).unwrap()] = 1.0;

        assert_eq!(
            desired_actions(&map, &values, true),
            [Action::Key(32)].into()
        );
        assert_eq!(
            desired_actions(&map, &values, false),
            [Action::Mouse(0)].into()
        );
    }

    /// 换模式：先松开旧模式按住的动作，切换时还按着的按钮要等松开才生效
    #[test]
    fn mode_switch_releases_and_blocks_held_buttons() {
        let mut relay = Relay::new();
        relay.target = Some(Uuid::from_u128(9));
        relay.grabbed = Some(true);
        relay.counts.insert(Action::Key(32), 1);
        relay.active.insert(0);

        let south = button_index(Button::South).unwrap();
        let mut values = empty_values();
        values.buttons[south] = 1.0;

        relay.on_mode_change(false, &values);
        assert_eq!(relay.grabbed, Some(false));
        assert!(relay.counts.is_empty(), "切换模式要松开旧模式的动作");
        assert!(relay.active.is_empty());

        // 切换瞬间还按着：新模式下这颗按钮先不发
        assert_eq!(relay.mask_blocked(&values).buttons[south], 0.0);
        // 松开一次解除，再按才生效
        values.buttons[south] = 0.0;
        let _ = relay.mask_blocked(&values);
        values.buttons[south] = 1.0;
        assert_eq!(relay.mask_blocked(&values).buttons[south], 1.0);
    }

    /// 映射换了版本（改过配置）也要先松开：规则编号会整体重排，按旧编号解键会解错
    #[test]
    fn map_reload_releases_held_actions() {
        let mut relay = Relay::new();
        relay.generation = map::generation();
        relay.target = Some(Uuid::from_u128(9));
        relay.counts.insert(Action::Key(32), 1);
        relay.active.insert(0);

        relay.sync_generation();
        assert!(!relay.counts.is_empty(), "版本没变时不该动");

        map::bump_generation();
        relay.sync_generation();
        assert!(relay.counts.is_empty());
        assert!(relay.active.is_empty());
    }

    /// 关掉分离时两种模式共用游戏内那套
    #[test]
    fn shared_buttons_when_separation_off() {
        let mut config = map::GamepadConfig::default();
        config.separate_cursor = false;
        config.buttons.clear();
        config.axes.clear();
        config.buttons.push(map::ButtonRule {
            button: Button::South,
            modifier: None,
            action: String::from("Space"),
            mode: map::ButtonMode::Normal,
        });
        config.cursor_buttons = Some(vec![map::ButtonRule {
            button: Button::South,
            modifier: None,
            action: String::from("MouseLeft"),
            mode: map::ButtonMode::Normal,
        }]);
        let map = config.compile().unwrap();

        let mut values = empty_values();
        values.buttons[button_index(Button::South).unwrap()] = 1.0;

        assert_eq!(
            desired_actions(&map, &values, true),
            [Action::Key(32)].into()
        );
        assert_eq!(
            desired_actions(&map, &values, false),
            [Action::Key(32)].into()
        );
    }
}
