/**
 * 把一张图拉回来给 canvas 用
 *
 * 走 fetch 再转 object URL：直接把跨协议地址交给 drawImage 会把画布标脏，toBlob 就导不出来了。
 *
 * - `url`: 图片地址，也可以是 data URL
 *
 * # 返回值
 *
 * 解码好的图片；拿不到或解不开返回 null
 */
export async function loadCanvasImage(url: string): Promise<HTMLImageElement | null> {
  if (!url) return null;
  try {
    const res = await fetch(url);
    if (!res.ok) return null;
    const blob = await res.blob();
    const objectUrl = URL.createObjectURL(blob);
    try {
      const img = new Image();
      await new Promise<void>((resolve, reject) => {
        img.onload = () => resolve();
        img.onerror = () => reject(new Error("image"));
        img.src = objectUrl;
      });
      return img;
    } finally {
      URL.revokeObjectURL(objectUrl);
    }
  } catch {
    return null;
  }
}
