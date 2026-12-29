# mml-lang

启动器文案的唯一来源。`zh_cn.json` 是简体中文，`en_us.json` 是美式英语，各占一个文件；两份 JSON 必须同结构、同键，改文案时两种语言一起改。

## 文件分工

| JSON 路径 | 生成物 |
| --- | --- |
| `web.messages`、`web.faqs` | `mml-vue/src/lib/i18n/locales/{zh-CN,en-US}.ts` |
| `core.info`、`core.error`、`core.panic`、`core.thread` | `mml-core/mml-names/src/i18/{zh_cn,en_us}.rs` |
| `gui.log`、`gui.notify`、`gui.checkKind` | `mml-gui/src-tauri/src/log_text_generated.rs`（由 `log_text.rs` include） |

`gui.notify` 的每个变体写成 `{ "title": "...", "body": "..." }`。`core.error.Panic` 直接委托 `get_panic`，不在 JSON 里。

## 生成

在仓库根执行：

```bash
node mml-lang/gen.mjs        # 写回全部生成物
node mml-lang/gen.mjs --check  # 只检查生成物是否最新
```

在 `mml-vue` 下等价于 `npm run gen:i18n` / `npm run check:i18n`。生成物带 `@generated` 头，勿手改。

生成器会校验：中英文的键、FAQ 条数、模板字段与条件一致；模板里的字段在当前变体上下文存在；Rust 枚举的每个变体都有翻译；Frontend 的 `{name}` 占位符两边相同。

## 模板写法

Rust 段的文案是模板字符串（前端 `web.messages` 仍是普通 `{name}` 文案）：

- `{field}`：插值，字段来自当前变体的命名结构体字段；元组载荷按声明顺序写 `{0}`、`{1}`。
- `{field:spec}`：沿用 Rust 格式化精度，如 `{secs:.2}`、`{code:X}`。
- `PathBuf` 字段自动走 `.display()`；`VERSION` 是内置占位，代表 `*crate::VERSION`。
- `{field|time}`：`time_text` 的耗时格式；`{field|escape}`：char 的 `escape_default()`；`{field|checkKind}`：按当前语言查 `check_kind_zh` / `check_kind_en`。
- `{{if field}}...{{else}}...{{/if}}`：条件模板。bool 判真，String 判非空，`Option<T>` 判 `Some` 并在分支里解包该字段；`{{else}}` 可省。

变体的值是对象时表示嵌套枚举：对象的键是那个枚举的变体名，分支里仍可使用外层结构体的字段（如 `NameInvalid` 的 `{name}`）。

示例：

```json
"HttpError": "网络请求 {{if url}}{url}{{else}}（无地址）{{/if}} 失败：{error}{{if status}}（状态码 {status}）{{/if}}"
```
