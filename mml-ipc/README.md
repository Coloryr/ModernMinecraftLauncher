# mml-ipc —— M²L 的 IPC 契约（npm 包）

跨 IPC 的类型、命令包装、事件名与自定义主页面的 `window.mml` 契约，供
[mml-vue](../mml-vue) 与 [custom 下的示例](../custom) 共用；类型与命令来自 Rust 源码生成。

> 本包只有 npm 内容，不含 Rust crate。生成器在仓库根 [`ipc-gen/`](../ipc-gen)。

## 目录

| 路径 | 来源 | 说明 |
| --- | --- | --- |
| `src/bindings.ts` | 生成 | `createCommands(invoke)` 命令包装，再导出全部类型 |
| `src/types/**` | 生成 | 跨 IPC 类型，按来源 .rs 一个文件；`types/index.ts` 是 barrel，跨文件引用自带 `import type` |
| `src/listens.ts` | 生成 | 事件名常量、`EventPayloads` 类型映射与 `createEvents(on)` 订阅函数 |
| `src/invoke.ts` | 手写 | 传输层类型 `Invoke`，把 Tauri / 自定义主页的差异挡在包外 |
| `src/home.ts` | 手写 | 自定义主页契约：`MmlApi`（`window.mml`）与 `getCommands()`，白名单事件从 `EventPayloads` 里挑 |
| `src/customUi.ts` | 手写 | 自定义界面类型：窗口页面 / 主页回调注册表、CSS 入口上下文（`CustomCssContext`） |
| `src/index.ts` | 手写 | 包入口，再导出上面几份 |

**`src/bindings.ts`、`src/listens.ts` 与 `src/types/**` 都是生成产物，不要手改。**
缺命令或字段时改 Rust 源码，再跑：

```bash
cd mml-gui && cargo check --manifest-path src-tauri/Cargo.toml
```

## 用法

命令包装不绑定传输层，调用方自己给 `invoke`：

```ts
// Tauri 页面（mml-vue）
import { invoke } from "@tauri-apps/api/core";
import { createCommands } from "mml-ipc";

const commands = createCommands(invoke);
await commands.main.getInstances();
```

```ts
// 自定义主页面（custom-main-demo）：window.mml 由启动器注入
import { createCommands } from "mml-ipc";
import { invoke } from "./bridge";

const commands = createCommands((cmd, args) => invoke(cmd, args ?? undefined));
await commands.main.launchGame(uuid, null, null, null);
```

自定义界面包不用自己绑传输层，直接取宿主命令表：

```ts
// 整页主题 / 自定义 CSS 入口：不在启动器里时 getCommands() 返回 null
import { getCommands } from "mml-ipc";

const commands = getCommands();
if (commands) await commands.windows.getGuiConfig();
```

自定义主页面直接用包里的 `MmlApi` 类型，导入本包即带 `window.mml` 的全局声明：

```ts
import { LaunchState, type MmlApi, type StateEvent } from "mml-ipc";

const mml: MmlApi | undefined = window.mml;
const off = mml?.on(LaunchState, (e: StateEvent) => console.log(e.uuid, e.state));
```

自定义主页面要记住一点东西时，用 `mml.read_custom_config()` / `mml.write_custom_config(text)`
读写运行目录的 `.custom_config`；读写都是字符串，启动器不解析内容。

自定义账户由页面自己验证后写入，启动器按 `custom` 类型存进账户列表：

```ts
await window.mml.account.addCustom({
  name: "Steve",
  uuid: "00000000-0000-0000-0000-000000000000",
  accessToken: "…",
  server: "https://auth.example.com/api/yggdrasil",
  customType: "XX 服登录",
});
const view = await window.mml.account.list();
await window.mml.account.setCurrent(view.accounts[0].uuid);
await window.mml.account.remove(view.accounts[0].uuid);
```

实例与版本也走同一份 `window.mml`：

```ts
const instances = await window.mml.instances.list();
await window.mml.instances.launch(instances[0].uuid);
const running = await window.mml.instances.running();
await window.mml.instances.stop(running[0]);
const build = await window.mml.version();
```

事件除了名字，还生成了带 payload 类型的订阅函数，接上自己的 `on` 即可：

```ts
import { createEvents } from "mml-ipc";

const { onLaunchState, onGameExit } = createEvents((event, cb) => window.mml!.on(event, cb));
const off = onLaunchState((e) => console.log(e.uuid, e.state, e.progress));
```

类型可以直接按需导入（包入口会带上 `types/` 的全部类型）：

```ts
import type { ChunkFindDto, InstanceInfoDto, StateEvent } from "mml-ipc";
```

命令 / 事件名、分组与 DTO 的生成规则见仓库根 [`ipc-gen/`](../ipc-gen/) 的扫描实现。
