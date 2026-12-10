//! 账户窗口：账户列表 + 微软设备码登录 + Token 刷新
//!
//! 数据由 `mml_auth::auths` 持有，落在 `accounts.json`，这里只做命令与事件转发。

use mml_auth::{
    AuthType, LoginObj, auths,
    legacy::{authlib_injector, little_skin, nide8},
};

use mml_sys::open_helper;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::dtos::account_dto::{AccountStoreDto, AccountStoreViewDto, auth_type_from_str};
use crate::err_keys;
use crate::listens;

// 带命令的子模块必须 `pub(crate)`：生成的 `tauri_commands!` 从 crate 根引用它们
pub(crate) mod oauth;
pub(crate) mod skin;

use self::oauth::microsoft_login;

/// 广播账户变更事件，让各窗口同步刷新列表
///
/// - `app`: 应用句柄，事件发往所有窗口
#[gui_macros::emit]
pub(super) fn emit_account_change(app: &AppHandle) {
    let _ = app.emit(listens::ACCOUNT_CHANGE, ());
}

/// 按 UUID 在账户列表中查找账户
///
/// 账户存储的键是 UUID 与认证类型，同一 UUID 可能对应多条不同类型的账户，
/// 这里只按 UUID 匹配并取第一条。
///
/// - `uuid`: 账户 UUID，不带连字符
///
/// # 返回值
///
/// 没有该 UUID 的账户时返回 `None`；有多条时取列表里的第一条
pub(super) fn find_by_uuid(uuid: &str) -> Option<LoginObj> {
    auths::get_all().into_iter().find(|a| a.uuid == uuid)
}

/// 获取账户列表 + 当前账户
///
/// # 返回值
///
/// 全部账户的 DTO 与当前账户的 UUID，未选任何账户时为 `None`
#[gui_macros::command]
pub fn account_get_accounts() -> AccountStoreViewDto {
    AccountStoreViewDto {
        accounts: auths::get_all()
            .iter()
            .map(AccountStoreDto::from_login)
            .collect(),
        current_uuid: auths::get_current().map(|k| k.uuid),
        locked: auths::current_is_locked(),
    }
}

/// 添加账户；离线与皮肤站等由前端传账户类型与凭据，微软走设备码登录流程
///
/// 皮肤站类 LittleSkin / 外置登录 / 统一通行证会向对应认证服务器发起真实
/// Yggdrasil 登录，服务器地址由认证层存入 `LoginObj.text1` 供后续刷新与皮肤拉取；
/// 离线账户本地直接创建。
///
/// - `app`: 应用句柄，微软登录流程与变更广播都要用
/// - `name`: 账户名，离线账户即游戏内名字
/// - `account_type`: 前端账户类型串：`offline` / `microsoft` / `littleskin` / `selflittleskin` / `authlib` / `nide8`，无法识别按离线处理
/// - `server`: 认证服务器地址；`None` 表示用该类型默认站点，LittleSkin 即官方站
/// - `password`: 账户密码；`None` 视为空串
///
/// # 返回值
///
/// 新建账户的 DTO；失败时返回前端 i18n 错误键，如 `err.loginLocked` / `err.serverEmpty` / `err.nameEmpty`
#[gui_macros::command]
pub async fn account_add_account(
    app: AppHandle,
    name: String,
    account_type: String,
    mut server: Option<String>,
    password: Option<String>,
) -> Result<AccountStoreDto, String> {
    // 登录方式锁定：客户端设置里开关打开且锁定列表非空时，只允许添加其中的类型；
    // 同一类型可有多个锁定条目，各带服务器；传入的服务器须命中其一，都没配则只按类型锁
    let lock = &crate::gui_config::get().client;
    let ty_locks: Vec<&crate::gui_config::LoginLockObj> = if lock.login_lock_on {
        lock.login_lock
            .iter()
            .filter(|s| s.ty == account_type)
            .collect()
    } else {
        Vec::new()
    };
    if lock.login_lock_on && !lock.login_lock.is_empty() && ty_locks.is_empty() {
        return Err(err_keys::LOGIN_LOCKED.to_string());
    }
    let locked_servers: Vec<&str> = ty_locks
        .iter()
        .map(|s| s.server.as_str())
        .filter(|s| !s.is_empty())
        .collect();
    if !locked_servers.is_empty() {
        let entered = server.as_deref().unwrap_or("").trim();
        match locked_servers.iter().find(|s| **s == entered) {
            Some(s) => server = Some((*s).to_string()),
            None => return Err(err_keys::LOGIN_LOCKED.to_string()),
        }
    }

    let auth_type = auth_type_from_str(&account_type);
    if auth_type == AuthType::Custom {
        // 自定义账户要先由主页跟自己的服务器验证，内置表单没有这一步
        return Err(err_keys::ACCOUNT_CUSTOM_PAGE_ONLY.to_string());
    }
    if auth_type == AuthType::OAuth {
        return microsoft_login(&app).await;
    }

    let server = server
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let user = name.trim().to_string();
    let password = password.unwrap_or_default();

    let login = match auth_type {
        AuthType::LittleSkin | AuthType::SelfLittleSkin => {
            // 自建皮肤站必须填服务器地址；LittleSkin 的 server 为 None 时使用官方站
            if auth_type == AuthType::SelfLittleSkin && server.is_none() {
                return Err(err_keys::SERVER_EMPTY.to_string());
            }
            little_skin::authenticate(Uuid::new_v4().to_string(), user, password, server, None)
                .await
        }
        AuthType::AuthlibInjector => {
            let Some(server) = server else {
                return Err(err_keys::SERVER_EMPTY.to_string());
            };
            authlib_injector::authenticate(Uuid::new_v4().to_string(), user, password, server, None)
                .await
        }
        AuthType::Nide8 => {
            let Some(server) = server else {
                return Err(err_keys::SERVER_EMPTY.to_string());
            };
            nide8::authenticate(Uuid::new_v4().to_string(), user, password, server).await
        }
        _ => {
            // 离线账户：本地生成，无凭据
            if user.is_empty() {
                return Err(err_keys::NAME_EMPTY.to_string());
            }
            Ok(LoginObj::new(
                user,
                Uuid::new_v4().to_string(),
                String::new(),
                String::new(),
            ))
        }
    }
    .map_err(|e| e.to_string())?;

    if auths::get_current().is_none() {
        auths::set_current(Some(login.get_key()));
    }
    login.save();
    emit_account_change(&app);
    Ok(AccountStoreDto::from_login(&login))
}

/// 把自定义主页面已验证好的账户写进启动器
///
/// 主页负责跟自己的服务器完成验证；这里只校验字段、落盘并广播。
/// 账户按 `AuthType::Custom` 存，启动时按 Authlib-Injector 注入，
/// 所以 `server` 必须是该服的 Yggdrasil 兼容根地址。
///
/// - `app`: 应用句柄，保存成功后广播变更
/// - `name`: 玩家名
/// - `uuid`: 玩家 UUID，带不带连字符都认
/// - `access_token`: 主页验证拿到的访问令牌
/// - `client_token`: 客户端令牌；不传或为空时生成一个
/// - `server`: 认证服务器根地址，必须是 http / https
/// - `custom_type`: 自定义类型显示名，可空
///
/// # 返回值
///
/// 保存后的账户 DTO；字段不合法时返回对应错误键
#[gui_macros::command]
pub fn account_add_custom_account(
    app: AppHandle,
    name: String,
    uuid: String,
    access_token: String,
    client_token: Option<String>,
    server: String,
    custom_type: Option<String>,
) -> Result<AccountStoreDto, String> {
    let user = name.trim().to_string();
    if user.is_empty() {
        return Err(err_keys::NAME_EMPTY.to_string());
    }
    let token = access_token.trim().to_string();
    if token.is_empty() {
        return Err(err_keys::ACCOUNT_TOKEN_EMPTY.to_string());
    }
    let uuid = Uuid::parse_str(uuid.trim())
        .map_err(|_| err_keys::UUID.to_string())?
        .simple()
        .to_string();
    let server = server.trim().trim_end_matches('/').to_string();
    let parsed =
        reqwest::Url::parse(&server).map_err(|_| err_keys::ACCOUNT_SERVER_INVALID.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(err_keys::ACCOUNT_SERVER_INVALID.to_string());
    }
    let custom_type = custom_type
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if let Some(label) = &custom_type
        && (label.chars().count() > 40 || label.chars().any(char::is_control))
    {
        return Err(err_keys::ACCOUNT_CUSTOM_TYPE_INVALID.to_string());
    }
    let client_token = client_token
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let mut login = LoginObj::new(user, uuid, token, client_token);
    login.auth_type = AuthType::Custom;
    login.text1 = Some(server);
    login.text2 = custom_type;
    if auths::get_current().is_none() {
        auths::set_current(Some(login.get_key()));
    }
    login.save();
    emit_account_change(&app);
    Ok(AccountStoreDto::from_login(&login))
}

/// 用系统浏览器打开微软授权页面
///
/// - `url`: 要打开的授权页地址，含设备码
#[gui_macros::command]
pub fn account_open_browser(url: String) {
    open_helper::open_url(&url);
}

/// 删除账户；被删的是当前账户时自动改选列表里的第一个
///
/// - `app`: 应用句柄，删除成功后广播变更
/// - `uuid`: 要删除的账户 UUID
///
/// # 返回值
///
/// 删掉返回 `Ok(true)`；该 UUID 不存在返回 `Ok(false)`
#[gui_macros::command]
pub fn account_remove_account(app: AppHandle, uuid: String) -> Result<bool, String> {
    let Some(login) = find_by_uuid(&uuid) else {
        return Ok(false);
    };
    // 当前账户按 UserKeyObj 判断：同一 UUID 的不同认证类型是两条账户
    let key = login.get_key();
    if !login.delete() {
        return Err(err_keys::LOBBY_ACCOUNT_LOCKED.into());
    }
    if auths::get_current().as_ref() == Some(&key) {
        auths::set_current(auths::get_all().first().map(|a| a.get_key()));
    }
    emit_account_change(&app);
    Ok(true)
}

/// 刷新账户 Token；按认证类型走 LoginObj::refresh，微软账户走完整 OAuth 刷新链
///
/// - `app`: 应用句柄，刷新成功后广播变更
/// - `uuid`: 要刷新的账户 UUID
///
/// # 返回值
///
/// 刷新成功返回 `Ok(true)`；该 UUID 不存在返回 `Ok(false)`；刷新失败返回认证层错误信息
#[gui_macros::command]
pub async fn account_refresh_account_token(app: AppHandle, uuid: String) -> Result<bool, String> {
    let Some(mut login) = find_by_uuid(&uuid) else {
        return Ok(false);
    };
    login
        .refresh(CancellationToken::new())
        .await
        .map_err(|e| e.to_string())?;
    login.save();
    emit_account_change(&app);
    Ok(true)
}

/// 刷新账户皮肤：清掉内存里的纹理缓存与源地址登记，下次取图重新从会话服务器拉取并渲染
///
/// 本地皮肤文件按内容 SHA1 缓存，服务器换肤后贴图内容变化自动落新文件；
/// webview 侧旧图由前端 bump 图片版本号破掉
///
/// - `app`: 应用句柄，清缓存后广播变更让各窗口重取贴图
/// - `uuid`: 账户 UUID，仅用于校验账户存在
///
/// # 返回值
///
/// 账户不存在时返回 `err.accountMissing`
#[gui_macros::command]
pub fn account_refresh_skin(app: AppHandle, uuid: String) -> Result<(), String> {
    find_by_uuid(&uuid).ok_or(err_keys::ACCOUNT_MISSING)?;
    crate::image_manager::clear_texture_images();
    emit_account_change(&app);
    Ok(())
}

/// 设置当前使用账户
///
/// - `app`: 应用句柄，设置成功后广播变更
/// - `uuid`: 要选中的账户 UUID；空串表示取消选择
///
/// # 返回值
///
/// 设置成功返回 `Ok(true)`，空串取消也算成功；该 UUID 不存在返回 `Ok(false)`
#[gui_macros::command]
pub fn account_set_current_account(app: AppHandle, uuid: String) -> Result<bool, String> {
    // 空串 = 取消选择；登录方式锁定把当前账户滤掉时前端调这个
    if uuid.is_empty() {
        if !auths::set_current(None) {
            return Err(err_keys::LOBBY_ACCOUNT_LOCKED.into());
        }
        emit_account_change(&app);
        return Ok(true);
    }
    let Some(login) = find_by_uuid(&uuid) else {
        return Ok(false);
    };
    if !auths::set_current(Some(login.get_key())) {
        return Err(err_keys::LOBBY_ACCOUNT_LOCKED.into());
    }
    emit_account_change(&app);
    Ok(true)
}

/// 编辑离线账户的名字与 UUID
///
/// 离线账户没有服务器凭据，改名/改 UUID 就是改账户本身，存储键随之更新。
///
/// - `app`: 应用句柄，改名成功后广播变更
/// - `uuid`: 原账户 UUID
/// - `new_name`: 新账户名，首尾空白会被去掉，不能为空
/// - `new_uuid`: 新 UUID，首尾空白会被去掉，不能为空
///
/// # 返回值
///
/// 失败时返回前端 i18n 错误键：`err.accountMissing` / `err.nameEmpty` /
/// `err.uuidEmpty` / `err.uuidConflict`
#[gui_macros::command]
pub fn account_edit_offline(
    app: AppHandle,
    uuid: String,
    new_name: String,
    new_uuid: String,
) -> Result<(), String> {
    let mut login = auths::get(&uuid, AuthType::Offline).ok_or(err_keys::ACCOUNT_MISSING)?;

    let new_name = new_name.trim().to_string();
    let new_uuid = new_uuid.trim().to_string();
    if new_name.is_empty() {
        return Err(err_keys::NAME_EMPTY.to_string());
    }
    if new_uuid.is_empty() {
        return Err(err_keys::UUID_EMPTY.to_string());
    }
    // 新 UUID 不能与其它离线账户冲突，同键会静默覆盖
    if new_uuid != uuid && auths::get(&new_uuid, AuthType::Offline).is_some() {
        return Err(err_keys::UUID_CONFLICT.to_string());
    }

    let was_current = auths::get_current()
        .map(|k| k.uuid == uuid && k.auth_type == AuthType::Offline)
        .unwrap_or(false);

    login.delete();
    login.user_name = new_name;
    login.uuid = new_uuid;
    login.save();

    if was_current {
        auths::set_current(Some(login.get_key()));
    }
    emit_account_change(&app);
    Ok(())
}
