// 首启向导中收集、最后「完成」时才执行的旧数据处理方案。
import type { ColorMcInfoDto, MinecraftInfoDto } from "../../lib/bindings";

/** ColorMC 的处理方式：不迁移 / 复制 / 移动 */
export type FirstRunColorMcMode = "skip" | "copy" | "move";

/** 旧数据处理方案：每个来源都可能没被检测到 */
export interface FirstRunOldDataPlan {
  /** ColorMC 数据目录与处理方式；null 表示没有检测到或已问过 */
  colorMc: { info: ColorMcInfoDto; mode: FirstRunColorMcMode } | null;
  /** .minecraft 数据目录、模式与导入版本；null 表示没有检测到或已问过 */
  minecraft: {
    info: MinecraftInfoDto;
    /** skip 只落跳过标记，不导入也不启用兼容 */
    mode: "import" | "compat" | "skip";
    /** import 模式选中的版本 id；compat / skip 模式为空数组 */
    versions: string[];
  } | null;
}
