// 全局搜索：指令面板的数据形状与按输入筛选的纯函数
//
// 面板本身不认具体业务；主窗口把当前选中实例能执行的指令组装成 GlobalSearchCommand[]，
// 输入筛选只在这里做，便于复用和单测。

import type { GlyphName } from "../components/ui/glyphs";

/** 一条可被全局搜索找到并执行的指令 */
export interface GlobalSearchCommand {
  /** 指令唯一 id，用作列表 key */
  id: string;
  /** 列表里显示的标题，已本地化 */
  title: string;
  /** 标题下方的一行说明，可缺省 */
  subtitle?: string;
  /** 说明是否参与搜索匹配；缺省为 true，仅作上下文展示的副标题可设为 false */
  matchSubtitle?: boolean;
  /** 分组名，已本地化 */
  group: string;
  /** 左侧图标 */
  icon: GlyphName;
  /** 额外搜索词：中英文别名，标题本身无需重复 */
  keywords: string[];
  /** 当前是否可执行；未选中实例时为 false */
  enabled: boolean;
  /** 执行指令 */
  run: () => void | Promise<void>;
}

/** 把查询词折叠空白并转小写 */
function normalizeQuery(value: string): string {
  return value.trim().toLowerCase().replace(/\s+/g, " ");
}

/**
 * 一段文本是否命中查询词
 *
 * 完整子串优先，同时忽略空白做紧凑匹配；多词查询则每个词都要命中。
 * 与筛选、命中高亮共用同一口径，避免「搜到了却没标色」。
 *
 * - `text`: 待比对文本（标题 / 说明 / 别名）
 * - `query`: 用户的原始输入
 *
 * # 返回值
 *
 * 命中时为 `true`；空查询不算命中
 */
export function matchesGlobalQuery(text: string, query: string): boolean {
  const q = normalizeQuery(query);
  if (!q) return false;
  const haystack = normalizeQuery(text);
  if (haystack.includes(q)) return true;
  const compact = q.replace(/\s+/g, "");
  if (compact && haystack.replace(/\s+/g, "").includes(compact)) return true;
  return q.split(" ").every((token) => haystack.includes(token));
}

/**
 * 按输入筛选指令
 *
 * 完整子串优先，同时忽略空白做紧凑匹配；多词查询则每个词都要命中。
 * 这样输入「打开文件夹」能同时命中「打开模组文件夹」「打开存档文件夹」，
 * 输入「打开 模组」也能按词命中。空输入返回全部指令。
 *
 * - `commands`: 全部指令
 * - `query`: 用户的原始输入
 *
 * # 返回值
 *
 * 命中的指令，保持原顺序
 */
export function filterGlobalCommands(
  commands: GlobalSearchCommand[],
  query: string,
): GlobalSearchCommand[] {
  const q = normalizeQuery(query);
  if (!q) return commands;
  const compactQ = q.replace(/\s+/g, "");
  const tokens = q.split(" ");
  const scored = commands
    .map((command, index) => ({ command, index, score: scoreCommand(command, q, compactQ, tokens) }))
    .filter((item) => item.score > 0);
  // 分数高的在前；同分保持原顺序，保证「打开文件夹」这类同级别名结果稳定
  scored.sort((a, b) => b.score - a.score || a.index - b.index);
  return scored.map((item) => item.command);
}

/** 给一条命中指令打分：标题命中优先于说明 / 别名命中，避免搜实例名时被文件夹指令淹没 */
function scoreCommand(
  command: GlobalSearchCommand,
  q: string,
  compactQ: string,
  tokens: string[],
): number {
  const title = normalizeQuery(command.title);
  const subtitle = normalizeQuery(command.subtitle ?? "");
  const searchableSubtitle = command.matchSubtitle === false ? "" : subtitle;
  const keywords = command.keywords.map(normalizeQuery);
  const haystack = [title, searchableSubtitle, ...keywords].join(" ");
  if (!matchesGlobalQuery(haystack, q)) return 0;

  const compactTitle = title.replace(/\s+/g, "");
  const compactSubtitle = subtitle.replace(/\s+/g, "");
  let score = 100;
  if (title === q) score = Math.max(score, 1000);
  else if (title.startsWith(q)) score = Math.max(score, 900);
  else if (title.includes(q)) score = Math.max(score, 800);
  else if (compactTitle === compactQ) score = Math.max(score, 850);
  else if (compactTitle.startsWith(compactQ)) score = Math.max(score, 750);
  else if (compactTitle.includes(compactQ)) score = Math.max(score, 700);
  else if (tokens.every((token) => title.includes(token))) score = Math.max(score, 650);

  if (searchableSubtitle) {
    if (subtitle === q) score = Math.max(score, 500);
    else if (subtitle.startsWith(q)) score = Math.max(score, 450);
    else if (subtitle.includes(q)) score = Math.max(score, 400);
    else if (compactSubtitle.includes(compactQ)) score = Math.max(score, 380);
  }

  if (keywords.some((keyword) => keyword === q)) score = Math.max(score, 350);
  else if (keywords.some((keyword) => keyword.includes(q))) score = Math.max(score, 300);
  else if (keywords.some((keyword) => keyword.replace(/\s+/g, "").includes(compactQ))) {
    score = Math.max(score, 280);
  }
  return score;
}

/**
 * 查询词只命中了别名、标题与说明里看不到时，返回要补显示的命中别名
 *
 * 标题或说明里已经有可见命中（高亮会落在那里）时返回 `null`。
 *
 * - `command`: 被筛出的指令
 * - `query`: 用户的原始输入
 *
 * # 返回值
 *
 * 需要补显示的第一个命中别名；不需要时为 `null`
 */
export function matchedKeywordOf(command: GlobalSearchCommand, query: string): string | null {
  const q = normalizeQuery(query);
  if (!q) return null;
  const tokens = q.split(" ").filter(Boolean);
  const visible = (text: string) => {
    const lower = text.toLowerCase();
    return tokens.some((token) => lower.includes(token));
  };
  if (visible(command.title)) return null;
  if (command.subtitle && visible(command.subtitle)) return null;
  return command.keywords.find((keyword) => matchesGlobalQuery(keyword, q)) ?? query.trim();
}
