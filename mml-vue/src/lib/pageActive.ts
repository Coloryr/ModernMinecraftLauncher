// 「本页面是否仍在前台」
//
// 单窗口模式下 App.vue 只缓存常驻的主页面：切到别的页面时它只是 deactivate，页面 DOM
// 被挪进缓存容器；其余页面不缓存，离开即卸载。`Teleport to="body"` 的浮层不随页面
// DOM 移动，页面失活或卸载后不能再显示或响应：异步流程回来时据此判断弹窗与关窗动作。
//
// 判据与 Vue 自己那套一致：沿组件父链看有没有祖先处于停用状态。
// `onActivated` / `onDeactivated` 会被 Vue 注入到缓存根上，所以组件嵌多深都收得到；
// 非缓存页面不会触发这两个钩子，卸载时必须在 onBeforeUnmount 里置 false，
// 否则异步闭包仍会看到 true。
import {
  getCurrentInstance,
  onActivated,
  onDeactivated,
  onBeforeUnmount,
  ref,
  type ComponentInternalInstance,
  type Ref,
} from "vue";

/** 沿父链找有没有正被 KeepAlive 停用的祖先 */
function isDeactivated(instance: ComponentInternalInstance | null): boolean {
  let current = instance;
  while (current) {
    if (current.isDeactivated) return true;
    current = current.parent;
  }
  return false;
}

/**
 * 所属页面是否在前台，响应式，须在 setup 里调用
 *
 * 初始值按**当下**判定：浮层可能在页面已经切走之后才出现（异步流程回来了），
 * 那它一开始就不该渲染。之后跟着切页变化。
 * 未缓存的页面在整个挂载期间为 true，卸载后变 false；App.vue 直接渲染的全局浮层不在页面里，恒为 true。
 *
 * # 返回值
 *
 * 本页是否在前台，随切页变化的响应式布尔值
 */
export function usePageActive(): Ref<boolean> {
  const instance = getCurrentInstance();
  const active = ref(!isDeactivated(instance));
  if (instance) {
    onActivated(() => {
      active.value = true;
    });
    onDeactivated(() => {
      active.value = false;
    });
    onBeforeUnmount(() => {
      active.value = false;
    });
  }
  return active;
}
