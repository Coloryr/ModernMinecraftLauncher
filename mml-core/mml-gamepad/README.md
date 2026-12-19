# 手柄输入与测试

M²L 通过 SDL3 读取手柄，再按映射配置向游戏发送 M²L IPC 输入。不会向系统注入键盘或鼠标事件，只在游戏内生效。

## 使用

入口在「设置 → 手柄」；主窗口标题栏检测到手柄时也会显示快捷入口。

- 支持多套配置、按钮与轴绑定、修饰组合键、连发、轴区间和摇杆参数，配置保存在运行目录的 gamepad/。
- 实时测试面板显示两个摇杆和已按按钮，只读取当前采样快照，不另开驱动，也不发送游戏输入。
- 转发默认使用配置里选中的设备；未选择或设备未连接时使用第一个已连接手柄。
- 切换目标、设备或鼠标抓取模式时会先释放旧按键。切换期间一直按住的按钮需要松开再按；方向轴可立即恢复移动。
- 鼠标模式与游戏内模式可分别使用一套按钮绑定。SeparateCursor 默认开启，鼠标模式使用 CursorButtons；没有该项时两种模式共用 Buttons，旧配置行为不变。关闭后两模式共用 Buttons，轴绑定和摇杆设置始终共用。

手柄由 SDL3 静态构建，需要 CMake 和 C/C++ 编译器，运行时不依赖额外 SDL3 DLL。读取线程不创建窗口。

## 测试

```bash
cargo test -p mml-gamepad --lib
cargo run -p mml-gamepad --example probe -- 10
cargo run -p mml-gamepad --example gamepad_demo
```

单测覆盖配置解析、组合键、方向轴、滚轮和采样快照。tcp_relay 测试使用本机 TCP 和可控设备快照，验证按键、重复抑制、模式切换、设备断开、游戏重连、目标切换与实例隔离。它不依赖物理手柄，也不模拟系统输入。

自动测试不能代替真实手柄验收。接上手柄后仍需手动确认热插拔、摇杆方向、死区、按钮、菜单切换和游戏内手感。

macOS 的 GameController 需要 run loop 才返回已连接手柄，probe 和 demo 会在枚举与采集期间驱动 run loop。

## English

Open Settings → Gamepad, or use the title-bar shortcut shown when a controller is connected. Profiles and mappings live under the launcher run directory's gamepad/. The live test panel reads existing snapshots and does not open a second driver or change the forwarding device.

Target, device and capture-mode changes release held actions. Directional axes can resume immediately. SeparateCursor is on by default; CursorButtons holds mouse-mode buttons and falls back to Buttons when absent. Axis bindings and stick settings remain shared.

Tests run against the real local relay over TCP. Hardware hotplug, dead zones and menu transitions still require a physical controller.
