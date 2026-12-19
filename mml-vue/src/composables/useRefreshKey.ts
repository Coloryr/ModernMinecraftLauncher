// F5 刷新入口：全局快捷键已经移除，保留空实现兼容现有调用点。

/**
 * 旧 F5 刷新入口，已不做任何事
 *
 * - `_refresh`: 旧的刷新回调，现已不调用，仅为兼容现有调用点保留签名
 */
export function useRefreshKey(_refresh: () => void | Promise<void>) {
  // 全局快捷键已移除：F5 不再刷新页面，保留函数签名让现有调用点不用改
}
