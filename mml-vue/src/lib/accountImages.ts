// 账户皮肤 / 头像 / 披风图片
// 优先走 mml-image 协议由 Rust 渲染真实皮肤：后端按账户类型从对应认证服务器拉取，
// 离线或拉取失败时该 URI 返回 400，前端监听 img @error 回退到 SVG 占位图
import { ref } from "vue";
import type { AccountStoreDto } from "./bindings";
import type { CapeDisplay } from "./guiConfig";
import { getImageBaseUrl } from "./api";
import steveHead from "../assets/steve-head-gray.png";

/** mml-image 协议前缀：进窗口后异步取一次，浏览器预览取不到时保持空串走占位图 */
export const imageBase = ref("");

void getImageBaseUrl()
  .then((url) => {
    imageBase.value = url;
  })
  .catch(() => {
    /* 浏览器环境：保持空串，始终用占位图 */
  });

/** 图片版本号：皮肤 / 头像显示模式变化后 +1，URL 带 v= 让浏览器丢弃旧渲染图 */
export const imageVersion = ref(0);

/** 皮肤或头像显示设置变化后调用，所有账户图片立即按新模式重取 */
export function bumpImageVersion(): void {
  imageVersion.value += 1;
}

/**
 * 清掉某账户的加载失败 / 已加载标记，刷新皮肤后让它重走一遍加载流程
 *
 * - `acc`: 目标账户
 */
export function resetImageState(acc: AccountStoreDto): void {
  const keep = (set: Set<string>) =>
    new Set([...set].filter((key) => !key.startsWith(`${acc.uuid}:`)));
  failedImages.value = keep(failedImages.value);
  loadedImages.value = keep(loadedImages.value);
}

/**
 * 没有皮肤时的固定头像：黑白史蒂夫脸
 *
 * 取自官方默认皮肤 `textures/entity/player/wide/steve.png` 的头部正面（8,8 起的 8×8 像素），
 * 放大成 128px 后去色。去色是为了不和"这个账户自己的皮肤"混淆：彩色头像一律是真实渲染图。
 */
export const DEFAULT_AVATAR = steveHead;

/**
 * 是否为没有登录凭据的离线账户
 *
 * 离线账户没有皮肤，后端没有可渲染的贴图；头像改由内置图兜底，不请求 mml-image。
 *
 * - `acc`: 目标账户
 *
 * # 返回值
 *
 * `authType` 为 `offline` 时返回 true
 */
export function isOfflineAccount(acc: AccountStoreDto): boolean {
  return acc.authType === "offline";
}

/**
 * 头像是不是那张固定兜底图
 *
 * 三种情况都算"没有皮肤"：离线账户本来就没有皮肤；协议前缀还没就绪；后端拉了但失败
 * （400 / 无皮肤 / 解码失败）。三者对用户是同一件事，界面上统一给固定头像。
 *
 * - `acc`: 目标账户
 *
 * # 返回值
 *
 * 用固定头像时为 true
 */
export function usesDefaultAvatar(acc: AccountStoreDto): boolean {
  return (
    isOfflineAccount(acc) ||
    !imageBase.value ||
    failedImages.value.has(`${acc.uuid}:avatar`)
  );
}

/**
 * 头像地址：有皮肤走后端渲染，没有皮肤一律给固定的黑白史蒂夫
 *
 * - `acc`: 目标账户
 *
 * # 返回值
 *
 * 渲染图 URL；用兜底图时是内置资源地址，不会是空串
 */
export function accountAvatarUrl(acc: AccountStoreDto): string {
  if (usesDefaultAvatar(acc)) return DEFAULT_AVATAR;
  return `${imageBase.value}/head/${acc.authType}/${acc.uuid}?v=${imageVersion.value}`;
}

/**
 * 皮肤全身图地址，后端按全局显示模式配置选 2D 展开图 / 2D 大图 / 3D 等距模型
 *
 * - `acc`: 目标账户
 *
 * # 返回值
 *
 * 渲染图 URL；协议前缀未就绪时为空串
 */
export function accountSkinUrl(acc: AccountStoreDto): string {
  if (!imageBase.value) return "";
  return `${imageBase.value}/skin/${acc.authType}/${acc.uuid}/auto?v=${imageVersion.value}`;
}

/** 披风显示模式对应的图片路由名，与后端 `image_manager` 的路由一致 */
const CAPE_ROUTES: Record<CapeDisplay, string> = {
  Cape2D: "cape",
  Cape3D: "cape3d",
  Elytra: "elytra3d",
};

/**
 * 披风渲染图地址，档位由调用方按"披风显示"配置传入
 *
 * 带图片版本号：披风 3D 的角度也来自配置，改角度时地址不变、图却变了，
 * 靠版本号让浏览器与前端都重取。
 *
 * - `acc`: 目标账户
 * - `mode`: 披风显示模式，缺省披风正反面
 *
 * # 返回值
 *
 * 渲染图 URL；协议前缀未就绪时为空串
 */
export function accountCapeUrl(acc: AccountStoreDto, mode: CapeDisplay = "Cape2D"): string {
  if (!imageBase.value) return "";
  return `${imageBase.value}/${CAPE_ROUTES[mode]}/${acc.authType}/${acc.uuid}?v=${imageVersion.value}`;
}

/**
 * 按内容 sha1 取披风渲染图地址，账户列表缩略图与悬浮大图共用
 *
 * - `sha1`: 披风贴图内容 SHA1
 * - `mode`: 披风显示模式，缺省披风正反面
 *
 * # 返回值
 *
 * 渲染图 URL；协议前缀未就绪或 sha1 为空时为空串
 */
export function capeRenderUrl(sha1: string, mode: CapeDisplay = "Cape2D"): string {
  if (!imageBase.value || !sha1) return "";
  return `${imageBase.value}/${CAPE_ROUTES[mode]}/${sha1}?v=${imageVersion.value}`;
}

/**
 * 设置页披风 / 鞘翅样例地址：内置样例披风按显示模式渲染
 *
 * - `mode`: 披风显示模式
 *
 * # 返回值
 *
 * 渲染图 URL；协议前缀未就绪时为空串
 */
export function capeSampleUrl(mode: CapeDisplay): string {
  if (!imageBase.value) return "";
  return `${imageBase.value}/${CAPE_ROUTES[mode]}/preview/0?v=${imageVersion.value}`;
}

/**
 * 披风背面渲染图地址，只有 2D 正反面档用得到：悬浮大图与正面并排
 *
 * - `acc`: 目标账户
 *
 * # 返回值
 *
 * 渲染图 URL；协议前缀未就绪时为空串
 */
export function accountCapeBackUrl(acc: AccountStoreDto): string {
  if (!imageBase.value) return "";
  // 刷新皮肤后正反面要一起换，版本号不能只带给正面，否则背面还是旧缓存
  return `${imageBase.value}/capeback/${acc.authType}/${acc.uuid}?v=${imageVersion.value}`;
}

/** 图片加载失败标记，键为 `uuid:kind`，标记后回退占位图 */
export const failedImages = ref(new Set<string>());

/**
 * 某账户某张图是否已回退占位
 *
 * 协议前缀未就绪时也算"失败"，但此时 img 根本不渲染，不会像 src="" 那样
 * 立刻触发 @error 把图永久标记失败。之前 base 是异步取的，网格先渲染出 src="" 的 img，
 * error 事件抢在 base 到手前把所有图标记掉，导致皮肤 / 披风请求从未真正发出。
 *
 * 头像不再用它判断：取不到时改由 `usesDefaultAvatar` 换成固定图，不走"失败就隐藏"这条路。
 *
 * - `acc`: 目标账户
 * - `kind`: 图片种类，`avatar` / `skin` / `cape`
 *
 * # 返回值
 *
 * 已标记失败或协议前缀未就绪时为 true
 */
export function imageFailed(acc: AccountStoreDto, kind: string): boolean {
  return !imageBase.value || failedImages.value.has(`${acc.uuid}:${kind}`);
}

/**
 * 标记某账户某张图加载失败，触发 Set 更新以重渲染
 *
 * - `acc`: 目标账户
 * - `kind`: 图片种类，`avatar` / `skin` / `cape`
 */
export function markImageFailed(acc: AccountStoreDto, kind: string): void {
  const next = new Set(failedImages.value);
  next.add(`${acc.uuid}:${kind}`);
  failedImages.value = next;
}

/**
 * 某账户是否确认"没有皮肤"，用于隐藏依赖皮肤的按钮
 *
 * 与 `imageFailed` 的区别在于**协议前缀未就绪时不算没有皮肤**：
 * `imageFailed` 把 base 为空串也当作失败，那是给渲染逻辑用的；而 base 是进窗口后
 * 异步取的，页面刚打开那一瞬间它还是空的，直接拿 imageFailed 当判据会让
 * 「查看皮肤 / 刷新皮肤」在加载完成前先闪一下或干脆不出现。
 *
 * 这里只在图片真的加载失败过时才认定没有皮肤，服务端返回 400 或解码失败都算。
 * 宁可多显示两个按钮，也不要让它们抖动。
 *
 * - `acc`: 目标账户
 *
 * # 返回值
 *
 * 协议前缀未就绪时为 false
 */
export function hasNoSkin(acc: AccountStoreDto): boolean {
  return !imageBase.value ? false : failedImages.value.has(`${acc.uuid}:skin`);
}

/** 已成功加载的图，键为 `uuid:kind`，加载中转圈用 */
export const loadedImages = ref(new Set<string>());

/**
 * 某账户某张图是否正在加载：协议前缀就绪、未失败、还没 onload
 *
 * 用固定头像时没有加载等待，也就不该在图上叠转圈。
 *
 * - `acc`: 目标账户
 * - `kind`: 图片种类，`avatar` / `skin` / `cape`
 *
 * # 返回值
 *
 * 正在加载中时为 true；头像用固定图时恒为 false
 */
export function imageLoading(acc: AccountStoreDto, kind: string): boolean {
  if (kind === "avatar" && usesDefaultAvatar(acc)) return false;
  return (
    !!imageBase.value &&
    !imageFailed(acc, kind) &&
    !loadedImages.value.has(`${acc.uuid}:${kind}`)
  );
}

/**
 * 标记某账户某张图加载完成
 *
 * - `acc`: 目标账户
 * - `kind`: 图片种类，`avatar` / `skin` / `cape`
 */
export function markImageLoaded(acc: AccountStoreDto, kind: string): void {
  if (loadedImages.value.has(`${acc.uuid}:${kind}`)) return;
  const next = new Set(loadedImages.value);
  next.add(`${acc.uuid}:${kind}`);
  loadedImages.value = next;
}

/** 拼一个 SVG data URL */
function svg(w: number, h: number, body: string): string {
  const data =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`;
  return "data:image/svg+xml;charset=utf-8," + encodeURIComponent(data);
}

/** 由种子与盐生成固定的十六进制颜色 */
function seedColor(seed: number, salt: number): string {
  const h = ((seed * 2654435761 + salt * 40503) >>> 0).toString(16).padStart(6, "0");
  return h.slice(0, 6);
}

/**
 * 头像占位图，64x64，皮肤拉取失败 / 无皮肤时兜底
 *
 * - `seed`: 配色种子，同一账户固定
 * - `skin`: 皮肤底色，`#rrggbb`
 *
 * # 返回值
 *
 * SVG data URL
 */
export function avatarImage(seed: number, skin: string): string {
  const hair = seedColor(seed, 1);
  const bg = seedColor(seed, 2);
  return svg(
    64,
    64,
    `<rect width="64" height="64" fill="#${bg}"/>` +
    `<rect x="14" y="12" width="36" height="38" rx="7" fill="${skin}"/>` +
    `<rect x="14" y="12" width="36" height="12" rx="4" fill="#${hair}"/>` +
    `<rect x="22" y="28" width="8" height="10" rx="2" fill="#fff"/><rect x="34" y="28" width="8" height="10" rx="2" fill="#fff"/>` +
    `<rect x="24" y="30" width="4" height="6" rx="1" fill="#1f2937"/><rect x="36" y="30" width="4" height="6" rx="1" fill="#1f2937"/>` +
    `<rect x="26" y="40" width="12" height="4" rx="2" fill="#1f2937"/>`,
  );
}

/**
 * 皮肤占位图，64x128，正面全身
 *
 * - `seed`: 配色种子，同一账户固定
 * - `skin`: 皮肤底色，`#rrggbb`
 *
 * # 返回值
 *
 * SVG data URL
 */
export function skinImage(seed: number, skin: string): string {
  const hair = seedColor(seed, 3);
  const shirt = seedColor(seed, 4);
  const bg = seedColor(seed, 5);
  return svg(
    64,
    128,
    `<rect width="64" height="128" fill="#${bg}"/>` +
    `<rect x="20" y="6" width="24" height="24" rx="3" fill="${skin}"/>` +
    `<rect x="20" y="6" width="24" height="8" rx="3" fill="#${hair}"/>` +
    `<rect x="24" y="18" width="5" height="5" rx="1" fill="#fff"/><rect x="35" y="18" width="5" height="5" rx="1" fill="#fff"/>` +
    `<rect x="18" y="32" width="28" height="38" rx="4" fill="#${shirt}"/>` +
    `<rect x="6" y="32" width="10" height="36" rx="4" fill="#${shirt}"/>` +
    `<rect x="48" y="32" width="10" height="36" rx="4" fill="#${shirt}"/>` +
    `<rect x="20" y="72" width="11" height="30" rx="4" fill="#334155"/>` +
    `<rect x="33" y="72" width="11" height="30" rx="4" fill="#334155"/>`,
  );
}

/**
 * 披风占位图，64x32
 *
 * - `seed`: 配色种子，同一账户固定
 * - `skin`: 皮肤底色，`#rrggbb`
 *
 * # 返回值
 *
 * SVG data URL
 */
export function capeImage(seed: number, skin: string): string {
  const c1 = seedColor(seed, 6);
  const c2 = seedColor(seed, 7);
  return svg(
    64,
    32,
    `<rect width="64" height="32" fill="#${c1}"/>` +
    `<rect x="10" y="6" width="12" height="22" rx="3" fill="${skin}"/>` +
    `<rect x="26" y="6" width="12" height="22" rx="3" fill="#${c2}"/>` +
    `<rect x="42" y="6" width="12" height="22" rx="3" fill="#${c2}"/>`,
  );
}
