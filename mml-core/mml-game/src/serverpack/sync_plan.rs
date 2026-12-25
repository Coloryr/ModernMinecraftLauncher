//! 从清单生成下载计划与一次更新清单
//!
//! 这里只做纯计算：把 DownloadSources 展开成每个文件的候选地址、把 Chunks 校验成
//! 可用的分片方案、按轮次挑出这一轮要下发的一次更新条目。

use std::collections::{HashMap, HashSet};

use mml_downloader::{
    ChunkPart, ChunkPlan, DownloadCandidate, DownloadPlan,
    plan::{publish_base, source_of},
};

use super::serverpack_obj::{
    ServerChunkFileObj, ServerDownloadSourceObj, ServerPackObj, ServerUpdateOnceAction,
    ServerUpdateOnceObj,
};

/// 单片上限，单位字节
const MAX_CHUNK_SIZE: u64 = 8 * 1024 * 1024;
/// 单个文件最多多少片
const MAX_PARTS: usize = 4096;

/// 生成一批下载的计划：候选地址 + 分片
///
/// - `pack`: 本轮清单
/// - `urls`: 本批要下载的地址，通常是 FileItemObj 里的 url
///
/// # 返回值
///
/// 见 DownloadPlan；清单没有同步字段时是一个空计划
pub fn plan_for<'a>(
    pack: &ServerPackObj,
    urls: impl IntoIterator<Item = &'a str>,
) -> DownloadPlan {
    let mut plan = DownloadPlan::new();
    let sources = pack.sync_download_sources();

    for url in urls {
        if url.trim().is_empty() {
            continue;
        }
        let list = source_candidates(url, sources, &pack.source_base);
        plan.add_candidates(url, list);
    }

    let Some(index) = pack.sync_chunks() else {
        return plan;
    };
    if index.version != 1 {
        return plan;
    }
    plan.set_whole_file_sources(index.whole_file_sources.clone());
    for item in &pack.online_list {
        let Some(url) = item.url.as_deref().filter(|url| !url.trim().is_empty()) else {
            continue;
        };
        let Some(entry) = index.files.get(&item.file) else {
            continue;
        };
        if let Some(chunk) = chunk_of(entry) {
            plan.add_chunk(url, chunk);
        }
    }
    plan
}

/// 一个文件的候选地址
///
/// 按每个命中的 DownloadSource 换基址，最后一项永远是原地址。
///
/// - `url`: 文件地址
/// - `sources`: 清单里的下载镜像
/// - `manifest_base`: 清单所在目录，From 缺省时用它
///
/// # 返回值
///
/// 按优先级排列的候选；原地址一定在最后
pub fn source_candidates(
    url: &str,
    sources: &[ServerDownloadSourceObj],
    manifest_base: &str,
) -> Vec<DownloadCandidate> {
    let mut out: Vec<DownloadCandidate> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for source in sources {
        let from = normalize_base(&source.from, manifest_base);
        let to = normalize_base(&source.to, "");
        if from.is_empty() || to.is_empty() {
            continue;
        }
        // 用前缀比较，不能直接切片：From 里可能有非 ASCII
        if !url
            .get(..from.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(&from))
        {
            continue;
        }
        let candidate = format!("{to}{}", &url[from.len()..]);
        if seen.insert(candidate.clone()) {
            out.push(DownloadCandidate {
                url: candidate,
                source: to.clone(),
            });
        }
    }

    let origin = url.to_string();
    if seen.insert(origin.clone()) {
        out.push(DownloadCandidate {
            url: origin.clone(),
            source: source_of(&origin),
        });
    }
    out
}

/// 把清单里的分片描述校验成可用方案
///
/// - `entry`: 清单里的分片描述
///
/// # 返回值
///
/// 全部约束成立时返回方案，否则 None，该文件按整件下载
pub fn chunk_of(entry: &ServerChunkFileObj) -> Option<ChunkPlan> {
    if entry.size == 0 || entry.chunk_size == 0 || entry.chunk_size > MAX_CHUNK_SIZE {
        return None;
    }
    if !is_hex64(&entry.sha256) {
        return None;
    }
    if entry.parts.is_empty() || entry.parts.len() > MAX_PARTS {
        return None;
    }
    if entry.size.div_ceil(entry.chunk_size) != entry.parts.len() as u64 {
        return None;
    }

    let mut total: u64 = 0;
    let mut parts: Vec<ChunkPart> = Vec::with_capacity(entry.parts.len());
    for (index, part) in entry.parts.iter().enumerate() {
        if part.size == 0 || part.size > entry.chunk_size || !is_hex64(&part.sha256) {
            return None;
        }
        let last = index + 1 == entry.parts.len();
        if !last && part.size != entry.chunk_size {
            return None;
        }
        total = total.checked_add(part.size)?;
        if total > entry.size {
            return None;
        }
        parts.push(ChunkPart {
            size: part.size,
            sha256: part.sha256.clone(),
        });
    }
    if total != entry.size {
        return None;
    }

    Some(ChunkPlan {
        size: entry.size,
        sha256: entry.sha256.clone(),
        chunk_size: entry.chunk_size,
        parts,
    })
}

/// 这一轮要下发的一次更新条目
///
/// 同一路径取 Generation 最大的一条；只保留启用的，并在下面任一条件成立时下发：
/// - 包版本与上次同步的不同：换版本后重新生效一次；
/// - 轮次比本地旧清单大：同一版本内手动重发。
///
/// - `old`: 本地旧清单，没有时按轮次 0 处理
/// - `new`: 本轮清单
/// - `previous_version`: 上次成功同步时记下的包版本；没有时传空串
///
/// # 返回值
///
/// 按路径排序的条目
pub fn pending_update_once<'a>(
    old: Option<&ServerPackObj>,
    new: &'a ServerPackObj,
    previous_version: &str,
) -> Vec<&'a ServerUpdateOnceObj> {
    let applied = applied_generations(old);
    let and_reapply = {
        let version = new.pack_version_info.trim();
        !version.is_empty() && !version.eq_ignore_ascii_case(previous_version.trim())
    };
    let mut best: HashMap<&str, &ServerUpdateOnceObj> = HashMap::new();
    for rule in new.sync_update_once() {
        if !rule_valid(rule) {
            continue;
        }
        best.entry(rule.file.as_str())
            .and_modify(|current| {
                if rule.generation > current.generation {
                    *current = rule;
                }
            })
            .or_insert(rule);
    }

    let mut out: Vec<&ServerUpdateOnceObj> = best
        .into_values()
        .filter(|rule| {
            rule.enabled
                && (and_reapply || rule.generation > applied.get(&rule.file).copied().unwrap_or(0))
        })
        .collect();
    out.sort_by(|a, b| a.file.cmp(&b.file));
    out
}

/// 本地旧清单里每个路径的最大轮次
///
/// - `old`: 本地旧清单
///
/// # 返回值
///
/// 路径 → 轮次；没有旧清单时是空表
pub fn applied_generations(old: Option<&ServerPackObj>) -> HashMap<String, i64> {
    let mut out: HashMap<String, i64> = HashMap::new();
    let Some(old) = old else {
        return out;
    };
    for rule in old.sync_update_once() {
        if rule.file.trim().is_empty() || rule.generation < 1 {
            continue;
        }
        out.entry(rule.file.clone())
            .and_modify(|value| *value = (*value).max(rule.generation))
            .or_insert(rule.generation);
    }
    out
}

/// 一次更新接管过的路径
///
/// 这些路径不在 Files 里，删除比对不能因为旧有新无把它们删掉。
///
/// - `packs`: 旧清单与本轮清单
///
/// # 返回值
///
/// 全部路径
pub fn update_once_paths(packs: &[&ServerPackObj]) -> HashSet<String> {
    let mut out = HashSet::new();
    for pack in packs {
        for rule in pack.sync_update_once() {
            let file = rule.file.trim();
            if !file.is_empty() {
                out.insert(file.to_string());
            }
        }
    }
    out
}

/// 分片条目是否合法
///
/// - `rule`: 清单条目
fn rule_valid(rule: &ServerUpdateOnceObj) -> bool {
    if rule.file.trim().is_empty() || rule.generation < 1 {
        return false;
    }
    match rule.action {
        // 删除条目只认路径与轮次，不下载也不校验哈希
        ServerUpdateOnceAction::Delete => true,
        ServerUpdateOnceAction::Add => {
            !rule.url.trim().is_empty()
                && (non_empty(rule.sha1.as_deref()) || non_empty(rule.sha256.as_deref()))
                // 压缩包条目还要有解压目标目录
                && (!rule.archive || !rule.path.trim().is_empty())
        }
    }
}

/// 字符串字段是否有内容
fn non_empty(value: Option<&str>) -> bool {
    value.is_some_and(|item| !item.trim().is_empty())
}

/// 是否 64 位十六进制
fn is_hex64(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// 基址补尾斜杠；空值用 fallback
///
/// - `value`: 原始基址
/// - `fallback`: 为空时改用它的值
fn normalize_base(value: &str, fallback: &str) -> String {
    let text = if value.trim().is_empty() {
        fallback.trim()
    } else {
        value.trim()
    };
    if text.is_empty() {
        return String::new();
    }
    if text.ends_with('/') {
        text.to_string()
    } else {
        format!("{text}/")
    }
}

/// 从资源地址推出发布根，供测试与调用方复用
///
/// - `url`: 文件地址
///
/// # 返回值
///
/// 发布根（保留尾斜杠）；地址里没有 `/files/` 时为空串
pub fn chunk_publish_base(url: &str) -> String {
    publish_base(url)
}

#[cfg(test)]
mod tests {
    //! 清单同步计划的纯函数用例

    use std::collections::BTreeMap;

    use crate::serverpack::{
        serverpack_obj::{
            ServerChunkFileObj, ServerChunkIndexObj, ServerChunkPartObj, ServerDownloadSourceObj,
            ServerInfoObj, ServerPackObj, ServerUpdateOnceObj,
        },
        sync_plan,
    };

    /// 一份最小清单
    fn pack() -> ServerPackObj {
        ServerPackObj {
            source_base: "https://main.example/pack".to_string(),
            ..Default::default()
        }
    }

    /// 一条规则
    fn rule(file: &str, generation: i64) -> ServerUpdateOnceObj {
        ServerUpdateOnceObj {
            file: file.to_string(),
            generation,
            enabled: true,
            url: format!("https://main.example/pack/files/{file}"),
            sha1: Some("a".repeat(40)),
            sha256: None,
            optional: false,
            ..Default::default()
        }
    }

    #[test]
    fn candidates_replace_from_and_keep_origin_last() {
        let sources = vec![ServerDownloadSourceObj {
            from: "https://main.example/pack/".to_string(),
            to: "https://mirror.example/pack".to_string(),
        }];
        let list = sync_plan::source_candidates(
            "https://main.example/pack/files/mods/a.jar",
            &sources,
            "https://main.example/pack",
        );
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].url, "https://mirror.example/pack/files/mods/a.jar");
        assert_eq!(list[0].source, "https://mirror.example/pack/");
        assert_eq!(list[1].url, "https://main.example/pack/files/mods/a.jar");
    }

    #[test]
    fn candidates_default_from_uses_manifest_base() {
        let sources = vec![ServerDownloadSourceObj {
            from: String::new(),
            to: "https://mirror.example/pack/".to_string(),
        }];
        let list = sync_plan::source_candidates(
            "https://main.example/pack/files/a.jar",
            &sources,
            "https://main.example/pack",
        );
        assert_eq!(list[0].url, "https://mirror.example/pack/files/a.jar");
    }

    #[test]
    fn chunk_of_accepts_valid_index() {
        let entry = ServerChunkFileObj {
            size: 10,
            sha256: "b".repeat(64),
            chunk_size: 4,
            parts: vec![
                ServerChunkPartObj {
                    size: 4,
                    sha256: "c".repeat(64),
                },
                ServerChunkPartObj {
                    size: 4,
                    sha256: "d".repeat(64),
                },
                ServerChunkPartObj {
                    size: 2,
                    sha256: "e".repeat(64),
                },
            ],
        };
        let plan = sync_plan::chunk_of(&entry).expect("合法索引应通过");
        assert_eq!(plan.parts.len(), 3);
    }

    #[test]
    fn chunk_of_rejects_broken_index() {
        let mut entry = ServerChunkFileObj {
            size: 10,
            sha256: "b".repeat(64),
            chunk_size: 4,
            parts: vec![
                ServerChunkPartObj {
                    size: 4,
                    sha256: "c".repeat(64),
                },
                ServerChunkPartObj {
                    size: 6,
                    sha256: "d".repeat(64),
                },
            ],
        };
        assert!(sync_plan::chunk_of(&entry).is_none(), "片数应先于片段校验");
        entry.parts = vec![
            ServerChunkPartObj {
                size: 4,
                sha256: "c".repeat(64),
            },
            ServerChunkPartObj {
                size: 4,
                sha256: "d".repeat(64),
            },
            ServerChunkPartObj {
                size: 2,
                sha256: "e".repeat(64),
            },
        ];
        entry.chunk_size = 9 * 1024 * 1024;
        assert!(
            sync_plan::chunk_of(&entry).is_none(),
            "片大小超过 8 MiB 应拒绝"
        );
    }

    #[test]
    fn update_once_first_round_applies_and_same_round_skips() {
        let mut new = pack();
        new.update_once = vec![rule("config/a.cfg", 2)];
        let pending = sync_plan::pending_update_once(None, &new, "");
        assert_eq!(pending.len(), 1);

        let mut old = pack();
        old.update_once = vec![rule("config/a.cfg", 2)];
        assert!(sync_plan::pending_update_once(Some(&old), &new, "").is_empty());

        let mut higher = new.clone();
        higher.update_once = vec![rule("config/a.cfg", 3)];
        assert_eq!(
            sync_plan::pending_update_once(Some(&old), &higher, "").len(),
            1
        );
    }

    #[test]
    fn update_once_disabled_and_invalid_are_skipped() {
        let mut new = pack();
        let mut off = rule("config/a.cfg", 1);
        off.enabled = false;
        let mut bad = rule("config/b.cfg", 0);
        bad.url.clear();
        new.update_once = vec![off, bad];
        assert!(sync_plan::pending_update_once(None, &new, "").is_empty());
    }

    #[test]
    fn update_once_paths_cover_both_manifests() {
        let mut old = pack();
        old.update_once = vec![rule("a.cfg", 1)];
        let mut new = pack();
        new.update_once = vec![rule("b.cfg", 1)];
        let paths = sync_plan::update_once_paths(&[&new, &old]);
        assert!(paths.contains("a.cfg"));
        assert!(paths.contains("b.cfg"));
    }

    #[test]
    fn plan_for_reads_chunks_only_for_known_files() {
        let mut new = pack();
        let entry = ServerChunkFileObj {
            size: 4,
            sha256: "b".repeat(64),
            chunk_size: 4,
            parts: vec![ServerChunkPartObj {
                size: 4,
                sha256: "c".repeat(64),
            }],
        };
        let mut files = BTreeMap::new();
        files.insert("mods/a.jar".to_string(), entry);
        files.insert(
            "mods/unknown.jar".to_string(),
            ServerChunkFileObj {
                size: 4,
                sha256: "b".repeat(64),
                chunk_size: 4,
                parts: vec![ServerChunkPartObj {
                    size: 4,
                    sha256: "c".repeat(64),
                }],
            },
        );
        new.chunks = Some(ServerChunkIndexObj {
            version: 1,
            whole_file_sources: Vec::new(),
            files,
        });
        new.online_list = vec![crate::serverpack::serverpack_obj::ServerItemObj {
            file: "mods/a.jar".to_string(),
            url: Some("https://main.example/pack/files/mods/a.jar".to_string()),
            ..Default::default()
        }];
        let plan = sync_plan::plan_for(&new, ["https://main.example/pack/files/mods/a.jar"]);
        assert!(
            plan.chunk_for("https://main.example/pack/files/mods/a.jar")
                .is_some()
        );
        // 清单里没有的地址没有分片
        assert!(
            plan.chunk_for("https://main.example/pack/files/other.jar")
                .is_none()
        );
    }

    #[test]
    fn info_notes_accepts_string_and_array() {
        let text: ServerInfoObj = serde_json::from_str(
            r#"{"Version":1,"PackVersion":"1.0.0","Name":"P","Sha1":"","Notes":"单条"}"#,
        )
        .unwrap();
        assert_eq!(text.notes, ["单条"]);
        let list: ServerInfoObj =
            serde_json::from_str(r#"{"Version":1,"Notes":["A","B"]}"#).unwrap();
        assert_eq!(list.notes, ["A", "B"]);
    }

    #[test]
    fn update_once_reapplies_when_pack_version_changes() {
        let mut new = pack();
        new.pack_version_info = "1.1.0".to_string();
        new.update_once = vec![rule("config/a.cfg", 2)];
        let mut old = pack();
        old.update_once = vec![rule("config/a.cfg", 2)];

        // 轮次没变，但包版本换了：重新生效一次
        assert_eq!(
            sync_plan::pending_update_once(Some(&old), &new, "1.0.0").len(),
            1
        );
        // 同一版本不再重复
        assert!(sync_plan::pending_update_once(Some(&old), &new, "1.1.0").is_empty());
        // 没有版本信息时退回轮次判断
        new.pack_version_info.clear();
        assert!(sync_plan::pending_update_once(Some(&old), &new, "1.0.0").is_empty());
    }
}
