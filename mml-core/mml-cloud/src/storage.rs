//! 存储型云同步：把实例配置与存档按文件放到网盘目录（OpenList / OneDrive / Google Drive）。
//!
//! 目录约定（以实例的云端 UUID 为根）：
//! - `/mml/sync/<uuid>/config/index.json`：配置索引，相对路径 → SHA1 与体积
//! - `/mml/sync/<uuid>/config/files/<相对路径>`：配置文件，一个文件一次读写
//! - `/mml/sync/<uuid>/meta.json`：实例名等元数据
//! - `/mml/sync/<uuid>/saves/<name>.zip`：每个存档一整包
//!
//! 存储端没有差异接口，配置按文件逐个比对上传 / 下载，存档仍是整包；两种网盘的
//! 调用形状不同，由 `Backend` 归一，同步逻辑只认这一层。

use std::{collections::BTreeMap, path::Path};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    Error, Quota, Result, archive, google, onedrive,
    openlist::Client,
};

/// 网盘上放云同步数据的根目录
pub const SYNC_ROOT: &str = "/mml/sync";

/// 实例身份文件：始终参与同步，界面不给取消勾选
///
/// 少了它们，另一台电脑拿到的只是一个没有版本、没有加载器、没有图标的空壳。
///
/// # 返回值
///
/// 按 `game.json`、`gui_setting.json`、`icon.png` 的顺序返回三个始终同步的实例身份文件名
pub fn identity_paths() -> [&'static str; 3] {
    ["game.json", "gui_setting.json", "icon.png"]
}

/// 实例同步覆盖的文件与目录，相对实例根目录
///
/// 只收配置与模组；存档由 `saves/` 单独同步。
///
/// # 返回值
///
/// 要同步的相对路径列表；实例身份文件在前，随后是游戏目录下的配置、模组等目录与加载器目录
pub fn config_paths() -> Vec<String> {
    let game = mml_names::names::GAME_DIR;
    // 实例身份文件排在最前：换电脑后要按它们重建版本、加载器、界面设置与图标
    let mut paths: Vec<String> = identity_paths().iter().map(|item| item.to_string()).collect();
    paths.extend(
        [
            "config",
            "defaultconfigs",
            "kubejs",
            "scripts",
            "mods",
            "resourcepacks",
            "datapacks",
            "local",
            "logs",
            "shaderpacks",
            "crash-reports",
            "options.txt",
            "optionsof.txt",
            "servers.dat",
        ]
        .into_iter()
        .map(|item| format!("{game}/{item}")),
    );
    // 加载器与补丁目录在实例根：GTNH 这类整合包换电脑后少了它们起不来
    paths.push("libraries".to_string());
    paths.push("patches".to_string());
    paths
}

/// 云端实例配置的信息
pub struct ConfigFile {
    /// 云端修改时间，RFC3339
    pub time: String,
    /// 全部文件字节数之和
    pub size: u64,
    /// 文件个数
    pub files: u32,
}

/// 一份云端存档
pub struct WorldFile {
    /// 云端存档 UUID，网盘上就是存档目录名
    pub uuid: String,
    /// 存档显示名
    pub name: String,
    /// 云端修改时间，RFC3339
    pub time: String,
    /// 完整包字节数
    pub size: u64,
    /// 历史备份份数
    pub backups: u32,
}

/// 存储型云同步的状态
pub struct Status {
    /// 网盘上是否已经有这份实例的目录
    pub enabled: bool,
    /// 已用字节：实例目录下全部云端文件之和，含配置包、元数据与存档
    pub used: u64,
    /// 网盘总容量，单位字节；没有容量信息时为 0
    pub quota: u64,
    /// 云端配置；还没上传时为空
    pub config: Option<ConfigFile>,
    /// 云端存档，按名字排序
    pub worlds: Vec<WorldFile>,
}

/// 网盘上的配置索引，放在 config/index.json：按相对路径记 SHA1 与体积
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct ConfigIndex {
    /// 最近一次上传时间，RFC3339
    time: String,
    /// 相对路径 → 文件信息
    files: BTreeMap<String, ConfigEntry>,
    /// 内容是不是打包上传的：true 表示在 `bundle/` 下的分片里，false 表示逐文件
    bundle: bool,
    /// 打包分片数；0 表示没有分片（旧版单个 `bundle.zip` 也是 0）
    parts: u32,
}

/// 索引里的一个文件
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct ConfigEntry {
    /// 文件 SHA1
    sha1: String,
    /// 文件字节数
    size: u64,
}

/// 一个云端存档的元数据
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct SaveDoc {
    /// 存档显示名
    name: String,
    /// 已写入的增量包数量，0 表示只有完整包
    revision: u32,
    /// 当前 base.zip 的 SHA1；老数据为空，遇到时按字节比对补上
    sha1: String,
}

/// 网盘上的一份历史备份
pub struct RemoteBackup {
    /// 备份文件名，形如 `<毫秒时间戳>.zip`
    pub name: String,
    /// 备份时间，RFC3339
    pub time: String,
    /// 用户备注，可能是空串
    pub note: String,
    /// 包体字节数
    pub size: u64,
}

/// 一个云端存档
pub struct RemoteSave {
    /// 存档 UUID
    pub uuid: String,
    /// 显示名
    pub name: String,
    /// 增量包数量
    pub revision: u32,
    /// 完整包字节数
    pub size: u64,
    /// 存档目录的修改时间，RFC3339；取不到时为空串
    pub time: String,
    /// 历史备份份数
    pub backups: u32,
}

/// 网盘上的一份实例目录
pub struct RemoteInstance {
    /// 目录名，即云端实例 UUID
    pub uuid: String,
    /// 实例名，取 `meta.json`
    pub name: String,
}

/// 目录里的一项，两种网盘归一后的形状
struct Entry {
    /// 条目名
    name: String,
    /// 是否目录
    dir: bool,
    /// 文件大小，单位字节；目录为 0
    size: u64,
    /// 修改时间，RFC3339；网盘没给时是空串
    modified: String,
}

/// 存储型同步依赖的网盘客户端
pub enum Backend {
    /// OpenList
    Openlist(Client),
    /// OneDrive
    Onedrive(onedrive::Client),
    /// Google Drive
    Google(google::Client),
}

impl Backend {
    /// 该网盘"路径不存在"用的错误键
    fn missing(&self) -> &'static str {
        match self {
            Backend::Openlist(_) => "err.openlistMissing",
            Backend::Onedrive(_) => "err.onedriveMissing",
            Backend::Google(_) => "err.googleMissing",
        }
    }

    /// 这个错误是不是"路径不存在"
    ///
    /// 同步逻辑要区分"目录还没有"与"网络 / 权限出错"：前者当空表，后者必须上抛。
    fn is_missing(&self, error: &Error) -> bool {
        error.key == self.missing()
    }

    async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        match self {
            Backend::Openlist(client) => Ok(client
                .list(path, "")
                .await?
                .nodes
                .into_iter()
                .map(|node| Entry {
                    name: node.name,
                    dir: node.is_dir,
                    size: node.size,
                    modified: node.modified,
                })
                .collect()),
            Backend::Onedrive(client) => Ok(client
                .list(path)
                .await?
                .nodes
                .into_iter()
                .map(|node| Entry {
                    name: node.name,
                    dir: node.is_dir,
                    size: node.size,
                    modified: node.modified,
                })
                .collect()),
            Backend::Google(client) => Ok(client
                .list(path)
                .await?
                .nodes
                .into_iter()
                .map(|node| Entry {
                    name: node.name,
                    dir: node.is_dir,
                    size: node.size,
                    modified: node.modified,
                })
                .collect()),
        }
    }

    async fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        match self {
            Backend::Openlist(client) => client.read(path).await,
            Backend::Onedrive(client) => client.read(path).await,
            Backend::Google(client) => client.read(path).await,
        }
    }

    /// 按指定上限读一个文件。
    ///
    /// 打包上传的配置整包会超过默认上限（256 MiB），读它时把上限抬到包的级别。
    ///
    /// - `path`: 文件路径
    /// - `limit`: 允许的最大字节数
    async fn read_big(&self, path: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        match self {
            Backend::Openlist(client) => {
                let bytes = client.read(path).await?;
                if bytes.as_ref().is_some_and(|bytes| bytes.len() > limit) {
                    return Err(Error::new("err.cloudLimit"));
                }
                Ok(bytes)
            }
            Backend::Onedrive(client) => client.read_with_limit(path, limit).await,
            Backend::Google(client) => client.read_with_limit(path, limit).await,
        }
    }

    async fn put(&self, path: &str, data: Vec<u8>) -> Result<()> {
        match self {
            Backend::Openlist(client) => client.put(path, data).await,
            Backend::Onedrive(client) => client.put(path, data).await,
            Backend::Google(client) => client.put(path, data).await,
        }
    }

    async fn remove(&self, path: &str) -> Result<()> {
        match self {
            Backend::Openlist(client) => client.remove(path).await,
            Backend::Onedrive(client) => client.remove(path).await,
            Backend::Google(client) => client.remove(path).await,
        }
    }

    async fn ensure_dir(&self, path: &str) -> Result<()> {
        match self {
            Backend::Openlist(client) => client.ensure_dir(path).await,
            Backend::Onedrive(client) => client.ensure_dir(path).await,
            Backend::Google(client) => client.ensure_dir(path).await,
        }
    }

    async fn quota(&self) -> Result<Option<Quota>> {
        match self {
            Backend::Openlist(client) => client.quota().await,
            Backend::Onedrive(client) => client.quota().await,
            Backend::Google(client) => client.quota().await,
        }
    }
}

/// 一份网盘上的实例同步目录
pub struct SyncStore {
    /// 已登录的网盘客户端
    backend: Backend,
    /// 实例在网盘上的根路径
    root: String,
    /// 这次会话已经确认存在的目录：网盘建目录要 list 一层再建，逐个文件重来太慢
    dirs: std::sync::Mutex<std::collections::HashSet<String>>,
}

impl SyncStore {
    /// 绑定一份 OpenList 上的实例目录
    ///
    /// - `client`: 已登录的 OpenList 客户端
    /// - `remote`: 云端实例 UUID，作为网盘目录名
    ///
    /// # 返回值
    ///
    /// 绑定到该 OpenList 实例目录的同步存储
    pub fn openlist(client: Client, remote: &str) -> Self {
        Self::new(Backend::Openlist(client), remote)
    }

    /// 绑定一份 OneDrive 上的实例目录
    ///
    /// - `client`: 已登录的 OneDrive 客户端
    /// - `remote`: 云端实例 UUID，作为网盘目录名
    ///
    /// # 返回值
    ///
    /// 绑定到该 OneDrive 实例目录的同步存储
    pub fn onedrive(client: onedrive::Client, remote: &str) -> Self {
        Self::new(Backend::Onedrive(client), remote)
    }

    /// 绑定一份 Google Drive 上的实例目录
    ///
    /// - `client`: 已登录的 Google Drive 客户端
    /// - `remote`: 云端实例 UUID，作为网盘目录名
    ///
    /// # 返回值
    ///
    /// 绑定到该 Google Drive 实例目录的同步存储
    pub fn google(client: google::Client, remote: &str) -> Self {
        Self::new(Backend::Google(client), remote)
    }

    fn new(backend: Backend, remote: &str) -> Self {
        Self {
            backend,
            root: format!("{SYNC_ROOT}/{remote}"),
            dirs: std::sync::Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// 读取同步状态与云端文件列表
    ///
    /// 根目录、`saves`、容量三个请求并发发出：网盘一次往返几百毫秒，串行会拖到几秒。
    ///
    /// # 返回值
    ///
    /// 启用状态、已用容量、配置与存档列表；目录 / 索引 / 存档列表读取失败返回错误，容量读取失败按 0 处理
    pub async fn status(&self) -> Result<Status> {
        let (root, quota, index) = tokio::join!(
            self.backend.list(&self.root),
            self.backend.quota(),
            self.read_config_index()
        );
        let listing = match root {
            Ok(list) => Some(list),
            Err(error) if self.backend.is_missing(&error) => None,
            Err(error) => return Err(error),
        };
        let enabled = listing.is_some();
        let mut used = 0u64;
        for node in listing.into_iter().flatten() {
            if node.dir {
                continue;
            }
            used = used.saturating_add(node.size);
        }
        let config = match index {
            Ok(index) if !index.files.is_empty() => Some(ConfigFile {
                time: index.time.clone(),
                size: index.files.values().map(|item| item.size).sum(),
                files: index.files.len() as u32,
            }),
            Ok(_) => None,
            Err(error) => return Err(error),
        };
        if let Some(item) = &config {
            used = used.saturating_add(item.size);
        }

        let mut worlds = Vec::new();
        if enabled {
            // 存档按目录存放（saves/<uuid>/base.zip），与 put_save_base 的写法保持一致
            for save in self.list_saves().await? {
                used = used.saturating_add(save.size);
                worlds.push(WorldFile {
                    uuid: save.uuid,
                    name: save.name,
                    time: save.time,
                    size: save.size,
                    backups: save.backups,
                });
            }
        }
        worlds.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(Status {
            enabled,
            used,
            quota: quota.ok().flatten().map(|item| item.total).unwrap_or(0),
            config,
            worlds,
        })
    }


    /// 网盘上是否已经有这份实例的目录
    ///
    /// # 返回值
    ///
    /// 目录存在返回 true，不存在返回 false；其它查询失败返回错误
    pub async fn exists(&self) -> Result<bool> {
        match self.backend.list(&self.root).await {
            Ok(_) => Ok(true),
            Err(error) if self.backend.is_missing(&error) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// 上传模组 / 资源包的在线信息
    ///
    /// - `bytes`: 实例在线信息文件的原始内容
    ///
    /// # 返回值
    ///
    /// 上传成功返回空结果；建目录或写入失败时返回错误
    pub async fn put_modinfo(&self, bytes: Vec<u8>) -> Result<()> {
        self.backend.ensure_dir(&self.root).await?;
        self.backend
            .put(&format!("{}/modfileinfo.json", self.root), bytes)
            .await
    }

    /// 读取模组 / 资源包的在线信息
    ///
    /// # 返回值
    ///
    /// 在线信息原文；还没上传过时返回 `None`
    pub async fn read_modinfo(&self) -> Result<Option<Vec<u8>>> {
        self.backend
            .read(&format!("{}/modfileinfo.json", self.root))
            .await
    }

    /// 上传文件清单
    ///
    /// - `files`: 模组与资源包的来源清单
    ///
    /// # 返回值
    ///
    /// 上传成功返回空结果；清单序列化、建目录或写入失败时返回错误
    pub async fn put_files(&self, files: &crate::files::CloudFiles) -> Result<()> {
        self.backend.ensure_dir(&self.root).await?;
        self.backend
            .put(&format!("{}/manifest.json", self.root), files.to_bytes()?)
            .await
    }

    /// 删掉逐文件模式留下的清单。
    ///
    /// 打包上传后模组与资源包都在整包里，旧清单不再更新，留着只会让「模组」页显示过期的条目。
    ///
    /// # 返回值
    ///
    /// 始终返回空结果，清单删除失败也忽略
    pub async fn remove_files(&self) -> Result<()> {
        let _ = self.backend.remove(&format!("{}/manifest.json", self.root)).await;
        Ok(())
    }

    /// 读取文件清单
    ///
    /// # 返回值
    ///
    /// 清单；还没上传过时返回 `None`
    pub async fn read_files(&self) -> Result<Option<crate::files::CloudFiles>> {
        match self
            .backend
            .read(&format!("{}/manifest.json", self.root))
            .await?
        {
            Some(bytes) => Ok(Some(crate::files::CloudFiles::from_bytes(&bytes)?)),
            None => Ok(None),
        }
    }

    /// 上传一个没有在线来源的文件
    ///
    /// - `relative`: 相对实例根目录的路径
    /// - `data`: 文件内容
    ///
    /// # 返回值
    ///
    /// 上传成功返回空结果；路径非法、建目录或写入失败时返回错误
    pub async fn put_stored_file(&self, relative: &str, data: Vec<u8>) -> Result<()> {
        archive::relative_path(relative)?;
        let parent = relative.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
        if !parent.is_empty() {
            self.backend
                .ensure_dir(&format!("{}/files/{parent}", self.root))
                .await?;
        } else {
            self.backend
                .ensure_dir(&format!("{}/files", self.root))
                .await?;
        }
        self.backend
            .put(&format!("{}/files/{relative}", self.root), data)
            .await
    }

    /// 读取一个已上传的文件
    ///
    /// - `relative`: 相对实例根目录的路径
    ///
    /// # 返回值
    ///
    /// 文件内容；不存在时返回 `None`
    pub async fn read_stored_file(&self, relative: &str) -> Result<Option<Vec<u8>>> {
        archive::relative_path(relative)?;
        self.backend
            .read(&format!("{}/files/{relative}", self.root))
            .await
    }

    /// 建立实例目录并写入元数据
    ///
    /// - `name`: 实例名，写进 `meta.json`
    ///
    /// # 返回值
    ///
    /// 创建成功返回空结果；建目录或写入元数据失败时返回错误
    pub async fn create(&self, name: &str) -> Result<()> {
        self.backend.ensure_dir(&self.root).await?;
        self.backend
            .ensure_dir(&format!("{}/saves", self.root))
            .await?;
        self.put_meta(name).await
    }

    /// 配置目录
    fn config_root(&self) -> String {
        format!("{}/config", self.root)
    }

    /// 配置索引路径
    fn config_index(&self) -> String {
        format!("{}/index.json", self.config_root())
    }

    /// 单个配置文件的路径
    fn config_file(&self, relative: &str) -> String {
        format!("{}/files/{relative}", self.config_root())
    }

    /// 把「云端已有、本地还在」的文件并进这次要传的清单。
    ///
    /// 整包必须是完整的，否则这次只选几个文件，换电脑只能拿到这几个；从整包切回
    /// 逐文件时也靠它把云端那些文件补齐成一个个对象。
    ///
    /// - `root`: 本地实例根目录
    /// - `old`: 云端现有索引
    /// - `selected`: 这次选中的清单
    ///
    /// # 返回值
    ///
    /// 合并后的清单；本地已经删掉的文件不会出现
    fn merged_manifest(
        &self,
        root: &Path,
        old: &ConfigIndex,
        selected: crate::Manifest,
    ) -> Result<crate::Manifest> {
        let mut manifest = selected;
        for relative in old.files.keys() {
            if manifest.contains_key(relative) {
                continue;
            }
            let full = root.join(archive::relative_path(relative)?);
            if full.is_file() {
                manifest.insert(relative.clone(), archive::hash_file(&full)?);
            }
        }
        Ok(manifest)
    }

    /// 打包上传的分片目录
    fn config_bundle_dir(&self) -> String {
        format!("{}/bundle", self.config_root())
    }

    /// 第 index 个分片的路径
    fn config_part(&self, index: u32) -> String {
        format!("{}/{}.zip", self.config_bundle_dir(), index)
    }

    /// 旧版单个整包的路径：只用于读，新上传都走分片
    fn config_bundle(&self) -> String {
        format!("{}/bundle.zip", self.config_root())
    }

    /// 读配置索引；还没上传过时返回空索引
    async fn read_config_index(&self) -> Result<ConfigIndex> {
        match self.backend.read(&self.config_index()).await? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
            None => Ok(ConfigIndex::default()),
        }
    }

    /// 写配置索引
    async fn write_config_index(&self, index: &ConfigIndex) -> Result<()> {
        self.backend.ensure_dir(&self.config_root()).await?;
        self.backend
            .put(&self.config_index(), serde_json::to_vec_pretty(index)?)
            .await
    }

    /// 上传一个配置文件
    async fn put_config_file(&self, relative: &str, data: Vec<u8>) -> Result<()> {
        archive::relative_path(relative)?;
        let parent = relative.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
        let dir = if parent.is_empty() {
            format!("{}/files", self.config_root())
        } else {
            format!("{}/files/{parent}", self.config_root())
        };
        // 同一个目录只确认一次：OneDrive 每建一层要 list + POST，几千个文件全做一遍太慢
        let fresh = self
            .dirs
            .lock()
            .map(|mut dirs| dirs.insert(dir.clone()))
            .unwrap_or(true);
        if fresh {
            self.backend.ensure_dir(&dir).await?;
        }
        self.backend.put(&self.config_file(relative), data).await
    }

    /// 上传实例配置：按文件比对，只传变化的那几个
    ///
    /// - `root`: 本地实例根目录
    /// - `paths`: 需要同步的相对路径，可以是目录或单个文件
    /// - `name`: 实例名，写进 meta.json
    ///
    /// # 返回值
    ///
    /// 是否有文件新增、变化或被删除；扫描结果为空返回 `err.cloudMissing`，本地读写或网盘请求失败时返回错误
    pub async fn upload_config(&self, root: &Path, paths: &[&str], name: &str) -> Result<bool> {
        let manifest = archive::scan_paths(root, paths)?;
        if manifest.is_empty() {
            return Err(Error::new("err.cloudMissing"));
        }
        let remote = self.read_config_index().await?;
        let mut index = ConfigIndex {
            time: Utc::now().to_rfc3339(),
            files: BTreeMap::new(),
            bundle: false,
            parts: 0,
        };
        let mut changed = false;
        for (relative, sha1) in &manifest {
            let full = root.join(archive::relative_path(relative)?);
            let size = std::fs::metadata(&full).map(|meta| meta.len()).unwrap_or(0);
            index.files.insert(
                relative.clone(),
                ConfigEntry {
                    sha1: sha1.clone(),
                    size,
                },
            );
            if remote.files.get(relative).map(|item| &item.sha1) == Some(sha1) {
                continue;
            }
            let data = std::fs::read(&full)?;
            self.put_config_file(relative, data).await?;
            changed = true;
        }
        // 云端有、本地没有：从云端删掉
        for relative in remote.files.keys() {
            if manifest.contains_key(relative) {
                continue;
            }
            let _ = self.backend.remove(&self.config_file(relative)).await;
            changed = true;
        }
        self.write_config_index(&index).await?;
        self.put_meta(name).await?;
        for part in 0..remote.parts {
            let _ = self.backend.remove(&self.config_part(part)).await;
        }
        let _ = self.backend.remove(&self.config_bundle()).await;
        Ok(changed)
    }

    /// 只上传选中的文件，云端其它文件保持原样
    ///
    /// - `root`: 本地实例根目录
    /// - `paths`: 选中的相对路径
    /// - `name`: 实例名，写进 meta.json
    ///
    /// # 返回值
    ///
    /// 是否有文件上传；未选路径返回 false，扫描结果为空返回 `err.cloudMissing`，本地读写或网盘请求失败时返回错误
    pub async fn upload_config_selected(
        &self,
        root: &Path,
        paths: &[&str],
        name: &str,
    ) -> Result<bool> {
        self.upload_config_selected_with(root, paths, name, &|_, _, _| {})
            .await
    }

    /// 只上传选中的文件，并把每个文件的进度报出来
    ///
    /// 网盘是逐文件 PUT，几千个文件要跑几分钟，界面需要知道现在传到哪了。
    ///
    /// - `root`: 本地实例根目录
    /// - `paths`: 选中的相对路径
    /// - `name`: 实例名，写进 meta.json
    /// - `progress`: 进度回调，参数是已完成、总数、当前文件
    ///
    /// # 返回值
    ///
    /// 是否有文件上传；未选路径返回 false，扫描结果为空返回 `err.cloudMissing`，本地读写或网盘请求失败时返回错误
    pub async fn upload_config_selected_with(
        &self,
        root: &Path,
        paths: &[&str],
        name: &str,
        progress: &(dyn Fn(u32, u32, &str) + Sync),
    ) -> Result<bool> {
        if paths.is_empty() {
            return Ok(false);
        }
        let selected = archive::scan_paths(root, paths)?;
        if selected.is_empty() {
            return Err(Error::new("err.cloudMissing"));
        }
        let mut index = self.read_config_index().await?;
        // 云端上一份是整包时那些文件在网盘上没有单独对象，这次要一并补传，不能因哈希相同跳过
        let was_bundle = index.bundle;
        let was_parts = index.parts;
        let selected = if was_bundle {
            self.merged_manifest(root, &index, selected)?
        } else {
            selected
        };
        let total = selected.len() as u32;
        // 逐文件上传：索引与内容都不再对应那个整包
        index.bundle = false;
        let mut changed = false;
        for (index_done, (relative, sha1)) in selected.iter().enumerate() {
            progress(index_done as u32 + 1, total, relative);
            let full = root.join(archive::relative_path(relative)?);
            let size = std::fs::metadata(&full).map(|meta| meta.len()).unwrap_or(0);
            if was_bundle || index.files.get(relative).map(|item| &item.sha1) != Some(sha1) {
                let data = std::fs::read(&full)?;
                self.put_config_file(relative, data).await?;
                changed = true;
            }
            index.files.insert(
                relative.clone(),
                ConfigEntry {
                    sha1: sha1.clone(),
                    size,
                },
            );
        }
        index.time = Utc::now().to_rfc3339();
        self.write_config_index(&index).await?;
        self.put_meta(name).await?;
        // 换回逐文件后打包的分片没人用了，留着白占空间
        for part in 0..was_parts {
            let _ = self.backend.remove(&self.config_part(part)).await;
        }
        let _ = self.backend.remove(&self.config_bundle()).await;
        Ok(changed)
    }

    /// 把选中的内容打成 ZIP 分片上传。
    ///
    /// 网盘逐文件 PUT 每个文件一次往返，几千个文件要十几分钟，打包后只有几个请求；
    /// 索引照旧写全，文件树与下载仍按它判断，下载时按索引里的 `Bundle` 取回分片。
    ///
    /// - `root`: 本地实例根目录
    /// - `paths`: 选中的相对路径，目录会展开
    /// - `name`: 实例名，写进 meta.json
    /// - `progress`: 进度回调，参数是已上传片数、总片数、空文件名
    ///
    /// # 返回值
    ///
    /// 内容有变化并重新上传时返回 true
    pub async fn upload_config_packed(
        &self,
        root: &Path,
        paths: &[&str],
        name: &str,
        progress: &(dyn Fn(u32, u32, &str) + Sync),
    ) -> Result<bool> {
        if paths.is_empty() {
            return Ok(false);
        }
        let selected = archive::scan_paths(root, paths)?;
        if selected.is_empty() {
            return Err(Error::new("err.cloudMissing"));
        }
        let old = self.read_config_index().await?;
        let manifest = self.merged_manifest(root, &old, selected)?;
        let total = manifest.len() as u32;
        for (index, relative) in manifest.keys().enumerate() {
            progress(index as u32 + 1, total, relative);
        }
        // 内容没变就不重传几百 MB
        let same = old.bundle
            && old.files.len() == manifest.len()
            && manifest
                .iter()
                .all(|(path, sha1)| old.files.get(path).map(|item| &item.sha1) == Some(sha1));
        if same {
            return Ok(false);
        }
        // 按 SAVE_BATCH 切片：一片一个 zip，几 GB 的实例也不用整包读进内存
        let plan = archive::plan_delta(root, &manifest, &crate::Manifest::new(), crate::SAVE_BATCH)?
            .ok_or_else(|| Error::new("err.cloudMissing"))?;
        let parts = plan.len() as u32;
        let dir = self.config_bundle_dir();
        self.backend.ensure_dir(&dir).await?;
        for index in 0..parts {
            progress(index + 1, parts, "");
            let temp = std::env::temp_dir()
                .join(format!("mml-config-{}-{}.zip", index, uuid::Uuid::new_v4()));
            let packed = (|| {
                plan.pack_to(root, index as usize, &temp)?;
                Ok::<_, Error>(std::fs::read(&temp)?)
            })();
            let _ = std::fs::remove_file(&temp);
            self.backend.put(&self.config_part(index), packed?).await?;
        }
        // 上次片数更多时把多余的删掉，否则下载会把旧内容再盖一遍
        for stale in parts..old.parts {
            let _ = self.backend.remove(&self.config_part(stale)).await;
        }
        let mut index = ConfigIndex {
            time: Utc::now().to_rfc3339(),
            files: BTreeMap::new(),
            bundle: true,
            parts,
        };
        for (relative, sha1) in &manifest {
            let size = std::fs::metadata(root.join(archive::relative_path(relative)?))
                .map(|meta| meta.len())
                .unwrap_or(0);
            index.files.insert(
                relative.clone(),
                ConfigEntry {
                    sha1: sha1.clone(),
                    size,
                },
            );
        }
        self.write_config_index(&index).await?;
        self.put_meta(name).await?;
        Ok(true)
    }

    /// 下载并应用云端配置：按文件取回，只动变化的那几个
    ///
    /// - `root`: 本地实例根目录
    /// - `backup`: 被覆盖文件的备份父目录
    ///
    /// # 返回值
    ///
    /// 是否覆盖或删除了本地文件；云端没有配置索引返回 `err.cloudMissing`，网盘读取或本地写入失败时返回错误
    pub async fn download_config(&self, root: &Path, backup: &Path) -> Result<bool> {
        let index = self.read_config_index().await?;
        if index.files.is_empty() {
            return Err(Error::new("err.cloudMissing"));
        }
        let paths = config_paths();
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let local = archive::scan_paths(root, &refs)?;
        // 只在登记过同步的文件上做删除：没传过的目录不能被云端清单顺手清掉
        let synced = crate::selection::FileSelection::read(root)
            .map(|item| item.synced)
            .unwrap_or_default();
        let backup_dir = backup.join(uuid::Uuid::new_v4().to_string());
        let mut changed = false;
        if index.bundle {
            // 先比清单：内容一样就不必下几百 MB
            let same = index
                .files
                .iter()
                .all(|(path, entry)| local.get(path) == Some(&entry.sha1))
                && local
                    .keys()
                    .all(|path| index.files.contains_key(path) || !synced.contains_key(path));
            if same {
                return Ok(false);
            }
            // 打包上传的：按分片逐片落地，只覆盖包里列出的文件
            let parts: Vec<String> = if index.parts > 0 {
                (0..index.parts).map(|part| self.config_part(part)).collect()
            } else {
                // 旧版是单个 bundle.zip
                vec![self.config_bundle()]
            };
            for (order, path) in parts.iter().enumerate() {
                let bytes = self
                    .backend
                    .read_big(path, crate::MAX_PACKAGE as usize)
                    .await?
                    .ok_or_else(|| Error::new("err.cloudMissing"))?;
                let temp = std::env::temp_dir()
                    .join(format!("mml-config-{order}-{}.zip", uuid::Uuid::new_v4()));
                std::fs::write(&temp, bytes)?;
                let applied = archive::apply_scoped_file(root, &temp, backup);
                let _ = std::fs::remove_file(&temp);
                applied?.ok_or_else(|| Error::new("err.cloudMissing"))?;
            }
            changed = true;
        } else {
            for (relative, entry) in &index.files {
                if local.get(relative) == Some(&entry.sha1) {
                    continue;
                }
                let data = self
                    .backend
                    .read(&self.config_file(relative))
                    .await?
                    .ok_or_else(|| Error::new("err.cloudMissing"))?;
                let full = root.join(archive::relative_path(relative)?);
                if full.is_file() {
                    let target = backup_dir.join(archive::relative_path(relative)?);
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::copy(&full, &target)?;
                }
                if let Some(parent) = full.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&full, data)?;
                changed = true;
            }
        }
        for relative in local.keys() {
            if index.files.contains_key(relative) || !synced.contains_key(relative) {
                continue;
            }
            let full = root.join(archive::relative_path(relative)?);
            if full.is_file() {
                let target = backup_dir.join(archive::relative_path(relative)?);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(&full, &target)?;
                std::fs::remove_file(&full)?;
                changed = true;
            }
        }
        Ok(changed)
    }

    /// 存档目录
    fn save_root(&self) -> String {
        format!("{}/saves", self.root)
    }

    fn save_dir(&self, save: &str) -> String {
        format!("{}/{}", self.save_root(), save)
    }

    /// 一份存档的历史备份目录
    fn backup_dir(&self, save: &str) -> String {
        format!("{}/backup/saves/{save}", self.root)
    }

    /// 读一个存档的元数据，没有时按默认值
    async fn save_doc(&self, save: &str) -> Result<SaveDoc> {
        match self
            .backend
            .read(&format!("{}/save.json", self.save_dir(save)))
            .await?
        {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(SaveDoc::default()),
        }
    }

    /// 这份包和云端当前那份是不是一样。
    ///
    /// 界面在上传前先问一次：内容没变就不必传几百 MB，也不会凭空多出一份历史备份。
    ///
    /// - `save`: 存档 UUID
    /// - `bytes`: 已经打好的完整包
    ///
    /// # 返回值
    ///
    /// 一致时返回 true；云端没有这份存档或没记过哈希时返回 false
    pub async fn base_matches(&self, save: &str, bytes: &[u8]) -> Result<bool> {
        archive::validate_name(save)?;
        let doc = self.save_doc(save).await?;
        Ok(!doc.sha1.is_empty() && doc.sha1.eq_ignore_ascii_case(&crate::sha1(bytes)))
    }

    /// 写入存档的完整包，增量序号清零
    ///
    /// - `save`: 存档 UUID
    /// - `name`: 显示名
    /// - `bytes`: 完整包
    ///
    /// # 返回值
    ///
    /// 写入后的增量序号，完整包恒为 0
    pub async fn put_save_base(&self, save: &str, name: &str, bytes: Vec<u8>) -> Result<u32> {
        archive::validate_name(save)?;
        let dir = self.save_dir(save);
        self.backend.ensure_dir(&dir).await?;
        let mut doc = self.save_doc(save).await?;
        let sha1 = crate::sha1(&bytes);
        // 内容和云端那份一样就什么都不做：重传一遍既费流量，又会凭空多出一份备份
        if !doc.sha1.is_empty() && doc.sha1.eq_ignore_ascii_case(&sha1) {
            return Ok(doc.revision);
        }
        // 覆盖前把旧版本复制一份到 backup/saves/<uuid>/，这就是历史版本
        let old = self
            .backend
            .read_big(&format!("{dir}/base.zip"), crate::MAX_PACKAGE as usize)
            .await
            .ok()
            .flatten();
        if let Some(old) = old {
            // 老数据没记哈希时按字节比对，内容没变同样不留备份
            if old == bytes {
                doc.sha1 = sha1;
                doc.name = name.to_string();
                self.write_save_doc(&dir, &doc).await?;
                return Ok(doc.revision);
            }
            let backup = self.backup_dir(save);
            self.backend.ensure_dir(&backup).await?;
            let stamp = Utc::now().timestamp_millis().to_string();
            self.backend
                .put(&format!("{backup}/{stamp}.zip"), old)
                .await?;
            // 自动留的这份也记一条旁注：备份列表里要显示时间
            let meta = json!({"Time": Utc::now().to_rfc3339(), "Note": ""});
            let _ = self
                .backend
                .put(&format!("{backup}/{stamp}.json"), serde_json::to_vec(&meta)?)
                .await;
        }
        self.backend.put(&format!("{dir}/base.zip"), bytes).await?;
        doc.name = name.to_string();
        doc.revision = 0;
        doc.sha1 = sha1;
        self.write_save_doc(&dir, &doc).await?;
        Ok(0)
    }

    /// 写回存档元数据
    async fn write_save_doc(&self, dir: &str, doc: &SaveDoc) -> Result<()> {
        self.backend
            .put(&format!("{dir}/save.json"), serde_json::to_vec(doc)?)
            .await
    }

    /// 追加一个增量包
    ///
    /// - `save`: 存档 UUID
    /// - `bytes`: 增量包
    ///
    /// # 返回值
    ///
    /// 新写入的增量序号
    pub async fn put_save_delta(&self, save: &str, bytes: Vec<u8>) -> Result<u32> {
        archive::validate_name(save)?;
        let mut doc = self.save_doc(save).await?;
        doc.revision += 1;
        // base.zip 没变，但内容已经被增量改过，哈希不再代表当前内容
        doc.sha1.clear();
        let dir = self.save_dir(save);
        self.backend
            .put(&format!("{dir}/delta-{}.zip", doc.revision), bytes)
            .await?;
        self.backend
            .put(&format!("{dir}/save.json"), serde_json::to_vec(&doc)?)
            .await?;
        Ok(doc.revision)
    }

    /// 列出云端实例下的全部存档
    ///
    /// # 返回值
    ///
    /// 按名字排序的存档列表
    pub async fn list_saves(&self) -> Result<Vec<RemoteSave>> {
        let listing = match self.backend.list(&self.save_root()).await {
            Ok(list) => list,
            Err(error) if self.backend.is_missing(&error) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut list = Vec::new();
        for node in listing {
            if !node.dir {
                continue;
            }
            let doc = self.save_doc(&node.name).await?;
            let size = self
                .backend
                .list(&self.save_dir(&node.name))
                .await
                .map(|files| {
                    files
                        .iter()
                        .find(|file| file.name == "base.zip")
                        .map(|file| file.size)
                        .unwrap_or(0)
                })
                .unwrap_or(0);
            let backups = self
                .backend
                .list(&self.backup_dir(&node.name))
                .await
                .map(|files| {
                    files
                        .iter()
                        .filter(|file| !file.dir && file.name.ends_with(".zip"))
                        .count() as u32
                })
                .unwrap_or(0);
            list.push(RemoteSave {
                uuid: node.name.clone(),
                name: if doc.name.is_empty() {
                    node.name
                } else {
                    doc.name
                },
                revision: doc.revision,
                size,
                time: node.modified,
                backups,
            });
        }
        list.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(list)
    }

    /// 下载存档的完整包
    ///
    /// - `save`: 存档 UUID
    ///
    /// # 返回值
    ///
    /// 完整包字节
    pub async fn pull_save_base(&self, save: &str) -> Result<Vec<u8>> {
        self.backend
            .read(&format!("{}/base.zip", self.save_dir(save)))
            .await?
            .ok_or_else(|| Error::new("err.cloudMissing"))
    }

    /// 下载一个增量包
    ///
    /// - `save`: 存档 UUID
    /// - `revision`: 增量序号，传 0 取最新的
    ///
    /// # 返回值
    ///
    /// 增量包；没有这一版时返回 `None`
    pub async fn pull_save_delta(&self, save: &str, revision: u32) -> Result<Option<Vec<u8>>> {
        let revision = if revision == 0 {
            self.save_doc(save).await?.revision
        } else {
            revision
        };
        if revision == 0 {
            return Ok(None);
        }
        self.backend
            .read(&format!("{}/{}/delta-{revision}.zip", self.save_root(), save))
            .await
    }

    /// 列出一份存档的历史备份。
    ///
    /// - `save`: 存档 UUID
    ///
    /// # 返回值
    ///
    /// 按时间倒序的备份；时间与备注取同名 `.json` 旁注
    pub async fn list_save_backups(&self, save: &str) -> Result<Vec<RemoteBackup>> {
        archive::validate_name(save)?;
        let dir = self.backup_dir(save);
        let listing = match self.backend.list(&dir).await {
            Ok(list) => list,
            Err(error) if self.backend.is_missing(&error) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut list = Vec::new();
        for node in listing {
            if node.dir || !node.name.ends_with(".zip") {
                continue;
            }
            let sidecar = node.name.trim_end_matches(".zip");
            let meta: serde_json::Value = match self
                .backend
                .read(&format!("{dir}/{sidecar}.json"))
                .await?
            {
                Some(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
                None => serde_json::Value::Null,
            };
            let time = meta["Time"].as_str().unwrap_or_default().to_string();
            let note = meta["Note"].as_str().unwrap_or_default().to_string();
            list.push(RemoteBackup {
                name: node.name,
                time: if time.is_empty() { node.modified } else { time },
                note,
                size: node.size,
            });
        }
        // 名字是毫秒时间戳，倒序就是新的在前
        list.sort_by(|left, right| right.name.cmp(&left.name));
        Ok(list)
    }

    /// 把云端当前版本另存成一份历史备份。
    ///
    /// - `save`: 存档 UUID
    /// - `note`: 用户备注，空串表示不写
    ///
    /// # 返回值
    ///
    /// 新建的历史备份信息；云端没有完整包返回 `err.cloudMissing`，参数非法或网盘读写失败时返回错误
    pub async fn put_save_backup_copy(&self, save: &str, note: &str) -> Result<RemoteBackup> {
        archive::validate_name(save)?;
        let bytes = self
            .backend
            .read(&format!("{}/base.zip", self.save_dir(save)))
            .await?
            .ok_or_else(|| Error::new("err.cloudMissing"))?;
        self.put_save_backup(save, bytes, note).await
    }

    /// 上传一份已经打好的备份包。
    ///
    /// - `save`: 存档 UUID
    /// - `bytes`: ZIP 内容
    /// - `note`: 用户备注，空串表示不写
    ///
    /// # 返回值
    ///
    /// 新建的历史备份信息；参数非法或网盘读写失败时返回错误
    pub async fn put_save_backup(
        &self,
        save: &str,
        bytes: Vec<u8>,
        note: &str,
    ) -> Result<RemoteBackup> {
        archive::validate_name(save)?;
        let dir = self.backup_dir(save);
        self.backend.ensure_dir(&dir).await?;
        let size = bytes.len() as u64;
        let stamp = Utc::now().timestamp_millis().to_string();
        let name = format!("{stamp}.zip");
        let time = Utc::now().to_rfc3339();
        self.backend.put(&format!("{dir}/{name}"), bytes).await?;
        let meta = json!({"Time": time, "Note": note});
        self.backend
            .put(&format!("{dir}/{stamp}.json"), serde_json::to_vec(&meta)?)
            .await?;
        Ok(RemoteBackup {
            name,
            time,
            note: note.to_string(),
            size,
        })
    }

    /// 取回一份历史备份。
    ///
    /// - `save`: 存档 UUID
    /// - `name`: 备份文件名
    ///
    /// # 返回值
    ///
    /// ZIP 内容
    pub async fn pull_save_backup(&self, save: &str, name: &str) -> Result<Vec<u8>> {
        archive::validate_name(save)?;
        archive::validate_name(name.trim_end_matches(".zip"))?;
        self.backend
            .read_big(
                &format!("{}/{name}", self.backup_dir(save)),
                crate::MAX_PACKAGE as usize,
            )
            .await?
            .ok_or_else(|| Error::new("err.cloudMissing"))
    }

    /// 删除一份历史备份。
    ///
    /// - `save`: 存档 UUID
    /// - `name`: 备份文件名
    ///
    /// # 返回值
    ///
    /// 成功返回空结果；名称非法或备份删除失败时返回错误，旁注删除失败会被忽略
    pub async fn delete_save_backup(&self, save: &str, name: &str) -> Result<()> {
        archive::validate_name(save)?;
        let stamp = name.trim_end_matches(".zip");
        archive::validate_name(stamp)?;
        let dir = self.backup_dir(save);
        self.backend.remove(&format!("{dir}/{name}")).await?;
        // 旁注一起删，列表里才不会再冒出没有包的条目
        let _ = self
            .backend
            .remove(&format!("{dir}/{stamp}.json"))
            .await;
        Ok(())
    }

    /// 删除一个云端存档
    ///
    /// - `save`: 存档 UUID
    ///
    /// # 返回值
    ///
    /// 成功返回空结果；完整包删除或读取元数据失败时返回错误，增量包、元数据与历史备份删除失败会被忽略
    pub async fn delete_save(&self, save: &str) -> Result<()> {
        self.backend
            .remove(&format!("{}/base.zip", self.save_dir(save)))
            .await?;
        let revision = self.save_doc(save).await?.revision;
        for index in 1..=revision {
            let _ = self
                .backend
                .remove(&format!("{}/{save}/delta-{index}.zip", self.save_root()))
                .await;
        }
        let _ = self
            .backend
            .remove(&format!("{}/save.json", self.save_dir(save)))
            .await;
        // 备份跟着存档一起删：云端已经没有这份存档了，留着的备份也没处可还原
        if let Ok(files) = self.backend.list(&self.backup_dir(save)).await {
            for file in files {
                if !file.dir {
                    let _ = self
                        .backend
                        .remove(&format!("{}/{}", self.backup_dir(save), file.name))
                        .await;
                }
            }
        }
        Ok(())
    }

    /// 删除整个实例的同步目录
    ///
    /// 目录不存在时按成功处理：用户重复点删除不该报错。
    ///
    /// # 返回值
    ///
    /// 成功返回空结果，目录不存在也按成功处理；其它删除失败时返回错误
    pub async fn delete_instance(&self) -> Result<()> {
        match self.backend.remove(&self.root).await {
            Ok(()) => Ok(()),
            Err(error) if self.backend.is_missing(&error) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// 列出网盘上已有的实例目录
    ///
    /// # 返回值
    ///
    /// 按实例名排序的实例列表，`/mml/sync` 不存在时为空列表；根目录列表请求失败时返回错误，元数据读取失败时用目录名作实例名
    pub async fn list_instances(&self) -> Result<Vec<RemoteInstance>> {
        let listing = match self.backend.list(SYNC_ROOT).await {
            Ok(list) => list,
            Err(error) if self.backend.is_missing(&error) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut items = Vec::new();
        for node in listing {
            if !node.dir {
                continue;
            }
            let name = match self
                .backend
                .read(&format!("{SYNC_ROOT}/{}/meta.json", node.name))
                .await
            {
                Ok(Some(bytes)) => serde_json::from_slice::<serde_json::Value>(&bytes)
                    .ok()
                    .and_then(|value| value["Name"].as_str().map(str::to_string))
                    .unwrap_or_else(|| node.name.clone()),
                _ => node.name.clone(),
            };
            items.push(RemoteInstance {
                uuid: node.name,
                name,
            });
        }
        items.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(items)
    }

    async fn put_meta(&self, name: &str) -> Result<()> {
        let meta = serde_json::to_vec(&json!({"Name": name}))?;
        self.backend
            .put(&format!("{}/meta.json", self.root), meta)
            .await
    }
}
