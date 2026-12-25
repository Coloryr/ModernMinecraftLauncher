//! 下载线程模块
//!
//! 实现下载工作线程和文件下载的核心逻辑。
//!
//! # 下载流程
//!
//! 1. **检查已存在文件** — 文件已存在且哈希匹配 → 直接后处理
//! 2. **发起 HTTP 请求** — 成功响应才落盘；续传需校验 206 响应的 `Content-Range`
//! 3. **流式写入临时文件** — 边下载边写入，实时更新进度
//! 4. **下载后校验** — 开启文件检查时核对大小与已知哈希值
//! 5. **移至目标路径** — 校验通过后移动临时文件到最终位置
//! 6. **后处理** — 解压 native 库 / 存档文件，成功后才记为完成
//!
//! # 重试策略
//!
//! 单文件最多尝试 3 次（首次加两次重试）；流读取失败可保留已下载数据，
//! 范围或内容校验失败则重新下载。
//!
//! # 文件职责
//!
//! | 文件 | 职责 |
//! | --- | --- |
//! | `worker` | 工作线程与队列消费主循环 |
//! | `download` | 单文件下载主流程与后处理 |
//! | `transfer` | 响应校验与流式落盘 |
//! | `verify` | 大小与哈希校验 |
//! | `retry` | 失败计数与重试判定 |
//! | `runtime` | 共享异步运行时与可取消阻塞执行 |

use std::{
    fs::File,
    future::Future,
    io::{Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

use mml_base::{
    archives::{ArchiveType, BaseArchive},
    file_item::{FileHash, LaterRun},
    hash_helper::{self, HashType},
};
use mml_names::i18_items::error_type::{
    CoreResult, DownloadFileHashErrorData, DownloadFileOverFailData, DownloadFileSizeErrorData,
    DownloadItemFailData, ErrorData,
    ErrorType::{self, StreamError},
    HttpErrorData,
};
use mml_sys::path_helper;
use reqwest::Response;
use semka::Sem;

use crate::{
    DownloadObj, download_item::DownloadItemState, download_task::DownloadTask, later_tasks,
};

mod download;
mod retry;
mod runtime;
mod transfer;
mod verify;
mod worker;

pub(crate) use self::download::download;
pub(crate) use self::retry::is_need_err;
pub(crate) use self::runtime::{block_on, block_on_cancellable};
pub(crate) use self::transfer::{resumed_total, write_file};
pub(crate) use self::verify::{check_hash, stream_err};
pub(crate) use self::worker::DownloadThread;

#[cfg(test)]
mod transfer_tests {
    //! 用本机 HTTP 响应验证下载重试和终态，不启动下载线程池。

    use super::*;
    use mml_base::file_item::FileItemObj;
    use std::{
        fs,
        net::TcpListener,
        sync::Once,
        time::{Duration, Instant},
    };

    fn setup() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let root = crate::test_util::ensure_env();
            {
                let mut config = mml_config::write_config();
                config.http.work_proxy = mml_config::config_obj::ProxyState::None;
                config.http.check_file = true;
            }
            mml_net::init();
            crate::init(&root).unwrap();
        });
    }

    fn server(responses: Vec<String>) -> (String, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let mut requests = Vec::new();
            for response in responses {
                let deadline = Instant::now() + Duration::from_secs(10);
                let mut stream = loop {
                    if let Ok((stream, _)) = listener.accept() {
                        break stream;
                    }
                    assert!(Instant::now() < deadline, "下载器没有发出预期请求");
                    thread::sleep(Duration::from_millis(10));
                };
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut byte = [0u8];
                    stream.read_exact(&mut byte).unwrap();
                    head.push(byte[0]);
                }
                requests.push(String::from_utf8(head).unwrap().to_lowercase());
                stream.write_all(response.as_bytes()).unwrap();
            }
            requests
        });
        (url, handle)
    }

    fn run_download(
        url: String,
        name: &str,
        hash: FileHash,
        later: LaterRun,
    ) -> (
        PathBuf,
        Arc<DownloadTask>,
        Arc<crate::download_item::DownloadItem>,
    ) {
        let target = crate::test_util::make_temp_dir(name).join("download.bin");
        let task = Arc::new(DownloadTask::new(vec![FileItemObj {
            name: name.into(),
            file: target.clone(),
            url,
            hash,
            later,
        }]));
        let item = task.get_item().unwrap();
        download(
            0,
            DownloadObj {
                task: task.clone(),
                item: item.clone(),
            },
        );
        (target, task, item)
    }

    #[test]
    fn resume_keeps_prefix_and_restarts_when_range_is_ignored() {
        setup();
        for resumed in [
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-9/10\r\nContent-Length: 7\r\nConnection: close\r\n\r\ndefghij",
            "HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabcdefghij",
        ] {
            let (url, handle) = server(vec![
            "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabc".into(),
            resumed.into(),
        ]);
            let hash = FileHash::Sha256(hash_helper::gen_hash(HashType::Sha256, b"abcdefghij"));
            let (target, task, item) = run_download(url, "resume", hash, LaterRun::None);
            let requests = handle.join().unwrap();
            assert!(requests[1].contains("range: bytes=3-"));
            assert_eq!(item.get_state(), DownloadItemState::Done);
            assert_eq!(task.completed_count.load(Ordering::SeqCst), 1);
            assert_eq!(fs::read(target).unwrap(), b"abcdefghij");
        }
    }

    #[test]
    fn resume_rejects_wrong_range() {
        setup();
        let (url, handle) = server(vec![
        "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabc".into(),
        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-9/10\r\nContent-Length: 8\r\nConnection: close\r\n\r\ncdefghij".into(),
        "HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabcdefghij".into(),
    ]);
        let (target, _, item) = run_download(url, "wrong-range", FileHash::None, LaterRun::None);
        let requests = handle.join().unwrap();
        assert!(requests[1].contains("range: bytes=3-"));
        assert!(!requests[2].contains("range:"));
        assert_eq!(item.get_state(), DownloadItemState::Done);
        assert_eq!(fs::read(target).unwrap(), b"abcdefghij");
    }

    #[test]
    fn http_error_bodies_never_complete_a_download() {
        setup();
        for status in ["404 Not Found", "500 Internal Server Error"] {
            let response =
                format!("HTTP/1.1 {status}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nerror");
            // 单个文件最多尝试 3 次（首次加两次重试），见 retry::MAX_ATTEMPTS
            let (url, handle) = server(vec![response; 3]);
            let (target, task, item) =
                run_download(url, "http-error", FileHash::None, LaterRun::None);
            assert_eq!(handle.join().unwrap().len(), 3);
            assert_eq!(item.get_state(), DownloadItemState::Error);
            assert_eq!(task.failed_count.load(Ordering::SeqCst), 1);
            assert_eq!(task.completed_count.load(Ordering::SeqCst), 0);
            assert!(!target.exists());
        }
    }

    #[test]
    fn http_range_error_retries_as_a_full_download() {
        setup();
        let (url, handle) = server(vec![
        "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabc".into(),
        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 5\r\nConnection: close\r\n\r\nerror".into(),
        "HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabcdefghij".into(),
    ]);
        let (target, task, item) = run_download(url, "range-error", FileHash::None, LaterRun::None);
        let requests = handle.join().unwrap();
        assert!(requests[1].contains("range: bytes=3-"));
        assert!(!requests[2].contains("range:"));
        assert_eq!(item.get_state(), DownloadItemState::Done);
        assert_eq!(task.completed_count.load(Ordering::SeqCst), 1);
        assert_eq!(fs::read(target).unwrap(), b"abcdefghij");
    }

    #[test]
    fn postprocessing_errors_fail_downloads_and_cached_retries() {
        setup();
        for native in [false, true] {
            let output = crate::test_util::make_temp_dir("unpack-error").join("unpacked");
            let later = if native {
                LaterRun::UnpackNative(output)
            } else {
                LaterRun::UnpackSave(output)
            };
            let (url, handle) = server(vec![
                "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nbad".into(),
            ]);
            let (target, task, item) = run_download(url, "unpack-error", FileHash::None, later);
            assert_eq!(handle.join().unwrap().len(), 1);
            assert_eq!(fs::read(target).unwrap(), b"bad");
            assert_eq!(item.get_state(), DownloadItemState::Error);
            assert_eq!(task.failed_count.load(Ordering::SeqCst), 1);
            assert_eq!(task.completed_count.load(Ordering::SeqCst), 0);

            let retry = Arc::new(DownloadTask::new(vec![item.base.clone()]));
            let retry_item = retry.get_item().unwrap();
            download(
                0,
                DownloadObj {
                    task: retry.clone(),
                    item: retry_item.clone(),
                },
            );
            assert_eq!(retry_item.get_state(), DownloadItemState::Error);
            assert_eq!(retry.failed_count.load(Ordering::SeqCst), 1);
            assert_eq!(retry.completed_count.load(Ordering::SeqCst), 0);
        }
    }

    #[test]
    fn postprocessing_runs_for_a_valid_cached_archive() {
        setup();
        let root = crate::test_util::make_temp_dir("cached-unpack");
        let target = root.join("cached.zip");
        let output = root.join("unpacked");
        let mut writer = zip::ZipWriter::new(fs::File::create(&target).unwrap());
        writer
            .start_file("data.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"cached-data").unwrap();
        writer.finish().unwrap();
        let task = Arc::new(DownloadTask::new(vec![FileItemObj {
            name: "cached-unpack".into(),
            file: target,
            url: "http://127.0.0.1:1/unused".into(),
            hash: FileHash::None,
            later: LaterRun::UnpackSave(output.clone()),
        }]));
        let item = task.get_item().unwrap();
        download(
            0,
            DownloadObj {
                task: task.clone(),
                item: item.clone(),
            },
        );
        assert_eq!(fs::read(output.join("data.txt")).unwrap(), b"cached-data");
        assert_eq!(item.get_state(), DownloadItemState::Done);
        assert_eq!(task.completed_count.load(Ordering::SeqCst), 1);
        assert_eq!(task.failed_count.load(Ordering::SeqCst), 0);
    }

    #[cfg(windows)]
    #[test]
    fn postprocessing_unreadable_cached_file_fails_without_panicking() {
        setup();
        let root = crate::test_util::make_temp_dir("cached-read-error");
        let task = Arc::new(DownloadTask::new(vec![FileItemObj {
            name: "cached-read-error".into(),
            file: root,
            url: "http://127.0.0.1:1/unused".into(),
            hash: FileHash::None,
            later: LaterRun::None,
        }]));
        let item = task.get_item().unwrap();
        download(
            0,
            DownloadObj {
                task: task.clone(),
                item: item.clone(),
            },
        );
        assert_eq!(item.get_state(), DownloadItemState::Error);
        assert_eq!(task.failed_count.load(Ordering::SeqCst), 1);
        assert_eq!(task.completed_count.load(Ordering::SeqCst), 0);
    }

    /// 分片下载：逐片取回、按序拼接，最后校验整件
    #[test]
    fn chunk_plan_assembles_parts() {
        setup();
        let data = b"abcdefghij";
        let parts = [&data[..4], &data[4..8], &data[8..]];
        let responses: Vec<String> = parts
            .iter()
            .map(|part| {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    part.len(),
                    String::from_utf8_lossy(part)
                )
            })
            .collect();
        let (url, handle) = server(responses);
        let base = url.trim_end_matches("/file").to_string();
        let candidate = format!("{base}/files/a.bin");

        let mut plan = crate::plan::DownloadPlan::new();
        plan.add_candidates(
            &candidate,
            vec![crate::plan::DownloadCandidate {
                url: candidate.clone(),
                source: format!("{base}/"),
            }],
        );
        plan.add_chunk(
            &candidate,
            crate::plan::ChunkPlan {
                size: data.len() as u64,
                sha256: hash_helper::gen_hash(HashType::Sha256, data),
                chunk_size: 4,
                parts: parts
                    .iter()
                    .map(|part| crate::plan::ChunkPart {
                        size: part.len() as u64,
                        sha256: hash_helper::gen_hash(HashType::Sha256, part),
                    })
                    .collect(),
            },
        );

        let target = crate::test_util::make_temp_dir("chunk-plan").join("a.bin");
        let task = Arc::new(DownloadTask::new_with_plan(
            vec![FileItemObj {
                name: "a.bin".into(),
                file: target.clone(),
                url: candidate.clone(),
                hash: FileHash::Sha256(hash_helper::gen_hash(HashType::Sha256, data)),
                later: LaterRun::None,
            }],
            plan,
        ));
        let item = task.get_item().unwrap();
        download(
            0,
            DownloadObj {
                task: task.clone(),
                item: item.clone(),
            },
        );

        assert_eq!(handle.join().unwrap().len(), 3);
        assert_eq!(item.get_state(), DownloadItemState::Done);
        assert_eq!(fs::read(target).unwrap(), data);
    }

    /// 候选回落：第一个地址一直 404，换第二个地址成功
    #[test]
    fn candidate_falls_back_to_next_source() {
        setup();
        let body = b"mirror-body";
        let mut responses = vec![
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string();
        3
    ];
        responses.push(format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            String::from_utf8_lossy(body)
        ));
        let (url, handle) = server(responses);
        let base = url.trim_end_matches("/file").to_string();
        let first = format!("{base}/files/a.bin");
        let second = format!("{base}/mirror/files/a.bin");

        let mut plan = crate::plan::DownloadPlan::new();
        plan.add_candidates(
            &first,
            vec![
                crate::plan::DownloadCandidate {
                    url: first.clone(),
                    source: format!("{base}/files/"),
                },
                crate::plan::DownloadCandidate {
                    url: second.clone(),
                    source: format!("{base}/mirror/"),
                },
            ],
        );

        let target = crate::test_util::make_temp_dir("candidate-fallback").join("a.bin");
        let task = Arc::new(DownloadTask::new_with_plan(
            vec![FileItemObj {
                name: "a.bin".into(),
                file: target.clone(),
                url: first,
                hash: FileHash::Sha256(hash_helper::gen_hash(HashType::Sha256, body)),
                later: LaterRun::None,
            }],
            plan,
        ));
        let item = task.get_item().unwrap();
        download(
            0,
            DownloadObj {
                task: task.clone(),
                item: item.clone(),
            },
        );

        assert_eq!(handle.join().unwrap().len(), 4);
        assert_eq!(item.get_state(), DownloadItemState::Done);
        assert_eq!(fs::read(target).unwrap(), body);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use mml_base::file_item::FileHash;

    use super::*;

    /// "hello" 的标准哈希值，公开测试向量
    const HELLO_MD5: &str = "5d41402abc4b2a76b9719d911017c592";
    const HELLO_SHA1: &str = "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d";
    const HELLO_SHA256: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    const HELLO_SHA512: &str = "9b71d224bd62f3785d96d46ad3ea3d73319bfbc2890caadae2dff72519673ca72323c3d99ba5c11d7c7acc6e14b8c5da0c4663475c2e5c3adef46f73bcdec043";

    /// 在临时目录创建内容为 "hello" 的测试文件
    ///
    /// - `name`: 临时子目录的用例特征
    ///
    /// # 返回值
    ///
    /// 返回已写入 `hello` 的文件路径
    fn make_hello_file(name: &str) -> PathBuf {
        let dir = crate::test_util::make_temp_dir(name);
        let file = dir.join("hello.txt");
        fs::write(&file, b"hello").unwrap();
        file
    }

    /// 尝试次数未达上限 3 次时继续重试
    #[test]
    fn is_need_err_allows_under_threshold() {
        crate::test_util::ensure_env();

        // 日志要文件名与地址，测试里给个空项就够
        let item = mml_base::file_item::FileItemObj {
            name: String::new(),
            file: Default::default(),
            url: String::new(),
            hash: Default::default(),
            later: Default::default(),
        };
        let mut times = 0;
        for _ in 0..2 {
            assert!(!is_need_err(&item, ErrorType::TaskCancel, &mut times));
        }
        assert_eq!(times, 2);
    }

    /// 尝试次数达到上限 3 次后放弃
    #[test]
    fn is_need_err_stops_over_threshold() {
        crate::test_util::ensure_env();

        let item = mml_base::file_item::FileItemObj {
            name: String::new(),
            file: Default::default(),
            url: String::new(),
            hash: Default::default(),
            later: Default::default(),
        };
        let mut times = 2;
        assert!(is_need_err(&item, ErrorType::TaskCancel, &mut times));
        assert_eq!(times, 3);
    }

    /// 无需校验时直接通过
    #[test]
    fn check_hash_none_passes() {
        let file = make_hello_file("hash-none");
        let mut stream = fs::File::open(&file).unwrap();
        assert!(check_hash(&file, &FileHash::None, &mut stream).is_ok());
    }

    /// 单哈希 MD5/SHA1/SHA256/SHA512 匹配，且大小写不敏感
    #[test]
    fn check_hash_single_matches() {
        let file = make_hello_file("hash-single");
        let cases = [
            (FileHash::Md5(HELLO_MD5.to_string()), HELLO_MD5),
            (FileHash::Sha1(HELLO_SHA1.to_string()), HELLO_SHA1),
            (FileHash::Sha256(HELLO_SHA256.to_string()), HELLO_SHA256),
            (FileHash::Sha512(HELLO_SHA512.to_string()), HELLO_SHA512),
        ];

        for (hash, expected) in cases {
            // 小写匹配
            let mut stream = fs::File::open(&file).unwrap();
            assert!(
                check_hash(&file, &hash, &mut stream).is_ok(),
                "{expected} 应校验通过"
            );

            // 大写匹配，校验值大小写不敏感
            let upper = hash_to_upper(&hash);
            let mut stream = fs::File::open(&file).unwrap();
            assert!(
                check_hash(&file, &upper, &mut stream).is_ok(),
                "{expected} 大写应校验通过"
            );
        }
    }

    /// 单哈希不匹配时返回错误
    #[test]
    fn check_hash_single_mismatch() {
        let file = make_hello_file("hash-mismatch");
        let wrong = FileHash::Sha256("0".repeat(64));
        let mut stream = fs::File::open(&file).unwrap();
        let result = check_hash(&file, &wrong, &mut stream);
        assert!(result.is_err(), "错误的 SHA256 应校验失败");
    }

    /// 期望值是空串时按"没公布哈希"处理：不校验、也不判失败
    ///
    /// Fabric 的 loader jar 就是这样：上游 JSON 里声明了 sha256 字段但值是空
    #[test]
    fn check_hash_empty_expected_passes() {
        let file = make_hello_file("hash-empty");
        let empty = FileHash::Sha256(String::new());
        let mut stream = fs::File::open(&file).unwrap();
        assert!(
            check_hash(&file, &empty, &mut stream).is_ok(),
            "空期望值不该判失败"
        );
    }

    /// 组合校验 SHA1+SHA256：两者都匹配才通过
    #[test]
    fn check_hash_sha1_sha256() {
        let file = make_hello_file("hash-combo256");

        // 都匹配
        let mut stream = fs::File::open(&file).unwrap();
        let combo = FileHash::Sha1Sha256(HELLO_SHA1.to_string(), HELLO_SHA256.to_string());
        assert!(check_hash(&file, &combo, &mut stream).is_ok());

        // SHA1 匹配但 SHA256 错误
        let mut stream = fs::File::open(&file).unwrap();
        let combo = FileHash::Sha1Sha256(HELLO_SHA1.to_string(), "0".repeat(64));
        assert!(check_hash(&file, &combo, &mut stream).is_err());

        // SHA1 错误时短路，不再校验第二个
        let mut stream = fs::File::open(&file).unwrap();
        let combo = FileHash::Sha1Sha256("0".repeat(40), HELLO_SHA256.to_string());
        assert!(check_hash(&file, &combo, &mut stream).is_err());
    }

    /// 组合校验 SHA1+SHA512：两者都匹配才通过
    #[test]
    fn check_hash_sha1_sha512() {
        let file = make_hello_file("hash-combo512");

        // 都匹配
        let mut stream = fs::File::open(&file).unwrap();
        let combo = FileHash::Sha1Sha512(HELLO_SHA1.to_string(), HELLO_SHA512.to_string());
        assert!(check_hash(&file, &combo, &mut stream).is_ok());

        // SHA1 匹配但 SHA512 错误
        let mut stream = fs::File::open(&file).unwrap();
        let combo = FileHash::Sha1Sha512(HELLO_SHA1.to_string(), "0".repeat(128));
        assert!(check_hash(&file, &combo, &mut stream).is_err());

        // SHA1 错误
        let mut stream = fs::File::open(&file).unwrap();
        let combo = FileHash::Sha1Sha512("0".repeat(40), HELLO_SHA512.to_string());
        assert!(check_hash(&file, &combo, &mut stream).is_err());
    }

    /// 将校验值转为大写，用于测试大小写不敏感比较
    fn hash_to_upper(hash: &FileHash) -> FileHash {
        match hash {
            FileHash::Md5(v) => FileHash::Md5(v.to_uppercase()),
            FileHash::Sha1(v) => FileHash::Sha1(v.to_uppercase()),
            FileHash::Sha256(v) => FileHash::Sha256(v.to_uppercase()),
            FileHash::Sha512(v) => FileHash::Sha512(v.to_uppercase()),
            _ => unreachable!("仅用于单哈希测试"),
        }
    }
}
