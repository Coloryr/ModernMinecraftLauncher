//! ColoRyMod 百科接口
//!
//! MC 百科（mcmod.cn）的搜索与项目 ID 反查：添加资源 / 添加整合包窗口按百科名字搜索，
//! 也给 CurseForge / Modrinth 的条目反查一个「从 MC百科 打开」的入口。
//!
//! 接口都挂在 `api.coloryr.com` 上，请求体统一是 `{"type": .., "ids": [..]}`：
//! `type = 0` 按 CurseForge 项目 ID 反查，`1` 按 Modrinth 项目 ID 反查，
//! `2` 按名字搜索，此时 `ids` 依次是 搜索词 / 页码 / 保留位 / 游戏版本 / 加载器编号。
//! 业务码 `res = 100` 才算成功，其余按请求失败处理。

use std::collections::HashMap;

use mml_names::i18_items::error_type::{CoreResult, ErrorType};
use serde::Deserialize;

use crate::{get_work_client, http_error, log_request_error, urls};

/// 搜索接口一页的条目数，老服务端不给 `count` 时按它推算总数
const PAGE_SIZE: u64 = 20;

/// findmod 返回的单条百科数据
#[derive(Debug, Deserialize)]
struct McmodItem {
    /// 百科条目 ID
    mcmod_id: i64,
    /// 百科页面名
    mcmod_name: String,
    /// 0 = 模组，1 = 整合包
    #[serde(default)]
    mcmod_type: i32,
    /// CurseForge 页面；旧接口可能给 null
    #[serde(default)]
    curseforge_url: Option<String>,
    /// CurseForge 数值 ID；旧接口可能给 null
    #[serde(default)]
    curseforge_id: Option<String>,
    /// Modrinth 页面；旧接口可能给 null
    #[serde(default)]
    modrinth_url: Option<String>,
    /// Modrinth 项目 ID；旧接口可能给 null
    #[serde(default)]
    modrinth_id: Option<String>,
}

/// findmod 的搜索响应
#[derive(Debug, Deserialize)]
struct McmodList {
    /// 业务码，100 才是成功
    res: i32,
    /// 命中总数；老服务端没有这个字段
    #[serde(default)]
    count: Option<u64>,
    /// 条目，键是百科 ID
    #[serde(default)]
    data: HashMap<String, McmodItem>,
}

/// findmod 按项目 ID 反查的响应
#[derive(Debug, Deserialize)]
struct McmodLookup {
    /// 业务码，100 才是成功
    res: i32,
    /// 请求的项目 ID → 百科条目；查不到是 null
    #[serde(default)]
    data: HashMap<String, Option<McmodItem>>,
}

/// getmcmodgroup 的响应，只取版本列表
#[derive(Debug, Deserialize)]
struct McmodGroup {
    /// 数据部分；老服务端没有这个字段时按空表处理
    #[serde(default)]
    data: McmodGroupData,
}

/// getmcmodgroup 响应里的数据部分
#[derive(Debug, Default, Deserialize)]
struct McmodGroupData {
    /// 支持的游戏版本列表
    #[serde(default)]
    versions: Vec<String>,
}

/// findmod 返回的百科条目，字段已归一成字符串
pub struct McmodObj {
    /// 百科条目 ID
    pub mcmod_id: String,
    /// 百科页面名
    pub mcmod_name: String,
    /// CurseForge 项目 ID，没有时为空串
    pub curseforge_id: String,
    /// CurseForge 页面地址，可能为空串
    pub curseforge_url: String,
    /// Modrinth 项目 ID，没有时为空串
    pub modrinth_id: String,
    /// Modrinth 页面地址，可能为空串
    pub modrinth_url: String,
    /// 百科页面地址
    pub mcmod_url: String,
}

/// 百科搜索的一页结果
pub struct McmodListObj {
    /// 命中总数；老服务端没有总数时按当前页推算
    pub count: u64,
    /// 本页指定百科类型的条目
    pub items: Vec<McmodObj>,
}

/// 取字符串字段并去掉前后空白，空串当作没有
///
/// - `value`: 接口字段，可能缺省或为 null
///
/// # 返回值
///
/// 去掉首尾空白后的文本；原值为空时是空串
fn text_of(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// 原始条目转指定类型的对外结构
///
/// - `item`: findmod 返回的单条数据
/// - `mcmod_type`: 需要的百科类型，0 = 模组，1 = 整合包
///
/// # 返回值
///
/// 类型匹配的条目；其他类型返回 `None`
fn typed_entry(item: McmodItem, mcmod_type: i32) -> Option<McmodObj> {
    if item.mcmod_type != mcmod_type {
        return None;
    }

    let page = if mcmod_type == 1 {
        urls::MCMOD_MODPACK
    } else {
        urls::MCMOD_CLASS
    };
    Some(McmodObj {
        mcmod_id: item.mcmod_id.to_string(),
        mcmod_name: item.mcmod_name,
        curseforge_id: text_of(item.curseforge_id.as_deref()),
        curseforge_url: text_of(item.curseforge_url.as_deref()),
        modrinth_id: text_of(item.modrinth_id.as_deref()),
        modrinth_url: text_of(item.modrinth_url.as_deref()),
        mcmod_url: format!("{}{}.html", page, item.mcmod_id),
    })
}

/// 原始条目转模组对外结构
///
/// - `item`: findmod 返回的单条数据
///
/// # 返回值
///
/// 模组条目；整合包条目返回 `None`
fn mod_entry(item: McmodItem) -> Option<McmodObj> {
    typed_entry(item, 0)
}

/// 业务码不是成功时构造的错误
///
/// - `res`: 接口返回的业务码，100 表示成功
///
/// # 返回值
///
/// 带接口地址的 HttpError，文案里保留业务码便于对照服务端
fn res_error(res: i32) -> ErrorType {
    let err = http_error(
        format!("业务码 {res}"),
        urls::COLORYR_FINDMOD.to_string(),
        None,
    );
    log_request_error(&err);
    err
}

/// 按名字搜索百科条目
///
/// - `filter`: 搜索词，空串表示不限
/// - `page`: 页码，从 0 开始
/// - `version`: 游戏版本，空串表示不限
/// - `loader`: 加载器编号，0 = 任意，1 = Forge，2 = Fabric，3 = Quilt，4 = NeoForge
///
/// # 返回值
///
/// 本页模组条目与命中总数；接口失败或业务码不是 100 时返回错误
pub async fn search(
    filter: &str,
    page: u32,
    version: &str,
    loader: i32,
) -> CoreResult<McmodListObj> {
    search_page(filter, page, version, loader, 0).await
}

/// 按名字搜索百科里的整合包条目
///
/// findmod 的搜索响应会混入模组，这里只保留 `mcmod_type = 1` 的整合包。
///
/// - `filter`: 搜索词，空串表示不限
/// - `page`: 页码，从 0 开始
/// - `version`: 游戏版本，空串表示不限
/// - `loader`: 加载器编号，0 = 任意，1 = Forge，2 = Fabric，3 = Quilt，4 = NeoForge
///
/// # 返回值
///
/// 本页整合包条目与接口给出的命中总数；接口失败或业务码不是 100 时返回错误
pub async fn search_modpacks(
    filter: &str,
    page: u32,
    version: &str,
    loader: i32,
) -> CoreResult<McmodListObj> {
    search_page(filter, page, version, loader, 1).await
}

/// 请求一页 findmod 搜索并按百科类型过滤
///
/// - `filter`: 搜索词，空串表示不限
/// - `page`: 页码，从 0 开始
/// - `version`: 游戏版本，空串表示不限
/// - `loader`: 加载器编号，0 = 任意，1 = Forge，2 = Fabric，3 = Quilt，4 = NeoForge
/// - `mcmod_type`: 需要的百科类型，0 = 模组，1 = 整合包
///
/// # 返回值
///
/// 过滤后的本页条目与接口命中总数；接口失败或业务码不是 100 时返回错误
async fn search_page(
    filter: &str,
    page: u32,
    version: &str,
    loader: i32,
    mcmod_type: i32,
) -> CoreResult<McmodListObj> {
    let ids = vec![
        filter.to_string(),
        page.to_string(),
        String::new(),
        version.to_string(),
        loader.to_string(),
    ];
    // mcmod_type 需要新版服务端才会在 SQL 里过滤；旧版服务端忽略它，下面仍按类型再滤一遍
    let body = serde_json::json!({ "type": 2, "ids": ids, "mcmod_type": mcmod_type });

    let list: McmodList = get_work_client()
        .post_json_get_json(urls::COLORYR_FINDMOD, &body)
        .await?;
    if list.res != 100 {
        return Err(res_error(list.res));
    }

    let items: Vec<McmodObj> = list
        .data
        .into_values()
        .filter_map(|item| typed_entry(item, mcmod_type))
        .collect();
    // 老服务端没有 count，用当前页兜底，至少首屏能显示
    let count = match list.count {
        Some(count) if count > 0 => count,
        _ => page as u64 * PAGE_SIZE + items.len() as u64,
    };

    Ok(McmodListObj { count, items })
}

/// 按 CurseForge / Modrinth 项目 ID 反查百科条目
///
/// - `kind`: 项目来源，0 = CurseForge，1 = Modrinth
/// - `ids`: 项目 ID 列表，一页最多 20 个，请求体不会超过服务端的 500 字节限制
///
/// # 返回值
///
/// 项目 ID → 百科条目；`kind` 非法或列表为空时不发请求，返回空表
pub async fn lookup(kind: u8, ids: Vec<String>) -> CoreResult<HashMap<String, McmodObj>> {
    if ids.is_empty() || kind > 1 {
        return Ok(HashMap::new());
    }

    let body = serde_json::json!({ "type": kind, "ids": ids });
    let list: McmodLookup = get_work_client()
        .post_json_get_json(urls::COLORYR_FINDMOD, &body)
        .await?;
    if list.res != 100 {
        return Err(res_error(list.res));
    }

    let mut out = HashMap::new();
    for (key, item) in list.data {
        let Some(entry) = item.and_then(mod_entry) else {
            continue;
        };
        out.insert(key, entry);
    }

    Ok(out)
}

/// 获取百科支持的游戏版本列表
///
/// # 返回值
///
/// 版本字符串列表；接口不可用时返回对应错误
pub async fn versions() -> CoreResult<Vec<String>> {
    let group: McmodGroup = get_work_client()
        .post_json_get_json(urls::COLORYR_GROUPMOD, &serde_json::json!({}))
        .await?;

    Ok(group.data.versions)
}
