//! 方块列表窗口：方块贴图渲染状态 + IPC 命令，含渲染 / 设图标 / 皮肤方块
//!
//! 从主窗口拆出为独立窗口；渲染进度通过 `block-render` 事件广播，
//! 前端三态视图由状态驱动：未渲染 / 渲染中 / 已渲染。

use std::sync::{
    Arc, LazyLock, Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

use tauri::{AppHandle, Emitter};

use crate::dtos::{BlockGroupDto, BlockGroupsDto, BlockItemDto, BlockStatusDto};
use crate::{image_manager, listens};
use mml_game::gui_hook::IProgressGui;
use mml_names::{Lang, i18_items::error_type::ErrorType};

// 带命令的子模块必须 `pub(crate)`：生成的 `tauri_commands!` 从 crate 根引用它
pub(crate) mod icon;

/// 方块贴图渲染状态，含渲染进度与结果，驱动前端三态视图
struct BlockRenderState {
    /// 渲染中，防重入
    running: AtomicBool,
    /// 进度：已处理数
    now: AtomicU32,
    /// 进度：总数
    total: AtomicU32,
    /// 进度文字
    text: Mutex<Option<String>>,
    /// 上次渲染失败的错误信息
    error: Mutex<Option<String>>,
}

/// 方块贴图渲染进度状态，内存态，`render_status` 查询与事件推送共用
static BLOCK_RENDER: LazyLock<BlockRenderState> = LazyLock::new(|| BlockRenderState {
    running: AtomicBool::new(false),
    now: AtomicU32::new(0),
    total: AtomicU32::new(0),
    text: Mutex::new(None),
    error: Mutex::new(None),
});

/// 方块渲染状态快照，内存进度与渲染结果合并；命令 `block_status` 同名，故叫 render_status
///
/// # 返回值
///
/// 合并后的状态：是否在渲染同时看 GUI 标志与内核的加载标志，其余取内存进度与错误
fn render_status() -> BlockStatusDto {
    BlockStatusDto {
        // 用 O(1) 的 has_rendered：`blocks() / items()` 各返回**全表克隆**，而快照每个进度步都调一次，
        // N 个方块就是 N 次整表拷贝
        rendered: mml_tex_draw::has_rendered(),
        version: mml_tex_draw::block_version(),
        running: BLOCK_RENDER.running.load(Ordering::Acquire) || mml_tex_draw::is_loading(),
        now: BLOCK_RENDER.now.load(Ordering::Acquire),
        total: BLOCK_RENDER.total.load(Ordering::Acquire),
        text: BLOCK_RENDER.text.lock().unwrap().clone(),
        error: BLOCK_RENDER.error.lock().unwrap().clone(),
    }
}

/// 渲染收尾守卫：Drop 时复位 `running` 并广播终态，panic 展开也会执行
struct RenderGuard {
    /// 广播渲染终态用的窗口句柄
    app: AppHandle,
}

impl Drop for RenderGuard {
    /// 复位渲染标志并广播一次终态
    fn drop(&mut self) {
        BLOCK_RENDER.running.store(false, Ordering::Release);
        emit_block_render(&self.app, render_status());
    }
}

/// 方块渲染进度回调：写状态并广播事件；回调全同步，直接 emit
struct BlockRenderGui {
    /// 广播渲染进度用的窗口句柄
    app: AppHandle,
}

impl IProgressGui for BlockRenderGui {
    /// 更新进度文字并广播
    ///
    /// - `text`: 新的进度文字，`None` 表示清空
    fn set_progress_text(&self, text: Option<String>) {
        *BLOCK_RENDER.text.lock().unwrap() = text;
        emit_block_render(&self.app, render_status());
    }

    /// 更新步数进度并广播
    ///
    /// - `value`: 已处理数
    /// - `all`: 总数，`None` 表示本次不改总数
    fn set_progress_now(&self, value: usize, all: Option<usize>) {
        BLOCK_RENDER.now.store(value as u32, Ordering::Release);
        if let Some(all) = all {
            BLOCK_RENDER.total.store(all as u32, Ordering::Release);
        }
        emit_block_render(&self.app, render_status());
    }
}

/// 方块渲染状态事件，进度变化 / 结束时推给方块窗口
///
/// - `app`: 窗口句柄
/// - `data`: 本次要推给前端的状态快照
#[gui_macros::emit]
pub fn emit_block_render(app: &AppHandle, data: BlockStatusDto) {
    let _ = app.emit(listens::BLOCK_RENDER, data);
}

/// 后台读回贴图数据后广播一次方块状态，已打开的方块窗口据此刷新列表
///
/// - `app`: 窗口句柄
pub(crate) fn notify_texture_data_loaded(app: &AppHandle) {
    emit_block_render(app, render_status());
}

/// 渲染是否进行中，供窗口关闭保护用
///
/// 已取消时算「不在渲染」：渲染循环还要几毫秒才退出，若仍拦着，前端「取消 → 关窗」会撞上这段窗口期又弹一次确认
///
/// # 返回值
///
/// 渲染进行中且未被取消时为 `true`
pub fn render_running() -> bool {
    (BLOCK_RENDER.running.load(Ordering::Acquire) || mml_tex_draw::is_loading())
        && !mml_tex_draw::is_cancelled()
}

/// 注册内核侧的渲染进度回调，启动时调用一次
///
/// 供内核侧自行发起的渲染上报事件与进度（`load_blocks` 没传回调那种）；界面触发的渲染自带回调，这里只是兜底
///
/// - `app`: 窗口句柄，回调据此广播进度事件
pub fn set_gui_handel(app: &AppHandle) {
    let gui: Arc<dyn IProgressGui> = Arc::new(BlockRenderGui { app: app.clone() });
    mml_tex_draw::set_gui_handel(Some(gui));
}

/// 分类的固定 uuid：自带分类按 `CAT_ORDER` 下标从全 0 开始编号
///
/// 不在表里的分类（将来的新标签页）用名字派生 UUIDv5，稳定且不会和已登记的撞上。
///
/// - `cat`: 分类原始 id，如 buildingBlocks / playerSkin
///
/// # 返回值
///
/// 形如 `00000000-0000-0000-0000-000000000000` 的 uuid 串
fn cat_uuid(cat: &str) -> String {
    match mml_tex_draw::order::CAT_ORDER
        .iter()
        .position(|c| *c == cat)
    {
        Some(index) => format!("00000000-0000-0000-0000-{index:012}"),
        None => uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, cat.as_bytes()).to_string(),
    }
}

/// 获取方块与物品列表，按请求语言翻译；顺序＝游戏创造栏顺序
///
/// 顺序完全由 crate 给的合并序列 `mml_tex_draw::ordered_entries` 决定：
/// **不要**在这里按分类名 / 方块名排序——显示名是翻译后的文字，随界面语言变，也与游戏内顺序无关。
///
/// - `lang`: 界面语言，`en_us` 取英文、其余一律按中文
///
/// # 返回值
///
/// 方块与物品条目，含名称 / 分类 / 图标地址 / id，顺序即游戏创造栏顺序
#[gui_macros::command]
pub fn block_list(lang: String) -> Vec<BlockItemDto> {
    let lang = if lang == "en_us" {
        Lang::en_us
    } else {
        Lang::zh_cn
    };
    let base = image_manager::image_base_url();
    let version = mml_tex_draw::block_version();
    let item_version = mml_tex_draw::item_version();

    // 分组名从游戏语言文件翻译，键为 itemGroup.<cat>，与方块名同一来源；
    // miss 时回退原值，比如自定义皮肤分组 playerSkin 不是游戏键，前端兜底
    let cat_name = |cat: String| -> String {
        match mml_tex_draw::get_lang(lang, &format!("itemGroup.{cat}")) {
            Some(name) if !name.is_empty() => name,
            _ => cat,
        }
    };

    mml_tex_draw::ordered_entries()
        .into_iter()
        .map(|entry| {
            // 没有创造分类的条目（cat 为空）不进左栏分组，uuid 留空由前端跳过
            let cat_uuid = if entry.cat.is_empty() {
                String::new()
            } else {
                cat_uuid(&entry.cat)
            };
            // 分类已在 ordered_entries 里算过，直接取，不再重复查 block_cat / item_cat；
            // 方块与物品只差名称语言键、图标目录与版本号
            let (name_key, dir, ver) = match entry.kind {
                mml_tex_draw::EntryKind::Block => {
                    (mml_tex_draw::block_name_key(&entry.id), "block", &version)
                }
                mml_tex_draw::EntryKind::Item => (
                    mml_tex_draw::item_name_key(&entry.id),
                    "item",
                    &item_version,
                ),
            };
            // 显示名：语言键翻译，miss 回退 id 尾段，如 minecraft:stone → stone
            let name = name_key
                .and_then(|key| mml_tex_draw::get_lang(lang, &key))
                .unwrap_or_else(|| entry.id.rsplit(':').next().unwrap_or(&entry.id).to_string());
            // 2D 平面贴图按贴图分组（上下同图已合并）；物品与头颅没有，列表为空
            let faces2d = if dir == "block" {
                mml_tex_draw::block_2d_faces(&entry.id)
                    .into_iter()
                    .map(|group| {
                        let face = group.faces.first().map(String::as_str).unwrap_or("side");
                        crate::dtos::Block2dFaceDto {
                            faces: group.faces.join(","),
                            image: format!("{base}/block2d/{face}/{}?v={ver}", entry.id),
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            };

            BlockItemDto {
                name,
                cat: cat_name(entry.cat.clone()),
                cat_id: entry.cat,
                cat_uuid,
                image: format!("{base}/{dir}/{}?v={ver}", entry.id),
                faces2d,
                id: entry.id,
            }
        })
        .collect()
}

/// 玩家皮肤（头颅）分类的左栏键
///
/// 这一栏在没有皮肤方块时也要留着：「添加玩家皮肤」的入口在它里面，而分类键是后端按 [`mml_tex_draw::order::CAT_ORDER`] 派生的 uuid，前端不重复这套规则。
///
/// # 返回值
///
/// 形如 `00000000-0000-0000-0000-000000000011` 的 uuid 串
#[gui_macros::command]
pub fn block_skin_cat() -> String {
    cat_uuid(mml_tex_draw::SKIN_CAT)
}

/// 取方块窗口的用户数据：左栏顺序 / 自建分组 / 收藏
///
/// # 返回值
///
/// 见 [`BlockGroupsDto`]
#[gui_macros::command]
pub fn block_get_groups() -> BlockGroupsDto {
    let obj = crate::block_groups::get();
    BlockGroupsDto {
        order: obj.order,
        groups: obj
            .groups
            .into_iter()
            .map(|(uuid, group)| BlockGroupDto {
                uuid,
                name: group.name,
            })
            .collect(),
        members: obj.members,
        favorites: obj.favorites,
    }
}

/// 整份写回方块窗口的用户数据
///
/// 界面一次只改一处（收藏 / 分组 / 顺序），整份小，直接覆盖最省事；落盘是异步的，见 [`crate::block_groups`]。
///
/// - `data`: 新的完整数据
#[gui_macros::command]
pub fn block_set_groups(data: BlockGroupsDto) {
    crate::block_groups::set(crate::block_groups::BlockGroupsObj {
        order: data.order,
        groups: data
            .groups
            .into_iter()
            .map(|group| {
                (
                    group.uuid,
                    crate::block_groups::BlockGroupObj { name: group.name },
                )
            })
            .collect(),
        members: data.members,
        favorites: data.favorites,
    });
}

/// 获取方块贴图渲染状态
///
/// # 返回值
///
/// 当前渲染状态快照
#[gui_macros::command]
pub async fn block_status() -> BlockStatusDto {
    mml_tex_draw::wait_data_loaded().await;
    render_status()
}

/// 开始渲染方块贴图
///
/// 渲染一律由界面触发，启动时不再自动补渲染。
///
/// - `app`: 窗口句柄，进度与终态都经它广播
/// - `force`: 是否忽略版本短路、强制全量重渲染
///
/// # 返回值
///
/// 成功启动返回 `Ok(true)`；已在渲染中返回 `Ok(false)`，前端据此提示
#[gui_macros::command]
pub async fn block_render_start(app: AppHandle, force: bool) -> Result<bool, String> {
    // 防重入查两处：GUI 的 running 标志 + 内核的 LOADING，后者可能由内核侧自发起一轮、不走 GUI 标志。
    // is_loading 必须先于 swap：它命中就直接返回，若先把 running 置 true 而本轮没有任务复位，标志会卡死
    if mml_tex_draw::is_loading() || BLOCK_RENDER.running.swap(true, Ordering::AcqRel) {
        return Ok(false);
    }

    // 新一轮渲染：清掉上次的错误与进度
    *BLOCK_RENDER.error.lock().unwrap() = None;
    *BLOCK_RENDER.text.lock().unwrap() = None;
    BLOCK_RENDER.now.store(0, Ordering::Release);
    BLOCK_RENDER.total.store(0, Ordering::Release);
    emit_block_render(&app, render_status());

    let gui: Arc<dyn IProgressGui> = Arc::new(BlockRenderGui { app: app.clone() });
    tauri::async_runtime::spawn(async move {
        // 收尾守卫：正常结束、返回 Err、甚至 load_blocks panic 展开，都会走到 Drop，
        // 把 running 复位并广播一次终态。没有它的话，一次 panic 会让 running 永远是
        // true —— `render_running()` 之后永远拦关窗、界面永远停在"已在渲染中"。
        let _guard = RenderGuard { app: app.clone() };

        let result = mml_tex_draw::load_blocks(Some(gui), force).await;
        // 主动取消不算失败，渲染循环随后就退出，状态复位交给守卫统一做
        if let Err(err) = result
            && !matches!(err, ErrorType::TaskCancel)
        {
            *BLOCK_RENDER.error.lock().unwrap() = Some(err.to_string());
        }
    });

    Ok(true)
}

/// 取消正在进行的渲染
///
/// 渲染循环与在途下载都是协作式的，取消后几毫秒内退出本轮，残留的半成品 PNG 不会被登记，下次全量渲染会覆盖。
///
/// - `app`: 窗口句柄，取消后广播一次状态
///
/// # 返回值
///
/// 确实有渲染在进行、已发出取消时返回 `true`；没有可取消的返回 `false`
#[gui_macros::command]
pub fn block_render_cancel(app: AppHandle) -> bool {
    if !render_running() {
        return false;
    }
    mml_tex_draw::cancel();
    emit_block_render(&app, render_status());
    true
}
