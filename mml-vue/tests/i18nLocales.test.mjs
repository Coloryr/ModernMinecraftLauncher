// 校验 mml-lang 的中英文源头和生成出的前端语言包一致；改完 JSON 跑 npm run gen:i18n。
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import zh from "../src/lib/i18n/locales/zh-CN.ts";
import en from "../src/lib/i18n/locales/en-US.ts";
import { faqs as zhFaqs } from "../src/lib/i18n/locales/zh-CN.ts";
import { faqs as enFaqs } from "../src/lib/i18n/locales/en-US.ts";

const source = (lang) => JSON.parse(readFileSync(new URL("../../mml-lang/" + lang + ".json", import.meta.url), "utf8"));

test("前端语言包与 mml-lang JSON 一致", () => {
  assert.deepEqual(zh, source("zh_cn").web.messages);
  assert.deepEqual(en, source("en_us").web.messages);
  assert.deepEqual(zhFaqs, source("zh_cn").web.faqs);
  assert.deepEqual(enFaqs, source("en_us").web.faqs);
});

test("中英文文案的键与占位符一致", () => {
  const zhKeys = Object.keys(zh);
  assert.deepEqual([...zhKeys].sort(), Object.keys(en).sort());
  const placeholders = (text) => (text.match(/\{\w+\}/g) ?? []).sort().join(", ");
  for (const key of zhKeys) {
    assert.equal(placeholders(en[key]), placeholders(zh[key]), key);
  }
  assert.equal(enFaqs.length, zhFaqs.length);
  for (let i = 0; i < zhFaqs.length; i++) {
    assert.equal(placeholders(enFaqs[i].q), placeholders(zhFaqs[i].q), "FAQ #" + i + " q");
    assert.equal(placeholders(enFaqs[i].a), placeholders(zhFaqs[i].a), "FAQ #" + i + " a");
  }
});
