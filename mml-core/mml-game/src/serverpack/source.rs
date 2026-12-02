//! 清单源选择与拉取
//!
//! 候选顺序：本地 `server.json` 的 Sources → `server.json.old` 的 Sources →
//! 实例设置里手动追加的来源 → 实例网址。手动来源只追加，清单自带的源永远在前。
//!
//! `server_info.json` 只是加速项：它的 Sha1 与本地清单一致时不再下载清单。

use std::path::Path;

use mml_base::{
    hash_helper::{HashType, gen_hash},
    serialize_tools,
};
use mml_names::i18_items::error_type::{CoreResult, DataNotFoundData, ErrorType};
use url::Url;

use crate::{
    add_game::{normalize_server_pack_url, server_pack_base_url},
    launcher::instance_setting_obj::InstanceSettingObj,
};

use super::serverpack_obj::{ServerInfoObj, ServerPackObj};

/// 一次拉取的结果
#[derive(Debug, Clone)]
pub struct FetchedPack {
    /// 实际使用的清单地址
    pub manifest_url: String,
    /// 发布目录地址，末尾不带斜杠
    pub base_url: String,
    /// 清单；`unchanged` 为 true 时是本地那份
    pub pack: ServerPackObj,
    /// 同目录的 `server_info.json`，可能没有
    pub info: Option<ServerInfoObj>,
    /// 清单没变：命中 `server_info.Sha1`，或下载内容与本地逐字节相同
    pub unchanged: bool,
}

/// 拼候选清单地址
///
/// - `instance_url`: 实例设置的服务器网址，可能是发布目录或清单地址
/// - `manual`: 实例设置里手动追加的来源
/// - `local`: 本地 `server.json`
/// - `old`: 本地 `server.json.old`
///
/// # 返回值
///
/// 去重后的清单地址，顺序即优先级；没有可用地址时为空表
pub fn candidate_sources(
    instance_url: Option<&str>,
    manual: &[String],
    local: Option<&ServerPackObj>,
    old: Option<&ServerPackObj>,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |value: &str| {
        if let Some(url) = normalize_source(value)
            && !out.contains(&url)
        {
            out.push(url);
        }
    };
    for pack in [local, old].into_iter().flatten() {
        for item in pack.sync_sources() {
            push(item);
        }
    }
    for item in manual {
        push(item);
    }
    if let Some(value) = instance_url {
        push(value);
    }
    out
}

/// 规整一个候选来源
///
/// 相对地址与非 http(s) 地址一律跳过；末尾不是 `server.json` 时按发布目录补上。
///
/// - `value`: 原始来源
///
/// # 返回值
///
/// 可用的清单地址；非法时返回 `None`
fn normalize_source(value: &str) -> Option<String> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return None;
    }
    let url = normalize_server_pack_url(text).ok()?;
    Url::parse(&url).ok()?;
    Some(url)
}

/// 与清单同目录的 `server_info.json` 地址
///
/// - `manifest_url`: 已规整的清单地址
fn info_url(manifest_url: &str) -> String {
    format!(
        "{}/{}",
        server_pack_base_url(manifest_url),
        mml_names::names::SERVER_INFO_FILE
    )
}

/// 取 `server_info.json`；取不到或格式不对时返回 `None`
///
/// - `manifest_url`: 清单地址
async fn fetch_info(manifest_url: &str) -> Option<ServerInfoObj> {
    let data = mml_net::get_work_client()
        .get_bytes(&info_url(manifest_url))
        .await
        .ok()?;
    serialize_tools::json_from_bytes::<ServerInfoObj>(&data).ok()
}

/// 下载并解析一份清单，同时把相对地址按清单地址补全
///
/// - `manifest_url`: 已规整的清单地址
///
/// # 返回值
///
/// 清单与可选的 `server_info.json`
async fn fetch_manifest(
    manifest_url: &str,
) -> CoreResult<(ServerPackObj, Option<ServerInfoObj>)> {
    let client = mml_net::get_work_client();
    let info = fetch_info(manifest_url).await;
    let data = client.get_bytes(manifest_url).await?;
    let mut pack = serialize_tools::json_from_bytes::<ServerPackObj>(&data)?;
    resolve_pack_urls(&mut pack, manifest_url);
    Ok((pack, info))
}

/// 从单个地址拉清单
///
/// 添加实例的预览与真正导入共用这一趟；不读本地清单，也不做快速判断。
///
/// - `url`: 发布目录或清单地址
///
/// # 返回值
///
/// 见 `FetchedPack`；地址为空或清单解析失败返回对应错误
pub async fn fetch_pack_from(url: &str) -> CoreResult<FetchedPack> {
    let manifest_url = normalize_server_pack_url(url)?;
    let (mut pack, info) = fetch_manifest(&manifest_url).await?;
    let base_url = server_pack_base_url(&manifest_url);
    pack.source_base = base_url.clone();
    pack.pack_version_info = pack.display_version(info.as_ref());
    Ok(FetchedPack {
        base_url,
        manifest_url,
        pack,
        info,
        unchanged: false,
    })
}

impl InstanceSettingObj {
    /// 按实例的候选源拉清单，并做 `server_info` 快速判断
    ///
    /// - `force`: 为 true 时忽略快速判断，总是下载清单
    ///
    /// # 返回值
    ///
    /// 见 `FetchedPack`；没有可用来源或全部失败时返回对应错误
    pub async fn fetch_sync_pack(&self, force: bool) -> CoreResult<FetchedPack> {
        let local_path = self.get_server_pack_file();
        let local_pack = read_pack(&local_path);
        let old_pack = read_pack(&self.get_server_pack_old_file());
        let candidates = candidate_sources(
            self.server_url.as_deref(),
            &self.server_sources,
            local_pack.as_ref(),
            old_pack.as_ref(),
        );
        if candidates.is_empty() {
            return Err(ErrorType::DataNotFound(DataNotFoundData::Url));
        }
        let local_bytes = std::fs::read(&local_path).ok();
        let local_sha1 = local_bytes
            .as_ref()
            .map(|bytes| gen_hash(HashType::Sha1, bytes));
        let client = mml_net::get_work_client();
        let mut last: Option<ErrorType> = None;
        // 清单字节没变、但包版本换了：仍要跑一次同步，让一次更新按版本重新生效
        let version_changed = |pack: &ServerPackObj| {
            let version = pack.pack_version_info.trim();
            !version.is_empty() && !version.eq_ignore_ascii_case(self.applied_pack_version().trim())
        };

        for url in candidates {
            let info = fetch_info(&url).await;
            if !force
                && let (Some(sha1), Some(local)) = (info.as_ref().and_then(|i| i.valid_sha1()), &local_sha1)
                && sha1.eq_ignore_ascii_case(local)
                && let Some(mut pack) = local_pack.clone()
            {
                pack.source_base = server_pack_base_url(&url);
                pack.pack_version_info = pack.display_version(info.as_ref());
                let unchanged = !version_changed(&pack);
                return Ok(FetchedPack {
                    base_url: pack.source_base.clone(),
                    manifest_url: url,
                    pack,
                    info,
                    unchanged,
                });
            }

            match client.get_bytes(&url).await {
                Ok(data) => {
                    if !force && local_bytes.as_deref() == Some(data.as_slice())
                        && let Some(mut pack) = local_pack.clone()
                    {
                        pack.source_base = server_pack_base_url(&url);
                        pack.pack_version_info = pack.display_version(info.as_ref());
                        let unchanged = !version_changed(&pack);
                        return Ok(FetchedPack {
                            base_url: pack.source_base.clone(),
                            manifest_url: url,
                            pack,
                            info,
                            unchanged,
                        });
                    }
                    let mut pack = serialize_tools::json_from_bytes::<ServerPackObj>(&data)?;
                    resolve_pack_urls(&mut pack, &url);
                    pack.source_base = server_pack_base_url(&url);
                    pack.pack_version_info = pack.display_version(info.as_ref());
                    return Ok(FetchedPack {
                        base_url: pack.source_base.clone(),
                        manifest_url: url,
                        pack,
                        info,
                        unchanged: false,
                    });
                }
                Err(err) => last = Some(err),
            }
        }

        Err(last.unwrap_or(ErrorType::DownloadFileFail))
    }
}

/// 读一份本地清单
///
/// - `file`: 清单路径
///
/// # 返回值
///
/// 能解析时返回清单，否则 `None`
fn read_pack(file: &Path) -> Option<ServerPackObj> {
    serialize_tools::json_from_file::<ServerPackObj>(file).ok()
}

/// 把清单里的相对地址按清单地址补全
///
/// - `pack`: 清单
/// - `manifest_url`: 清单地址
fn resolve_pack_urls(pack: &mut ServerPackObj, manifest_url: &str) {
    let Ok(base) = Url::parse(manifest_url) else {
        return;
    };
    for item in &mut pack.online_list {
        item.url = item.url.as_deref().and_then(|url| resolve_url(&base, url));
    }
    for item in &mut pack.archive_list {
        item.url = item.url.as_deref().and_then(|url| resolve_url(&base, url));
    }
    if let Some(base_item) = &mut pack.base {
        base_item.url = resolve_url(&base, &base_item.url).unwrap_or_default();
    }
}

/// 相对地址按清单地址解析
///
/// - `base`: 清单地址
/// - `url`: 条目里的地址
///
/// # 返回值
///
/// 绝对地址；空地址返回 `None`
fn resolve_url(base: &Url, url: &str) -> Option<String> {
    let value = url.trim();
    if value.is_empty() {
        return None;
    }
    if value.contains("://") {
        return Some(value.to_string());
    }
    base.join(value).ok().map(|item| item.to_string())
}