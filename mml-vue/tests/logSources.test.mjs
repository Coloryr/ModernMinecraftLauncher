// 日志来源分组：最新 / 历史 / 崩溃
import test from "node:test";
import assert from "node:assert/strict";
import { groupLogFiles, logFileDay } from "../src/lib/logSources.ts";

test("日志文件按最新、历史、崩溃分组，组内新的在前", () => {
  const files = [
    "/game/logs/2026-06-06-1.log.gz",
    "/game/logs/latest.log",
    "C:\\game\\crash-reports\\crash-2026-06-11_20.23.13-client.txt",
    "/game/logs/2026-06-06-10.log.gz",
    "/game/logs/crash-2026-06-10_10.00.00-fml.txt",
    "/game/logs/2026-06-11-2.log.gz",
    "/game/logs/notes.txt",
  ];
  const groups = groupLogFiles(files);
  assert.deepEqual(groups.latest, ["/game/logs/latest.log"]);
  assert.deepEqual(groups.history, [
    "/game/logs/2026-06-11-2.log.gz",
    "/game/logs/2026-06-06-10.log.gz",
    "/game/logs/2026-06-06-1.log.gz",
    "/game/logs/notes.txt",
  ]);
  assert.deepEqual(groups.crash, [
    "C:\\game\\crash-reports\\crash-2026-06-11_20.23.13-client.txt",
    "/game/logs/crash-2026-06-10_10.00.00-fml.txt",
  ]);
});

test("没有日志文件时三组都为空", () => {
  assert.deepEqual(groupLogFiles([]), { latest: [], history: [], crash: [] });
});

test("只有 latest.log 也能识别最新组", () => {
  assert.deepEqual(groupLogFiles(["logs\\LATEST.LOG"]).latest, ["logs\\LATEST.LOG"]);
});

test("从历史日志和崩溃报告文件名取日期", () => {
  assert.equal(logFileDay("/game/logs/2026-06-06-1.log.gz"), "2026-06-06");
  assert.equal(logFileDay("C:\\game\\crash-reports\\crash-2026-12-21_20.15.32-client.txt"), "2026-12-21");
  assert.equal(logFileDay("/game/logs/latest.log"), null);
  assert.equal(logFileDay("/game/logs/notes.txt"), null);
});
