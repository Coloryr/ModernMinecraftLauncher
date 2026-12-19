# mml-ipc：M²L 的 IPC 契约包

mml-ipc 给 mml-vue、自定义主页面和主题包提供同一套命令名、参数与返回类型、事件和自定义界面接口。命令与 DTO 从 Rust 源码生成，前端缺字段时应修改 Rust 并重新生成，不要手改生成物。

## 目录

| 路径 | 来源 | 内容 |
| --- | --- | --- |
| src/bindings.ts | 生成 | createCommands(invoke) 命令包装和全部 DTO 类型 |
| src/listens.ts | 生成 | 事件名、EventPayloads、createEvents(on) |
| src/types/ | 生成 | 按来源 .rs 拆分的 DTO |
| src/invoke.ts | 手写 | 传输层 Invoke 类型 |
| src/home.ts | 手写 | 自定义主页面 window.mml 契约 MmlApi、getCommands()，以及白名单事件 |
| src/customUi.ts | 手写 | 窗口页面与主页面回调注册表、CustomCssContext |
| src/index.ts | 手写 | 包入口和再导出 |

生成器在 [ipc-gen](../ipc-gen/)，前端用法见 [mml-vue](../mml-vue/README.md)，自定义界面说明见 [custom](../custom/README.md)。

## 重新生成

```bash
cd mml-gui && cargo check --manifest-path src-tauri/Cargo.toml
```

生成器会改写 bindings.ts、listens.ts 和 types/。提交前只保留本次契约变化。

## 使用

### Tauri 页面

```ts
import { invoke } from "@tauri-apps/api/core";
import { createCommands } from "mml-ipc";

const commands = createCommands(invoke);
await commands.main.getInstances();
```

### 自定义主页面与主题包

window.mml 由启动器注入，window.mml 的类型也由 mml-ipc 声明。自定义界面可以直接取宿主命令表：

```ts
import { getCommands, LaunchState, createEvents, type MmlApi, type StateEvent } from "mml-ipc";

const commands = getCommands();
await commands?.windows.getGuiConfig();

const mml: MmlApi | undefined = window.mml;
const off = mml?.on(LaunchState, (e: StateEvent) => console.log(e.uuid, e.state));
const { onGameExit } = createEvents((event, cb) => window.mml!.on(event, cb));
```

组件路线的页面也可以自己包装传输层：

```ts
const commands = createCommands((cmd, args) => invoke(cmd, args ?? undefined));
await commands.main.launchGame(uuid, null, null, null);
```

### 自定义主页面的小存储

```ts
const text = await window.mml.read_custom_config();
await window.mml.write_custom_config(JSON.stringify(state));
```

读写内容都是字符串，启动器不解析内容，保存到运行目录的 .custom_config。read_cutsom_config() 是兼容拼写。

### 自定义账户

页面先与自己的服务器完成验证，再写入账户：

```ts
const account = await window.mml.account.addCustom({
  name,
  uuid,
  accessToken,
  server: "https://auth.example.com/api/yggdrasil",
  customType: "XX 服登录",
});
await window.mml.account.setCurrent(account.uuid);
```

server 必须是 Authlib-Injector 兼容的 Yggdrasil 根地址，clientToken 和 customType 可省略。账户存为 custom 类型，启动时按 Authlib-Injector 注入；刷新和重新登录由页面负责。其它接口包括 list()、setCurrent(uuid)、remove(uuid)。账户变化会广播 account-change。

### 实例

```ts
const instances = await window.mml.instances.list();
const running = await window.mml.instances.running();
await window.mml.instances.check(instances[0].uuid);
await window.mml.instances.launch(instances[0].uuid);
await window.mml.instances.stop(running[0]);
const version = await window.mml.version();
```

launch 使用实例自己的设置；启动阶段通过 launch-state 等事件获取。完整注册表与事件白名单见 src/home.ts 和 src/bindings.ts。
