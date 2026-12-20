// 单窗口模式下只有常驻主页面走 KeepAlive；其它页面离开即卸载，重新进入会重新挂载，
// onMounted 里的初始化与数据拉取自然重跑。切回页面补刷新的历史需求已经消失，
// 这里保留空实现兼容现有调用点。

/**
 * 旧的"切回页面时补刷新"入口，现已不做任何事
 *
 * - `_refresh`: 旧的刷新回调，现不再调用，仅为兼容现有调用点保留签名
 */
export function useWindowRefresh(_refresh: () => void | Promise<void>) {
  // 页面重新进入时走 onMounted 的初始化
}
