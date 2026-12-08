// 实例占位图：像素画数据与按行合并
//
// 同一份数据给两处用：实例列表的 InstancePlaceholder.vue 画 <svg>，
// 年度报告的 canvas 画实例图标 —— 不各画一套。

/** 一张像素画：调色板 + 逐行字符 */
export interface InstancePixelArt {
  /** 字符到颜色的映射；没有映射的字符表示透明 */
  palette: Record<string, string>;
  /** 逐行字符，每行等长 */
  rows: string[];
}

/** 色块：网格坐标与合并后的宽度 */
export interface PixelBlock {
  /** 起始列，单位格 */
  x: number;
  /** 起始行，单位格 */
  y: number;
  /** 横向格数 */
  w: number;
  /** 填充色，十六进制 */
  fill: string;
}

/** 各类占位图：键是加载器 id，认不出的统一用 custom（扳手） */
export const INSTANCE_ART: Record<string, InstancePixelArt> = {
  normal: {
    palette: {
      L: "#7cb845",
      G: "#6faa3c",
      d: "#5d9431",
      D: "#8a6244",
      K: "#7c573c",
    },
    rows: [
      "LLLLLLLLLLLLLLLL",
      "LLLLLLLLLLLLLLLL",
      "GGGGGGGGGGGGGGGG",
      "GGGGGGGGGGGGGGGG",
      "GGGGGGGGGGGGGGGG",
      "dddddddddddddddd",
      "DDDDDDDDDDDDDDDD",
      "DDDDDDDDDDDDDDDD",
      "DDDDDDDDDDDDDDDD",
      "DDDDDDDDDDDDDDDD",
      "DDDDDDDDDDDDDDDD",
      "DDDDDDDDDDDDDDDD",
      "DDDDDDDDDDDDDDDD",
      "DDDDDDDDDDDDDDDD",
      "KKKKKKKKKKKKKKKK",
      "KKKKKKKKKKKKKKKK",
    ],
  },
  forge: {
    palette: {
      l: "#b3bdc9",
      m: "#7a8697",
      s: "#5c6779",
      d: "#454e5e",
    },
    rows: [
      "........................",
      "........................",
      "........................",
      "........lllllllllll.....",
      "......llllllllllllll....",
      "....llmmmmmmmmmmmmmm....",
      "...mmmmmmmmmmmmmmmmm....",
      "..mmmmmmmmmmmmmmmmmm....",
      ".mms...ssssssssssss.....",
      "........ssssssss........",
      "..........lmmd..........",
      "..........lmmd..........",
      "..........lmmd..........",
      ".........mmmmmm.........",
      ".......llllllllll.......",
      ".....mmmmmmmmmmmmmm.....",
      "...mmmmmmmmmmmmmmmmmm...",
      "...ssssssssssssssssss...",
      "....ddddd......ddddd....",
      "........................",
      "........................",
      "........................",
      "........................",
      "........................",
    ],
  },
  fabric: {
    palette: {
      A: "#6b5537",
      B: "#dccda3",
      C: "#c4b384",
      D: "#b0a074",
      F: "#f2e9d2",
    },
    rows: [
      ".........A......",
      ".......AADA.....",
      ".......ADFDA....",
      ".......ADDBDA...",
      "......ABDDDBDA..",
      ".....ABBBBADBDA.",
      "....ABBBBBBADDAA",
      "..AAFBBBBBBBAADA",
      ".ADBBBBBBBCBAAA.",
      "ADBFBBBBBBCA....",
      "ADDBBBBBBDA.....",
      ".ADDBBBBDA......",
      "..ADDBBDA.......",
      "...ADDDAA.......",
      "....ADAAA.......",
      ".....AA.........",
    ],
  },
  quilt: {
    palette: {
      p: "#9722ff",
      m: "#dc29dd",
      c: "#27a2fd",
    },
    rows: [
      "........................",
      "........................",
      "..pppppp.mmmmmm.cccccc..",
      "..pppppp.mmmmmm.cccccc..",
      "..pppppp.mmmmmm.cccccc..",
      "..pppppp.mmmmmm.cccccc..",
      "..pppppp.mmmmmm.cccccc..",
      "..pppppp.mmmmmm.cccccc..",
      "........................",
      "..mmmmmm.cccccc.pppppp..",
      "..mmmmmm.cccccc.pppppp..",
      "..mmmmmm.cccccc.pppppp..",
      "..mmmmmm.cccccc.pppppp..",
      "..mmmmmm.cccccc.pppppp..",
      "..mmmmmm.cccccc.pppppp..",
      "........................",
      "..cccccc.pppppp.mmmmmm..",
      "..cccccc.pppppp.mmmmmm..",
      "..cccccc.pppppp.mmmmmm..",
      "..cccccc.pppppp.mmmmmm..",
      "..cccccc.pppppp.mmmmmm..",
      "..cccccc.pppppp.mmmmmm..",
      "........................",
      "........................",
    ],
  },
  neoforge: {
    palette: {
      H: "#66534d",
      I: "#8d7168",
      J: "#e7d9d3",
      K: "#a44e37",
      L: "#c7a3b9",
      M: "#bf6134",
      N: "#d7742f",
      O: "#e68c37",
      P: "#f9f4f4",
      R: "#262a33",
      S: "#13151a",
    },
    rows: [
      "ABBBBBBBBBBBBBBBBA",
      "BCCDDDDDCCCCCCCCCB",
      "BDEFGGHHGFHHFFFEFB",
      "BFGFFHIHGGHIHFFFFB",
      "BCFGHIJHKKHJIHFFEB",
      "BFFFKHLKMMKLHKFFFB",
      "BFFFKMMNOONMMKFFEB",
      "BFFFMNNNOONNNMFFEB",
      "BFFMNPJNONNJPNMFEB",
      "QFFFMPRNNNNRPMGGEQ",
      "QFEKNJSNMMNSJNKEEQ",
      "QFEEKNNNNNNNNKEEEQ",
      "QFEEKMMPSSPMMKEEEQ",
      "QFEEEKKPJJPKKEEEEQ",
      "QEQEEEEKKKKEEEEQEQ",
      "QETEEEEEEEEEEEETEQ",
    ],
  },
  cleanroom: {
    palette: {
      D: "#1f5c9e",
      w: "#f4f7fa",
    },
    rows: [
      "........................",
      "........................",
      "......DDDDDDDDDDDD......",
      "......DDDDDDDDDDDD......",
      ".....DDDDDDDDDDDDDD.....",
      "....DDDDDDwwwwwwDDDD....",
      "...DDDDwwwwwwwwwDDDDD...",
      "..DDDDDwwwwwwwwwDDDDDD..",
      ".DDDDDDwwwDDDDwwDDDDDDD.",
      ".DDDDDDwwwwwwwwwDDDDDDD.",
      ".DDDDDDwwwwwwwwwDDDDDDD.",
      ".DDDDDDwwwwwwwwDDDDDDDD.",
      ".DDDDDDwwwwwwDDDDDDDDDD.",
      ".DDDDDDwwwDwwwDDDDDDDDD.",
      ".DDDDDDwwwDDwwwDDDDDDDD.",
      ".DDDDDDwwwDDDwwwDDDDDDD.",
      ".DDDDDDwwwDDDDwwwDDDDDD.",
      "..DDDDDwwwDDDDDwwwDDDD..",
      "...DDDDDDDDDDDDDwwwDD...",
      "....DDDDDDDDDDDDDDDD....",
      ".....DDDDDDDDDDDDDD.....",
      "......DDDDDDDDDDDD......",
      "........................",
      "........................",
    ],
  },
  optifine: {
    palette: {
      r: "#6f1a1a",
      R: "#4a1010",
      y: "#f2c230",
    },
    rows: [
      "RRRRRRRRRRRRRRRR",
      "RrrrrrrrrrrrrrrR",
      "RrrrrrrrrrrrrrrR",
      "RrrryyyrryyyyyrR",
      "RrryrrryryrrrrrR",
      "RrryrrryryrrrrrR",
      "RrryrrryryyyyrrR",
      "RrryrrryryrrrrrR",
      "RrryrrryryrrrrrR",
      "RrryrrryryrrrrrR",
      "RrryrrryryrrrrrR",
      "RrrryyyrryrrrrrR",
      "RrrrrrrrrrrrrrrR",
      "RrrrrrrrrrrrrrrR",
      "RrrrrrrrrrrrrrrR",
      "RRRRRRRRRRRRRRRR",
    ],
  },
  liteloader: {
    palette: {
      w: "#f8f5ee",
      W: "#e4dfd1",
      g: "#cfc9ba",
      b: "#eda23c",
      r: "#c9503f",
      e: "#242424",
    },
    rows: [
      ".............rr.........",
      "...........rrrr.........",
      "...........rrrrrr.......",
      "...........rr..rr.......",
      "..........wwwwww........",
      ".........wwwwwwww.......",
      ".........wwwwwwww.......",
      ".........wwwwweww.......",
      ".........wwwwwewbb......",
      ".........wwwwwwwwbb.....",
      ".ggg.....wwwwwwwbb......",
      "..ggg....wwwwwwrr.......",
      "...gggwwwwwwwwwrr.......",
      ".....wwwwwwwwwwww.......",
      "....wwwwggwwwwwwww......",
      "....wwgWWWWgwwwwww......",
      "....wwgWWWWgwwwwww......",
      "....wwgWWWWgwwwwww......",
      "....wwggggggwwwwww......",
      ".....wwwggwwwwwww.......",
      "......wwwwwwwwww........",
      ".........bbwwbb.........",
      "........bbb..bbb........",
      "........................",
    ],
  },
  custom: {
    palette: {
      l: "#c8d0db",
      m: "#a7b0bf",
      s: "#6f7889",
    },
    rows: [
      "...s....................",
      "....s...................",
      ".....sssss..............",
      "l.....sssss.............",
      ".l.....sssss............",
      "..l.....sssss...........",
      "..ll.....ssss...........",
      "..lll.....sss...........",
      "..llll.....ss...........",
      "..lllll....ss...........",
      "...lllll..mmss..........",
      "....llllllmmmss.........",
      ".....llllllmmmss........",
      "..........llmmmss.......",
      "...........llmmmss......",
      "............llmmmss.....",
      ".............llmmmss....",
      "..............llmmmss...",
      "...............llmmmss..",
      "................llmmmss.",
      ".................llmmmss",
      "..................llmmms",
      "...................llmmm",
      "....................llmm",
    ],
  },
};

/**
 * 像素画切成色块：每行把同色相连的格子并成一条，少画一堆矩形
 *
 * - `art`: 见 [`InstancePixelArt`]
 *
 * # 返回值
 *
 * 色块列表，透明格跳过，按行从上到下
 */
export function pixelArtBlocks(art: InstancePixelArt): PixelBlock[] {
  const out: PixelBlock[] = [];
  art.rows.forEach((row, y) => {
    let x = 0;
    while (x < row.length) {
      const ch = row[x];
      let stop = x + 1;
      while (stop < row.length && row[stop] === ch) stop += 1;
      const fill = art.palette[ch];
      if (fill) out.push({ x, y, w: stop - x, fill });
      x = stop;
    }
  });
  return out;
}
