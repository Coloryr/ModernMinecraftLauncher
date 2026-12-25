//! Java 可执行文件探测：运行 `java -version` 解析出版本、发行版与架构

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

use mml_sys::{ArchEnum, process_helper};

use crate::JavaInfoObj;

/// 从版本字符串提取主版本号
///
/// 传统格式：1.8.0_201 -> 8
/// 新格式：11.0.2 -> 11, 17.0.1 -> 17
///
/// - `version`: 输入版本号
///
/// # 返回值
///
/// 无法解析时返回 0
fn get_major_version(version: &str) -> i32 {
    if version.starts_with("1.") {
        // 传统版本: 1.8.0 -> 8
        version
            .split('.')
            .nth(1)
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0)
    } else {
        // 新版本: 11.0.2 -> 11
        version
            .split('.')
            .next()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0)
    }
}

/// 从 `java -version` 输出与安装路径识别发行商
///
/// 版本行首词只区分 `openjdk` / `java`，真正的发行商写在运行时行里：
/// `OpenJDK Runtime Environment Temurin-...`、`... Zulu...`；Oracle JDK 只写 `Java(TM)`。
/// 路径只作兜底，因为 `C:\Program Files\Java\openjdk\...` 里也可能装的是 Temurin。
///
/// - `output`: `java -version` 的 stdout 与 stderr
/// - `path`: Java 可执行文件路径
/// - `java_type`: 版本行首词，`openjdk` / `java`
///
/// # 返回值
///
/// 发行商名；认不出时回落到 `OpenJDK` / `Java`
fn detect_vendor(output: &str, path: &Path, java_type: &str) -> String {
    const KNOWN: &[(&str, &str)] = &[
        ("zulu", "Zulu"),
        ("azul", "Zulu"),
        ("temurin", "Temurin"),
        ("adoptium", "Temurin"),
        ("adoptopenjdk", "Temurin"),
        ("semeru", "Semeru"),
        ("openj9", "Semeru"),
        ("ibm", "Semeru"),
        ("corretto", "Amazon Corretto"),
        ("microsoft", "Microsoft"),
        ("liberica", "Liberica"),
        ("bellsoft", "Liberica"),
        ("dragonwell", "Dragonwell"),
        ("graalvm", "GraalVM"),
        ("sapmachine", "SapMachine"),
        ("kona", "Tencent Kona"),
        ("bisheng", "Huawei Bisheng"),
        ("jetbrains", "JetBrains Runtime"),
        ("jbr", "JetBrains Runtime"),
        ("oracle", "Oracle"),
    ];

    let lower = output.to_ascii_lowercase();
    let path_lower = path.to_string_lossy().to_ascii_lowercase();

    // 运行时行里的厂商名优先；路径只在输出里认不出时兜底
    for (needle, name) in KNOWN {
        if lower.contains(needle) {
            return (*name).to_string();
        }
    }
    for (needle, name) in KNOWN {
        if path_lower.contains(needle) {
            return (*name).to_string();
        }
    }

    // Oracle JDK 的运行时不写 Oracle，只写 Java(TM) / Java HotSpot
    if lower.contains("java(tm)") || lower.contains("java hotspot") {
        return "Oracle".to_string();
    }
    if lower.contains("openjdk") || java_type.eq_ignore_ascii_case("openjdk") {
        return "OpenJDK".to_string();
    }
    if java_type.eq_ignore_ascii_case("java") {
        return "Java".to_string();
    }

    if java_type.is_empty() {
        "Java".to_string()
    } else {
        java_type.to_string()
    }
}

/// 获取 Java 信息
///
/// - `file`: 需要检测的 Java 可执行文件路径
///
/// # 返回值
///
/// 解析 `java -version` 成功返回 Java 信息，路径无效或输出异常返回 `None`
pub fn test_java<P: AsRef<Path>>(file: P) -> Option<JavaInfoObj> {
    let path = file.as_ref().to_path_buf();

    if !path.exists() || !path.is_file() {
        return None;
    }

    let working_dir = path
        .parent()
        .and_then(|parent| parent.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    // 扫描软件偶尔会把刚解压出来的 exe 卡住，别让一次检测把整个安装挂死
    let mut child = match process_helper::hidden_command(&path)
        .arg("-version")
        .current_dir(working_dir)
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return None,
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(_) => return None,
    };

    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{}\n{}", stderr, stdout);

    let mut parsed: Option<(String, String)> = None;
    for line in combined.lines() {
        let line = line.trim();
        if line.contains(" version ") || line.contains("\"") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                parsed = Some((
                    parts[0].to_string(),
                    parts[2].trim_matches('"').to_string(),
                ));
                break;
            }
        }
    }

    let (java_type, version) = parsed?;
    let is64 = combined.contains("64-Bit") || combined.contains("64-bit");
    let arch = if cfg!(target_arch = "aarch64") {
        if is64 {
            ArchEnum::AArch64
        } else {
            ArchEnum::Arm
        }
    } else if is64 {
        ArchEnum::X86_64
    } else {
        ArchEnum::X86
    };

    let major_version = get_major_version(&version);
    let vendor = detect_vendor(&combined, &path, &java_type);

    Some(JavaInfoObj {
        name: format!("{}-{}-{}", &java_type, &version, arch.to_string()),
        path,
        version,
        arch,
        java_type,
        major_version,
        vendor,
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use mml_names::names;

    use super::*;

    /// 唯一临时子目录，由进程号 + 自增计数拼成，避免并行冲突
    fn make_temp_dir(name: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = mml_testutil::temp_dir().join(format!(
            "mml-jvms-unit-{}-{}-{}",
            name,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 主版本号解析：传统 1.x 格式
    #[test]
    fn major_version_legacy_format() {
        assert_eq!(get_major_version("1.8.0_201"), 8);
        assert_eq!(get_major_version("1.7.0_80"), 7);
        assert_eq!(get_major_version("1.6"), 6);
    }

    /// 主版本号解析：新格式，JDK 9 起
    #[test]
    fn major_version_new_format() {
        assert_eq!(get_major_version("11.0.2"), 11);
        assert_eq!(get_major_version("17.0.1"), 17);
        assert_eq!(get_major_version("21.0.5+11"), 21);
        assert_eq!(get_major_version("21"), 21);
        assert_eq!(get_major_version("8"), 8);
    }

    /// 主版本号解析：非法输入回落为 0
    #[test]
    fn major_version_invalid_returns_zero() {
        assert_eq!(get_major_version(""), 0);
        assert_eq!(get_major_version("abc"), 0);
        assert_eq!(get_major_version("1.x"), 0);
        assert_eq!(get_major_version("x.8"), 0);
    }

    /// 不存在的路径返回 None
    #[test]
    fn test_java_missing_path_returns_none() {
        let dir = make_temp_dir("missing");
        let result = test_java(dir.join("no-such-java").join(names::JAVA_FILE));
        assert!(result.is_none());
    }

    /// 目录而非文件时返回 None
    #[test]
    fn test_java_directory_returns_none() {
        let dir = make_temp_dir("dir");
        assert!(test_java(&dir).is_none());
    }

    /// 存在但不是可执行 Java 的文件返回 None
    #[test]
    fn test_java_not_java_returns_none() {
        let dir = make_temp_dir("notjava");
        let file = dir.join("not-java.txt");
        fs::write(&file, b"i am not java").unwrap();

        // Windows 上 .txt 无法作为进程启动；Unix 上无可执行权限
        assert!(test_java(&file).is_none(), "普通文本文件不应被识别为 Java");
    }

    /// 用模拟输出验证 `java -version` 的解析逻辑，Windows 走批处理文件
    #[cfg(windows)]
    #[test]
    fn test_java_parses_fake_bat_output() {
        let dir = make_temp_dir("fake-bat");
        // test_java 以 path.parent().parent() 作为工作目录，因此需要 bin 结构
        let bin = dir.join("jdk").join("bin");
        fs::create_dir_all(&bin).unwrap();

        let fake = bin.join("fake-java.bat");
        fs::write(
        &fake,
        "@echo off\r\necho fake java launcher 1>&2\r\necho openjdk version \"17.0.2\" 2024-01-16 1>&2\r\necho OpenJDK 64-Bit Server VM mixed mode 1>&2\r\nexit /b 0\r\n",
    )
    .unwrap();

        let info = test_java(&fake).expect("模拟 java 输出应被正确解析");
        assert_eq!(info.version, "17.0.2");
        assert_eq!(info.major_version, 17);
        assert_eq!(info.java_type, "openjdk");
        assert_eq!(info.vendor, "OpenJDK");
        // 输出包含 64-Bit，架构应与当前系统的 64 位架构一致
        assert_eq!(info.arch, mml_sys::get_system_info().system_arch);
        assert_eq!(info.path, fake);
        assert!(info.name.starts_with("openjdk-17.0.2-"));
    }

    /// 发行商识别：运行时行优先，路径只作兜底
    #[test]
    fn detect_vendor_from_output_and_path() {
        use std::path::Path;

        let empty = Path::new("");
        assert_eq!(
            detect_vendor(
                "openjdk version \"21.0.5\"\nOpenJDK Runtime Environment Temurin-21.0.5+11",
                empty,
                "openjdk"
            ),
            "Temurin"
        );
        assert_eq!(
            detect_vendor(
                "openjdk version \"21.0.5\"\nOpenJDK Runtime Environment Zulu21.38+21-CA",
                empty,
                "openjdk"
            ),
            "Zulu"
        );
        assert_eq!(
            detect_vendor(
                "java version \"21.0.5\"\nJava(TM) SE Runtime Environment",
                empty,
                "java"
            ),
            "Oracle"
        );
        assert_eq!(
            detect_vendor(
                "openjdk version \"21.0.5\"\nOpenJDK Runtime Environment (build 21)",
                empty,
                "openjdk"
            ),
            "OpenJDK"
        );
        assert_eq!(
            detect_vendor("java version \"1.8.0\"", empty, "java"),
            "Java"
        );
        // 输出里没有厂商名时才看路径
        assert_eq!(
            detect_vendor(
                "openjdk version \"21.0.5\"",
                Path::new("C:\\Program Files\\Zulu\\zulu-21"),
                "openjdk"
            ),
            "Zulu"
        );
    }

    /// 用模拟输出验证 `java -version` 的解析逻辑，Unix 走 shell 脚本
    #[cfg(unix)]
    #[test]
    fn test_java_parses_fake_sh_output() {
        let dir = make_temp_dir("fake-sh");
        let bin = dir.join("jdk").join("bin");
        fs::create_dir_all(&bin).unwrap();

        let fake = bin.join("fake-java");
        fs::write(
        &fake,
        "#!/bin/sh\necho 'fake java launcher' >&2\necho 'openjdk version \"17.0.2\" 2024-01-16' >&2\necho 'OpenJDK 64-Bit Server VM mixed mode' >&2\n",
    )
    .unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();

        let info = test_java(&fake).expect("模拟 java 输出应被正确解析");
        assert_eq!(info.version, "17.0.2");
        assert_eq!(info.major_version, 17);
        assert_eq!(info.java_type, "openjdk");
        assert_eq!(info.arch, mml_sys::get_system_info().system_arch);
    }

    /// 可执行文件只输出口令、没有版本信息时返回 None
    #[cfg(windows)]
    #[test]
    fn test_java_output_without_version_returns_none() {
        let dir = make_temp_dir("no-version");
        let bin = dir.join("jdk").join("bin");
        fs::create_dir_all(&bin).unwrap();

        let fake = bin.join("fake-no-version.bat");
        fs::write(&fake, "@echo off\r\necho hello world\r\nexit /b 0\r\n").unwrap();

        assert!(test_java(&fake).is_none(), "无版本行不应被识别为 Java");
    }
}
