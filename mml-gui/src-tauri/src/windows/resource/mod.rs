//! 资源管理窗口：实例的模组 / 材质包 / 存档 / 截图 / 服务器 / 光影包 / 结构 / 数据包列表与操作
//!
//! **一个实例一个窗口**：窗口身份由实例 uuid 派生、打开时就锁定，同一实例重复打开只聚焦，
//! 窗口内不再选择实例，见 `windows/registry` 的窗口族。
//!
//! 列表复用 mml-game 的扫描：模组元数据、材质包 pack.mcmeta、存档 level.dat、
//! servers.dat、光影包语言文件、结构文件 NBT；模组启用 / 禁用 / 删除按 uuid 定位后走
//! `ModObj` 方法；材质包启用 / 禁用按文件名定位后走 `InstanceSettingObj` 的
//! enable / disable_resourcepacks，options.txt 的读写在那儿；其余类型按「目录 + 纯文件名」
//! 直接操作，删除进回收站。图标在列表 DTO 里转 base64 data URL：条目少、体积小，不走图片协议。

// 带命令的子模块必须 `pub(crate)`：生成的 `tauri_commands!` 从 crate 根引用它们
// windows::resource::screenshots::...，私有模块在这里会 E0603
pub(crate) mod auto_mark;
pub(crate) mod datapacks;
pub(crate) mod dep_tree {
    //! 资源窗口的模组依赖图：从窗口模型那份扫描结果里整理出节点与连线
    //!
    //! 这张图原来是在前端建的（`mml-vue/.../composables/modDepGraph.ts`），按 AGENTS.md §12.1
    //! 搬到后端：依赖关系属于"换个界面回来还要用、重新算一遍不便宜"的那一类，
    //! 前端只留 dagre 布局与画，关系一个字都不留。
    //!
    //! 建图口径：
    //! - **按 modid 去重**：同一个前置被多条路径共用、甚至绕回来成环时只画一个节点，
    //!   同一对节点只留一条边；
    //! - 只沿**直接依赖**往下铺，展开过的节点不再往下（否则菱形会展开成指数级）；
    //! - **反向只铺一层**：谁直接声明了它是前置，再往上会牵出整张网，图就没法看了；
    //! - 游戏 / 加载器提供的"虚拟前置"与内核 `provided_version` 同一份名单；
    //! - 加载器 → minecraft 那条不是谁声明的，是运行环境的常识，两边都在图上时补一条。

    pub(crate) mod build;
    mod draft;
    pub(crate) mod related;

    #[cfg(test)]
    mod tests {
        //! 依赖树相关单元测试

        use super::build::*;
        use super::related::*;

        use mml_game::game_mods::ModObj;
        use mml_game::launcher::instance_setting_obj::InstanceSettingObj;
        use mml_game::loader::LoaderType;

        use crate::dtos::{ModDepNodeDto, ModDepTreeDto};

        use std::path::PathBuf;

        use mml_base::range_checker::RangeSyntax;
        use mml_game::game_mods::{DependantInfo, DependantType, ModItemObj};

        /// 造一条前置声明
        ///
        /// - `mod_id`: 前置的 modid
        /// - `optional`: 是不是推荐安装
        /// - `range`: 版本要求
        fn dep(mod_id: &str, optional: bool, range: &str) -> DependantType {
            let info = DependantInfo::parse_required_version(mod_id, range, RangeSyntax::Maven);
            if optional {
                DependantType::Recommend(info)
            } else {
                DependantType::Required(info)
            }
        }

        /// 造一个模组条目，只填建图用得到的字段
        ///
        /// - `mod_id`: modid，同时用作文件名
        /// - `deps`: 它声明的前置，(modid, 是否可选, 版本要求)
        fn item(mod_id: &str, deps: &[(&str, bool, &str)]) -> ModObj {
            let file = PathBuf::from(format!("{mod_id}.jar"));
            ModObj {
                uuid: mml_game::game_mods::gen_mod_uuid(&file),
                file,
                info: vec![ModItemObj {
                    mod_id: mod_id.to_string(),
                    name: mod_id.to_string(),
                    version: Some("1.0".to_string()),
                    loaders: LoaderType::Forge,
                    dependants: deps
                        .iter()
                        .map(|(id, optional, range)| dep(id, *optional, range))
                        .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }
        }

        /// 造实例设置：只要游戏版本与加载器
        fn game(loader: LoaderType, version: &str, loader_version: &str) -> InstanceSettingObj {
            InstanceSettingObj {
                version: version.to_string(),
                loader,
                loader_version: Some(loader_version.to_string()),
                ..Default::default()
            }
        }

        /// 默认实例：Forge 1.20.4 / 47.2.0
        fn forge() -> InstanceSettingObj {
            game(LoaderType::Forge, "1.20.4", "47.2.0")
        }

        /// 建图，列表里的第一个条目当根
        fn tree_of(list: &[ModObj], game: &InstanceSettingObj) -> ModDepTreeDto {
            build_tree(game, list, &list[0].uuid.to_string()).unwrap()
        }

        /// 节点键集合，排序后方便断言"出现且只出现一次"
        fn keys(tree: &ModDepTreeDto) -> Vec<String> {
            let mut keys: Vec<String> = tree.nodes.iter().map(|node| node.key.clone()).collect();
            keys.sort();
            keys
        }

        /// 取一个节点
        fn node<'a>(tree: &'a ModDepTreeDto, key: &str) -> &'a ModDepNodeDto {
            tree.nodes
                .iter()
                .find(|node| node.key == key)
                .expect("节点应当存在")
        }

        /// 同一个前置被两条路径共用：只画一个节点，两条边汇过去
        #[test]
        fn shared_prerequisite_has_one_node_two_edges() {
            let c = item("C", &[]);
            let a = item("A", &[("C", false, "[1.0,)")]);
            let b = item("B", &[("C", false, "*")]);
            let root = item("Root", &[("A", false, "*"), ("B", false, "*")]);

            let tree = tree_of(&[root, a, b, c], &forge());

            assert_eq!(keys(&tree), ["a", "b", "c", "root"]);
            assert_eq!(tree.edges.iter().filter(|edge| edge.to == "c").count(), 2);
            assert_eq!(tree.edges.iter().filter(|edge| edge.backward).count(), 0);
            for key in ["a", "b", "c"] {
                assert!(node(&tree, key).installed, "{key} 应当算装了");
            }
        }

        /// 环：回边标出来且不再展开，节点不重复
        #[test]
        fn cycle_marks_backward_edge() {
            let a = item("A", &[("Root", false, "*")]);
            let root = item("Root", &[("A", false, "*")]);

            let tree = tree_of(&[root, a], &forge());

            assert_eq!(keys(&tree), ["a", "root"]);
            let backward: Vec<_> = tree.edges.iter().filter(|edge| edge.backward).collect();
            assert_eq!(backward.len(), 1);
            assert_eq!(backward[0].from, "a");
            assert_eq!(backward[0].to, "root");
        }

        /// 模组自己依赖自己：只留下一条回边
        #[test]
        fn self_dependency_leaves_one_backward_edge() {
            let root = item("Root", &[("Root", false, "*")]);

            let tree = tree_of(&[root], &forge());

            assert_eq!(keys(&tree), ["root"]);
            assert_eq!(tree.edges.len(), 1);
            assert!(tree.edges[0].backward);
        }

        /// 同一条声明写两遍：只连一条边
        #[test]
        fn duplicated_declaration_has_one_edge() {
            let c = item("C", &[]);
            let root = item("Root", &[("C", false, "*"), ("C", false, "*")]);

            let tree = tree_of(&[root, c], &forge());

            assert_eq!(tree.edges.iter().filter(|edge| edge.to == "c").count(), 1);
        }

        /// 缺失只认强制前置：可选前置没装不算缺失，虚拟前置也不算
        #[test]
        fn missing_only_counts_required() {
            let root = item(
                "Root",
                &[
                    ("Missing", false, "*"),
                    ("Optional", true, "*"),
                    ("Minecraft", false, "*"),
                ],
            );

            let tree = tree_of(&[root], &forge());

            let missing = node(&tree, "missing");
            assert!(missing.missing);
            assert!(!missing.installed);
            assert!(missing.mandatory);

            let optional = node(&tree, "optional");
            assert!(!optional.mandatory);
            assert!(!optional.missing);

            let virtual_node = node(&tree, "minecraft");
            assert!(virtual_node.r#virtual);
            assert!(virtual_node.installed);
            assert!(!virtual_node.missing);
            assert_eq!(virtual_node.version, "1.20.4");

            assert!(
                tree.edges
                    .iter()
                    .find(|edge| edge.to == "optional")
                    .is_some_and(|edge| edge.optional)
            );
        }

        /// 反着只画一层：谁直接依赖它，那一级自己的上游不再展开
        #[test]
        fn reverse_layer_is_one_level() {
            let root = item("Root", &[]);
            let parent = item("Parent", &[("Root", false, "*")]);
            let grand = item("Grand", &[("Parent", false, "*")]);

            let tree = tree_of(&[root, parent, grand], &forge());

            assert_eq!(keys(&tree), ["parent", "root"]);
            let edge = tree
                .edges
                .iter()
                .find(|edge| edge.from == "parent" && edge.to == "root")
                .expect("应当有一条 Parent → Root 的边");
            assert!(!edge.optional);
            assert!(node(&tree, "parent").installed);
        }

        /// 反过来那条边照样分可选 / 必装
        #[test]
        fn reverse_edge_keeps_optional() {
            let root = item("Root", &[]);
            let soft = item("Soft", &[("Root", true, "*")]);

            let tree = tree_of(&[root, soft], &forge());

            let edge = tree
                .edges
                .iter()
                .find(|edge| edge.from == "soft" && edge.to == "root")
                .expect("应当有一条 Soft → Root 的边");
            assert!(edge.optional);
        }

        /// 加载器 → minecraft：两边都在图上时补一条合成边
        #[test]
        fn loader_edge_is_added_when_both_sides_present() {
            let root = item(
                "Root",
                &[("Minecraft", false, "*"), ("MinecraftForge", false, "*")],
            );

            let tree = tree_of(&[root], &forge());

            let link = tree
                .edges
                .iter()
                .find(|edge| edge.from == "minecraftforge" && edge.to == "minecraft")
                .expect("应当补一条 加载器 → minecraft 的边");
            assert!(link.loader);
            // 模组自己声明的那条边不能带上这个标记
            let declared = tree
                .edges
                .iter()
                .find(|edge| edge.from == "root" && edge.to == "minecraft")
                .expect("模组声明的那条边还在");
            assert!(!declared.loader);
        }

        /// 只声明了 minecraft 时不凭空补出加载器
        #[test]
        fn loader_edge_needs_loader_node() {
            let root = item("Root", &[("Minecraft", false, "*")]);

            let tree = tree_of(&[root], &forge());

            assert_eq!(keys(&tree), ["minecraft", "root"]);
            assert!(!tree.edges.iter().any(|edge| edge.loader));
        }

        /// 图标与显示名跟着提供者走，内置 jar 提供的标 nested
        #[test]
        fn provider_details_come_from_the_item() {
            let mut nested = item("Bundled", &[]);
            nested.info[0].name = "Bundled Lib".to_string();
            let mut parent = item("Parent", &[]);
            parent.jar_in_jar = vec![nested];
            let root = item("Root", &[("Bundled", false, "*")]);

            let tree = tree_of(&[root, parent], &forge());

            let found = node(&tree, "bundled");
            assert_eq!(found.label, "Bundled Lib");
            assert!(found.nested);
        }

        /// 根可以是内置模组：图上双击换到它时，uuid 不在顶层列表里
        #[test]
        fn root_can_be_a_nested_item() {
            let nested = item("Bundled", &[("API", false, "*")]);
            let api = item("API", &[]);
            let mut parent = item("Parent", &[]);
            parent.jar_in_jar = vec![nested];
            let list = vec![parent, api];
            let root_uuid = list[0].jar_in_jar[0].uuid.to_string();

            let tree = build_tree(&forge(), &list, &root_uuid).unwrap();

            assert!(tree.nodes.iter().any(|node| node.key == "bundled"));
            assert!(tree.nodes.iter().any(|node| node.key == "api"));
        }

        /// 依赖方与前置：禁用方向找"谁还需要它"
        #[test]
        fn related_on_disable_finds_enabled_dependents() {
            let api = item("API", &[]);
            let user = item("User", &[("API", false, "*")]);
            let soft = item("Soft", &[("API", true, "*")]);
            let mut disabled_user = item("Off", &[("API", false, "*")]);
            disabled_user.disable = true;

            let api_uuid = api.uuid.to_string();
            let user_uuid = user.uuid.to_string();
            let list = vec![api, user, soft, disabled_user];
            let related = related_mods(&list, LoaderType::Forge, &[api_uuid], true);

            assert_eq!(related, vec![user_uuid]);
        }

        /// 前置与依赖方：启用方向找"它要的前置里还有哪些禁用着"
        #[test]
        fn related_on_enable_finds_disabled_prerequisites() {
            let mut api = item("API", &[]);
            api.disable = true;
            let mut lib = item("Lib", &[]);
            lib.disable = true;
            let user = item("User", &[("API", false, "*"), ("Lib", true, "*")]);

            let api_uuid = api.uuid.to_string();
            let user_uuid = user.uuid.to_string();
            let list = vec![api, lib, user];
            let related = related_mods(&list, LoaderType::Forge, &[user_uuid], false);

            // 只收强制前置：Lib 是推荐前置，不进来
            assert_eq!(related, vec![api_uuid]);
        }
    }
}
pub(crate) mod folder;
pub(crate) mod groups {
    //! 资源管理窗口的模组自定义分组与备注：分组表读写、顺序、折叠、成员、备注
    //!
    //! 分组数据落在实例的 `gui_setting.json` 的 `Mod.Groups` / `Mod.ModName`，与 ColorMC 同一套
    //! 口径；分组以 **SHA1** 为成员身份，启用 / 禁用只改文件名，SHA1 不变。
    //!
    //! 所有写入都经 [`edit_mod_setting`]：它用**写锁**把"读文件 → 改 → 写回整份"串起来，
    //! 避免几个命令并发时互相覆盖。

    pub(crate) mod cmds;
    mod state;
}
pub(crate) mod import {
    //! 资源管理窗口的拖拽导入：把拖进来的文件放进**当前分类**对应的目录
    //!
    //! 落点就是当前面板那一类，见 [`dir_of`]：模组 / 资源包 / 光影包 / 截图 / 服务器 /
    //! 结构文件都是"把文件复制进那个目录"；存档页收的是存档压缩包，走内核 `import_save`
    //! 解压成一个存档目录，目录名由压缩包内结构决定，不由调用方指定。
    //!
    //! 同名冲突按"每次问我"处理：先以 `mode = "check"` 预检拿冲突清单，用户在前端弹窗里
    //! 选完再带 `overwrite` / `skip` / `rename` 回来真正导入 —— 判定与落盘都在这一个命令里，
    //! 免得"预检"和"导入"两处对同名口径各写一遍。
    //!
    //! 目录一律跳过：拖进来的东西是目录时不导入、也不报错，前端据此不显示导入遮罩，
    //! 见 useFileDrop 的 accept。

    mod common;
    pub(crate) mod files;
    mod saves;

    #[cfg(test)]
    mod tests {
        //! 导入相关单元测试

        use super::common::*;
        use super::files::*;

        use std::path::{Path, PathBuf};

        use crate::test_support::{cleanup, ensure_boot, temp_dir};

        /// 在 `dir` 下造一个内容为 `name` 的文件
        fn write(dir: &Path, name: &str) -> PathBuf {
            let path = dir.join(name);
            std::fs::write(&path, name.as_bytes()).unwrap();
            path
        }

        /// 在 `dir` 下造一个**指定文件名与内容**的文件，覆盖 / 跳过 / 重命名那几个用例要区分这两者
        fn write_as(dir: &Path, name: &str, text: &str) -> PathBuf {
            let path = dir.join(name);
            std::fs::write(&path, text.as_bytes()).unwrap();
            path
        }

        /// 预检：只报冲突，一个字节都不落盘，也不建目标目录
        #[test]
        fn check_reports_conflicts_without_writing() {
            ensure_boot();
            let root = temp_dir("import-check");
            let src = root.join("src");
            std::fs::create_dir_all(&src).unwrap();
            let a = write(&src, "a.jar");
            let b = write(&src, "b.jar");
            // 目标目录都还不存在：预检不该顺手把它建出来
            let dst = root.join("mods");

            let result = copy_into(&dst, &[a, b], MODE_CHECK).unwrap();
            assert!(result.conflicts.is_empty());
            assert!(result.imported.is_empty());
            assert!(!dst.exists());

            cleanup(&[&root]);
        }

        /// 预检撞上同名：只报那一个，且不动盘上的东西
        #[test]
        fn check_reports_conflict_names() {
            ensure_boot();
            let root = temp_dir("import-conflict");
            let src = root.join("src");
            let dst = root.join("mods");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::create_dir_all(&dst).unwrap();
            let a = write(&src, "a.jar");
            let b = write(&src, "b.jar");
            let old = write(&dst, "a.jar");

            let result = copy_into(&dst, &[a, b], MODE_CHECK).unwrap();
            assert_eq!(result.conflicts, vec![String::from("a.jar")]);
            // 盘上那条还是老内容，预检不是"先删后报"
            assert_eq!(std::fs::read_to_string(&old).unwrap(), "a.jar");

            cleanup(&[&root]);
        }

        /// 没有冲突时直接导入，目标目录不存在就建出来
        #[test]
        fn import_creates_dir_and_copies() {
            ensure_boot();
            let root = temp_dir("import-copy");
            let src = root.join("src");
            std::fs::create_dir_all(&src).unwrap();
            let a = write(&src, "a.jar");
            let dst = root.join("mods");
            assert!(!dst.exists());

            let result = copy_into(&dst, &[a], "overwrite").unwrap();
            assert_eq!(result.imported, vec![String::from("a.jar")]);
            assert_eq!(std::fs::read_to_string(dst.join("a.jar")).unwrap(), "a.jar");

            cleanup(&[&root]);
        }

        /// 覆盖：老内容被新的顶掉，名字不变
        #[test]
        fn import_overwrites_same_name() {
            ensure_boot();
            let root = temp_dir("import-overwrite");
            let src = root.join("src");
            let dst = root.join("mods");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::create_dir_all(&dst).unwrap();
            let a = write_as(&src, "a.jar", "new");
            std::fs::write(dst.join("a.jar"), b"old").unwrap();

            let result = copy_into(&dst, &[a], "overwrite").unwrap();
            assert_eq!(result.imported, vec![String::from("a.jar")]);
            assert_eq!(std::fs::read_to_string(dst.join("a.jar")).unwrap(), "new");

            cleanup(&[&root]);
        }

        /// 跳过：盘上那条原封不动，结果里记一笔
        #[test]
        fn import_skips_same_name() {
            ensure_boot();
            let root = temp_dir("import-skip");
            let src = root.join("src");
            let dst = root.join("mods");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::create_dir_all(&dst).unwrap();
            let a = write_as(&src, "a.jar", "new");
            std::fs::write(dst.join("a.jar"), b"old").unwrap();

            let result = copy_into(&dst, &[a], MODE_SKIP).unwrap();
            assert_eq!(result.skipped, vec![String::from("a.jar")]);
            assert!(result.imported.is_empty());
            assert_eq!(std::fs::read_to_string(dst.join("a.jar")).unwrap(), "old");

            cleanup(&[&root]);
        }

        /// 重命名：老的留着，新的按 ` (n)` 递增找空位，`a (1)` 占了就给 `a (2)`
        #[test]
        fn import_renames_with_next_free_index() {
            ensure_boot();
            let root = temp_dir("import-rename");
            let src = root.join("src");
            let dst = root.join("mods");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::create_dir_all(&dst).unwrap();
            let a = write_as(&src, "a.jar", "new");
            std::fs::write(dst.join("a.jar"), b"old").unwrap();
            std::fs::write(dst.join("a (1).jar"), b"older").unwrap();

            let result = copy_into(&dst, &[a], MODE_RENAME).unwrap();
            assert_eq!(result.imported, vec![String::from("a (2).jar")]);
            assert_eq!(std::fs::read_to_string(dst.join("a.jar")).unwrap(), "old");
            assert_eq!(
                std::fs::read_to_string(dst.join("a (2).jar")).unwrap(),
                "new"
            );

            cleanup(&[&root]);
        }

        /// 一次拖入**多个文件**要全部落盘，不是只导第一个，冲突也逐个判
        #[test]
        fn import_multiple_files_at_once() {
            ensure_boot();
            let root = temp_dir("import-multi");
            let src = root.join("src");
            let dst = root.join("mods");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::create_dir_all(&dst).unwrap();
            let a = write_as(&src, "a.jar", "A");
            let b = write_as(&src, "b.jar", "B");
            let c = write_as(&src, "c.jar", "C");
            // b.jar 的目标位置已有同名：选"跳过"只该跳它一个
            std::fs::write(dst.join("b.jar"), b"old").unwrap();

            let result = copy_into(&dst, &[a, b, c], MODE_SKIP).unwrap();
            assert_eq!(
                result.imported,
                vec![String::from("a.jar"), String::from("c.jar")]
            );
            assert_eq!(result.skipped, vec![String::from("b.jar")]);
            assert_eq!(std::fs::read_to_string(dst.join("a.jar")).unwrap(), "A");
            assert_eq!(std::fs::read_to_string(dst.join("c.jar")).unwrap(), "C");
            assert_eq!(std::fs::read_to_string(dst.join("b.jar")).unwrap(), "old");

            cleanup(&[&root]);
        }

        /// 目录一律跳过：不导入、不报错，这是"拖目录不显示导入标志"那条的兜底
        #[test]
        fn directories_are_skipped() {
            ensure_boot();
            let root = temp_dir("import-dir");
            let dst = root.join("mods");
            std::fs::create_dir_all(&dst).unwrap();
            let folder = root.join("some-pack");
            std::fs::create_dir_all(&folder).unwrap();
            write(&folder, "inside.jar");

            let result = copy_into(&dst, &[folder], "overwrite").unwrap();
            assert!(result.imported.is_empty());
            assert!(result.skipped.is_empty());
            assert_eq!(std::fs::read_dir(&dst).unwrap().count(), 0);

            cleanup(&[&root]);
        }

        /// 没扩展名 / 多个点的文件名不被 ` (n)` 规则弄坏
        #[test]
        fn rename_keeps_name_without_extension() {
            ensure_boot();
            let root = temp_dir("import-rename-noext");
            let src = root.join("src");
            let dst = root.join("mods");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::create_dir_all(&dst).unwrap();
            let a = write(&src, "servers.dat");
            std::fs::write(dst.join("servers.dat"), b"old").unwrap();

            let result = copy_into(&dst, &[a], MODE_RENAME).unwrap();
            assert_eq!(result.imported, vec![String::from("servers (1).dat")]);

            cleanup(&[&root]);
        }
    }
}
mod model;

// 删实例前要问一句"这个实例的资源窗口还有没有在跑的操作"：model 是私有模块，
// 这里再导出一份给 windows::main 用
pub(crate) use self::model::instance_busy;
pub(crate) mod mods;
pub(crate) mod pack;
pub(crate) mod packs;
pub(crate) mod rename;
pub(crate) mod saves;
pub(crate) mod schematics;
pub(crate) mod screenshots;
pub(crate) mod servers;
pub(crate) mod shaders;
pub(crate) mod update;
pub(crate) mod view;

/// 关窗前终止本窗口还在跑的操作，见 [`model::cancel_window`]
pub(crate) use model::cancel_window;

use std::path::{Path, PathBuf};

use crate::err_keys;
use mml_base::hash_helper;
use mml_game::GameInstance;
use mml_game::game_saves::SaveObj;
use mml_game::launcher::instance_setting_obj::InstanceSettingObj;
use mml_names::names;
use uuid::Uuid;

/// 模组目录，`kind` 入参之一
const KIND_MODS: &str = "mods";
/// 材质包目录
pub(super) const KIND_RESOURCEPACKS: &str = "resourcepacks";
/// 存档目录
pub(super) const KIND_SAVES: &str = "saves";
/// 截图目录，screenshots 子模块也要用
pub(super) const KIND_SCREENSHOTS: &str = "screenshots";
/// 光影包目录
pub(super) const KIND_SHADERPACKS: &str = "shaderpacks";
/// 结构文件目录
pub(super) const KIND_SCHEMATICS: &str = "schematics";
/// 服务器，打开的是游戏根目录
const KIND_SERVERS: &str = "servers";
/// 数据包，存档子页，需配合 parent = 存档目录名
pub(super) const KIND_DATAPACKS: &str = "datapacks";

/// 解析实例 uuid
///
/// - `uuid`: 实例 uuid 字符串
///
/// # 返回值
///
/// uuid 非法返回 `err.uuid`，实例不存在返回 `err.gameNotFound`
pub(super) fn parse_instance(uuid: &str) -> Result<GameInstance, String> {
    let uuid = Uuid::parse_str(uuid).map_err(|_| err_keys::UUID.to_string())?;
    mml_game::get_instance(&uuid).ok_or_else(|| err_keys::GAME_NOT_FOUND.to_string())
}

/// 实例下的资源目录路径，拿设置本体，给"已经取了快照"的调用方用
///
/// - `game`: 实例设置本体，调用方已持有的快照
/// - `kind`: 资源类别，取值 `mods` / `resourcepacks` / `saves` / `screenshots` /
///   `shaderpacks` / `schematics` / `servers`
///
/// # 返回值
///
/// 未知类别返回 `err.fileTypeNotFound`
pub(super) fn dir_of(game: &InstanceSettingObj, kind: &str) -> Result<PathBuf, String> {
    Ok(match kind {
        KIND_MODS => game.get_mods_path(),
        KIND_RESOURCEPACKS => game.get_resourcepacks_path(),
        KIND_SAVES => game.get_saves_path(),
        KIND_SCREENSHOTS => game.get_screenshots_path(),
        KIND_SHADERPACKS => game.get_shaderpacks_path(),
        KIND_SCHEMATICS => game.get_schematics_path(),
        KIND_SERVERS => game.get_game_path(),
        _ => return Err(err_keys::FILE_TYPE_NOT_FOUND.to_string()),
    })
}

/// 实例下的资源目录路径，锁内只取路径后立即释放
///
/// - `instance`: 实例句柄
/// - `kind`: 资源类别，见 [`dir_of`]
///
/// # 返回值
///
/// 类别未知返回 `err.fileTypeNotFound`
pub(super) fn instance_dir(instance: &GameInstance, kind: &str) -> Result<PathBuf, String> {
    let game = instance.read().unwrap();
    dir_of(&game, kind)
}

/// 校验"存档目录名"：只接受**纯名字**，防路径穿越，返回可直接 join 的路径
///
/// 数据包挂在某个存档下，前端把存档目录名原样传过来 —— 那是 IPC 入参，
/// 必须按"目录 + 纯文件名"的同一口径挡一次，与 [`resource_file`] 一致。
///
/// - `parent`: 存档目录名，前后空白会被去掉
///
/// # 返回值
///
/// 空串 / 带路径分隔符 / 上跳的名字返回 `err.fileName`
pub(super) fn check_parent(parent: &str) -> Result<&Path, String> {
    let parent = parent.trim();
    let path = Path::new(parent);
    if parent.is_empty() || path.file_name() != Some(path.as_os_str()) {
        return Err(err_keys::FILE_NAME.to_string());
    }
    Ok(path)
}

/// 数据包的落点：`saves/<存档目录名>/datapacks`
///
/// - `game`: 实例设置本体，调用方已持有的快照
/// - `parent`: 存档目录名，见 [`check_parent`]
///
/// # 返回值
///
/// 存档目录名非法时返回 `err.fileName`
pub(super) fn datapack_dir(game: &InstanceSettingObj, parent: &str) -> Result<PathBuf, String> {
    let parent = check_parent(parent)?;
    Ok(game
        .get_saves_path()
        .join(parent)
        .join(names::GAME_DATAPACK_DIR))
}

/// 目录 + 纯文件名定位一个资源文件，防路径穿越
///
/// - `instance`: 实例句柄
/// - `kind`: 资源类别，见 [`dir_of`]
/// - `name`: 纯文件名，不带目录分隔符
///
/// # 返回值
///
/// 类别未知或名字不是纯文件名时返回对应错误串
pub(super) fn resource_file(
    instance: &GameInstance,
    kind: &str,
    name: &str,
) -> Result<PathBuf, String> {
    let dir = instance_dir(instance, kind)?;
    let name_path = Path::new(name);
    if name.is_empty() || name_path.file_name() != Some(name_path.as_os_str()) {
        return Err(err_keys::FILE_NAME.to_string());
    }
    let file = dir.join(name_path);
    if !file.starts_with(&dir) {
        return Err(err_keys::FILE_NAME.to_string());
    }
    Ok(file)
}

/// 图片字节转 data URL；没有图时返回空串
///
/// - `bytes`: 图片原始字节，`None` 与空数组都按没有图处理
///
/// # 返回值
///
/// `data:<mime>;base64,<...>`；没有图时是空串
pub(super) fn data_url(bytes: Option<&Vec<u8>>) -> String {
    match bytes {
        Some(data) if !data.is_empty() => format!(
            "data:{};base64,{}",
            image_mime(data),
            hash_helper::gen_base64_bytes(data)
        ),
        _ => String::new(),
    }
}

/// 按魔术字节认图片 MIME，认不出的按 `image/png`
///
/// 以前一律写死 `image/png`，但模组 logo 里 JPG / GIF 很常见：声明错了
/// 只能靠浏览器嗅探兜底，WebView2 会兜但不该指望。
///
/// - `data`: 图片文件开头的字节
///
/// # 返回值
///
/// `image/jpeg` / `image/gif` / `image/bmp` / `image/webp` / `image/png`
fn image_mime(data: &[u8]) -> &'static str {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        "image/gif"
    } else if data.starts_with(b"BM") {
        "image/bmp"
    } else if data.len() >= 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/png"
    }
}

/// 异步实例方法放阻塞线程执行的通用包装，锁卫不跨 await，future 保持 Send
///
/// - `instance`: 实例句柄
/// - `f`: 拿到设置快照后在阻塞线程上执行的同步逻辑
///
/// # 返回值
///
/// `f` 的结果；阻塞任务 panic / 被取消时返回错误串
async fn block_on_instance<T: Send + 'static>(
    instance: GameInstance,
    f: impl FnOnce(InstanceSettingObj) -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // 取快照后**立刻放锁**再把快照交给 f：读锁卫活到 f 里的话，f 内 `block_on`
        // 跑异步方法如 get_saves 会和写锁互相卡死，clippy 的 await_holding_lock 报的就是这条
        let game = instance.read().unwrap().clone();
        f(game)
    })
    .await
    .map_err(|err| err.to_string())
}

/// 获取实例的存档列表，异步扫描放阻塞线程执行
///
/// - `instance`: 实例句柄
///
/// # 返回值
///
/// 存档列表；扫描失败返回内核给的错误串
pub(super) async fn load_saves(
    instance: GameInstance,
) -> Result<Vec<mml_game::game_saves::SaveObj>, String> {
    block_on_instance(instance, |game| {
        tokio::runtime::Handle::current().block_on(async { game.get_saves().await })
    })
    .await
}

/// 按目录名找存档，目录名是 saves 下的一级目录
///
/// - `instance`: 实例句柄
/// - `dir`: 存档目录名，即 saves 下的一级目录
///
/// # 返回值
///
/// 找不到返回 `err.saveNotFound`
pub(super) async fn find_save(instance: GameInstance, dir: &str) -> Result<SaveObj, String> {
    let dir = dir.to_string();
    let saves = load_saves(instance).await?;
    saves
        .into_iter()
        .find(|item| {
            item.path
                .file_name()
                .map(|n| *n.to_string_lossy() == dir)
                .unwrap_or(false)
        })
        .ok_or_else(|| err_keys::SAVE_NOT_FOUND.to_string())
}

#[cfg(test)]
mod tests {
    use super::check_parent;
    use super::image_mime;
    use super::mods::{mod_note, mod_note_key};
    use std::collections::HashMap;
    use std::path::{MAIN_SEPARATOR, Path};

    /// 按魔术字节认 MIME；认不出来的一律 png，PNG 自己的魔数也走这条
    #[test]
    fn test_image_mime() {
        assert_eq!(
            image_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            "image/png"
        );
        assert_eq!(image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
        assert_eq!(image_mime(b"GIF89a..."), "image/gif");
        assert_eq!(image_mime(b"GIF87a..."), "image/gif");
        assert_eq!(image_mime(b"BM\x00\x00"), "image/bmp");
        assert_eq!(image_mime(b"RIFF\x00\x00\x00\x00WEBPVP8 "), "image/webp");
        // 太短 / 认不出来：退回 png，不 panic
        assert_eq!(image_mime(b""), "image/png");
        assert_eq!(image_mime(b"RIFF"), "image/png");
        assert_eq!(image_mime(b"\x00\x01\x02\x03"), "image/png");
    }

    /// 存档目录名只收**纯名字**：带分隔符 / 上跳 / 空白一律拒绝，这是数据包落点的路径穿越防线
    #[test]
    fn test_check_parent() {
        assert_eq!(check_parent("New World").unwrap(), Path::new("New World"));
        // 前后空白不算名字的一部分
        assert_eq!(
            check_parent("  New World  ").unwrap(),
            Path::new("New World")
        );

        let nested = format!("a{MAIN_SEPARATOR}b");
        let bad = [
            "",
            "   ",
            ".",
            "..",
            "../x",
            &nested,
            &format!("..{MAIN_SEPARATOR}..{MAIN_SEPARATOR}x"),
        ];
        for item in bad {
            assert!(check_parent(item).is_err(), "{item:?} 不该通过");
        }
        // 反斜杠只有在 Windows 上才是分隔符；macOS / Linux 上它是普通文件名字符
        #[cfg(windows)]
        assert!(check_parent("..\\x").is_err(), "..\\x 不该通过");
    }

    /// 备注的键：禁用后缀要剥掉，这样启用 / 禁用来回切时备注才是同一份
    #[test]
    fn test_mod_note_key() {
        assert_eq!(mod_note_key("sodium.jar"), "sodium.jar");
        assert_eq!(mod_note_key("sodium.jar.disabled"), "sodium.jar");
        assert_eq!(mod_note_key("sodium.jar.disable"), "sodium.jar");
        // 名字里本来就带 disabled 的不许误伤，只认结尾
        assert_eq!(mod_note_key("disabled.jar"), "disabled.jar");
    }

    /// 读备注：归一键优先，退化到原始文件名，即 ColorMC 在禁用状态下写的那个
    #[test]
    fn test_mod_note() {
        let mut notes: HashMap<String, Option<String>> = HashMap::new();
        notes.insert("sodium.jar".into(), Some("优化".into()));
        assert_eq!(mod_note(&notes, "sodium.jar"), "优化");
        assert_eq!(mod_note(&notes, "sodium.jar.disabled"), "优化");

        // 只有带后缀那个键也能读出来，那是别的启动器写的
        let mut legacy: HashMap<String, Option<String>> = HashMap::new();
        legacy.insert("old.jar.disabled".into(), Some("旧备注".into()));
        assert_eq!(mod_note(&legacy, "old.jar.disabled"), "旧备注");

        // 没有 / 值为 None / 文件名为空：都返回空串，不 panic
        assert_eq!(mod_note(&notes, "missing.jar"), "");
        assert_eq!(mod_note(&notes, ""), "");
        let mut empty: HashMap<String, Option<String>> = HashMap::new();
        empty.insert("none.jar".into(), None);
        assert_eq!(mod_note(&empty, "none.jar"), "");
    }
}
