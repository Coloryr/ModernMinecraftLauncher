//! 本机 Minecraft 局域网广播实时检测
//!
//! 复用内核的 `GameLan` 客户端：它已经处理了 IPv4 / IPv6、每块网卡加入组播和
//! `[MOTD]` / `[AD]` 解析。这里维护常驻监听，游戏停止广播几秒后自动从列表移除。

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use mml_game::game_lan::{GameLan, GameMotd};

use crate::dtos::LobbyLocalGameDto;

/// 超过这个时间没再收到广播就从列表移除；游戏每 1.5 秒广播一次
const EXPIRE: Duration = Duration::from_secs(5);

/// 一条检测到的游戏及最后一次广播时间
pub(super) struct SeenGame {
    /// 给前端的条目
    game: LobbyLocalGameDto,
    /// 最后一次收到广播的时间
    seen: Instant,
}

/// 本机检测到的游戏，键是端口
pub(super) type SeenGames = Arc<Mutex<HashMap<u16, SeenGame>>>;

/// 建一份空的检测结果
pub(super) fn new_games() -> SeenGames {
    Arc::new(Mutex::new(HashMap::new()))
}

/// 取当前仍有效的游戏列表
///
/// - `games`: 常驻监听写入的结果
///
/// # 返回值
///
/// 按端口排序、已剔除超时条目的列表
pub(super) fn snapshot(games: &SeenGames) -> Vec<LobbyLocalGameDto> {
    let mut map = games.lock().unwrap();
    map.retain(|_, item| item.seen.elapsed() <= EXPIRE);
    let mut list: Vec<_> = map.values().map(|item| item.game.clone()).collect();
    list.sort_by_key(|game| game.port);
    list
}

/// 常驻的局域网监听；释放时停掉接收线程
pub(super) struct LocalScan {
    /// 内核的组播客户端
    client: GameLan,
    /// 事件回调 ID，停止时移除
    handler: u64,
}

impl LocalScan {
    /// 开始监听
    ///
    /// - `games`: 检测结果写入这里，停止监听后仍保留已有列表
    ///
    /// # 返回值
    ///
    /// 监听句柄；创建 socket 或启动接收线程失败时返回 `None`
    pub(super) fn start(games: SeenGames) -> Option<Self> {
        let client = GameLan::new_client().ok()?;
        let sink = games.clone();
        let handler = client.add_event_handler(move |motd: &GameMotd| {
            let Ok(port) = motd.port.trim().parse::<u16>() else {
                return;
            };
            if port == 0 {
                return;
            }
            let mut map = sink.lock().unwrap();
            map.insert(
                port,
                SeenGame {
                    game: LobbyLocalGameDto {
                        motd: strip_colors(&motd.motd),
                        port,
                        address: format!("127.0.0.1:{port}"),
                    },
                    seen: Instant::now(),
                },
            );
        });
        if client.start_read().is_err() {
            return None;
        }
        Some(Self { client, handler })
    }

    /// 停止接收并摘掉回调
    fn stop(&mut self) {
        self.client.stop();
        self.client.remove_event_handler(self.handler);
    }
}

impl Drop for LocalScan {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 去掉 Minecraft 的 `§` 颜色控制符
fn strip_colors(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_color_codes() {
        assert_eq!(strip_colors("§aHello §rWorld"), "Hello World");
    }
}
