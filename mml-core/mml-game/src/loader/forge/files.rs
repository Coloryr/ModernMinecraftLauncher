//! 实例设置上的 Forge 下载入口，把实例的加载器版本转给运行库构建

use super::*;

impl InstanceSettingObj {
    /// 获取 Forge 下载项目
    ///
    /// # 返回值
    ///
    /// 返回加载器与安装器各自的下载项列表；下载或解析失败返回对应错误
    pub async fn get_forge_libs(&self) -> CoreResult<ForgeGetFilesObj> {
        let Some(loader_version) = self.loader_version.as_ref() else {
            return Err(ErrorType::InstanceLoaderVersionMissing);
        };
        get_forge_libs(
            &self.version,
            loader_version,
            self.loader == LoaderType::NeoForge,
            self.loader == LoaderType::Cleanroom,
        )
        .await
    }

    /// 创建 Forge 安装器下载项目
    ///
    /// - `hash`: 是否联网获取文件哈希
    ///
    /// # 返回值
    ///
    /// 返回下载项
    pub async fn build_forge_installer(&self, hash: bool) -> FileItemObj {
        // 这些 build_* 返回的是下载项本身，没有加载器版本时给空串，由下载失败暴露问题
        let loader_version = self.loader_version.clone().unwrap_or_default();
        build_forge_installer(&self.version, &loader_version, hash).await
    }

    /// 创建 Forge universal 包下载项目
    ///
    /// - `hash`: 是否联网获取文件哈希
    ///
    /// # 返回值
    ///
    /// 返回下载项
    pub async fn build_forge_universal(&self, hash: bool) -> FileItemObj {
        let loader_version = self.loader_version.clone().unwrap_or_default();
        build_forge_universal(&self.version, &loader_version, hash).await
    }

    /// 创建 Forge client 包下载项目
    ///
    /// - `hash`: 是否联网获取文件哈希
    ///
    /// # 返回值
    ///
    /// 返回下载项
    pub async fn build_forge_client(&self, hash: bool) -> FileItemObj {
        let loader_version = self.loader_version.clone().unwrap_or_default();
        build_forge_client(&self.version, &loader_version, hash).await
    }
}
