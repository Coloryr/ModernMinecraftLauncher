//! frpc 客户端：按平台自动下载、管理进程、收集日志并识别外网地址。
//!
//! NATFRP / OpenFRP 的下载信息由 mml-net 对应模块给出；自定义来源走 GitHub 发布包，
//! 失败时依次尝试镜像。frpc 和自己启动的游戏一样是独立进程，关大厅要能收掉。

use super::model::LobbyModel;
use crate::{
    dtos::{
        LobbyFrpAccountDto, LobbyFrpCreateDto, LobbyFrpDto, LobbyFrpNodeDto, LobbyTunnelDto,
    },
    err_keys,
};
use mml_base::file_item::{FileHash, FileItemObj, LaterRun};
use mml_names::i18_items::error_type::ErrorType;
use mml_net::sakurafrp_api::{
    NODE_FLAG_CREATABLE, NODE_FLAG_HTTP, NODE_FLAG_PUBLIC_GAME, SakuraFrpCreateTunnelArg,
};
use serde::Deserialize;
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

/// 日志最多保留的行数，界面只显示最近这一段
const LOG_LINES: usize = 400;
/// 下载上限，frpc 发布包远小于这个值
const DOWNLOAD_LIMIT: u64 = 128 * 1024 * 1024;

/// GitHub 上 frp 的最新发布信息
const FRP_LATEST: &str = "https://api.github.com/repos/fatedier/frp/releases/latest";
/// GitHub 下载镜像前缀，直连失败时依次尝试
const FRP_MIRRORS: [&str; 2] = ["https://ghfast.top/", "https://gh-proxy.com/"];

/// 正在运行的 frpc
pub(super) struct FrpProcess {
    /// 子进程，停止时直接结束
    child: Child,
    /// 启动来源：natfrp / openfrp / custom
    pub(super) kind: String,
}

/// GitHub 发布信息里用得到的字段
#[derive(Deserialize)]
struct Release {
    /// 发布包列表
    assets: Vec<ReleaseAsset>,
}

/// 一个发布包
#[derive(Deserialize)]
struct ReleaseAsset {
    /// 文件名，用来挑出当前平台的包
    name: String,
    /// 下载地址
    browser_download_url: String,
}

/// 一个 frpc 下载来源
struct Source {
    /// 依次尝试的下载地址
    urls: Vec<String>,
    /// 校验方式；上游没给时是 FileHash::None
    hash: FileHash,
}

/// 当前平台在 frpc 发布包名里的标识，如 windows_amd64
///
/// # 返回值
///
/// 不支持的平台返回 err.lobbyPlatform
fn platform() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Ok("windows_amd64"),
        ("windows", "aarch64") => Ok("windows_arm64"),
        ("linux", "x86_64") => Ok("linux_amd64"),
        ("linux", "aarch64") => Ok("linux_arm64"),
        ("macos", "x86_64") => Ok("darwin_amd64"),
        ("macos", "aarch64") => Ok("darwin_arm64"),
        ("freebsd", "x86_64") => Ok("freebsd_amd64"),
        ("freebsd", "aarch64") => Ok("freebsd_arm64"),
        _ => Err(err_keys::LOBBY_PLATFORM.into()),
    }
}

/// frpc 的安装目录
///
/// 按平台和来源分开存：运行目录被同步 / 复制到别的系统时，不会拿到另一套架构的 frpc。
///
/// - platform: 平台标识，见 [`platform`]
/// - kind: 启动来源
///
/// # 返回值
///
/// 运行目录下的 frpc/<平台>/<来源>；没配置运行目录时返回 None
fn folder(platform: &str, kind: &str) -> Option<PathBuf> {
    Some(
        crate::gui_config::dir()?
            .join("frpc")
            .join(platform)
            .join(kind),
    )
}

/// frpc 可执行文件路径
///
/// - platform: 平台标识
/// - kind: 启动来源
///
/// # 返回值
///
/// 该平台该来源的 frpc 路径；没配置运行目录时返回 None
fn executable(platform: &str, kind: &str) -> Option<PathBuf> {
    Some(folder(platform, kind)?.join(if cfg!(windows) { "frpc.exe" } else { "frpc" }))
}

/// 确保 frpc 已就位，没有就下载并解包
///
/// - model: 大厅模型，下载进度写进它的视图
/// - kind: 启动来源
///
/// # 返回值
///
/// frpc 可执行文件路径；平台不支持、下载、校验或解包失败返回错误
pub(super) async fn ensure(model: &Arc<LobbyModel>, kind: &str) -> Result<PathBuf, String> {
    let platform = platform()?;
    let exe = executable(platform, kind).ok_or(err_keys::LOBBY_CLOSED)?;
    if exe.is_file() {
        return Ok(exe);
    }
    let source = source(kind).await?;
    download(model, platform, kind, source, &exe).await?;
    Ok(exe)
}

/// 取某个来源的 frpc 下载信息
///
/// - kind: 启动来源
///
/// # 返回值
///
/// 见 Source；未知来源、平台不支持或接口失败返回错误
async fn source(kind: &str) -> Result<Source, String> {
    match kind {
        "natfrp" => {
            let item = mml_net::sakurafrp_api::build_download_item()
                .await
                .map_err(|e| e.to_string())?;
            Ok(Source {
                urls: vec![item.url],
                hash: item.hash,
            })
        }
        "openfrp" => {
            let item = mml_net::openfrp_api::build_download_item()
                .await
                .map_err(|e| e.to_string())?;
            Ok(Source {
                urls: vec![item.url],
                hash: item.hash,
            })
        }
        "custom" => github_source().await,
        _ => Err(err_keys::LOBBY_FRP.into()),
    }
}

/// 从 GitHub 最新发布里挑当前平台的 frpc 包
///
/// # 返回值
///
/// 直连与镜像地址；接口失败、找不到对应包返回 err.lobbyFrp
async fn github_source() -> Result<Source, String> {
    let platform = platform()?;
    let client = mml_net::get_work_client();
    let release: Release = client
        .get(FRP_LATEST)
        .await
        .map_err(|_| err_keys::LOBBY_FRP.to_string())?
        .error_for_status()
        .map_err(|_| err_keys::LOBBY_FRP.to_string())?
        .json()
        .await
        .map_err(|_| err_keys::LOBBY_FRP.to_string())?;
    let asset = release
        .assets
        .iter()
        .find(|asset| {
            asset.name.contains(platform)
                && (asset.name.ends_with(".zip") || asset.name.ends_with(".tar.gz"))
        })
        .ok_or_else(|| err_keys::LOBBY_FRP.to_string())?;
    let mut urls = vec![asset.browser_download_url.clone()];
    for mirror in FRP_MIRRORS {
        urls.push(format!("{mirror}{}", asset.browser_download_url));
    }
    Ok(Source {
        urls,
        hash: FileHash::None,
    })
}

/// 下载并解包 frpc
///
/// - model: 大厅模型，进度写进它的视图
/// - kind: 启动来源
/// - source: 下载信息
/// - exe: 解包后要落到的可执行文件路径
///
/// # 返回值
///
/// 落盘并校验通过返回 Ok(())；取消、超限、校验或解包失败返回错误
async fn download(
    model: &Arc<LobbyModel>,
    platform: &str,
    kind: &str,
    source: Source,
    exe: &Path,
) -> Result<(), String> {
    {
        let mut state = model.frp_download.lock().unwrap();
        state.0 = true;
        state.1 = 0;
    }
    let work = async {
        let client = mml_net::get_work_client();
        let mut failure = err_keys::LOBBY_FRP.to_string();
        for url in &source.urls {
            let Ok(response) = client.get(url).await else {
                continue;
            };
            let Ok(mut response) = response.error_for_status() else {
                continue;
            };
            let total = response.content_length().unwrap_or(0);
            let mut bytes: Vec<u8> = Vec::new();
            let mut failed = false;
            while let Ok(Some(chunk)) = response.chunk().await {
                if bytes.len() as u64 + chunk.len() as u64 > DOWNLOAD_LIMIT {
                    failed = true;
                    break;
                }
                bytes.extend_from_slice(&chunk);
                if total > 0 {
                    model.frp_download.lock().unwrap().1 =
                        ((bytes.len() as u64 * 100 / total).min(100)) as u32;
                }
            }
            if failed || bytes.is_empty() {
                continue;
            }
            match verify(&source.hash, &bytes, platform, kind) {
                Ok(true) => {}
                Ok(false) => {
                    failure = err_keys::LOBBY_FRP.to_string();
                    continue;
                }
                Err(error) => {
                    failure = error;
                    continue;
                }
            }
            let exe = exe.to_path_buf();
            let unpacked =
                tauri::async_runtime::spawn_blocking(move || unpack(&bytes, &exe))
                    .await
                    .map_err(|e| e.to_string())?;
            match unpacked {
                Ok(()) => return Ok(()),
                Err(error) => failure = error,
            }
        }
        Err(failure)
    };
    let result = tokio::select! {
        _ = model.cancel.cancelled() => Err(err_keys::LOBBY_CLOSED.into()),
        result = tokio::time::timeout(std::time::Duration::from_secs(180), work) => {
            result.unwrap_or_else(|_| Err(err_keys::LOBBY_FRP.to_string()))
        }
    };
    model.frp_download.lock().unwrap().0 = false;
    result
}

/// 按上游给的哈希校验下载内容
///
/// - hash: 校验方式，FileHash::None 或空值视为不校验
/// - bytes: 下载到的字节
/// - kind: 启动来源，决定临时文件放哪
///
/// # 返回值
///
/// 校验通过返回 Ok(true)；不通过为 Ok(false)；写临时文件失败返回错误
fn verify(hash: &FileHash, bytes: &[u8], platform: &str, kind: &str) -> Result<bool, String> {
    if hash.is_empty() {
        return Ok(true);
    }
    let folder = folder(platform, kind).ok_or(err_keys::LOBBY_CLOSED)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let temp = folder.join("download.tmp");
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    let item = FileItemObj {
        name: String::new(),
        file: temp.clone(),
        url: String::new(),
        hash: hash.clone(),
        later: LaterRun::None,
    };
    let ok = item.check_hash();
    let _ = std::fs::remove_file(&temp);
    Ok(ok)
}

/// 解包下载到的 frpc 发布包
///
/// - bytes: 压缩包内容
/// - exe: 可执行文件最终位置
///
/// # 返回值
///
/// 解出 frpc 返回 Ok(())；格式不认识、条目超限或找不到 frpc 返回错误
fn unpack(bytes: &[u8], exe: &Path) -> Result<(), String> {
    let folder = exe.parent().ok_or(err_keys::LOBBY_FRP)?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let temp = exe.with_extension("tmp");
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
        for entry in archive.entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            if !entry.header().entry_type().is_file() || entry.size() > DOWNLOAD_LIMIT {
                continue;
            }
            let path = entry.path().map_err(|e| e.to_string())?.into_owned();
            if !is_frpc(&path) {
                continue;
            }
            write_entry(&mut entry, &temp)?;
            return finish(&temp, exe);
        }
    } else {
        let mut archive =
            zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            if entry.is_dir() || entry.size() > DOWNLOAD_LIMIT {
                continue;
            }
            let name = entry.name().map_err(|e| e.to_string())?.to_string();
            if !is_frpc(Path::new(&name)) {
                continue;
            }
            let mut data = Vec::new();
            entry.read_to_end(&mut data).map_err(|e| e.to_string())?;
            std::fs::write(&temp, data).map_err(|e| e.to_string())?;
            return finish(&temp, exe);
        }
    }
    Err(err_keys::LOBBY_FRP.into())
}

/// 条目是不是 frpc 本体
///
/// - path: 压缩包里的条目路径
fn is_frpc(path: &Path) -> bool {
    let name = if cfg!(windows) { "frpc.exe" } else { "frpc" };
    path.file_name()
        .and_then(|item| item.to_str())
        .is_some_and(|item| item.eq_ignore_ascii_case(name))
}

/// 把一个条目写到临时文件
///
/// - entry: 压缩包里的文件条目
/// - temp: 临时文件路径
fn write_entry(entry: &mut impl Read, temp: &Path) -> Result<(), String> {
    let mut data = Vec::new();
    entry
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    std::fs::write(temp, data).map_err(|e| e.to_string())
}

/// 把临时文件换成正式的可执行文件
///
/// - temp: 刚写好的临时文件
/// - exe: 最终路径
fn finish(temp: &Path, exe: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(temp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    std::fs::rename(temp, exe).map_err(|e| e.to_string())
}

/// 是否有 frpc 在跑，退出的进程顺手回收
///
/// - model: 大厅模型
///
/// # 返回值
///
/// 有进程活着返回 true
pub(super) fn alive(model: &LobbyModel) -> bool {
    let mut guard = model.frp.lock().unwrap();
    let exited = guard
        .as_mut()
        .is_some_and(|process| matches!(process.child.try_wait(), Ok(Some(_))));
    if exited {
        guard.take();
    }
    guard.is_some()
}

/// frpc 的启动方式
enum Launch {
    /// 写一份配置，用 `-c` 启动
    Config(String),
    /// OpenFrp 简易启动：`-u <用户密钥> -p <隧道 id>`
    Simple {
        /// 用户密钥，取自用户信息接口
        user: String,
        /// 隧道 id，可同时传多个，用逗号分隔
        proxy: String,
    },
}

/// 获取某个平台的隧道列表
///
/// - kind: natfrp / openfrp
/// - credential: NATFRP 访问密钥或 OpenFRP 登录凭据
///
/// # 返回值
///
/// 隧道列表；凭据为空、接口失败返回错误
pub(super) async fn tunnels(
    kind: &str,
    credential: &str,
) -> Result<Vec<LobbyTunnelDto>, String> {
    if credential.trim().is_empty() {
        return Err(err_keys::LOBBY_FRP.to_string());
    }
    match kind {
        "natfrp" => {
            let list = mml_net::sakurafrp_api::get_channel(credential)
                .await
                .map_err(|e| e.to_string())?;
            Ok(list
                .into_iter()
                .map(|channel| LobbyTunnelDto {
                    id: channel.id.to_string(),
                    name: channel.name,
                    kind: channel.c_type,
                    remote: channel.remote,
                    local: String::new(),
                })
                .collect())
        }
        "openfrp" => {
            let list = mml_net::openfrp_api::get_user_proxies(credential)
                .await
                .map_err(|e| e.to_string())?;
            Ok(list
                .data
                .list
                .into_iter()
                .map(|proxy| LobbyTunnelDto {
                    id: proxy.id.to_string(),
                    name: proxy.proxy_name,
                    kind: proxy.proxy_type,
                    remote: proxy.connect_address,
                    local: format!("{}:{}", proxy.local_ip, proxy.local_port),
                })
                .collect())
        }
        _ => Err(err_keys::LOBBY_FRP.into()),
    }
}

/// 节点 frpc 服务端口，延迟检测连的就是它
const NODE_PORT: u16 = 7000;

/// 检测一批节点地址的延迟
///
/// 对每个地址做一次到 frpc 服务端口的 TCP 连接，取握手耗时；连不上返回 0。
///
/// - hosts: 节点地址列表，顺序与返回值一一对应
///
/// # 返回值
///
/// 每个地址的延迟，单位毫秒；0 表示超时或连不上
pub(super) async fn ping(hosts: &[String]) -> Vec<u32> {
    let mut tasks = Vec::with_capacity(hosts.len());
    for host in hosts {
        let host = host.clone();
        tasks.push(tokio::spawn(async move { ping_one(&host).await }));
    }
    let mut result = Vec::with_capacity(tasks.len());
    for task in tasks {
        result.push(task.await.unwrap_or(0));
    }
    result
}

/// 检测单个节点的延迟
///
/// - host: 节点地址
///
/// # 返回值
///
/// 握手耗时，单位毫秒；超时或连不上返回 0
async fn ping_one(host: &str) -> u32 {
    if host.trim().is_empty() {
        return 0;
    }
    let start = std::time::Instant::now();
    let connect = tokio::net::TcpStream::connect((host, NODE_PORT));
    if tokio::time::timeout(std::time::Duration::from_secs(2), connect)
        .await
        .is_ok_and(|result| result.is_ok())
    {
        start.elapsed().as_millis().min(u32::MAX as u128) as u32
    } else {
        0
    }
}

/// 获取 NATFRP 账户信息
///
/// 用户组等级决定能建哪些 VIP 节点，隧道数上限用来提前拦下超额创建。
///
/// - credential: NATFRP 访问密钥
///
/// # 返回值
///
/// 账户信息；凭据为空或接口失败返回错误
pub(super) async fn account(credential: &str) -> Result<LobbyFrpAccountDto, String> {
    if credential.trim().is_empty() {
        return Err(err_keys::LOBBY_FRP.into());
    }
    let info = mml_net::sakurafrp_api::get_user_info(credential)
        .await
        .map_err(platform_error)?;
    Ok(LobbyFrpAccountDto {
        name: info.name,
        group: info.group.name,
        level: info.group.level,
        max_tunnels: info.tunnels,
    })
}

/// 获取 NATFRP 节点列表
///
/// - credential: NATFRP 访问密钥
///
/// # 返回值
///
/// 节点列表，节点能不能建隧道、能不能穿透公开游戏由平台给的标记位决定；
/// 凭据为空或接口失败返回错误
pub(super) async fn nodes(credential: &str) -> Result<Vec<LobbyFrpNodeDto>, String> {
    if credential.trim().is_empty() {
        return Err(err_keys::LOBBY_FRP.into());
    }
    let list = mml_net::sakurafrp_api::get_nodes(credential)
        .await
        .map_err(platform_error)?;
    Ok(list
        .into_iter()
        .map(|item| LobbyFrpNodeDto {
            id: item.id,
            name: item.node.name,
            host: item.node.host,
            vip: item.node.vip,
            description: item.node.description,
            creatable: item.node.flag & NODE_FLAG_CREATABLE != 0,
            public_game: item.node.flag & NODE_FLAG_PUBLIC_GAME != 0,
            // 文档把「允许 HTTP」写成 0b11，两位都要有才算放行
            http: item.node.flag & NODE_FLAG_HTTP
                == NODE_FLAG_HTTP,
        })
        .collect())
}

/// 创建一条 NATFRP 隧道
///
/// 隧道建在平台的账户里，之后在隧道列表里点「映射」启动 frpc；节点是否适合公开游戏
/// 由调用方按节点标记位先筛过一遍，这里只做参数校验，平台会再校验一次。
///
/// - credential: NATFRP 访问密钥
/// - request: 隧道参数
///
/// # 返回值
///
/// 创建后重新拉到的隧道列表；凭据为空、参数不合法或平台拒绝时返回错误
pub(super) async fn create(
    credential: &str,
    request: &LobbyFrpCreateDto,
) -> Result<Vec<LobbyTunnelDto>, String> {
    let name = request.name.trim();
    let kind = request.kind.trim();
    let http = matches!(kind, "http" | "https");
    let local_ip = if request.local_ip.trim().is_empty() {
        "127.0.0.1"
    } else {
        request.local_ip.trim()
    };
    if credential.trim().is_empty()
        || name.is_empty()
        || request.node <= 0
        || !(1..=65535).contains(&request.local_port)
        || (http && request.remote.trim().is_empty())
    {
        return Err(err_keys::LOBBY_FRP_CREATE_FORM.into());
    }
    mml_net::sakurafrp_api::create_tunnel(
        credential,
        &SakuraFrpCreateTunnelArg {
            name,
            c_type: kind,
            node: request.node,
            local_ip,
            local_port: request.local_port,
            remote: if http { request.remote.trim() } else { "" },
            note: request.note.trim(),
        },
    )
    .await
    .map_err(platform_error)?;
    tunnels("natfrp", credential).await
}

/// 网络层错误转成界面文案
///
/// 平台把拒绝原因写在响应体里，如「访问密钥无效」「隧道数量已达上限」，那才是用户
/// 唯一看得懂的一句；连接阶段的失败没有平台说明，退回内核错误文本。
///
/// - error: 网络层返回的错误
///
/// # 返回值
///
/// 可以直接显示的错误文本
fn platform_error(error: ErrorType) -> String {
    match error {
        ErrorType::HttpError(data) if data.status.is_some() && !data.error.is_empty() => data.error,
        other => other.to_string(),
    }
}

/// 映射一条隧道：取启动参数，自动下载 frpc 后拉起
///
/// - model: 大厅模型
/// - kind: natfrp / openfrp
/// - credential: NATFRP 访问密钥或 OpenFRP 登录凭据
/// - tunnel: 隧道 id
///
/// # 返回值
///
/// 进程已拉起返回 Ok(())；已有进程、凭据或 id 非法、取配置失败返回错误
pub(super) async fn map(
    model: &Arc<LobbyModel>,
    kind: &str,
    credential: &str,
    tunnel: &str,
) -> Result<(), String> {
    if alive(model) {
        return Err(err_keys::LOBBY_FRP_BUSY.into());
    }
    let (launch, address) = prepare(kind, credential, tunnel).await?;
    start_with(model, kind, launch, address).await
}

/// 取一条隧道的启动方式与外网地址
///
/// - kind: natfrp / openfrp
/// - credential: 平台凭据
/// - tunnel: 隧道 id
///
/// # 返回值
///
/// 启动方式与识别到的外网地址；接口失败或找不到隧道返回错误
async fn prepare(
    kind: &str,
    credential: &str,
    tunnel: &str,
) -> Result<(Launch, String), String> {
    if credential.trim().is_empty() {
        return Err(err_keys::LOBBY_FRP.to_string());
    }
    match kind {
        "natfrp" => {
            let id: i32 = tunnel
                .parse()
                .map_err(|_| err_keys::LOBBY_FRP.to_string())?;
            let version = mml_net::sakurafrp_api::get_download()
                .await
                .map_err(|e| e.to_string())?
                .frpc
                .ver;
            let config = mml_net::sakurafrp_api::get_channel_config(credential, id, &version)
                .await
                .map_err(|e| e.to_string())?;
            if config.trim().is_empty() {
                return Err(err_keys::LOBBY_FRP.into());
            }
            let remote = mml_net::sakurafrp_api::get_channel(credential)
                .await
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|channel| channel.id == id)
                .map(|channel| channel.remote)
                .unwrap_or_default();
            Ok((Launch::Config(config), remote))
        }
        "openfrp" => {
            let id: i64 = tunnel
                .parse()
                .map_err(|_| err_keys::LOBBY_FRP.to_string())?;
            let user = mml_net::openfrp_api::get_user_info(credential)
                .await
                .map_err(|e| e.to_string())?
                .data
                .token;
            if user.is_empty() {
                return Err(err_keys::LOBBY_FRP.into());
            }
            let address = mml_net::openfrp_api::get_user_proxies(credential)
                .await
                .map_err(|e| e.to_string())?
                .data
                .list
                .into_iter()
                .find(|proxy| proxy.id == id)
                .map(|proxy| proxy.connect_address)
                .unwrap_or_default();
            Ok((
                Launch::Simple {
                    user,
                    proxy: tunnel.to_string(),
                },
                address,
            ))
        }
        _ => Err(err_keys::LOBBY_FRP.into()),
    }
}

/// 启动自定义来源：配置文本写盘后拉起
///
/// - model: 大厅模型
/// - kind: 启动来源，固定 custom
/// - config: frpc 配置文本
///
/// # 返回值
///
/// 进程已拉起返回 Ok(())；已有进程、配置为空或启动失败返回错误
pub(super) async fn start(
    model: &Arc<LobbyModel>,
    kind: &str,
    config: &str,
) -> Result<(), String> {
    if alive(model) {
        return Err(err_keys::LOBBY_FRP_BUSY.into());
    }
    if kind != "custom" {
        return Err(err_keys::LOBBY_FRP_TUNNEL.into());
    }
    let config = config.trim();
    if config.is_empty() {
        return Err(err_keys::LOBBY_FRP_CONFIG.into());
    }
    start_with(
        model,
        kind,
        Launch::Config(config.to_string()),
        address_of(config),
    )
    .await
}

/// 按启动方式补齐 frpc 并拉起进程
///
/// - model: 大厅模型
/// - kind: 启动来源
/// - launch: 启动方式
/// - candidate: 外网地址，看到启动成功才对外公布
///
/// # 返回值
///
/// 进程已拉起返回 Ok(())；下载、写配置或拉起失败返回错误
async fn start_with(
    model: &Arc<LobbyModel>,
    kind: &str,
    launch: Launch,
    candidate: String,
) -> Result<(), String> {
    let exe = ensure(model, kind).await?;
    let folder = exe.parent().ok_or(err_keys::LOBBY_FRP)?.to_path_buf();
    let args = match launch {
        Launch::Config(config) => {
            let ini = config
                .lines()
                .any(|line| line.trim_start().starts_with("[common]"));
            let path = folder.join(if ini { "frpc.ini" } else { "frpc.toml" });
            std::fs::write(&path, config).map_err(|e| e.to_string())?;
            vec![
                "-c".to_string(),
                path.to_string_lossy().into_owned(),
            ]
        }
        Launch::Simple { user, proxy } => vec![
            "-u".to_string(),
            user,
            "-p".to_string(),
            proxy,
        ],
    };
    spawn(model, kind, &exe, &folder, &args, candidate)
}

/// 拉起 frpc 并挂上日志读取
///
/// - model: 大厅模型
/// - kind: 启动来源
/// - exe: frpc 可执行文件
/// - folder: frpc 工作目录
/// - args: 命令行参数
/// - candidate: 外网地址，看到启动成功才对外公布
fn spawn(
    model: &Arc<LobbyModel>,
    kind: &str,
    exe: &Path,
    folder: &Path,
    args: &[String],
    candidate: String,
) -> Result<(), String> {
    let mut command = Command::new(exe);
    command
        .args(args)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().map_err(|_| err_keys::LOBBY_FRP.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    model.frp_log.lock().unwrap().clear();
    model.frp_address.lock().unwrap().clear();
    let candidate = Arc::new(candidate);
    for stream in [
        stdout.map(|stream| Box::new(stream) as Box<dyn Read + Send>),
        stderr.map(|stream| Box::new(stream) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        pump(
            stream,
            model.frp_log.clone(),
            model.frp_address.clone(),
            candidate.clone(),
        );
    }
    *model.frp.lock().unwrap() = Some(FrpProcess {
        child,
        kind: kind.to_string(),
    });
    Ok(())
}

/// 持续读一路输出，写进日志并识别外网地址
///
/// - stream: frpc 的 stdout 或 stderr
/// - log: 共享日志缓冲
/// - address: 共享外网地址
/// - candidate: 从配置推出来的地址，看到启动成功后写入
fn pump(
    stream: Box<dyn Read + Send>,
    log: Arc<Mutex<VecDeque<String>>>,
    address: Arc<Mutex<String>>,
    candidate: Arc<String>,
) {
    std::thread::spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines().map_while(Result::ok) {
            if !candidate.is_empty() && line.contains("start proxy success") {
                let mut guard = address.lock().unwrap();
                if guard.is_empty() {
                    *guard = candidate.as_ref().clone();
                }
            }
            let mut guard = log.lock().unwrap();
            if guard.len() >= LOG_LINES {
                guard.pop_front();
            }
            guard.push_back(line);
        }
    });
}

/// 停止 frpc，日志与外网地址保留
///
/// - model: 大厅模型
pub(super) fn stop(model: &LobbyModel) {
    if let Some(mut process) = model.frp.lock().unwrap().take() {
        let _ = process.child.kill();
        let _ = process.child.wait();
    }
}

/// 组装 frpc 的运行快照
///
/// - model: 大厅模型
///
/// # 返回值
///
/// 见 LobbyFrpDto
pub(super) fn dto(model: &LobbyModel) -> LobbyFrpDto {
    let running = alive(model);
    let (downloading, download_percent) = *model.frp_download.lock().unwrap();
    let kind = model
        .frp
        .lock()
        .unwrap()
        .as_ref()
        .map(|process| process.kind.clone())
        .unwrap_or_default();
    LobbyFrpDto {
        running,
        kind,
        address: model.frp_address.lock().unwrap().clone(),
        log: model.frp_log.lock().unwrap().iter().cloned().collect(),
        downloading,
        download_percent,
    }
}

/// 从 frpc 配置里推出对外可用的地址
///
/// HTTP / HTTPS 隧道用 customDomains 里的域名，TCP / UDP 用服务器地址加远程端口。
/// 同时认 TOML 与 INI 两套键名，只取第一处非空值。
///
/// - config: frpc 配置文本
///
/// # 返回值
///
/// 推不出时为空串
fn address_of(config: &str) -> String {
    let mut server = String::new();
    let mut domain = String::new();
    let mut port = String::new();
    for raw in config.lines() {
        let line = raw.split(['#', ';']).next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = unquote(key.trim());
        let value = value.trim();
        match key.as_str() {
            "serverAddr" | "server_addr" => set_once(&mut server, unquote(value)),
            "remotePort" | "remote_port" => set_once(&mut port, unquote(value)),
            "customDomains" | "custom_domains" => {
                if domain.is_empty() {
                    domain = first_domain(value);
                }
            }
            _ => {}
        }
    }
    if !domain.is_empty() {
        return domain;
    }
    if !port.is_empty() && !server.is_empty() {
        return format!("{server}:{port}");
    }
    String::new()
}

/// 只在目标为空时写入
///
/// - slot: 目标字符串
/// - value: 候选值
fn set_once(slot: &mut String, value: String) {
    if slot.is_empty() && !value.is_empty() {
        *slot = value;
    }
}

/// 去掉值两侧的引号与空白
///
/// - value: 配置里的原始值
fn unquote(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string()
}

/// 取域名列表里的第一个域名
///
/// - value: TOML 数组或 INI 的逗号分隔列表
fn first_domain(value: &str) -> String {
    value
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(unquote)
        .find(|item| !item.is_empty())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "../../../tests/unit/windows_lobby_frp_tests.rs"]
mod tests;
