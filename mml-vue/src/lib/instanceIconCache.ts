// 实例图标的跨组件缓存
//
// 普通行 / 占满后的多列行 / 折叠展开都会重建 InstanceIcon，缓存必须放在
// <script setup> 外面；写在组件里的顶层变量是每个实例一份，重建就没了。
import { getImageBaseUrl } from "./api";

/** mml-image 前缀；null 表示还没取过 */
let base: string | null = null;
let basePromise: Promise<string> | null = null;

/** 已加载成功的图标地址 */
export const loadedIconUrls = new Set<string>();
/** 已加载成功的实例 uuid，地址拼接变化时也能认出是同一张图 */
export const loadedIconUuids = new Set<string>();
/** 已取到的 Blob URL，重建时直接画缓存 */
export const iconObjectUrls = new Map<string, string>();
/** 每个实例当前那张图对应的地址；换图时用它回收上一张的 Blob URL */
const iconLinks = new Map<string, string>();

/**
 * 记住实例当前用的地址，换图时把上一张的 Blob URL 回收掉
 *
 * 不回收的话每改一次图标就多留一份 Blob 与一条失效地址，窗口开久了会一直涨。
 *
 * - `uuid`: 实例 uuid
 * - `link`: 这张图当前的协议地址
 */
function adoptLink(uuid: string, link: string) {
  const previous = iconLinks.get(uuid);
  if (previous === link) return;
  iconLinks.set(uuid, link);
  if (!previous) return;
  const url = iconObjectUrls.get(previous);
  if (url) URL.revokeObjectURL(url);
  iconObjectUrls.delete(previous);
  loadedIconUrls.delete(previous);
}

/**
 * 取当前缓存的前缀；没取过为 null
 *
 * # 返回值
 *
 * mml-image 前缀；还没取过时为 null，取不到时为空串
 */
export function cachedImageBase(): string | null {
  return base;
}

/**
 * 取 mml-image 前缀；成功后缓存，重建组件不再等 IPC
 *
 * # 返回值
 *
 * mml-image 前缀；取不到时为空串，之后不再请求
 */
export function loadImageBase(): Promise<string> {
  if (base !== null) return Promise.resolve(base);
  basePromise ??= getImageBaseUrl()
    .then((value) => {
      base = value;
      return value;
    })
    .catch(() => {
      base = "";
      return "";
    });
  return basePromise;
}

/**
 * 预取一组实例图标
 *
 * 折叠分组里的实例行还没挂载，先按 uuid 把图取进浏览器缓存；
 * 第一次展开时 InstanceIcon 直接命中已加载状态，不会先闪占位。
 *
 * - `uuids`: 实例 uuid 列表
 */
export function preloadInstanceIcons(uuids: string[]) {
  void loadImageBase().then((base) => {
    if (!base) return;
    for (const uuid of uuids) {
      const link = `${base}/instance/${uuid}?v=0`;
      if (loadedIconUrls.has(link) || iconObjectUrls.has(link)) continue;
      const image = new Image();
      image.onload = () => {
        loadedIconUrls.add(link);
        loadedIconUuids.add(uuid);
        cacheIconBlob(link, uuid);
      };
      image.src = link;
    }
  });
}

/**
 * 把协议地址取成 Blob URL，供下一次重建直接使用
 *
 * - `link`: 协议地址，带 `?v=` 版本参数
 * - `uuid`: 实例 uuid，用来回收这个实例上一张图的 Blob
 */
export function cacheIconBlob(link: string, uuid: string) {
  if (!link) return;
  adoptLink(uuid, link);
  if (iconObjectUrls.has(link)) return;
  fetch(link)
    .then((response) => {
      // 没有图标的实例回的是 400：这种响应体是空的，存成 Blob 也画不出图，
      // 下次重建却会拿它当 src，白多一次失败请求
      const type = response.headers.get("content-type") ?? "";
      if (!response.ok || !type.startsWith("image/")) return null;
      return response.blob();
    })
    .then((blob) => {
      if (!blob || blob.size === 0) return;
      // 取的过程中又换了图：这份已经不是当前那张，存下来没人用还占着不放
      if (iconLinks.get(uuid) !== link) return;
      if (!iconObjectUrls.has(link)) iconObjectUrls.set(link, URL.createObjectURL(blob));
    })
    .catch(() => {
      /* 取不到就继续用协议地址 */
    });
}
