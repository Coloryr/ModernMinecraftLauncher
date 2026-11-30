//! 单文件下载主流程
//!
//! 负责已存在文件的复用判断、候选地址回落、分段下载与重试、临时文件落位，以及下载完成后的后处理；
//! HTTP 响应与流式落盘的细节见 transfer，大文件分片见本文件的 download_chunks。

use super::*;
use crate::plan::{ChunkPlan, DownloadCandidate, DownloadPlan};

/// 一次候选地址的下载结果
enum Attempt {
    /// 下好了，临时文件在这里
    Done(PathBuf),
    /// 任务被取消
    Cancel,
    /// 这个候选失败，换下一个
    Fail,
}

/// 下载单个文件
///
/// - `index`: 下载线程序号
/// - `obj`: 下载项目，包含任务和文件信息
pub(crate) fn download(index: u32, mut obj: DownloadObj) {
    if obj.item.base.file.exists() {
        if obj.item.overwrite {
            if let Err(err) = path_helper::delete(&obj.item.base.file) {
                mml_log::error_type(ErrorType::DownloadFileOverFail(DownloadFileOverFailData {
                    file: obj.item.base.file.clone(),
                    error: Box::new(err),
                }));
                // 这条早退也要落到终态，否则界面上这一行会一直停在取到项目时的「初始化」
                obj.item.set_state(DownloadItemState::Error);
                crate::update(index, &obj.item);
                obj.task.fail();
                return;
            }
        } else {
            let check_file = mml_config::read_config().http.check_file;
            if check_file {
                let mut file = match path_helper::open_read(&obj.item.base.file) {
                    Ok(file) => file,
                    Err(err) => {
                        mml_log::error_type(err);
                        obj.item.set_state(DownloadItemState::Error);
                        crate::update(index, &obj.item);
                        obj.task.fail();
                        return;
                    }
                };
                let check = check_hash(&obj.item.base.file, &obj.item.base.hash, &mut file);
                if let Err(err) = check {
                    mml_log::error_type(err);
                } else {
                    // 后处理可能在上一次下载后失败，复用文件时仍须执行。
                    drop(file);
                    finish_download(index, &obj);
                    return;
                }
            }
        }
    }

    let plan: Arc<DownloadPlan> = obj.item.plan.clone();
    let candidates: Vec<DownloadCandidate> = plan.candidates_for(&obj.item.base.url);
    let mut is_cancel = false;

    for candidate in candidates {
        if obj.task.is_cancelled() {
            is_cancel = true;
            break;
        }
        // 这个源本轮已经连续失败太多次：不再为它等超时
        if plan.source_disabled(&candidate.source) {
            continue;
        }

        let attempt = match plan.chunk_for(&obj.item.base.url) {
            Some(chunk) if !plan.is_whole_file(&candidate.url) => {
                match download_chunks(index, &obj, &candidate.url, chunk) {
                    // 分片不可用：同一个候选再试整件，别直接丢掉这个源
                    Attempt::Fail => download_whole(index, &mut obj, &candidate.url),
                    other => other,
                }
            }
            _ => download_whole(index, &mut obj, &candidate.url),
        };

        match attempt {
            Attempt::Done(temp) => {
                plan.mark_ok(&candidate.source);
                // 移动失败也必须记录任务终态，避免调用方一直等待完成。
                if let Err(err) = path_helper::move_file(&temp, &obj.item.base.file) {
                    mml_log::error_type(err);
                    let _ = path_helper::delete(&temp);
                    obj.item.set_state(DownloadItemState::Error);
                    crate::update(index, &obj.item);
                    obj.task.fail();
                    return;
                }
                finish_download(index, &obj);
                return;
            }
            Attempt::Cancel => {
                is_cancel = true;
                break;
            }
            Attempt::Fail => {
                plan.mark_failure(&candidate.source);
            }
        }
    }

    if is_cancel || obj.task.is_cancelled() {
        // 取消不是失败：状态记「已取消」、不计入任务失败数
        obj.item.set_state(DownloadItemState::Cancel);
        crate::update(index, &obj.item);
        obj.task.mark_cancelled();
        return;
    }

    // 所有候选都失败：不移动残缺的临时文件，按失败计入任务
    obj.item.set_state(DownloadItemState::Error);
    crate::update(index, &obj.item);
    obj.task.fail();
}

/// 从一个地址整件下载
///
/// - `index`: 下载线程序号
/// - `obj`: 下载项目
/// - `url`: 本次尝试的地址
///
/// # 返回值
///
/// 见 [`Attempt`]
fn download_whole(index: u32, obj: &mut DownloadObj, url: &str) -> Attempt {
    let mut times = 0;
    let mut use_break = false;
    let mut server_ranges = true;
    let temp_file = crate::gen_temp_file();

    loop {
        if obj.task.is_cancelled() {
            let _ = path_helper::delete(&temp_file);
            return Attempt::Cancel;
        }

        // 发起 HTTP 请求，支持断点续传。客户端先落成局部变量：请求 Future 借用它，
        // 写成 get_work_client().get(..) 的话临时 Arc 活不过这个 Future
        let client = mml_net::get_work_client();
        let offset = if use_break && server_ranges {
            std::fs::metadata(&temp_file)
                .map(|meta| meta.len())
                .unwrap_or(0)
        } else {
            0
        };
        let result = if offset > 0 {
            block_on_cancellable(&obj.task, client.get_ranges(url, offset))
        } else {
            block_on_cancellable(&obj.task, client.get(url))
        };
        let Some(result) = result else {
            let _ = path_helper::delete(&temp_file);
            return Attempt::Cancel;
        };
        let mut resp = match result {
            Ok(resp) => resp,
            Err(err) => {
                if obj.task.is_cancelled() {
                    let _ = path_helper::delete(&temp_file);
                    return Attempt::Cancel;
                }
                obj.item.add_error();
                if is_need_err(&obj.item.base, err, &mut times) {
                    let _ = path_helper::delete(&temp_file);
                    return Attempt::Fail;
                }
                continue;
            }
        };

        if !resp.status().is_success() {
            if offset > 0 {
                server_ranges = false;
            }
            obj.item.add_error();
            let err = ErrorType::HttpError(HttpErrorData {
                url: url.to_string(),
                error: resp.status().canonical_reason().unwrap_or_default().into(),
                status: Some(resp.status().as_u16()),
            });
            if is_need_err(&obj.item.base, err, &mut times) {
                let _ = path_helper::delete(&temp_file);
                return Attempt::Fail;
            }
            continue;
        }

        let append = if resp.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            let Some(total) = resumed_total(&resp, offset) else {
                server_ranges = false;
                obj.item.add_error();
                if is_need_err(
                    &obj.item.base,
                    ErrorType::DownloadRangeError(url.to_string()),
                    &mut times,
                ) {
                    let _ = path_helper::delete(&temp_file);
                    return Attempt::Fail;
                }
                continue;
            };
            obj.item.set_now_size(offset);
            obj.item.set_all_size(total);
            offset > 0
        } else {
            if offset > 0 && resp.status() != reqwest::StatusCode::OK {
                server_ranges = false;
                continue;
            }
            obj.item.set_now_size(0);
            obj.item.set_all_size(resp.content_length().unwrap_or(0));
            false
        };

        // 收到完整响应时重新截断；只有确认 Range 起点后才保留原文件。
        let file = if append {
            path_helper::open_read_write(&temp_file).and_then(|mut file| {
                file.seek(SeekFrom::End(0)).map_err(stream_err)?;
                Ok(file)
            })
        } else {
            path_helper::open_write(&temp_file)
        };
        let mut file = match file {
            Ok(file) => file,
            Err(err) => {
                obj.item.add_error();
                if is_need_err(&obj.item.base, err, &mut times) {
                    let _ = path_helper::delete(&temp_file);
                    return Attempt::Fail;
                }
                continue;
            }
        };

        use_break = resp.status() == reqwest::StatusCode::PARTIAL_CONTENT
            || resp
                .headers()
                .get("Accept-Ranges")
                .and_then(|value| value.to_str().ok())
                == Some("bytes");

        obj.item.set_state(DownloadItemState::GetInfo);
        crate::update(index, &obj.item);

        let result = block_on(write_file(index, obj, &mut resp, &mut file));
        if let Err(err) = result {
            if matches!(
                &err,
                ErrorType::DownloadFileHashError(_) | ErrorType::DownloadFileSizeError(_)
            ) {
                server_ranges = false;
            }
            if obj.task.is_cancelled() {
                let _ = path_helper::delete(&temp_file);
                return Attempt::Cancel;
            }
            obj.item.add_error();
            if is_need_err(&obj.item.base, err, &mut times) {
                let _ = path_helper::delete(&temp_file);
                return Attempt::Fail;
            }
            continue;
        }

        return Attempt::Done(temp_file);
    }
}

/// 下载一个大文件的全部切片并拼成一个临时文件
///
/// 片地址按候选自己的发布根推导：发布根 + chunks/整件 SHA-256/片大小/片号.part。
/// 同一片瞬时错误最多补试一次，哈希不符直接放弃这个候选。
///
/// - `index`: 下载线程序号
/// - `obj`: 下载项目
/// - `candidate`: 本次尝试的候选地址
/// - `chunk`: 分片方案
///
/// # 返回值
///
/// 见 [`Attempt`]
fn download_chunks(
    index: u32,
    obj: &DownloadObj,
    candidate: &str,
    chunk: &ChunkPlan,
) -> Attempt {
    let base = crate::plan::publish_base(candidate);
    if base.is_empty() {
        return Attempt::Fail;
    }
    let temp_file = crate::gen_temp_file();
    let Ok(mut file) = path_helper::open_write(&temp_file) else {
        return Attempt::Fail;
    };
    obj.item.set_all_size(chunk.size);
    obj.item.set_now_size(0);
    obj.item.set_state(DownloadItemState::Download);
    crate::update(index, &obj.item);

    let client = mml_net::get_work_client();
    for (number, part) in chunk.parts.iter().enumerate() {
        if obj.task.is_cancelled() {
            drop(file);
            let _ = path_helper::delete(&temp_file);
            return Attempt::Cancel;
        }
        let url = format!(
            "{}chunks/{}/{}/{:06}.part",
            base,
            chunk.sha256.to_ascii_lowercase(),
            chunk.chunk_size,
            number + 1
        );
        // 瞬时错误补试一次；长度或哈希不符直接换候选
        let mut data = None;
        for _ in 0..2 {
            let Some(result) = block_on_cancellable(&obj.task, client.get_bytes(&url)) else {
                drop(file);
                let _ = path_helper::delete(&temp_file);
                return Attempt::Cancel;
            };
            if let Ok(bytes) = result {
                data = Some(bytes);
                break;
            }
        }
        let Some(bytes) = data else {
            drop(file);
            let _ = path_helper::delete(&temp_file);
            return Attempt::Fail;
        };
        if bytes.len() as u64 != part.size
            || !hash_helper::gen_hash(HashType::Sha256, &bytes).eq_ignore_ascii_case(&part.sha256)
        {
            drop(file);
            let _ = path_helper::delete(&temp_file);
            return Attempt::Fail;
        }
        if let Err(err) = file.write_all(&bytes) {
            drop(file);
            let _ = path_helper::delete(&temp_file);
            mml_log::error_type(stream_err(err));
            return Attempt::Fail;
        }
        obj.item.add_progress(part.size);
        crate::update(index, &obj.item);
    }
    drop(file);

    // 拼完再校验整件，通过才交给外层落位
    let ok = std::fs::metadata(&temp_file)
        .map(|meta| meta.len() == chunk.size)
        .unwrap_or(false)
        && matches!(
            hash_helper::gen_hash_from_file(HashType::Sha256, &temp_file),
            Ok(value) if value.eq_ignore_ascii_case(&chunk.sha256)
        );
    if !ok {
        let _ = path_helper::delete(&temp_file);
        return Attempt::Fail;
    }
    Attempt::Done(temp_file)
}

/// 后处理成功才完成下载项，失败保留文件供下一次重试。
///
/// - `index`: 下载线程序号
/// - `obj`: 下载项目
fn finish_download(index: u32, obj: &DownloadObj) {
    obj.item.set_state(DownloadItemState::Action);
    crate::update(index, &obj.item);
    let res: Result<(), ErrorType> = match &obj.item.base.later {
        LaterRun::None => Ok(()),
        LaterRun::UnpackNative(path_buf) => match path_helper::open_read(&obj.item.base.file) {
            Ok(file) => later_tasks::unpack_native(path_buf, file),
            Err(err) => Err(err),
        },
        LaterRun::UnpackSave(path_buf) => {
            BaseArchive::decompress(ArchiveType::Zip, &obj.item.base.file, path_buf, None)
        }
        // 新文件就位后立即回收旧版本，无需等待整批下载完成。
        LaterRun::ReplaceOld(old) => path_helper::move_to_trash(old),
    };

    if let Err(err) = res {
        mml_log::error_type(err);
        obj.item.set_state(DownloadItemState::Error);
        crate::update(index, &obj.item);
        obj.task.fail();
        return;
    }

    obj.item.set_state(DownloadItemState::Done);
    crate::update(index, &obj.item);
    obj.task.done();
}
