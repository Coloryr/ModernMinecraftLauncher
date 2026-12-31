//! 把自定义加载器转成 MultiMC / Prism 能读取的 custom patch
//!
//! 自定义加载器的 loader.jar 自带 version.json 与 install_profile.json；MMC 没有对应的标准组件，
//! 把其中的主类、参数与运行库写成 patches/*.json，并带一份配对组件，导入后不用再安装加载器。

use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Seek},
};

use mml_base::serialize_tools;
use mml_names::{
    i18_items::error_type::{CoreResult, DataNotFoundData, ErrorType},
    names,
};
use serde_json::{json, Value};

use crate::{
    error::{archive_read_err, serializer_err},
    game_libraries::local_lib_name,
    launcher::instance_setting_obj::InstanceSettingObj,
    loader::{
        forge_install_obj::ForgeInstallObj,
        forge_launch_obj::ForgeLaunchObj,
        LoaderType,
    },
};

/// 自定义加载器写进 mmc-pack.json、也用作 patch 文件名的组件 UID
pub const CUSTOM_LOADER_UID: &str = "com.coloryr.mml.customloader";

/// 一个自定义加载器 patch：组件表字段、补丁 JSON 和随包携带的本地库
pub struct CustomLoaderPatch {
    /// mmc-pack.json 里的组件版本
    pub version: String,
    /// patches 下的补丁 JSON
    pub data: Vec<u8>,
    /// 实例根 libraries 下的本地库文件：文件名、内容
    pub local_libraries: Vec<(String, Vec<u8>)>,
}

/// 为自定义加载器生成 MMC patch；不是自定义加载器返回 None
///
/// - 读取 loader.jar 的 version.json 与 install_profile.json，主类、参数和运行库写进 patch。
/// - 没有下载地址的内嵌运行库一并解出来，用 MMC 的 MMC-hint: local 引用。
///
/// 返回值：可选的 patch；loader.jar 缺失或内容不合法时返回读取错误。
pub fn custom_loader_patch(game: &InstanceSettingObj) -> CoreResult<Option<CustomLoaderPatch>> {
    if game.loader != LoaderType::Custom {
        return Ok(None);
    }

    let mut file = File::open(game.get_loader_file()).map_err(archive_read_err)?;
    let mut zip = zip::ZipArchive::new(&mut file).map_err(archive_read_err)?;
    let launch: ForgeLaunchObj =
        serialize_tools::json_from_bytes(&read_entry(&mut zip, names::VERSION_FILE)?)?;
    let install: ForgeInstallObj =
        serialize_tools::json_from_bytes(&read_entry(&mut zip, names::FILE_INSTALL_PROFILE)?)?;

    let version = if install.version.trim().is_empty() {
        game.loader_version
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("1")
            .to_string()
    } else {
        install.version.trim().to_string()
    };

    let mut patch = serde_json::to_value(&launch).map_err(serializer_err)?;
    let object = patch
        .as_object_mut()
        .ok_or_else(|| ErrorType::DataNotFound(DataNotFoundData::Info))?;
    object.insert("formatVersion".to_string(), json!(1));
    object.insert("uid".to_string(), json!(CUSTOM_LOADER_UID));
    object.insert("name".to_string(), json!("Custom Loader"));
    object.insert("version".to_string(), json!(version));
    object.insert("order".to_string(), json!(100));
    object.insert("_minecraftVersion".to_string(), json!(game.version));
    if let Some(java) = &launch.java_version {
        object.insert("compatibleJavaMajors".to_string(), json!([java.major_version]));
    }
    // HMCL 的 MMC 导入只认旧式 minecraftArguments 和 +jvmArgs；把 Forge 的 arguments 摊平，
    // 同时删掉 arguments，避免 MML / 其它启动器再按它加一遍参数。
    if let Some(arguments) = &launch.arguments {
        let mut game = launch.minecraft_arguments.clone().unwrap_or_default();
        if !game.trim().is_empty() && !arguments.game.is_empty() {
            game.push(' ');
        }
        game.push_str(&arguments.game.join(" "));
        object.insert("minecraftArguments".to_string(), json!(game));
        if !arguments.jvm.is_empty() {
            object.insert("+jvmArgs".to_string(), json!(arguments.jvm));
        }
        object.remove("arguments");
    }

    let mut libraries = Vec::with_capacity(launch.libraries.len() + install.libraries.len());
    let mut seen = HashSet::new();
    let mut local_libraries = Vec::new();
    for item in launch.libraries.iter().chain(install.libraries.iter()) {
        if !seen.insert(item.name.clone()) {
            continue;
        }
        let mut value = serde_json::to_value(item).map_err(serializer_err)?;
        if item.downloads.artifact.url.trim().is_empty()
            && !item.downloads.artifact.path.trim().is_empty()
        {
            if let Some(bytes) = local_library(&mut zip, item.downloads.artifact.path.trim()) {
                if let Some(fields) = value.as_object_mut() {
                    fields.insert("MMC-hint".to_string(), json!("local"));
                }
                local_libraries.push((local_lib_name(&item.name), bytes));
            }
        }
        libraries.push(value);
    }
    object.insert("libraries".to_string(), Value::Array(libraries));

    let data = serialize_tools::json_to_bytes(&patch)?;
    Ok(Some(CustomLoaderPatch {
        version,
        data,
        local_libraries,
    }))
}

/// 读压缩包里的一个文件
fn read_entry<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> CoreResult<Vec<u8>> {
    let mut file = zip
        .by_name(name)
        .map_err(|_| ErrorType::DataNotFound(DataNotFoundData::Info))?;
    let mut data = Vec::new();
    file.read_to_end(&mut data).map_err(archive_read_err)?;
    Ok(data)
}

/// 取一个没有下载地址的加载器内嵌运行库：先在 loader.jar 的 maven 目录找，再回落到已装好的库目录
fn local_library<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, path: &str) -> Option<Vec<u8>> {
    let inner = format!("maven/{path}");
    if let Ok(mut file) = zip.by_name(&inner) {
        let mut data = Vec::new();
        if file.read_to_end(&mut data).is_ok() {
            return Some(data);
        }
    }
    let dir = crate::launcher_path::libraries_path::try_get_lib_dir()?;
    std::fs::read(dir.join(path)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use mml_base::archives::{ArchiveType, BaseArchive};

    /// 自定义加载器导出成 MMC 包：主类 / 参数 / 运行库写进 patch，内嵌库带进实例
    #[tokio::test]
    async fn mmc_export_writes_custom_loader_patch_and_local_library() {
        let run = crate::test_support::boot();
        crate::launcher_path::instance_path::init(&run).unwrap();
        let mut game: InstanceSettingObj = serde_json::from_value(json!({
            "Name": "custom-loader-export",
            "DirName": format!("custom-loader-export-{}", uuid::Uuid::new_v4()),
            "Version": "1.20.1",
            "LoaderVersion": "loader.jar"
        }))
        .unwrap();
        game.loader = LoaderType::Custom;
        let root = game.get_base_path();
        fs::create_dir_all(&root).unwrap();

        let loader = game.get_loader_file();
        let mut archive = BaseArchive::create_empty(ArchiveType::Zip, &loader).unwrap();
        archive.add_data(
            "version.json",
            br#"{
              "mainClass": "com.example.CustomLoader",
              "minecraftArguments": "--username test",
              "arguments": { "game": ["--demo"], "jvm": ["-Dcustom.loader=true"] },
              "libraries": [
                { "name": "com.example:remote:1.0", "downloads": { "artifact": {
                  "path": "com/example/remote/1.0/remote-1.0.jar", "sha1": "",
                  "url": "https://example.invalid/remote-1.0.jar" } } },
                { "name": "com.example:embedded:2.0", "downloads": { "artifact": {
                  "path": "com/example/embedded/2.0/embedded-2.0.jar", "sha1": "", "url": "" } } }
              ],
              "javaVersion": { "majorVersion": 17 }
            }"#,
        )
        .unwrap();
        archive
            .add_data(
                "install_profile.json",
                br#"{
                  "profile": "custom",
                  "version": "1.0.0",
                  "minecraft": "1.20.1",
                  "libraries": [
                    { "name": "com.example:profilelib:3.0", "downloads": { "artifact": {
                      "path": "com/example/profilelib/3.0/profilelib-3.0.jar", "sha1": "",
                      "url": "https://example.invalid/profilelib-3.0.jar" } } }
                  ]
                }"#,
            )
            .unwrap();
        archive
            .add_data("maven/com/example/embedded/2.0/embedded-2.0.jar", b"embedded")
            .unwrap();
        drop(archive);

        let patch = custom_loader_patch(&game).unwrap().expect("应生成 patch");
        assert_eq!(patch.version, "1.0.0");
        assert_eq!(patch.local_libraries.len(), 1);
        assert_eq!(patch.local_libraries[0].0, "embedded-2.0.jar");
        assert_eq!(patch.local_libraries[0].1, b"embedded");
        let value: Value = serde_json::from_slice(&patch.data).unwrap();
        assert_eq!(value["uid"], CUSTOM_LOADER_UID);
        assert_eq!(value["formatVersion"], 1, "HMCL 的 MMC patch 解析要求 formatVersion=1");
        assert_eq!(value["mainClass"], "com.example.CustomLoader");
        assert_eq!(value["compatibleJavaMajors"], json!([17]));
        assert_eq!(value["_minecraftVersion"], "1.20.1");
        assert_eq!(value["minecraftArguments"], "--username test --demo");
        assert_eq!(value["+jvmArgs"], json!(["-Dcustom.loader=true"]));
        assert!(value.get("arguments").is_none(), "HMCL 只读旧式参数，不能留 arguments");
        assert_eq!(value["libraries"].as_array().unwrap().len(), 3);
        let embedded = value["libraries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|lib| lib["name"] == "com.example:embedded:2.0")
            .unwrap();
        assert_eq!(embedded["MMC-hint"], "local");
        let parsed: crate::launcher::custom_game_arg_obj::CustomGameArgObj =
            serde_json::from_value(value.clone()).unwrap();
        assert_eq!(parsed.base.main_class, "com.example.CustomLoader");
        assert_eq!(parsed.minecraft_version.as_deref(), Some("1.20.1"));

        let out = mml_testutil::temp_path(format!("custom-loader-mmc-{}.zip", uuid::Uuid::new_v4()));
        game.export(super::super::ExportArg {
            file: out.clone(),
            pack: super::super::ExportPackType::MMC,
            archive: ArchiveType::Zip,
            mods: Vec::new(),
            files: Vec::new(),
            unselect: Vec::new(),
            select: Vec::new(),
            cancel: None,
            name: "custom-pack".to_string(),
            author: String::new(),
            version: "1".to_string(),
            summary: String::new(),
            gui: None,
        })
        .await
        .unwrap();

        let mut zip = zip::ZipArchive::new(fs::File::open(&out).unwrap()).unwrap();
        let pack: Value = {
            let f = zip
                .by_name("custom-loader-export/mmc-pack.json")
                .unwrap();
            serde_json::from_reader(f).unwrap()
        };
        assert!(
            pack["components"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["uid"] == CUSTOM_LOADER_UID),
            "mmc-pack 应新增自定义加载器组件: {pack}"
        );
        let written: Value = {
            let f = zip
                .by_name("custom-loader-export/patches/com.coloryr.mml.customloader.json")
                .unwrap();
            serde_json::from_reader(f).unwrap()
        };
        assert_eq!(written["mainClass"], "com.example.CustomLoader");
        let bytes = {
            let mut f = zip
                .by_name("custom-loader-export/libraries/embedded-2.0.jar")
                .unwrap();
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).unwrap();
            bytes
        };
        assert_eq!(bytes, b"embedded");

        let hmcl_out =
            mml_testutil::temp_path(format!("custom-loader-hmcl-{}.zip", uuid::Uuid::new_v4()));
        game.export(super::super::ExportArg {
            file: hmcl_out.clone(),
            pack: super::super::ExportPackType::HMCL,
            archive: ArchiveType::Zip,
            mods: Vec::new(),
            files: Vec::new(),
            unselect: Vec::new(),
            select: Vec::new(),
            cancel: None,
            name: "custom-pack".to_string(),
            author: String::new(),
            version: "1".to_string(),
            summary: String::new(),
            gui: None,
        })
        .await
        .unwrap();
        let mut hmcl_zip = zip::ZipArchive::new(fs::File::open(&hmcl_out).unwrap()).unwrap();
        assert!(
            hmcl_zip
                .by_name("custom-loader-export/mmc-pack.json")
                .is_ok(),
            "HMCL 自定义加载器应走带 patches 的 MMC 整包"
        );
        let hmcl_patch: Value = {
            let file = hmcl_zip
                .by_name("custom-loader-export/patches/com.coloryr.mml.customloader.json")
                .unwrap();
            serde_json::from_reader(file).unwrap()
        };
        assert_eq!(hmcl_patch["formatVersion"], 1);
        assert!(
            hmcl_zip.by_name("mcbbs.packmeta").is_err(),
            "HMCL 自己的 mcbbs.packmeta 没有自定义加载器组件位"
        );
    }
}
