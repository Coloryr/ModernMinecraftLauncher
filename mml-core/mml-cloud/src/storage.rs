//! 存储型云同步：把实例配置与存档打成 zip 直接放到网盘目录（OpenList / OneDrive）。
//!
//! 目录约定（以实例的云端 UUID 为根）：
//! - `/mml/sync/<uuid>/config.zip`：实例配置整包
//! - `/mml/sync/<uuid>/meta.json`：实例名等元数据
//! - `/mml/sync/<uuid>/saves/<name>.zip`：每个存档一整包
//!
//! 与 MML 协议的差异：存储端没有清单与差异接口，这里按整包上传 / 下载。
//! 两种网盘的调用形状不一样，由 `Backend` 归一，同步逻辑只认这一层。

use std::path::Path;

use serde_json::json;

use crate::{
    Error, Quota, Result, archive, onedrive,
    openlist::Client,
};

/// 网盘上放云同步数据的根目录
pub const SYNC_ROOT: &str = "/mml/sync";

/// 实例同步覆盖的文件与目录，相对实例根目录
///
/// 只收配置与模组；存档由 `saves/` 单独同步。
pub fn config_paths() -> Vec<String> {
    let game = mml_names::names::GAME_DIR;
    // game.json 也上传：换电脑后要按它重建 game version / loader
    // 实例元数据也跟配置一起走：换电脑后要按它重建版本、加载器、界面设置与图标
    let mut paths = vec![
        "game.json".to_string(),
        "gui_setting.json".to_string(),
        "icon.png".to_string(),
    ];
    paths.extend(
        [
            "config",
            "defaultconfigs",
            "kubejs",
            "scripts",
            "mods",
            "resourcepacks",
            "options.txt",
            "optionsof.txt",
            "servers.dat",
        ]
        .into_iter()
        .map(|item| format!("{game}/{item}")),
    );
    paths
}

/// 云端实例配置的信息
pub struct ConfigFile {
    /// 云端修改时间，RFC3339
    pub time: String,
    /// 压缩包字节数
    pub size: u64,
}

/// 一份云端存档
pub struct WorldFile {
    /// 存档目录名
    pub name: String,
    /// 云端修改时间，RFC3339
    pub time: String,
    /// 压缩包字节数
    pub size: u64,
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
}

impl Backend {
    /// 该网盘"路径不存在"用的错误键
    fn missing(&self) -> &'static str {
        match self {
            Backend::Openlist(_) => "err.openlistMissing",
            Backend::Onedrive(_) => "err.onedriveMissing",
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
        }
    }

    async fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        match self {
            Backend::Openlist(client) => client.read(path).await,
            Backend::Onedrive(client) => client.read(path).await,
        }
    }

    async fn put(&self, path: &str, data: Vec<u8>) -> Result<()> {
        match self {
            Backend::Openlist(client) => client.put(path, data).await,
            Backend::Onedrive(client) => client.put(path, data).await,
        }
    }

    async fn remove(&self, path: &str) -> Result<()> {
        match self {
            Backend::Openlist(client) => client.remove(path).await,
            Backend::Onedrive(client) => client.remove(path).await,
        }
    }

    async fn ensure_dir(&self, path: &str) -> Result<()> {
        match self {
            Backend::Openlist(client) => client.ensure_dir(path).await,
            Backend::Onedrive(client) => client.ensure_dir(path).await,
        }
    }

    async fn quota(&self) -> Result<Option<Quota>> {
        match self {
            Backend::Openlist(client) => client.quota().await,
            Backend::Onedrive(client) => client.quota().await,
        }
    }
}

/// 一份网盘上的实例同步目录
pub struct SyncStore {
    /// 已登录的网盘客户端
    backend: Backend,
    /// 实例在网盘上的根路径
    root: String,
}

impl SyncStore {
    /// 绑定一份 OpenList 上的实例目录
    ///
    /// - `client`: 已登录的 OpenList 客户端
    /// - `remote`: 云端实例 UUID，作为网盘目录名
    pub fn openlist(client: Client, remote: &str) -> Self {
        Self::new(Backend::Openlist(client), remote)
    }

    /// 绑定一份 OneDrive 上的实例目录
    ///
    /// - `client`: 已登录的 OneDrive 客户端
    /// - `remote`: 云端实例 UUID，作为网盘目录名
    pub fn onedrive(client: onedrive::Client, remote: &str) -> Self {
        Self::new(Backend::Onedrive(client), remote)
    }

    fn new(backend: Backend, remote: &str) -> Self {
        Self {
            backend,
            root: format!("{SYNC_ROOT}/{remote}"),
        }
    }

    /// 读取同步状态与云端文件列表
    ///
    /// 根目录、`saves`、容量三个请求并发发出：网盘一次往返几百毫秒，串行会拖到几秒。
    pub async fn status(&self) -> Result<Status> {
        let saves = format!("{}/saves", self.root);
        let (root, list, quota) = tokio::join!(
            self.backend.list(&self.root),
            self.backend.list(&saves),
            self.backend.quota()
        );
        let listing = match root {
            Ok(list) => Some(list),
            Err(error) if self.backend.is_missing(&error) => None,
            Err(error) => return Err(error),
        };
        let enabled = listing.is_some();
        let mut config = None;
        let mut used = 0u64;
        for node in listing.into_iter().flatten() {
            if node.dir {
                continue;
            }
            used = used.saturating_add(node.size);
            if node.name == "config.zip" {
                config = Some(ConfigFile {
                    time: node.modified,
                    size: node.size,
                });
            }
        }

        let mut worlds = Vec::new();
        if enabled {
            // 只有目录不存在才算没有存档，网络与权限错误必须交给调用方
            match list {
                Ok(list) => {
                    for node in list {
                        if node.dir {
                            continue;
                        }
                        used = used.saturating_add(node.size);
                        let Some(name) = node.name.strip_suffix(".zip") else {
                            continue;
                        };
                        worlds.push(WorldFile {
                            name: name.to_string(),
                            time: node.modified,
                            size: node.size,
                        });
                    }
                }
                Err(error) if self.backend.is_missing(&error) => {}
                Err(error) => return Err(error),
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
    pub async fn put_files(&self, files: &crate::files::CloudFiles) -> Result<()> {
        self.backend.ensure_dir(&self.root).await?;
        self.backend
            .put(&format!("{}/manifest.json", self.root), files.to_bytes()?)
            .await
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
    pub async fn create(&self, name: &str) -> Result<()> {
        self.backend.ensure_dir(&self.root).await?;
        self.backend
            .ensure_dir(&format!("{}/saves", self.root))
            .await?;
        self.put_meta(name).await
    }

    /// 上传实例配置整包
    ///
    /// - `root`: 本地实例根目录
    /// - `paths`: 需要同步的相对路径，可以是目录或单个文件
    /// - `name`: 实例名，写进 `meta.json`
    pub async fn upload_config(&self, root: &Path, paths: &[&str], name: &str) -> Result<bool> {
        let manifest = archive::scan_paths(root, paths)?;
        if manifest.is_empty() {
            return Err(Error::new("err.cloudMissing"));
        }
        let bytes = archive::zip_manifest(root, &manifest)?;
        self.backend.ensure_dir(&self.root).await?;
        self.backend
            .ensure_dir(&format!("{}/saves", self.root))
            .await?;
        self.backend
            .put(&format!("{}/config.zip", self.root), bytes)
            .await?;
        self.put_meta(name).await?;
        Ok(true)
    }

    /// 只上传选中的文件，云端其它文件保持原样
    ///
    /// 网盘只有整包：先取回现有 `config.zip` 展开，把选中的本地文件覆盖进去，
    /// 再整包上传；云端还没有配置时按选中内容新建。
    ///
    /// - `root`: 本地实例根目录
    /// - `paths`: 选中的相对路径
    /// - `name`: 实例名，写进 `meta.json`
    pub async fn upload_config_selected(
        &self,
        root: &Path,
        paths: &[&str],
        name: &str,
    ) -> Result<bool> {
        if paths.is_empty() {
            return Ok(false);
        }
        let selected = archive::scan_paths(root, paths)?;
        if selected.is_empty() {
            return Err(Error::new("err.cloudMissing"));
        }
        let package = match self.backend.read(&format!("{}/config.zip", self.root)).await? {
            Some(bytes) => {
                // 云端那份要先落成文件才能合并；两个目录分开，扫描时不带备份
                let staged = std::env::temp_dir().join(format!("mml-cloud-{}", uuid::Uuid::new_v4()));
                let backup = std::env::temp_dir().join(format!("mml-cloud-backup-{}", uuid::Uuid::new_v4()));
                let result = (|| -> Result<Vec<u8>> {
                    archive::apply_scoped(&staged, &bytes, &backup)?;
                    for (relative, _) in &selected {
                        let target = staged.join(archive::relative_path(relative)?);
                        if let Some(parent) = target.parent() {
                            std::fs::create_dir_all(parent)?;
                        }
                        std::fs::copy(root.join(archive::relative_path(relative)?), &target)?;
                    }
                    let manifest = archive::scan(&staged)?;
                    archive::zip_manifest(&staged, &manifest)
                })();
                let _ = std::fs::remove_dir_all(&staged);
                let _ = std::fs::remove_dir_all(&backup);
                result?
            }
            None => archive::zip_manifest(root, &selected)?,
        };
        self.backend.ensure_dir(&self.root).await?;
        self.backend
            .ensure_dir(&format!("{}/saves", self.root))
            .await?;
        self.backend
            .put(&format!("{}/config.zip", self.root), package)
            .await?;
        self.put_meta(name).await?;
        Ok(true)
    }

    /// 下载并应用实例配置整包
    ///
    /// - `root`: 本地实例根目录
    /// - `backup`: 被覆盖文件的备份父目录
    pub async fn download_config(&self, root: &Path, backup: &Path) -> Result<bool> {
        let bytes = self
            .backend
            .read(&format!("{}/config.zip", self.root))
            .await?
            .ok_or_else(|| Error::new("err.cloudMissing"))?;
        archive::apply_scoped(root, &bytes, backup)?;
        Ok(true)
    }

    /// 上传一个存档整包
    ///
    /// - `dir`: 本地存档目录
    /// - `name`: 存档目录名，同时作为云端 zip 文件名
    pub async fn upload_world(&self, dir: &Path, name: &str) -> Result<bool> {
        archive::validate_name(name)?;
        if !dir.is_dir() {
            return Err(Error::new("err.cloudMissing"));
        }
        let manifest = archive::scan(dir)?;
        let bytes = archive::zip_manifest(dir, &manifest)?;
        self.backend
            .ensure_dir(&format!("{}/saves", self.root))
            .await?;
        self.backend
            .put(&format!("{}/saves/{name}.zip", self.root), bytes)
            .await?;
        Ok(true)
    }

    /// 下载并应用一个存档整包
    ///
    /// - `dir`: 本地存档目录
    /// - `backup`: 被覆盖文件的备份父目录
    /// - `name`: 存档目录名
    pub async fn download_world(&self, dir: &Path, backup: &Path, name: &str) -> Result<bool> {
        archive::validate_name(name)?;
        let bytes = self
            .backend
            .read(&format!("{}/saves/{name}.zip", self.root))
            .await?
            .ok_or_else(|| Error::new("err.cloudMissing"))?;
        archive::apply_scoped(dir, &bytes, backup)?;
        Ok(true)
    }

    /// 删除云端的一个存档整包
    ///
    /// - `name`: 存档目录名
    pub async fn delete_world(&self, name: &str) -> Result<()> {
        archive::validate_name(name)?;
        self.backend
            .remove(&format!("{}/saves/{name}.zip", self.root))
            .await
    }

    /// 列出网盘上已有的实例目录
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
