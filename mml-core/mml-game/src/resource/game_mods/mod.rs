//! 游戏实例模组
//!
//! 模组类型与元数据结构在 `types`，各加载器的元数据解析在 `meta`，
//! jar 读取与扫描在 `jar`，mixin 目标在 `mixin`，ASM 变压器在 `asm`，
//! 启用 / 停用在 `toggle`，依赖与重复检测在 `depend`。

mod asm;
mod depend;
mod jar;
mod meta;
mod mixin;
mod package;
mod toggle;
mod types;

pub use self::depend::{
    DependantProblem, DependantProblemKind, DependantTest, ModDuplicate, ModDuplicateFile,
    ProvidedVersion, loader_modids, mods_dep_test, mods_duplicate_test, provided_version,
};
pub use self::asm::{ASM_SOURCE_COREMODS, ASM_SOURCE_PLUGIN, ASM_SOURCE_SERVICE};
pub use self::jar::{gen_mod_uuid, read_mod_info, read_mod_info_simple};
pub use self::package::{
    ModPackageCandidate, ModPackageSource, is_mod_jar_name, read_mod_package_bytes,
    scan_mod_packages,
};
pub use self::toggle::{add_disable_suffix, remove_disable_suffix};
pub use self::types::{
    AsmTarget, DependantInfo, DependantType, LoadSideType, MixinTarget, ModItemObj, ModObj,
};

#[cfg(test)]
mod patch_tests {
    //! mixin / ASM 目标扫描的单元测试
    //!
    //! 类文件是按格式手搓的：只放常量池、两个方法与类级注解，够走通解析就行。

    use std::io::{Cursor, Write};

    use zip::write::SimpleFileOptions;
    use zip::{ZipArchive, ZipWriter};

    use super::{ModObj, asm, mixin};

    /// 按 名字 -> 内容 造一个内存 jar
    fn build_zip(files: &[(&str, Vec<u8>)]) -> ZipArchive<Cursor<Vec<u8>>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        for (name, data) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        let cursor = writer.finish().unwrap();
        ZipArchive::new(cursor).unwrap()
    }

    /// 往常量池里塞一条 UTF8，返回索引
    fn push_utf8(pool: &mut Vec<Vec<u8>>, value: &str) -> u16 {
        let mut bytes = vec![1u8];
        bytes.extend_from_slice(&(value.len() as u16).to_be_bytes());
        bytes.extend_from_slice(value.as_bytes());
        pool.push(bytes);
        pool.len() as u16
    }

    /// 往常量池里塞一条 Class，返回索引
    fn push_class(pool: &mut Vec<Vec<u8>>, name_index: u16) -> u16 {
        let mut bytes = vec![7u8];
        bytes.extend_from_slice(&name_index.to_be_bytes());
        pool.push(bytes);
        pool.len() as u16
    }

    /// 一条注解的字节：单个注解、按 (元素名, 值) 给元素对
    fn annotation_body(type_index: u16, values: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&type_index.to_be_bytes());
        body.extend_from_slice(&(values.len() as u16).to_be_bytes());
        for (name, value) in values {
            body.extend_from_slice(&name.to_be_bytes());
            body.extend(value);
        }
        body
    }

    /// 字符串元素值，标签 s
    fn string_value(index: u16) -> Vec<u8> {
        let mut value = vec![b's'];
        value.extend_from_slice(&index.to_be_bytes());
        value
    }

    /// 空的 Code 属性体：max_stack / max_locals / 空指令 / 空异常表 / 空属性表
    fn code_body() -> Vec<u8> {
        vec![0; 12]
    }

    /// 写一条属性
    fn push_attribute(bytes: &mut Vec<u8>, name: u16, body: &[u8]) {
        bytes.extend_from_slice(&name.to_be_bytes());
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
    }

    /// 写一个方法
    fn push_method(bytes: &mut Vec<u8>, name: u16, desc: u16, attrs: &[(u16, Vec<u8>)]) {
        bytes.extend_from_slice(&0x0001u16.to_be_bytes());
        bytes.extend_from_slice(&name.to_be_bytes());
        bytes.extend_from_slice(&desc.to_be_bytes());
        bytes.extend_from_slice(&(attrs.len() as u16).to_be_bytes());
        for (attr_name, body) in attrs {
            push_attribute(bytes, *attr_name, body);
        }
    }

    /// 造一个带 `@Mixin`、`@Inject` 与 `@Overwrite` 的类
    fn mixin_class_bytes() -> Vec<u8> {
        let mut pool: Vec<Vec<u8>> = Vec::new();
        let this_name = push_utf8(&mut pool, "test/Mixin");
        let this_class = push_class(&mut pool, this_name);
        let super_name = push_utf8(&mut pool, "java/lang/Object");
        let super_class = push_class(&mut pool, super_name);
        let mixin_desc = push_utf8(&mut pool, "Lorg/spongepowered/asm/mixin/Mixin;");
        let targets_name = push_utf8(&mut pool, "targets");
        let target_class = push_utf8(&mut pool, "net.minecraft.client.Minecraft");
        let tick_name = push_utf8(&mut pool, "onTick");
        let void_desc = push_utf8(&mut pool, "()V");
        let inject_desc = push_utf8(&mut pool, "Lorg/spongepowered/asm/mixin/injection/Inject;");
        let method_name = push_utf8(&mut pool, "method");
        let target_method = push_utf8(&mut pool, "m_12345_");
        let overwrite_desc = push_utf8(&mut pool, "Lorg/spongepowered/asm/mixin/Overwrite;");
        let render_name = push_utf8(&mut pool, "onRender");
        let annotations = push_utf8(&mut pool, "RuntimeVisibleAnnotations");
        let code = push_utf8(&mut pool, "Code");

        let mut bytes = Vec::new();
        bytes.extend_from_slice(&[0xCA, 0xFE, 0xBA, 0xBE]);
        bytes.extend_from_slice(&0u16.to_be_bytes());
        bytes.extend_from_slice(&52u16.to_be_bytes());
        bytes.extend_from_slice(&((pool.len() + 1) as u16).to_be_bytes());
        for entry in &pool {
            bytes.extend_from_slice(entry);
        }

        bytes.extend_from_slice(&0x0021u16.to_be_bytes());
        bytes.extend_from_slice(&this_class.to_be_bytes());
        bytes.extend_from_slice(&super_class.to_be_bytes());
        bytes.extend_from_slice(&0u16.to_be_bytes());
        bytes.extend_from_slice(&0u16.to_be_bytes());

        bytes.extend_from_slice(&2u16.to_be_bytes());
        let inject = annotation_body(inject_desc, &[(method_name, string_value(target_method))]);
        push_method(
            &mut bytes,
            tick_name,
            void_desc,
            &[(annotations, inject), (code, code_body())],
        );
        let overwrite = annotation_body(overwrite_desc, &[]);
        push_method(
            &mut bytes,
            render_name,
            void_desc,
            &[(annotations, overwrite), (code, code_body())],
        );

        let mixin = annotation_body(mixin_desc, &[(targets_name, string_value(target_class))]);
        bytes.extend_from_slice(&1u16.to_be_bytes());
        push_attribute(&mut bytes, annotations, &mixin);

        bytes
    }

    #[test]
    fn mixin_annotations_are_read() {
        let mut zip = build_zip(&[
            (
                "test.mixins.json",
                br#"{"package":"test","mixins":["Mixin"]}"#.to_vec(),
            ),
            ("test/Mixin.class", mixin_class_bytes()),
        ]);
        let mut info = ModObj::default();
        mixin::read_mixins(&mut zip, &mut info);

        assert_eq!(info.mixins.len(), 2, "{:?}", info.mixins);
        let inject = info
            .mixins
            .iter()
            .find(|item| item.kind == "inject")
            .expect("没读出 @Inject");
        assert_eq!(inject.config, "test.mixins.json");
        assert_eq!(inject.mixin, "test.Mixin");
        assert_eq!(inject.target, "net.minecraft.client.Minecraft");
        assert_eq!(inject.method, "m_12345_");

        let overwrite = info
            .mixins
            .iter()
            .find(|item| item.kind == "overwrite")
            .expect("没读出 @Overwrite");
        assert_eq!(overwrite.method, "onRender", "@Overwrite 用方法自己的名字");
    }

    #[test]
    fn coremod_js_and_manifest_are_read() {
        let js = br#"function initializeCoreMod() {
    return {
        'ench': {
            'target': {
                'type': 'METHOD',
                'class': 'net.minecraft.world.item.ItemStack',
                'methodName': 'getRarity'
            }
        }
    }
}"#;
        let mut zip = build_zip(&[
            (
                "META-INF/coremods.json",
                br#"{"ench":"coremods/ench.js"}"#.to_vec(),
            ),
            ("coremods/ench.js", js.to_vec()),
            (
                "META-INF/MANIFEST.MF",
                b"Manifest-Version: 1.0\nFMLCorePlugin: com.example.Plugin\n".to_vec(),
            ),
            (
                "META-INF/services/cpw.mods.modlauncher.api.ITransformationService",
                b"com.example.Service\n".to_vec(),
            ),
        ]);
        let mut info = ModObj::default();
        asm::read_asm(&mut zip, &mut info);

        assert_eq!(info.asm.len(), 3, "{:?}", info.asm);
        let coremod = info
            .asm
            .iter()
            .find(|item| item.source == "coremods.json")
            .expect("没读出 coremods.json");
        assert_eq!(coremod.transformer, "ench");
        assert_eq!(coremod.target, "net.minecraft.world.item.ItemStack");
        assert_eq!(coremod.method, "getRarity");

        let plugin = info
            .asm
            .iter()
            .find(|item| item.source == "FMLCorePlugin")
            .expect("没读出 FMLCorePlugin");
        assert_eq!(plugin.transformer, "com.example.Plugin");
        assert!(plugin.target.is_empty(), "旧版插件没有可读的目标");

        assert!(
            info.asm
                .iter()
                .any(|item| item.transformer == "com.example.Service")
        );
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use uuid::Uuid;

    use crate::game_mods::jar::{forge_logo_file, mcmod_logo_file_in};
    use crate::game_mods::*;
    use crate::launcher::instance_setting_obj::InstanceSettingObj;
    use crate::loader::LoaderType;
    use crate::test_support::{TextEntry, text_entry};
    use mml_base::range_checker::{RangeSyntax, VersionRange};
    use mml_names::names;
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    // ==================== 元数据解析 ====================
    //
    // 单个元数据文件坏了不该影响整包：真实案例 `mekanism_lasers-1.1.10.3-a.jar` 里两个 toml
    // 坏了一个，旧实现用 `?` 抛出后整包判为"读取失败"、连名字都看不到；正确行为是坏的那个
    // 跳过并记一条日志，好的照常读。

    /// 起日志系统：解析失败时**故意**要记一条日志，而 `mml_log` 没 start 过就会 panic，
    /// 那是"日志系统还没起来"的前提问题，不是被测逻辑的问题。
    ///
    /// **走 crate 级的共用 boot**，见 [`crate::test_support::boot`]：`mml_log::STREAM` 是
    /// `OnceLock`，各测试模块各写一份就会第二次 `start()` → panic，本模块与
    /// `game_group::tests` 曾经互相踩挂就是这个原因。
    fn boot_log() {
        crate::test_support::boot();
    }

    /// 造一个只含指定条目的 jar
    fn make_jar(entries: &[TextEntry]) -> PathBuf {
        boot_log();
        let path = mml_testutil::temp_dir().join(format!("mml-mod-{}.jar", Uuid::new_v4()));
        let file = std::fs::File::create(&path).unwrap();
        let mut writer = ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        for e in entries {
            writer.start_file(e.name, options).unwrap();
            writer.write_all(e.text.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
        path
    }

    /// 两个 toml、其中一个非法：整包仍应读出**合法那个**的信息，而不是判失败
    ///
    /// 两个路径都必须是**会被扫描的**那三个之一，即 `META-INF/mods.toml` /
    /// `META-INF/neoforge.mods.toml` / `neoforge.mods.toml`；
    /// 放在别处的 toml 根本不进解析，拿它当样本是测不出问题的。
    #[test]
    fn broken_toml_does_not_fail_whole_jar() {
        let path = make_jar(&[
            text_entry(
                names::NEO_TOML_FILE,
                "modLoader=\"javafml\"\nloaderVersion=\"[1,)\"\nlicense=\"MIT\"\n\
             [[mods]]\nmodId=\"mekanism_lasers\"\ndisplayName=\"Mekanism Lasers\"\nversion=\"1.1.10.3\"\n",
            ),
            // 非法样本用**根目录的 neoforge.mods.toml**，即第三个扫描路径，`[[mods]` 少一个方括号；
            // 这正是"一个包里两个 toml、坏的那个把整包带崩"的真实形态
            text_entry(names::NEO_TOML1_FILE, "[[mods]\nmodId=\"whatever\"\n"),
        ]);

        let info = read_mod_info(&path).expect("坏 toml 不该让整包解析失败");
        assert!(!info.fail, "不该被判为读取失败");
        let first = info.info.first().expect("应读出合法 toml 的条目");
        assert_eq!(first.mod_id, "mekanism_lasers");
        assert_eq!(first.name, "Mekanism Lasers");
        assert_eq!(first.version.as_deref(), Some("1.1.10.3"));
    }

    /// 只有非法 toml：当作"读不出元数据"，但不 panic、也不报错
    #[test]
    fn only_broken_toml_yields_empty_info() {
        let path = make_jar(&[text_entry(names::MC_MOD_TOML_FILE, "[[mods]\n")]);

        let info = read_mod_info(&path).expect("坏 toml 不该让整包解析失败");
        assert!(info.info.is_empty(), "解析不出条目时 info 应为空");
    }

    /// MANIFEST.MF 里**没有** core mod 标记时，不该多出一条空 info
    ///
    /// `META-INF/MANIFEST.MF` 几乎每个 jar 都有，而 `read_core_mod` 以前无条件 push 一条
    /// info，那条的加载器是枚举默认值 `Normal`；界面改成"汇总**所有**条目的加载器"之后，
    /// 用户就会看到**每个模组都多出一个「原版」**。
    #[test]
    fn manifest_without_core_marker_adds_no_info() {
        let path = make_jar(&[
            text_entry(
                names::FABRIC_MOD_FILE,
                r#"{"id":"demo","name":"Demo","version":"1.0"}"#,
            ),
            text_entry(
                "META-INF/MANIFEST.MF",
                "Manifest-Version: 1.0\nCreated-By: Gradle\n",
            ),
        ]);

        let info = read_mod_info(&path).expect("应能解析");
        assert_eq!(info.info.len(), 1, "只该有 fabric 那一条，不该多出空条目");
        assert_eq!(info.info[0].loaders.id(), "fabric", "不该是默认的 normal");
        assert!(!info.core, "没有 core mod 标记就不该判成 core");
    }

    /// 真的带 core mod 标记时，那条 info 仍要保留，别把功能一起改掉
    #[test]
    fn manifest_with_core_marker_keeps_info() {
        let path = make_jar(&[text_entry(
            "META-INF/MANIFEST.MF",
            "Manifest-Version: 1.0\nFMLCorePlugin: com.example.CorePlugin\n",
        )]);

        let info = read_mod_info(&path).expect("应能解析");
        assert!(info.core, "有 FMLCorePlugin 就该判成 core");
        let first = info.info.first().expect("core mod 的 info 不该被丢掉");
        assert_eq!(first.loaders.id(), "forge");
    }

    // ==================== 依赖范围与依赖检测 ====================

    /// 造一个装着元数据的模组条目，加载器记为 **Forge**（与 `forge_game` 配套）
    ///
    /// 依赖检测只看与实例加载器一致的元数据，所以换加载器的用例要自己改
    /// `item.info[0].loaders`，见 `fabric_api_is_not_treated_as_loader`。
    ///
    /// - `file`: 文件名，重复安装那一档按它区分
    /// - `modid`: 模组标识
    /// - `version`: 版本号
    /// - `deps`: 前置列表
    fn mod_item(file: &str, modid: &str, version: &str, deps: Vec<DependantType>) -> ModObj {
        ModObj {
            file: PathBuf::from(file),
            info: vec![ModItemObj {
                mod_id: modid.to_string(),
                name: modid.to_string(),
                version: Some(version.to_string()),
                dependants: deps,
                loaders: LoaderType::Forge,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// 造一条强制前置，按 1.12.2 的 `modid@版本范围` 写法
    ///
    /// - `spec`: 形如 `b@[1.0,)`；不带 `@` 时整串就是 modid
    fn need(spec: &str) -> DependantType {
        DependantType::Required(DependantInfo::parse_required_name(spec))
    }

    /// 造一个 Forge 实例设置；版本留空，用来验证"版本未知时不比版本"
    fn forge_game() -> InstanceSettingObj {
        InstanceSettingObj {
            loader: LoaderType::Forge,
            ..Default::default()
        }
    }

    /// 带游戏版本与加载器版本的 Forge 实例，用来验证游戏 / 加载器版本检查
    fn forge_game_at(version: &str, loader_version: &str) -> InstanceSettingObj {
        InstanceSettingObj {
            loader: LoaderType::Forge,
            version: version.to_string(),
            loader_version: Some(loader_version.to_string()),
            ..Default::default()
        }
    }

    /// 带 `modid@` 前缀的解析：modid 取出来、范围可用
    #[test]
    fn parse_with_modid_prefix() {
        let d = DependantInfo::parse_required_name("spongeapi@[7.0.0,)");
        assert_eq!(d.modid, "spongeapi");
        assert!(d.version.contains("7.0.0"));
        assert!(!d.version.contains("6.9.9"));

        let d = DependantInfo::parse_required_name("Forge@[9.10.1.850,)");
        assert_eq!(d.modid, "Forge");
        assert!(d.version.contains("9.10.1.850"));

        let d = DependantInfo::parse_required_version("modid", ">=0.19.5", RangeSyntax::Semver);
        assert_eq!(d.modid, "modid");
        assert!(d.version.contains("0.20.0"));
    }

    /// 裸名字整串就是 modid、范围不限：当版本范围解析会让 modid 变空、依赖被丢掉
    #[test]
    fn parse_bare_name_is_modid() {
        let d = DependantInfo::parse_required_name("spongeapi");
        assert_eq!(d.modid, "spongeapi");
        assert_eq!(d.version, VersionRange::Any);
    }

    /// 缺前置：被依赖的包不在列表里 → Missing，并带上"谁要求它"
    #[test]
    fn missing_dep_is_reported() {
        let mods = vec![mod_item("a.jar", "a", "1.0", vec![need("b@[1.0,)")])];

        let test = mods_dep_test(&forge_game(), &mods).unwrap();
        assert_eq!(test.problems.len(), 1);
        assert_eq!(test.problems[0].modid, "b");
        assert_eq!(test.problems[0].kind, DependantProblemKind::Missing);
        assert_eq!(test.problems[0].required_by, vec!["a".to_string()]);
        assert!(test.problems[0].installed.is_empty());
    }

    /// 版本落在范围内 → 不报
    #[test]
    fn satisfied_dep_is_silent() {
        let mods = vec![
            mod_item("a.jar", "a", "1.0", vec![need("b@[1.0,)")]),
            mod_item("b.jar", "b", "1.4", vec![]),
        ];

        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 装着了但版本不在范围内 → Mismatch，并报出实际版本
    #[test]
    fn version_mismatch_is_reported() {
        let mods = vec![
            mod_item("a.jar", "a", "1.0", vec![need("b@[2.0,)")]),
            mod_item("b.jar", "b", "1.4", vec![]),
        ];

        let test = mods_dep_test(&forge_game(), &mods).unwrap();
        assert_eq!(test.problems.len(), 1);
        assert_eq!(test.problems[0].kind, DependantProblemKind::Mismatch);
        assert_eq!(test.problems[0].installed, "1.4");
    }

    /// 实例没记版本时，游戏 / 加载器自身的前置只当"有"，不比版本
    #[test]
    fn loader_provided_dep_without_version_is_silent() {
        let mods = vec![mod_item(
            "a.jar",
            "a",
            "1.0",
            vec![need("minecraft@[1.20,)"), need("forge@[47,)")],
        )];

        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 游戏版本落在要求范围内 → 不报
    #[test]
    fn minecraft_version_satisfied_is_silent() {
        let mods = vec![mod_item(
            "a.jar",
            "a",
            "1.0",
            vec![need("minecraft@[1.20,1.21)")],
        )];

        let test = mods_dep_test(&forge_game_at("1.20.1", "47.2.0"), &mods).unwrap();
        assert!(test.problems.is_empty());
    }

    /// 模组要求 1.20，实例是 1.21 → minecraft 版本不符，并报出实例的实际版本
    #[test]
    fn minecraft_version_mismatch_is_reported() {
        let mods = vec![mod_item(
            "a.jar",
            "a",
            "1.0",
            vec![need("minecraft@[1.20,1.21)")],
        )];

        let test = mods_dep_test(&forge_game_at("1.21", "47.2.0"), &mods).unwrap();
        assert_eq!(test.problems.len(), 1);
        assert_eq!(test.problems[0].modid, "minecraft");
        assert_eq!(test.problems[0].kind, DependantProblemKind::Mismatch);
        assert_eq!(test.problems[0].installed, "1.21");
    }

    /// 加载器版本落在要求范围内 → 不报
    #[test]
    fn loader_version_satisfied_is_silent() {
        let mods = vec![mod_item("a.jar", "a", "1.0", vec![need("forge@[47,)")])];

        let test = mods_dep_test(&forge_game_at("1.20.1", "47.2.0"), &mods).unwrap();
        assert!(test.problems.is_empty());
    }

    /// 加载器版本低于要求 → 报加载器版本不符
    #[test]
    fn loader_version_mismatch_is_reported() {
        let mods = vec![mod_item("a.jar", "a", "1.0", vec![need("forge@[47,)")])];

        let test = mods_dep_test(&forge_game_at("1.20.1", "46.0.14"), &mods).unwrap();
        assert_eq!(test.problems.len(), 1);
        assert_eq!(test.problems[0].modid, "forge");
        assert_eq!(test.problems[0].kind, DependantProblemKind::Mismatch);
        assert_eq!(test.problems[0].installed, "46.0.14");
    }

    /// 带构建元数据的版本（`9.5.1+1.21.1`）能顶 `[9.5.1,)`
    #[test]
    fn build_metadata_version_satisfies_min_range() {
        let mods = vec![
            mod_item("a.jar", "a", "1.0", vec![need("b@[9.5.1,)")]),
            mod_item("b.jar", "b", "9.5.1+1.21.1", vec![]),
        ];

        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 没替换的版本占位符（`${file.jarVersion}`）当"任何版本"，不比版本
    #[test]
    fn placeholder_version_is_satisfied() {
        let mods = vec![
            mod_item("a.jar", "a", "1.0", vec![need("b@[2.0,)")]),
            mod_item("b.jar", "b", "${file.jarVersion}", vec![]),
        ];

        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 1.12.2 的裸版本要求（`b@4.7.5.1`）是 Maven 的"推荐版本"，装了更新版本不算不符
    #[test]
    fn maven_bare_requirement_is_silent() {
        let mods = vec![
            mod_item("a.jar", "a", "1.0", vec![need("b@4.7.5.1")]),
            mod_item("b.jar", "b", "4.9.3", vec![]),
        ];

        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 闭区间上界：游戏版本 1.21.1 落在 `[1.21,1.21.1]` 里
    #[test]
    fn inclusive_upper_bound_is_satisfied() {
        let mods = vec![mod_item(
            "a.jar",
            "a",
            "1.0",
            vec![need("minecraft@[1.21,1.21.1]")],
        )];

        let test = mods_dep_test(&forge_game_at("1.21.1", "47.2.0"), &mods).unwrap();
        assert!(test.problems.is_empty());
    }

    /// 裸版本要求（fabric 的 `depends` 写法）按"这一档"匹配：要求 `1.21`、实例 `1.21.1` 算符合
    #[test]
    fn bare_version_requirement_matches_next_patch() {
        let mods = vec![mod_item(
            "a.jar",
            "a",
            "1.0",
            vec![DependantType::Required(
                DependantInfo::parse_required_version("minecraft", "1.21", RangeSyntax::Semver),
            )],
        )];

        let test = mods_dep_test(&forge_game_at("1.21.1", "47.2.0"), &mods).unwrap();
        assert!(test.problems.is_empty());
    }

    /// Forge 的裸版本要求（`minecraft@1.21`）按 Maven 的"推荐版本"处理，更宽松
    #[test]
    fn maven_bare_minecraft_requirement_is_silent() {
        let mods = vec![mod_item("a.jar", "a", "1.0", vec![need("minecraft@1.21")])];

        let test = mods_dep_test(&forge_game_at("1.21.1", "47.2.0"), &mods).unwrap();
        assert!(test.problems.is_empty());
    }

    /// 游戏版本按"这一档"：minecraft 要求 `[1.21]`，装 1.21.1 算符合
    #[test]
    fn minecraft_exact_line_matches_next_patch() {
        let mods = vec![mod_item(
            "a.jar",
            "a",
            "1.0",
            vec![need("minecraft@[1.21]")],
        )];

        let test = mods_dep_test(&forge_game_at("1.21.1", "47.2.0"), &mods).unwrap();
        assert!(test.problems.is_empty());
    }

    /// 模组之间不放宽：`b@[1.21]` 装了 1.21.1 照样报版本不符
    #[test]
    fn mod_exact_line_is_strict() {
        let mods = vec![
            mod_item("a.jar", "a", "1.0", vec![need("b@[1.21]")]),
            mod_item("b.jar", "b", "1.21.1", vec![]),
        ];

        let test = mods_dep_test(&forge_game(), &mods).unwrap();
        assert_eq!(test.problems.len(), 1);
        assert_eq!(test.problems[0].kind, DependantProblemKind::Mismatch);
    }

    /// 上界写成不包含、装的正是上界那个版本：minecraft 这类虚拟前置按"符合"处理
    #[test]
    fn exclusive_upper_bound_of_game_is_satisfied() {
        let mods = vec![mod_item(
            "a.jar",
            "a",
            "1.0",
            vec![need("minecraft@[1.21,1.21.1)")],
        )];

        let test = mods_dep_test(&forge_game_at("1.21.1", "47.2.0"), &mods).unwrap();
        assert!(test.problems.is_empty());
    }

    /// 模组之间不宽容：`[1.0,2.0)` 是真的排除了 2.0
    #[test]
    fn exclusive_upper_bound_of_mod_is_reported() {
        let mods = vec![
            mod_item("a.jar", "a", "1.0", vec![need("b@[1.0,2.0)")]),
            mod_item("b.jar", "b", "2.0", vec![]),
        ];

        let test = mods_dep_test(&forge_game(), &mods).unwrap();
        assert_eq!(test.problems.len(), 1);
        assert_eq!(test.problems[0].kind, DependantProblemKind::Mismatch);
    }

    /// Fabric 的 `fabric` 不排：Fabric API 的 modid 就是它，缺了要报出来
    #[test]
    fn fabric_api_is_not_treated_as_loader() {
        let game = InstanceSettingObj {
            loader: LoaderType::Fabric,
            ..Default::default()
        };
        let fabric_mod = |file: &str, modid: &str, dep: &str| {
            let mut item = mod_item(file, modid, "1.0", vec![need(dep)]);
            item.info[0].loaders = LoaderType::Fabric;
            item
        };
        let mods = vec![
            fabric_mod("a.jar", "a", "fabric"),
            // 加载器自己的 id 则要排掉
            fabric_mod("b.jar", "b", "fabricloader"),
        ];

        let test = mods_dep_test(&game, &mods).unwrap();
        assert_eq!(test.problems.len(), 1);
        assert_eq!(test.problems[0].modid, "fabric");
    }

    /// 只有禁用状态的包提供它 → Disabled，与"缺失"分开
    #[test]
    fn disabled_dep_is_reported() {
        let mut dep = mod_item("b.jar", "b", "1.4", vec![]);
        dep.disable = true;
        let mods = vec![mod_item("a.jar", "a", "1.0", vec![need("b")]), dep];

        let test = mods_dep_test(&forge_game(), &mods).unwrap();
        assert_eq!(test.problems.len(), 1);
        assert_eq!(test.problems[0].kind, DependantProblemKind::Disabled);
    }

    /// 内置 jar-in-jar 里的模组能顶上依赖，不算缺失
    #[test]
    fn bundled_dep_is_satisfied() {
        let mut a = mod_item("a.jar", "a", "1.0", vec![need("lib@[2.0,)")]);
        a.jar_in_jar = vec![mod_item("lib.jar", "lib", "2.1", vec![])];

        assert!(
            mods_dep_test(&forge_game(), &vec![a])
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 同一个 modid 被多个包内置、版本不同时，**任一份符合**就算满足
    ///
    /// 只留最后一份的话，这里能顶上的 2.1 会被后面那份 1.5 覆盖掉，报出假的版本不符。
    #[test]
    fn any_bundled_version_can_satisfy() {
        let mut a = mod_item("a.jar", "a", "1.0", vec![need("lib@[2.0,)")]);
        a.jar_in_jar = vec![mod_item("lib-new.jar", "lib", "2.1", vec![])];
        let mut c = mod_item("c.jar", "c", "1.0", vec![]);
        c.jar_in_jar = vec![mod_item("lib-old.jar", "lib", "1.5", vec![])];

        let mods = vec![a, c];
        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 依赖检测不再管重复：同一个 modid 装两份也不出问题
    #[test]
    fn dep_test_ignores_duplicates() {
        let mods = vec![
            mod_item("sodium-1.jar", "sodium", "0.5", vec![]),
            mod_item("sodium-2.jar", "sodium", "0.6", vec![]),
        ];

        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 同一个 modid 装了两份启用的包 → 重复，列出文件名与各自版本
    #[test]
    fn duplicate_modids_are_reported() {
        let mods = vec![
            mod_item("sodium-1.jar", "sodium", "0.5", vec![]),
            mod_item("sodium-2.jar", "sodium", "0.6", vec![]),
        ];

        let list = mods_duplicate_test(&mods);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].modid, "sodium");
        assert_eq!(
            list[0].files,
            vec![
                ModDuplicateFile {
                    file: "sodium-1.jar".to_string(),
                    version: "0.5".to_string(),
                },
                ModDuplicateFile {
                    file: "sodium-2.jar".to_string(),
                    version: "0.6".to_string(),
                },
            ]
        );
    }

    /// TweakClass / FMLCorePlugin 的类名不是 modid：两个包声明同一个 tweaker 不算重复
    #[test]
    fn core_class_names_are_not_duplicates() {
        let mut a = mod_item("extendedae.jar", "extendedae", "1.0", vec![]);
        a.info.push(ModItemObj {
            mod_id: "org.spongepowered.asm.launch.MixinTweaker".to_string(),
            ..Default::default()
        });
        let mut b = mod_item("glodium.jar", "glodium", "1.0", vec![]);
        b.info.push(ModItemObj {
            mod_id: "org.spongepowered.asm.launch.MixinTweaker".to_string(),
            ..Default::default()
        });

        assert!(mods_duplicate_test(&vec![a, b]).is_empty());
    }

    /// 禁用的包不算重复
    #[test]
    fn disabled_duplicate_is_silent() {
        let mut disabled = mod_item("sodium-2.jar", "sodium", "0.6", vec![]);
        disabled.disable = true;
        let mods = vec![mod_item("sodium-1.jar", "sodium", "0.5", vec![]), disabled];

        assert!(mods_duplicate_test(&mods).is_empty());
    }

    /// 同一个包里多份元数据声明同一个 modid 不算重复，只有不同文件才算
    #[test]
    fn same_file_metadata_is_not_duplicate() {
        let mut item = mod_item("sodium.jar", "sodium", "0.5", vec![]);
        item.info.push(ModItemObj {
            mod_id: "sodium".to_string(),
            name: "sodium".to_string(),
            version: Some("0.5".to_string()),
            ..Default::default()
        });

        assert!(mods_duplicate_test(&vec![item]).is_empty());
    }

    /// 推荐前置不报，禁用包声明的依赖也不报
    #[test]
    fn recommend_and_disabled_requirer_are_silent() {
        let mut disabled = mod_item(
            "c.jar",
            "c",
            "1.0",
            vec![DependantType::Required(DependantInfo::parse_required_name(
                "d",
            ))],
        );
        disabled.disable = true;
        let mods = vec![
            mod_item(
                "a.jar",
                "a",
                "1.0",
                vec![DependantType::Recommend(
                    DependantInfo::parse_required_name("z"),
                )],
            ),
            disabled,
        ];

        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    /// 装了但没写版本号时不判版本不符，避免把"元数据没写"报成问题
    #[test]
    fn empty_installed_version_is_not_mismatch() {
        let mut b = mod_item("b.jar", "b", "", vec![]);
        b.info[0].version = None;
        let mods = vec![mod_item("a.jar", "a", "1.0", vec![need("b@[2.0,)")]), b];

        assert!(
            mods_dep_test(&forge_game(), &mods)
                .unwrap()
                .problems
                .is_empty()
        );
    }

    // ==================== 图标 ====================

    /// 模板里被注释掉的 logoFile 必须跳过，这是最常见的形态
    #[test]
    fn logo_file_ignores_comments() {
        let text = "#logoFile=\"examplemod.png\"\nmodId=\"demo\"\n";
        assert_eq!(forge_logo_file(text), None);
    }

    /// 真写上的 logoFile 取得到，引号与行内注释都去掉
    #[test]
    fn logo_file_reads_value() {
        assert_eq!(
            forge_logo_file("modId=\"demo\"\nlogoFile=\"icon/logo.png\"\n").unwrap(),
            "icon/logo.png"
        );
        assert_eq!(
            forge_logo_file("logoFile = 'a.png' # 图标").unwrap(),
            "a.png"
        );
        assert_eq!(forge_logo_file("  logoFile=\"b.png\"  ").unwrap(), "b.png");
    }

    /// mcmod.info 顶层数组形态：取第一条写了 logoFile 的
    #[test]
    fn mcmod_logo_file_reads_array() {
        let json = r#"[
        {"modid": "demo", "name": "Demo"},
        {"modid": "other", "logoFile": "assets/logo.png"}
    ]"#;
        assert_eq!(mcmod_logo_file_in(json).unwrap(), "assets/logo.png");
    }

    /// 带 `modList` 的对象形态，部分老包这么写，空值跳过
    #[test]
    fn mcmod_logo_file_reads_mod_list() {
        let json = r#"{"modListVersion": 2, "modList": [
        {"modid": "demo", "logoFile": ""},
        {"modid": "other", "logoFile": "icon.png"}
    ]}"#;
        assert_eq!(mcmod_logo_file_in(json).unwrap(), "icon.png");
    }

    /// 非法的单引号 JSON 也能读，走 sanitize_mcmod_json 那条容错路径
    #[test]
    fn mcmod_logo_file_sanitizes_single_quotes() {
        let json = "[{'modid': 'demo', 'logoFile': 'logo.png'}]";
        assert_eq!(mcmod_logo_file_in(json).unwrap(), "logo.png");
    }

    /// 没写 logoFile / 结构不认识 / 文本不是 JSON 时返回 None，不 panic
    #[test]
    fn mcmod_logo_file_absent() {
        assert_eq!(mcmod_logo_file_in(r#"[{"modid": "demo"}]"#), None);
        assert_eq!(mcmod_logo_file_in("{}"), None);
        assert_eq!(mcmod_logo_file_in("not a json"), None);
    }

    // ==================== 简单扫描与拖入内容扫描 ====================

    /// 简单扫描只读基础元数据：不扫 class（side 保持 Unknown）、不读图标、不展开内置 jar
    #[test]
    fn simple_scan_reads_only_basic_metadata() {
        // 用一个真的带内置 jar 的测试包验证不展开、不读图标
        // 老 Forge 包只有 mcmod.info（不带 side），完整扫描能从 class 注解里定出加载侧
        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/mods/[forge-1.12.2]AllMusic_Client-3.7.4.jar");
        let simple = read_mod_info_simple(&fixture).expect("简单扫描应能读基础元数据");
        assert!(!simple.info.is_empty(), "基础元数据应被读出");
        assert!(simple.jar_in_jar.is_empty(), "简单扫描不展开内置 jar");
        assert!(simple.mixins.is_empty() && simple.asm.is_empty(), "简单扫描不扫 mixin / ASM");
        assert!(
            simple.info.iter().all(|item| item.icon.is_none()),
            "简单扫描不读图标"
        );
        assert!(
            simple.info.iter().all(|item| item.side == LoadSideType::Unknown),
            "简单扫描不扫 class，加载侧保持 Unknown"
        );
        let full = read_mod_info(&fixture).expect("完整扫描应能读");
        assert!(
            full.info.iter().any(|item| item.side != LoadSideType::Unknown),
            "完整扫描会从注解扫出加载侧，简单扫描与之不同"
        );
    }

    /// 文件夹递归扫描只看模组 jar，跳过系统垃圾与普通压缩包；候选键按来源与相对路径稳定
    #[test]
    fn scan_folder_finds_mod_jars_recursively() {
        boot_log();
        let root = mml_testutil::temp_dir().join(format!("mml-mod-scan-{}", Uuid::new_v4().simple()));
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(root.join("a.jar"), b"not zip").unwrap();
        std::fs::write(sub.join("b.jar.disabled"), b"not zip").unwrap();
        std::fs::write(sub.join("notes.txt"), b"x").unwrap();
        std::fs::write(root.join("._a.jar"), b"junk").unwrap();

        let list = scan_mod_packages(&[root.clone()]);
        let names: Vec<&str> = list.iter().map(|item| item.file.as_str()).collect();
        assert_eq!(names, ["a.jar", "b.jar.disabled"]);
        assert!(list[0].broken && list[1].broken, "坏 jar 仍保留并标 broken");
        assert!(list[1].disabled, "禁用后缀要标出来");
        assert_eq!(list[0].origin, "a.jar");
        assert_eq!(list[1].origin, "sub/b.jar.disabled");
        assert_ne!(list[0].key, list[1].key);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 压缩包里的模组 jar 逐条扫描，只收 .jar / 禁用后缀条目，候选键与包内路径区分
    #[test]
    fn scan_archive_entries_with_mod_jars() {
        boot_log();
        let root = mml_testutil::temp_dir()
            .join(format!("mml-mod-scan-archive-{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&root).unwrap();
        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/mods/[forge-1.12.2]AllMusic_Client-3.7.4.jar");
        let archive_path = root.join("pack.zip");
        let jar_bytes = std::fs::read(&fixture).unwrap();
        let file = std::fs::File::create(&archive_path).unwrap();
        let mut writer = ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        writer.start_file("mods/a.jar", options).unwrap();
        writer.write_all(&jar_bytes).unwrap();
        writer.start_file("mods/readme.txt", options).unwrap();
        writer.write_all(b"text").unwrap();
        writer.start_file("nested/b.jar.disable", options).unwrap();
        writer.write_all(b"bad").unwrap();
        writer.finish().unwrap();

        let list = scan_mod_packages(&[archive_path.clone()]);
        let names: Vec<&str> = list.iter().map(|item| item.file.as_str()).collect();
        assert_eq!(names, ["a.jar", "b.jar.disable"]);
        let good = &list[0];
        assert!(!good.broken, "合法模组 jar 应解析成功");
        assert!(!good.mod_info.as_ref().unwrap().info.is_empty());
        assert!(!good.disabled);
        assert_eq!(good.origin, "pack.zip/mods/a.jar");
        assert!(list[1].broken && list[1].disabled);
        let bytes = read_mod_package_bytes(&good.source).expect("应从压缩包条目读回字节");
        assert_eq!(bytes.len(), jar_bytes.len());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 模组文件名判定：认 jar 及两种禁用后缀，不认其他压缩包
    #[test]
    fn mod_jar_name_rules() {
        for good in ["a.jar", "A.JAR", "b.jar.disabled", "c.jar.disable"] {
            assert!(is_mod_jar_name(good), "{good} 应认作模组 jar");
        }
        for bad in ["a.zip", "a.jar.txt", "a.jarx", "a.txt"] {
            assert!(!is_mod_jar_name(bad), "{bad} 不该认作模组 jar");
        }
    }
}
