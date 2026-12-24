// SNBT 语法：Monaco 0.56 自带的 81 种语言定义里没有 SNBT，这里注册一份 Monarch 着色器。
//
// 只上色，不做校验。覆盖 Minecraft Stringified NBT 的主要形态：复合标签 {key: value}、
// 列表与 [B;] / [I;] / [L;] 类型数组、单双引号字符串和转义、带 b / s / l / f / d 后缀的
// 数字、true / false，以及 # 与 // 开头的行注释（方便编辑配置文件）。
// 键在冒号前且可带引号，值在冒号后，靠向前看冒号区分两者，不需要维护上下文状态。
import { monaco } from "./monaco";

/** 语言 id，ConfigWindow 的 SNBT 文件类型映射到这里 */
export const SNBT_LANGUAGE = "snbt";

/** 是否已注册：模块加载时调一次，重复调用也不叠加 */
let registered = false;

/** 注册 SNBT：语言本体 + 括号配置 + Monarch 着色器 */
export function registerSnbt() {
  if (registered) return;
  registered = true;

  monaco.languages.register({ id: SNBT_LANGUAGE, extensions: [".snbt"], aliases: ["SNBT"] });

  monaco.languages.setLanguageConfiguration(SNBT_LANGUAGE, {
    comments: { lineComment: "#" },
    brackets: [
      ["{", "}"],
      ["[", "]"],
    ],
    autoClosingPairs: [
      { open: "{", close: "}" },
      { open: "[", close: "]" },
      { open: '"', close: '"' },
      { open: "'", close: "'" },
    ],
    surroundingPairs: [
      { open: "{", close: "}" },
      { open: "[", close: "]" },
      { open: '"', close: '"' },
      { open: "'", close: "'" },
    ],
  });

  monaco.languages.setMonarchTokensProvider(SNBT_LANGUAGE, {
    defaultToken: "",
    tokenPostfix: ".snbt",
    tokenizer: {
      root: [
        [/#.*$/, "comment"],
        [/\/\/.*$/, "comment"],

        // 带引号的键要先于普通字符串认，且只看冒号前的那个
        [/"(?:[^"\\\r\n]|\\.)*"(?=\s*:)/, "type"],
        [/'(?:[^'\\\r\n]|\\.)*'(?=\s*:)/, "type"],
        // 裸键：允许 Minecraft 的未加引号字符串字符集，停在冒号前
        [/(?:[A-Za-z0-9._+-]+)(?=\s*:)/, "type"],

        // 类型数组的开头 [B; / [I; / [L;
        [/\[[BILbil];/, "keyword"],

        // 字符串走状态：未闭合时行尾弹回，不把后面整份文件染成字符串色
        [/"/, { token: "string.quote", next: "@doubleQuoted" }],
        [/'/, { token: "string.quote", next: "@singleQuoted" }],

        // 先认浮点再认整型；b / s / l / f / d 后缀一并吃掉
        [/[-+]?(?:(?:\d+\.\d*|\.\d+)(?:[eE][-+]?\d+)?|\d+[eE][-+]?\d+)[fFdD]?/, "number"],
        [/[-+]?\d+[bBsSlL]?/, "number"],

        [/\b(?:true|false)\b/, "keyword"],
        [/[{]|[}]|\[|\]/, "delimiter.bracket"],
        [/[,;]/, "delimiter"],
        [/:/, "operator"],

        // 不认识的裸标识符（字符串值必须带引号）按普通文本走，别让里面的数字被单独上色
        [/[A-Za-z_][A-Za-z0-9._+-]*/, "identifier"],
        [/\s+/, "white"],
      ],

      doubleQuoted: [
        [/[^"\\]+/, "string"],
        [/\\(?:u[0-9a-fA-F]{4}|.)/, "string.escape"],
        [/"/, { token: "string.quote", next: "@pop" }],
        [/$/, { token: "", next: "@pop" }],
      ],

      singleQuoted: [
        [/[^'\\]+/, "string"],
        [/\\(?:u[0-9a-fA-F]{4}|.)/, "string.escape"],
        [/'/, { token: "string.quote", next: "@pop" }],
        [/$/, { token: "", next: "@pop" }],
      ],
    },
  });
}
