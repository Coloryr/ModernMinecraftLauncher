// 双击 Shift 判定：只认两次间隔足够近、独立按下的 Shift
import assert from "node:assert/strict";
import test from "node:test";
import { createDoubleShiftDetector, DOUBLE_SHIFT_MS } from "../src/lib/doubleShift.ts";

/** 造一个判定器会读取的按键事件 */
function key(name, extra = {}) {
  return { key: name, repeat: false, ctrlKey: false, metaKey: false, altKey: false, ...extra };
}

test("两次单独按下 Shift 且间隔不超过阈值时触发", () => {
  const detector = createDoubleShiftDetector();
  assert.equal(detector.keydown(key("Shift"), 1000), false);
  assert.equal(detector.keydown(key("Shift"), 1000 + DOUBLE_SHIFT_MS), true);
  // 触发后重新计数，随后的单击不算
  assert.equal(detector.keydown(key("Shift"), 2000), false);
  assert.equal(detector.keydown(key("Shift"), 2400), false);
});

test("超过间隔的两次 Shift 不算双击", () => {
  const detector = createDoubleShiftDetector(300);
  assert.equal(detector.keydown(key("Shift"), 0), false);
  assert.equal(detector.keydown(key("Shift"), 301), false);
  assert.equal(detector.keydown(key("Shift"), 401), true);
});

test("长按 Shift 的自动重复不触发", () => {
  const detector = createDoubleShiftDetector();
  assert.equal(detector.keydown(key("Shift"), 0), false);
  assert.equal(detector.keydown(key("Shift", { repeat: true }), 80), false);
  assert.equal(detector.keydown(key("Shift", { repeat: true }), 160), false);
});

test("中间按过其它键不算双击", () => {
  const detector = createDoubleShiftDetector();
  assert.equal(detector.keydown(key("Shift"), 0), false);
  assert.equal(detector.keydown(key("KeyA"), 50), false);
  assert.equal(detector.keydown(key("Shift"), 100), false);
  assert.equal(detector.keydown(key("Shift"), 200), true);
});

test("带 Ctrl、Alt 或 Meta 的 Shift 不参与计数", () => {
  for (const modifier of ["ctrlKey", "altKey", "metaKey"]) {
    const detector = createDoubleShiftDetector();
    assert.equal(detector.keydown(key("Shift"), 0), false);
    assert.equal(detector.keydown(key("Shift", { [modifier]: true }), 50), false);
    assert.equal(detector.keydown(key("Shift"), 100), false);
  }
});

test("reset 后需要重新按两次", () => {
  const detector = createDoubleShiftDetector();
  assert.equal(detector.keydown(key("Shift"), 0), false);
  detector.reset();
  assert.equal(detector.keydown(key("Shift"), 50), false);
  assert.equal(detector.keydown(key("Shift"), 100), true);
});
