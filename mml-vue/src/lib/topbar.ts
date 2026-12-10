// 主窗口顶部栏显示规则
//
// 顶部栏每一个入口对应 ClientConfig.topbar 里的一个三态开关：
// true 显示、false 隐藏、null / 缺省按「自定义主页面是否生效」自动决定。
// 自定义主页面生效时默认只留主页、设置、账户、手柄与下载，其余收起；
// 服主可以在 gui_config.json 的 Client.Topbar 里逐项覆盖。
import type { ClientConfig, TopbarConfig } from "./guiConfig";

/** 顶部栏可配置的入口 */
export type TopbarItem = keyof TopbarConfig;

/** 全部入口，顺序与配置字段一致 */
export const TOPBAR_ITEMS: TopbarItem[] = [
  "home",
  "settings",
  "stats",
  "collect",
  "help",
  "account",
  "gamepad",
  "download",
  "modpack",
  "resource",
  "java",
  "lobby",
];

/** 自定义主页面生效时的默认可见入口 */
export const CUSTOM_HOME_TOPBAR: TopbarItem[] = [
  "home",
  "settings",
  "account",
  "gamepad",
  "download",
];

/** 每个入口算出来的显示状态 */
export type TopbarVisibility = Record<TopbarItem, boolean>;

/**
 * 计算顶部栏各入口是否显示
 *
 * - `client`: 客户端设置，带 topbar 三态开关
 * - `customHomeActive`: 自定义主页面是否真正生效（开关开且包已安装）
 *
 * # 返回值
 *
 * 每个入口的最终显示状态；显式配置优先于自定义主页面的默认值
 */
export function resolveTopbar(
  client: ClientConfig,
  customHomeActive: boolean,
): TopbarVisibility {
  const auto = new Set<TopbarItem>(customHomeActive ? CUSTOM_HOME_TOPBAR : TOPBAR_ITEMS);
  const result = {} as TopbarVisibility;
  for (const item of TOPBAR_ITEMS) {
    result[item] = client.topbar?.[item] ?? auto.has(item);
  }
  return result;
}
