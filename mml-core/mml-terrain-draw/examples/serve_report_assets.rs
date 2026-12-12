//! 报告出图的图片源：把运行时里的真实图片通过本机 HTTP 交给渲染页
//!
//! 出图链路不复制文件，渲染页直接从后端取图：
//! - `/backdrop.png`：报告底图，与 `settings_terrain_bg("report")` 同种子、同尺寸
//! - `/tex/<方块id>_top.png` / `_side.png`：block2d 的顶面与侧面（侧面缺图时回退顶面）
//! - `/block/<方块id>.png`：预渲染的 3D 方块图（月柱顶上贴的那张）
//! - `/launcher.png`：128px 启动器图标
//! - `/health`：探活
//!
//! 运行：`cargo run -p mml-terrain-draw --example serve_report_assets`
//! 环境变量：`MML_REPORT_PORT`（默认 1421）、`MML_RUN_DIR`（默认 target/debug/mml）、
//! `MML_TEST_JAR`（指定客户端 jar）

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use mml_terrain_draw::{
    BackSlice, RenderConfig, SliceConfig, TextureSource, WorldGenEngine, render_slice_stack,
};

/// 报告画布宽，与前端 `REPORT_W` × 2 一致
const REPORT_W: u32 = 2160;
/// 报告画布高，与前端 `REPORT_H` × 2 一致
const REPORT_H: u32 = 4120;
/// 最高地形之上保留的天空格数，与 `layout("report")` 一致
const SKY: u32 = 96;
/// 回填洞穴的邻层深度，与 `FILL_DEPTH` 一致
const FILL_DEPTH: i32 = 8;

fn main() {
    let port = std::env::var("MML_REPORT_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1421u16);
    let run_dir = run_dir();
    let jar = client_jar(&run_dir).expect("找不到客户端 jar，可设置 MML_TEST_JAR");
    let block2d = block2d_dir(&run_dir);
    let block3d = block3d_dir(&run_dir);
    println!("运行目录: {}", run_dir.display());
    println!("客户端 jar: {}", jar.display());
    println!("方块贴图: {}", block2d.display());
    println!("3D 方块图: {}", block3d.display());

    println!("渲染报告底图…");
    let backdrop = render_backdrop(&jar, &block2d).expect("渲染底图失败");
    println!("底图 {} 字节", backdrop.len());

    let blocks = cube_blocks(&block2d);
    println!("1×1 方块 {} 个", blocks.count);
    let state = std::sync::Arc::new(State {
        block2d,
        block3d,
        backdrop,
        blocks: blocks.json,
    });
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("端口被占用");
    println!("图片源已就绪: http://127.0.0.1:{port}/");
    for stream in listener.incoming().flatten() {
        let state = std::sync::Arc::clone(&state);
        std::thread::spawn(move || serve(stream, &state));
    }
}

/// 服务端持有的资源
struct State {
    /// block2d 贴图目录
    block2d: PathBuf,
    /// 预渲染 3D 方块图目录
    block3d: PathBuf,
    /// 预算好的底图 PNG
    backdrop: Vec<u8>,
    /// 全部 1×1 方块的 id（JSON 数组），`/blocks` 用
    blocks: Vec<u8>,
}

/// 全部 1×1 方块的 id：给 `/blocks` 用
struct CubeBlocks {
    /// 方块个数
    count: usize,
    /// JSON 数组
    json: Vec<u8>,
}

/// 扫出全部 1×1 方块的 id
///
/// 后端只给整块立方体出 2D 面：block2d 里的 `<id>_2d_top.png` 正好就是这个集合，
/// 台阶、楼梯、栅栏这类拼出来的几何没有这张图。
///
/// # 返回值
///
/// 见 [`CubeBlocks`]
fn cube_blocks(block2d: &Path) -> CubeBlocks {
    let mut ids: Vec<String> = std::fs::read_dir(block2d)
        .map(|items| {
            items
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name();
                    let name = name.to_str()?;
                    let base = name
                        .strip_prefix("minecraft_")?
                        .strip_suffix("_2d_top.png")?;
                    Some(base.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    let mut json = String::from("[");
    for (index, id) in ids.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push('"');
        json.push_str(id);
        json.push('"');
    }
    json.push(']');
    CubeBlocks {
        count: ids.len(),
        json: json.into_bytes(),
    }
}

/// 运行目录：与桌面壳 debug 构建取的一致
fn run_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("MML_RUN_DIR") {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/mml")
}

/// 版本号最高的客户端 jar
fn client_jar(run_dir: &Path) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("MML_TEST_JAR") {
        let path = PathBuf::from(path);
        if path.exists() {
            return Some(path);
        }
    }
    let mut dirs = vec![run_dir.join("minecraft/libraries/net/minecraft/client")];
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../mml-tex-draw/tests/out/tools"));
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let files: Vec<PathBuf> = if path.is_dir() {
                std::fs::read_dir(&path)
                    .map(|items| items.flatten().map(|item| item.path()).collect())
                    .unwrap_or_default()
            } else {
                vec![path]
            };
            for file in files {
                let Some(name) = file.file_name().and_then(|v| v.to_str()) else {
                    continue;
                };
                let Some(rest) = name.strip_prefix("client-") else {
                    continue;
                };
                let Some(version) = rest.strip_suffix(".jar") else {
                    continue;
                };
                let key: Vec<u32> = version.split('.').map(|part| part.parse().unwrap_or(0)).collect();
                if best.as_ref().is_none_or(|(known, _)| key > *known) {
                    best = Some((key, file));
                }
            }
        }
    }
    best.map(|(_, path)| path)
}

/// block2d 目录：运行目录下那份优先，退回 tex-draw 的测试产物
fn block2d_dir(run_dir: &Path) -> PathBuf {
    let dir = run_dir.join("block2d");
    if dir.is_dir() {
        return dir;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../mml-tex-draw/tests/out/block2d")
}

/// 预渲染 3D 方块图目录：运行目录下那份优先，退回 tex-draw 的测试产物
fn block3d_dir(run_dir: &Path) -> PathBuf {
    let dir = run_dir.join("block");
    if dir.is_dir() {
        return dir;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../mml-tex-draw/tests/out/block")
}

/// 报告底图的随机种子：每次起服务换一个世界，与桌面壳的 `random_seed` 同一套取法
fn random_seed() -> i64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    (nanos as u64 & 0x7fff_ffff_ffff_ffff) as i64
}

/// 渲染报告底图，参数与 `settings_terrain_bg("report")` 一致
fn render_backdrop(jar: &Path, block2d: &Path) -> Result<Vec<u8>, String> {
    let engine = WorldGenEngine::from_jar(jar)?;
    // 与桌面壳一致：报告底图每次换一个随机世界
    let seed = random_seed();
    println!("底图种子: {seed}");
    let probe = engine.generate_slice(&SliceConfig {
        seed,
        start_x: 0,
        z: 0,
        width: 64,
        enable_ores: false,
        enable_trees: true,
        enable_aquifers: false,
    })?;
    let top = probe.surface_y.iter().copied().max().unwrap_or(probe.sea_level) + 10;
    let rows = (top + SKY as i32 - probe.min_y + 1).max(1) as u32;
    let tile = (REPORT_H / rows).max(2);
    let cols = ((REPORT_W / tile).max(24) as usize).min(512);
    let base = SliceConfig {
        seed,
        start_x: 0,
        z: 0,
        width: cols,
        enable_ores: true,
        enable_trees: true,
        enable_aquifers: true,
    };
    let front = engine.generate_slice(&base)?;
    let mut back: Vec<BackSlice> = Vec::with_capacity(FILL_DEPTH as usize * 2);
    for n in 1..=FILL_DEPTH {
        for offset in [n, -n] {
            let slice = engine.generate_slice(&SliceConfig { z: offset, ..base.clone() })?;
            back.push(BackSlice { z_offset: offset, slice });
        }
    }
    let config = RenderConfig {
        tile_size: tile,
        sky_top_margin: SKY,
        ..Default::default()
    };
    let tex_source = TextureSource::Block2dWithJarFallback {
        block2d_dir: block2d.is_dir().then(|| block2d.to_path_buf()),
        jar_path: jar.to_path_buf(),
    };
    let image = render_slice_stack(&front, &back, tex_source, &config)?;
    image.to_png_bytes()
}

/// 处理一次请求
fn serve(mut stream: TcpStream, state: &State) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(clone) => clone,
        Err(_) => return,
    });
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
    // 请求头读到空行即可，不再解析
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
            break;
        }
    }

    let body = match path.as_str() {
        "/health" => Some(("text/plain; charset=utf-8", b"ok".to_vec())),
        "/backdrop.png" => Some(("image/png", state.backdrop.clone())),
        "/blocks" => Some(("application/json; charset=utf-8", state.blocks.clone())),
        "/launcher.png" => {
            let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../mml-gui/src-tauri/icons/128x128.png");
            std::fs::read(icon).ok().map(|png| ("image/png", png))
        }
        other => other
            .strip_prefix("/tex/")
            .and_then(|name| texture(state, name))
            .or_else(|| {
                let name = other.strip_prefix("/block/")?;
                let id = name.strip_suffix(".png")?;
                block3d(state, id)
            })
            .map(|png| ("image/png", png)),
    };

    let response = match body {
        Some((content_type, body)) => {
            let mut head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            head.extend_from_slice(&body);
            head
        }
        None => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
    };
    let _ = stream.write_all(&response);
    let _ = stream.flush();
}

/// 取一张预渲染的 3D 方块图
fn block3d(state: &State, id: &str) -> Option<Vec<u8>> {
    let base = id.strip_prefix("minecraft:").unwrap_or(id);
    std::fs::read(state.block3d.join(format!("minecraft_{base}.png"))).ok()
}

/// 取一张方块贴图：`<id>_top.png` / `<id>_side.png`，侧面缺图时回退顶面
fn texture(state: &State, name: &str) -> Option<Vec<u8>> {
    let (id, face) = if let Some(id) = name.strip_suffix("_top.png") {
        (id, "top")
    } else {
        (name.strip_suffix("_side.png")?, "side")
    };
    let base = id.strip_prefix("minecraft:").unwrap_or(id);
    let dir = &state.block2d;
    let top = dir.join(format!("minecraft_{base}_2d_top.png"));
    let file = if face == "top" {
        top
    } else {
        let side = dir.join(format!("minecraft_{base}_2d.png"));
        if side.exists() { side } else { top }
    };
    std::fs::read(file).ok()
}
