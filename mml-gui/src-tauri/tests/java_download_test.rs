//! Java 下载链路集成测试
//!
//! 走完整链路：foojay /packages 拉取候选列表 → 从列表缓存取出下载项 →
//! 下载压缩包 → 解包识别并注册进 Java 列表。
//!
//! 真实联网 + 真实解包；运行目录在仓库 target/temp，git 忽略，可反复复用。
//! 注意：本测试会下载几十 MB 的压缩包，比一般单测慢。

use std::path::PathBuf;
use std::sync::Once;

use mml_gui_lib::dtos::JavaTypes;
use mml_gui_lib::windows::java_download::{
    JavaInstallResult, install_cached, java_download_extract_archive, java_download_get_list,
};
use tokio_util::sync::CancellationToken;

static INIT: Once = Once::new();

/// 运行根目录，核心初始化 / 下载 / Java 存放都在这下面
///
/// # 返回值
///
/// 仓库 target/temp 下的固定目录，git 忽略，可跨进程复用
fn run_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/temp/java-download-test")
}

/// 初始化全局依赖链，进程内只执行一次，与应用 mml_core::init 同构
fn setup() {
    INIT.call_once(|| {
        std::fs::create_dir_all(run_dir()).unwrap();

        mml_core::init(mml_core::CoreInitObj {
            path: run_dir(),
            oauth_key: String::new(),
            curseforge_key: String::new(),
        })
        .expect("核心初始化失败");
        mml_core::load().expect("核心加载失败");
        // 应用在 tauri setup 里做的下载线程池启动
        mml_downloader::start();
    });
}

/// foojay：拉列表 → 下载压缩包 → 解包注册进 Java 列表
#[tokio::test]
async fn foojay_download_and_register() {
    setup();

    // 按当前系统取包：写死 windows 时在 Linux / macOS 上会去下一个几十 MB 的 Windows JRE，
    // 解包也认不出来，等于白跑
    let system = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };

    // jre 包比 jdk 小很多，下载快
    let list = java_download_get_list(
        JavaTypes::Foojay,
        "jre".to_string(),
        21,
        system.to_string(),
        arch.to_string(),
        String::new(),
    )
    .await
    .expect("foojay 拉取列表失败");
    assert!(
        !list.is_empty(),
        "foojay 21/jre/{system}/{arch} 应有候选包"
    );

    // 列表只留能解包的格式：deb / rpm / apk 这类包管理器格式不能出现
    for item in &list {
        let lower = item.filename.to_ascii_lowercase();
        assert!(
            [".zip", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".7z"]
                .iter()
                .any(|ext| lower.ends_with(ext)),
            "不可解包的格式混进列表: {}",
            item.filename
        );
    }

    // 优先 Temurin：包更小、下载地址最稳定；没有 zip 再退到 tar.gz
    let Some(picked) = list
        .iter()
        .find(|item| item.name.starts_with("Temurin") && item.filename.ends_with(".zip"))
        .or_else(|| list.iter().find(|item| item.filename.ends_with(".zip")))
        .or_else(|| list.iter().find(|item| item.filename.ends_with(".tar.gz")))
    else {
        panic!("候选包里应存在可解包的压缩包");
    };
    println!(
        "候选包 {} 个，选择下载: {} ({})",
        list.len(),
        picked.name,
        picked.filename
    );

    // 下载 → 解包 → 注册；与命令走同一条安装流程
    let result = install_cached(&picked.uuid, CancellationToken::new(), |_| {}).await;
    assert!(
        matches!(result, JavaInstallResult::Done),
        "下载 + 解包注册失败: {result:?}"
    );

    // 全新运行目录下，注册进来的 Java 必然来自本次下载
    let all = mml_jvms::get_all_java();
    assert!(!all.is_empty(), "下载后 Java 列表不应为空");
    for item in &all {
        println!(
            "已注册: {} · {} · {} · {} · {}",
            item.name,
            item.version,
            item.java_type,
            item.arch,
            item.path.display()
        );
    }
}

/// Liberica：只拉列表，不下载；确认返回标准 jdk 的二进制包
#[tokio::test]
async fn liberica_list() {
    setup();

    let list = java_download_get_list(
        JavaTypes::Liberica,
        "jdk".to_string(),
        21,
        "windows".to_string(),
        "x64".to_string(),
        String::new(),
    )
    .await
    .expect("liberica 拉取列表失败");
    assert!(!list.is_empty(), "liberica 21/jdk/windows/x64 应有候选包");
    for item in &list {
        let lower = item.filename.to_ascii_lowercase();
        assert!(
            item.name.starts_with("Liberica "),
            "显示名应以 Liberica 开头: {}",
            item.name
        );
        assert!(
            lower.ends_with(".zip") || lower.ends_with(".tar.gz"),
            "只应收能解包的二进制包: {}",
            item.filename
        );
        assert!(!lower.contains("-src."), "源码包不该进列表: {}", item.filename);
        assert!(item.size > 0, "Liberica 列表应带包大小: {}", item.filename);
    }
    println!(
        "候选包 {} 个: {:?}",
        list.len(),
        list.iter().map(|i| i.filename.as_str()).collect::<Vec<_>>()
    );
}

/// Liberica：选项接口给主版本、系统和换算后的架构候选
#[tokio::test]
async fn liberica_options() {
    setup();

    let options = mml_gui_lib::windows::java_download::java_download_get_options(JavaTypes::Liberica)
        .await
        .expect("liberica 拉取选项失败");
    assert!(options.majors.contains(&21), "主版本应含 21");
    assert!(
        options.majors.windows(2).all(|w| w[0] >= w[1]),
        "主版本应按数值降序"
    );
    assert!(options.systems.iter().any(|s| s == "windows"));
    assert_eq!(
        options.types.iter().map(String::as_str).collect::<Vec<_>>(),
        vec!["jdk", "jre"]
    );
    assert!(options.archs.iter().any(|s| s == "x64"));
    assert!(options.archs.iter().any(|s| s == "aarch64"));
}


/// Foojay：发行版筛选只返回指定发行版，选项里带发行版候选
#[tokio::test]
async fn foojay_distribution_filter() {
    setup();

    let options = mml_gui_lib::windows::java_download::java_download_get_options(JavaTypes::Foojay)
        .await
        .expect("foojay 拉取选项失败");
    assert!(
        options.distributions.iter().any(|d| d == "dragonwell"),
        "发行版候选应含 dragonwell"
    );
    assert!(
        options.distributions.iter().any(|d| d == "graalvm_community"),
        "发行版候选应含 graalvm_community"
    );

    let list = java_download_get_list(
        JavaTypes::Foojay,
        "jdk".to_string(),
        21,
        "windows".to_string(),
        "x64".to_string(),
        "dragonwell".to_string(),
    )
    .await
    .expect("foojay 拉取 dragonwell 列表失败");
    assert!(
        !list.is_empty(),
        "foojay 21/jdk/windows/x64/dragonwell 应有候选包"
    );
    for item in &list {
        assert!(
            item.name.starts_with("Dragonwell "),
            "应只返回 Dragonwell: {}",
            item.name
        );
    }
}


/// 自定义导入：解压压缩包并列出其中的 Java 可执行文件
#[tokio::test]
async fn custom_extract_archive_lists_exe() {
    setup();

    let zip_path = run_dir().join("custom-java-test.zip");
    let file = std::fs::File::create(&zip_path).unwrap();
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    for name in ["bin/javaw.exe", "bin/java"] {
        writer.start_file(name, options).unwrap();
        std::io::Write::write_all(&mut writer, b"fake java").unwrap();
    }
    writer.finish().unwrap();

    let res = java_download_extract_archive(zip_path.to_string_lossy().to_string())
        .await
        .expect("解压自定义 Java 压缩包失败");
    assert!(
        res.dir.ends_with("custom-java-test"),
        "解压目录不对: {}",
        res.dir
    );
    assert!(!res.exes.is_empty(), "应列出压缩包里的 Java 可执行文件");
    assert!(
        res.exes
            .iter()
            .any(|p| p.ends_with("javaw.exe") || p.ends_with("java")),
        "候选 exe 不对: {:?}",
        res.exes
    );
}

