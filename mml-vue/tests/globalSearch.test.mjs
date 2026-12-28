// 全局搜索筛选：验证「打开文件夹」能命中带别名与中间有修饰词的指令
import assert from "node:assert/strict";
import test from "node:test";
import { filterGlobalCommands, matchedKeywordOf } from "../src/lib/globalSearch.ts";

/** 造一条搜索指令；只填筛选相关字段，执行动作留空 */
function command(id, title, keywords = [], enabled = true, subtitle = "") {
  return { id, title, subtitle, group: "文件夹", icon: "folder", keywords, enabled, run: () => {} };
}

const commands = [
  command("mods", "打开模组文件夹", ["打开文件夹", "mods"]),
  command("saves", "打开存档文件夹", ["打开文件夹", "saves"]),
  command("resource", "打开资源管理", ["资源管理", "resource"]),
];

test("输入打开文件夹能命中所有带该别名的指令", () => {
  const hits = filterGlobalCommands(commands, "打开文件夹");
  assert.deepEqual(
    hits.map((item) => item.id),
    ["mods", "saves"],
  );
});

test("多词查询按词命中，空输入保留全部指令", () => {
  assert.deepEqual(
    filterGlobalCommands(commands, "模组 打开").map((item) => item.id),
    ["mods"],
  );
  assert.equal(filterGlobalCommands(commands, "   ").length, commands.length);
});

test("英文与大小写不敏感，查不到时返回空表", () => {
  assert.deepEqual(
    filterGlobalCommands(commands, "SAVES").map((item) => item.id),
    ["saves"],
  );
  assert.deepEqual(filterGlobalCommands(commands, "不存在的指令"), []);
});

test("标题已命中时不补别名；只命中别名时返回要显示的命中别名", () => {
  const mods = commands.find((item) => item.id === "mods");
  assert.equal(matchedKeywordOf(mods, "模组"), null, "标题里有「模组」，高亮在标题");
  assert.equal(matchedKeywordOf(mods, "打开文件夹"), "打开文件夹", "标题不含连续的「打开文件夹」，显示别名");
  assert.equal(matchedKeywordOf(mods, "   "), null);
});

test("标题命中排在说明 / 别名命中前面，搜实例名不会被文件夹指令淹没", () => {
  const ranked = [
    command("folder", "打开模组文件夹", ["打开文件夹"], true, "1.21.4 NeoForge"),
    command("instance", "1.21.4 NeoForge", ["instance"], true, "1.21.4 · 生存"),
    command("group", "生存", ["group"], true, "2 个实例"),
  ];
  assert.deepEqual(
    filterGlobalCommands(ranked, "1.21.4").map((item) => item.id),
    ["instance", "folder"],
  );
  assert.deepEqual(
    filterGlobalCommands(ranked, "生存").map((item) => item.id),
    ["group", "instance"],
  );
});
