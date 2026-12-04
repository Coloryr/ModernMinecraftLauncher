//! 云同步窗口的进度事件
//!
//! 上传可能几十秒到几分钟（大整合包），界面要能显示到哪个阶段了。

use tauri::{AppHandle, Emitter};

use crate::{dtos::integration_dto::CloudUploadProgressDto, listens};

/// 云同步上传进度，事件名 cloud-upload-progress
///
/// - `app`: 应用句柄，事件发给所有窗口
/// - `dto`: 阶段与进度
#[gui_macros::emit]
pub(crate) fn emit_cloud_upload_progress(app: &AppHandle, dto: CloudUploadProgressDto) {
    let _ = app.emit(listens::CLOUD_UPLOAD_PROGRESS, dto);
}
