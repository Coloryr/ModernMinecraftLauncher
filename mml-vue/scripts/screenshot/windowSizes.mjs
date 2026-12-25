// 截图视口：窗口类场景按后端注册表里的最小尺寸出图，控件预览页仍用自己声明的 size。
//
// 窗口最小（也是没有历史几何时的默认）尺寸的唯一来源是 mml-gui 的
// windows_manager/registry/spec.rs 里的 WINDOWS_INFO；这里在运行时读那份源码解析，
// 改了 Rust 不用再同步截图脚本里的一张表，也不会两边对不上。
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const SPEC_PATH = resolve(HERE, "../../../mml-gui/src-tauri/src/windows_manager/registry/spec.rs");

/**
 * 取 spec.rs 里 `const NAME: f64 = 1.0;` 形式的尺寸常量
 *
 * - `source`: spec.rs 全文
 *
 * # 返回值
 *
 * 常量名 → 数值
 */
function readConstants(source) {
  const table = new Map();
  for (const hit of source.matchAll(/const\s+([A-Z][A-Z0-9_]*)\s*:\s*f64\s*=\s*([0-9.]+)\s*;/g)) {
    table.set(hit[1], Number(hit[2]));
  }
  return table;
}

/**
 * 取 spec.rs 里每条窗口条目的标签与最小尺寸
 *
 * 条目形如 `WindowEntry { label: "mml-main", min_width: MAIN_MIN_WIDTH, min_height: MAIN_MIN_HEIGHT }`，
 * 尺寸引用上面的常量。
 *
 * - `source`: spec.rs 全文
 * - `constants`: 常量表
 *
 * # 返回值
 *
 * 窗口 kind → `[宽, 高]`
 */
function readWindowSizes(source, constants) {
  const table = new Map();
  for (const hit of source.matchAll(/WindowEntry\s*\{([^}]*)\}/g)) {
    const body = hit[1];
    const label = body.match(/label:\s*"(mml-[a-z_]+)"/);
    const width = body.match(/min_width:\s*([A-Z][A-Z0-9_]*)/);
    const height = body.match(/min_height:\s*([A-Z][A-Z0-9_]*)/);
    if (!label || !width || !height) continue;
    const w = constants.get(width[1]);
    const h = constants.get(height[1]);
    if (w === undefined || h === undefined) {
      throw new Error("spec.rs 里 " + label[1] + " 的最小尺寸常量没有定义: " + width[1] + " / " + height[1]);
    }
    table.set(label[1].slice("mml-".length), [w, h]);
  }
  if (table.size === 0) {
    throw new Error("没有从 " + SPEC_PATH + " 解析出任何窗口尺寸，文件结构可能改了");
  }
  return table;
}

const SPEC = readFileSync(SPEC_PATH, "utf8");
/** 窗口 kind → 最小客户区尺寸（逻辑像素） */
const WINDOW_SIZES = readWindowSizes(SPEC, readConstants(SPEC));

/**
 * 取窗口的最小客户区尺寸
 *
 * - `kind`: 窗口 kind，对应注册表里的 `mml-<kind>` 标签
 *
 * # 返回值
 *
 * `[宽, 高]`；没有登记这个窗口时返回 null
 */
export function minSizeOf(kind) {
  return WINDOW_SIZES.get(kind) ?? null;
}

/**
 * 场景的截图视口
 *
 * 窗口类场景用该窗口的最小尺寸：截图要能代表窗口缩到最小、也就是用户实际能见到的排布；
 * 控件预览页不是启动器窗口，直接用场景上声明的 `size`。
 *
 * - `scenario`: 场景
 *
 * # 返回值
 *
 * `[宽, 高]`；窗口没登记又没给 `size` 时抛错，不悄悄退回一个不对的尺寸
 */
export function viewportOf(scenario) {
  if (scenario.size) return scenario.size;
  const size = minSizeOf(scenario.kind);
  if (!size) {
    throw new Error("场景 " + scenario.id + " 的窗口 " + scenario.kind + " 没有最小尺寸，场景也没写 size");
  }
  return size;
}
