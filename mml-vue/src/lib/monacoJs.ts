// JavaScript 语法增强：Monaco 自带的 javascript 语法是 TypeScript 那套旧 Monarch 规则。
// 现代 JS 仍有漏项：??= / &&= / ||= 没算进运算符，模板字符串里的反引号与插值转义、
// \u{...} 会判成非法转义，正则的 v 旗标匹配不到，using / accessor 等新关键字也不认识。
// 这里在语言加载前给原对象补齐规则；不重写整份 tokenizer，也不引入 TS 语言服务。
// @ts-expect-error 这个内部语法模块没有声明文件
import { language as javascript } from "monaco-editor/languages/definitions/javascript/javascript.js";

/** 是否已补过：只在模块加载时调一次 */
let improved = false;

/** 给 JavaScript 的 tokenizer 补齐现代 JS 的漏项 */
export function improveJavaScriptSyntax() {
  if (improved) return;
  improved = true;

  const lang = javascript as {
    keywords: string[];
    operators: string[];
    escapes: RegExp;
    tokenizer: { common: unknown[] } & Record<string, unknown>;
  };

  for (const keyword of ["using", "accessor"]) {
    if (!lang.keywords.includes(keyword)) lang.keywords.push(keyword);
  }
  // symbols 会把 &&= 这类整段交给 @operators 判定；不加进表就落到空 token
  for (const op of ["&&=", "||=", "??="]) {
    if (!lang.operators.includes(op)) lang.operators.push(op);
  }

  // 原规则只认 \uXXXX；补上 \u{...}、\0、反引号与插值转义（模板串要用）
  lang.escapes = /\\(?:[abfnrtv0\\"'\x24\x60]|x[0-9A-Fa-f]{1,4}|u[0-9A-Fa-f]{4}|u\{[0-9A-Fa-f]+\}|U[0-9A-Fa-f]{8})/;

  const common = lang.tokenizer.common;
  // 自带规则只提到 .5 之前必须有数字：省略整数部分的小数会拆成点号 + 数字
  common.unshift([/\.\d+(?:[eE][-+]?\d+)?/, "number.float"]);

  // 对象字面量的键在冒号前，单独上色；关键字（如 default:）仍按关键字走
  common.unshift([
    /(?:[A-Za-z_$][\w$]*)(?=\s*:)/,
    { cases: { "@keywords": "keyword", "@default": "key" } },
  ]);

  // 正则识别在 common，收尾在 regexp 状态；两处旗标表都补上 v，避免整段识别失败
  for (const state of Object.values(lang.tokenizer)) {
    if (!Array.isArray(state)) continue;
    for (let i = 0; i < state.length; i += 1) {
      const rule = state[i];
      if (!Array.isArray(rule) || !(rule[0] instanceof RegExp)) continue;
      if (!rule[0].source.includes("[dgimsuy]")) continue;
      state[i] = [new RegExp(rule[0].source.replace("[dgimsuy]", "[dgimsuyv]"), rule[0].flags), ...rule.slice(1)];
    }
  }
}
