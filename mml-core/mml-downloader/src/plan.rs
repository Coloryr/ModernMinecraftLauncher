//! 一批下载的附加计划
//!
//! 服务器包同步要在单文件上做两件普通下载不会做的事：
//! 候选地址回落（主站失败换镜像），以及大文件按片取回再拼接。
//! 这两项都通过这张计划表传给下载线程，key 是文件项里的原始地址。
//! 空计划与原来的单地址下载完全一致。

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

/// 某个源连续失败多少个文件后，本轮不再请求它
pub const MAX_SOURCE_FAILURES: u32 = 6;

/// 一个候选地址
#[derive(Debug, Clone)]
pub struct DownloadCandidate {
    /// 实际请求的地址
    pub url: String,
    /// 这个地址属于哪个源，用于连续失败计数；镜像取基址，原地址取所在目录
    pub source: String,
}

/// 一个分片
#[derive(Debug, Clone)]
pub struct ChunkPart {
    /// 片大小，单位字节
    pub size: u64,
    /// 片的 SHA-256，64 位十六进制
    pub sha256: String,
}

/// 一个文件的分片方案
#[derive(Debug, Clone)]
pub struct ChunkPlan {
    /// 整件大小，单位字节
    pub size: u64,
    /// 整件 SHA-256
    pub sha256: String,
    /// 片大小，单位字节
    pub chunk_size: u64,
    /// 分片清单，顺序即拼接顺序
    pub parts: Vec<ChunkPart>,
}

/// 一批下载的附加计划
#[derive(Debug, Clone, Default)]
pub struct DownloadPlan {
    /// 原始地址 → 候选地址，按优先级排列，最后一个应是原地址
    candidates: HashMap<String, Vec<DownloadCandidate>>,
    /// 原始地址 → 分片方案
    chunks: HashMap<String, ChunkPlan>,
    /// 这些来源按整件下载，不走分片：主机名或带尾斜杠的发布基址
    whole_file_sources: Vec<String>,
    /// 源健康度，跨文件共享
    health: Arc<SourceHealth>,
}

impl DownloadPlan {
    /// 空计划：每个文件只走自己的地址，不分片
    ///
    /// # 返回值
    ///
    /// 空的下载计划，所有文件只走原地址且不分片
    pub fn new() -> Self {
        Self::default()
    }

    /// 给一个文件登记候选地址
    ///
    /// - `url`: 文件项里的原始地址
    /// - `list`: 本次要尝试的地址，最后一项应是原地址
    pub fn add_candidates(&mut self, url: &str, list: Vec<DownloadCandidate>) {
        if !list.is_empty() {
            self.candidates.insert(url.to_string(), list);
        }
    }

    /// 给一个文件登记分片方案
    ///
    /// - `url`: 文件项里的原始地址
    /// - `plan`: 分片方案
    pub fn add_chunk(&mut self, url: &str, plan: ChunkPlan) {
        self.chunks.insert(url.to_string(), plan);
    }

    /// 这些来源按整件下载
    ///
    /// - `list`: 主机名或带尾斜杠的发布基址
    pub fn set_whole_file_sources(&mut self, list: Vec<String>) {
        self.whole_file_sources = list;
    }

    /// 取某个文件的候选地址；没登记时按原地址单独一条
    ///
    /// - `url`: 文件项里的原始地址
    ///
    /// # 返回值
    ///
    /// 按登记顺序排列的候选地址副本；没登记时返回仅含原地址的一条
    pub fn candidates_for(&self, url: &str) -> Vec<DownloadCandidate> {
        self.candidates.get(url).cloned().unwrap_or_else(|| {
            vec![DownloadCandidate {
                url: url.to_string(),
                source: source_of(url),
            }]
        })
    }

    /// 取某个文件的分片方案
    ///
    /// - `url`: 文件项里的原始地址
    ///
    /// # 返回值
    ///
    /// 已登记的分片方案；没有登记时返回 `None`
    pub fn chunk_for(&self, url: &str) -> Option<&ChunkPlan> {
        self.chunks.get(url)
    }

    /// 这个候选是否应该整件下载
    ///
    /// - `url`: 候选地址
    ///
    /// # 返回值
    ///
    /// 命中整件下载来源时返回 true，否则返回 false；地址无法解析也返回 false
    pub fn is_whole_file(&self, url: &str) -> bool {
        let Ok(parsed) = url::Url::parse(url) else {
            return false;
        };
        let host = parsed.host_str().unwrap_or_default();
        let base = publish_base(url);
        self.whole_file_sources.iter().any(|source| {
            let source = source.trim();
            if source.contains("://") {
                source.ends_with('/')
                    && !base.is_empty()
                    && base
                        .to_ascii_lowercase()
                        .starts_with(&source.to_ascii_lowercase())
            } else {
                host.eq_ignore_ascii_case(source)
            }
        })
    }

    /// 这个源是否已连续失败到上限
    ///
    /// - `source`: 源标识
    ///
    /// # 返回值
    ///
    /// 本轮已放弃该源时返回 true，否则返回 false
    pub fn source_disabled(&self, source: &str) -> bool {
        self.health.is_disabled(source)
    }

    /// 记一次源失败，返回它当前的连续失败数
    ///
    /// - `source`: 源标识
    ///
    /// # 返回值
    ///
    /// 自增后的连续失败数；达到上限时同时把该源标记为已放弃
    pub fn mark_failure(&self, source: &str) -> u32 {
        self.health.fail(source)
    }

    /// 记一次源成功，清掉它的连续失败数
    ///
    /// - `source`: 源标识
    pub fn mark_ok(&self, source: &str) {
        self.health.ok(source);
    }
}

/// 源健康度：按源累计连续失败，成功后清零
#[derive(Debug, Default)]
pub struct SourceHealth {
    /// 连续失败数
    failures: Mutex<HashMap<String, u32>>,
    /// 本轮已放弃的源
    disabled: Mutex<HashSet<String>>,
}

impl SourceHealth {
    /// 记一次失败
    ///
    /// - `source`: 源标识
    ///
    /// # 返回值
    ///
    /// 这个源当前的连续失败数
    pub fn fail(&self, source: &str) -> u32 {
        let mut failures = self.failures.lock().unwrap();
        let count = failures.entry(source.to_string()).or_insert(0);
        *count += 1;
        if *count >= MAX_SOURCE_FAILURES {
            self.disabled.lock().unwrap().insert(source.to_string());
        }
        *count
    }

    /// 记一次成功
    ///
    /// - `source`: 源标识
    pub fn ok(&self, source: &str) {
        self.failures.lock().unwrap().remove(source);
    }

    /// 这个源是否已放弃
    ///
    /// - `source`: 源标识
    ///
    /// # 返回值
    ///
    /// 已被标记为放弃时返回 true，否则返回 false
    pub fn is_disabled(&self, source: &str) -> bool {
        self.disabled.lock().unwrap().contains(source)
    }
}

/// 地址所在的源：协议 + 主机 + 目录
///
/// - `url`: 文件地址
///
/// # 返回值
///
/// 协议、主机、端口与目录组成的源标识；地址无法解析时原样返回输入
pub fn source_of(url: &str) -> String {
    let Ok(parsed) = url::Url::parse(url) else {
        return url.to_string();
    };
    let mut base = format!(
        "{}://{}/",
        parsed.scheme(),
        parsed.host_str().unwrap_or_default()
    );
    if let Some(port) = parsed.port() {
        base = format!(
            "{}://{}:{}/",
            parsed.scheme(),
            parsed.host_str().unwrap_or_default(),
            port
        );
    }
    let path = parsed.path();
    if let Some(index) = path.rfind('/') {
        base.push_str(path[..index + 1].trim_start_matches('/'));
    }
    base
}

/// 从资源地址推出发布根：截到 files/ 之前
///
/// - `url`: 文件地址
///
/// # 返回值
///
/// 发布根；地址里没有 files/ 时为空串
pub fn publish_base(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    match without_query.find("/files/") {
        Some(index) => without_query[..index + 1].to_string(),
        None => String::new(),
    }
}
