// 日志来源分组：把后端的日志文件清单按用途分成「最新 / 历史 / 崩溃」三组
import { crashTimeOf } from "./crash.ts";

/** 按用途分好的日志文件路径，组内新的在前 */
export interface LogSourceGroups {
  /** 最新的游戏日志 latest.log，不含实时运行日志 */
  latest: string[];
  /** 轮转的历史日志，如 YYYY-MM-DD-N.log.gz */
  history: string[];
  /** 崩溃报告 crash-*.txt */
  crash: string[];
}

/** 取绝对路径里的文件名 */
function baseName(path: string): string {
  return path.replace(/\\/g, "/").split("/").pop() ?? path;
}

/** 是否是游戏自己写的最新日志 latest.log */
function isLatestLog(path: string): boolean {
  return baseName(path).toLowerCase() === "latest.log";
}

/**
 * 从日志文件名里取日期
 *
 * - `path`: 日志文件绝对路径
 *
 * # 返回值
 *
 * 日期 YYYY-MM-DD；文件名里没有日期（如 latest.log）时为 null
 */
export function logFileDay(path: string): string | null {
  const m = /^(?:crash-)?(\d{4}-\d{2}-\d{2})/.exec(baseName(path));
  return m ? m[1] : null;
}

/**
 * 轮转日志文件名里的日期与序号，用于把新的排在前面
 *
 * - `path`: 日志文件绝对路径
 *
 * # 返回值
 *
 * `[日期毫秒, 同日序号]`；认不出日期时日期为 -Infinity，排在带日期的日志后面
 */
function historyRank(path: string): [number, number] {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?:-(\d+))?/.exec(baseName(path));
  if (!m) return [Number.NEGATIVE_INFINITY, 0];
  return [new Date(+m[1], +m[2] - 1, +m[3]).getTime(), +(m[4] ?? 0)];
}

/**
 * 把实例日志文件按用途分组
 *
 * - `files`: `log_get_files` 返回的日志文件路径，可能来自 logs 与 crash-reports 目录
 *
 * # 返回值
 *
 * 最新 / 历史 / 崩溃三组，空组也保留；实时运行日志由界面另作固定选项，
 * 不在文件清单里。坏名字按历史组处理，组内按时间新的在前。
 */
export function groupLogFiles(files: string[]): LogSourceGroups {
  const latest: string[] = [];
  const history: string[] = [];
  const crash: string[] = [];
  for (const path of files) {
  if (crashTimeOf(path) !== null) crash.push(path);
    else if (isLatestLog(path)) latest.push(path);
    else history.push(path);
  }
  latest.sort((a, b) => baseName(a).localeCompare(baseName(b), undefined, { numeric: true }));
  history.sort((a, b) => {
    const [da, na] = historyRank(a);
    const [db, nb] = historyRank(b);
    if (da !== db) return db - da;
    if (na !== nb) return nb - na;
    return baseName(b).localeCompare(baseName(a), undefined, { numeric: true });
  });
  crash.sort((a, b) => (crashTimeOf(b) ?? 0) - (crashTimeOf(a) ?? 0) || a.localeCompare(b));
  return { latest, history, crash };
}
