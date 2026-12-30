//! 本地 Streamable HTTP 传输
//!
//! 单一端点 POST /mcp：解析 JSON-RPC 消息、校验 Bearer 令牌 / Host / Origin，
//! 响应 application/json（无状态，不建立 SSE 流，也不下发 Mcp-Session-Id）。

use std::{collections::HashMap, sync::Arc, time::Duration};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

use crate::{LATEST_PROTOCOL_VERSION, ServerOptions, SUPPORTED_PROTOCOL_VERSIONS, ToolHandler, dispatch};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(30);

struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

/// 在已绑定的本地监听器上持续接受连接
///
/// - `listener`: 已绑定到回环地址的 TCP 监听器
/// - `handler`: 宿主提供的工具集合
/// - `token`: Bearer 令牌，每个请求都要校验
/// - `options`: initialize 公布的名称 / 版本 / 说明
pub async fn serve(listener: TcpListener, handler: Arc<dyn ToolHandler>, token: String, options: ServerOptions) {
    let options = Arc::new(options);
    let token: Arc<str> = Arc::from(token);
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let handler = handler.clone();
                let token = token.clone();
                let options = options.clone();
                tokio::spawn(async move {
                    handle_connection(stream, handler, token, &options).await;
                });
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    handler: Arc<dyn ToolHandler>,
    token: Arc<str>,
    options: &ServerOptions,
) {
    let request = match timeout(IO_TIMEOUT, read_request(&mut stream)).await {
        Ok(Ok(request)) => request,
        Ok(Err(status)) => {
            let _ = timeout(IO_TIMEOUT, stream.write_all(&plain(status, ""))).await;
            return;
        }
        Err(_) => return,
    };
    let response = process(&request, &handler, &token, options).await;
    let _ = timeout(IO_TIMEOUT, stream.write_all(&response)).await;
    let _ = stream.shutdown().await;
}

/// 校验请求、分发 JSON-RPC 并组成响应字节
async fn process(
    request: &HttpRequest,
    handler: &Arc<dyn ToolHandler>,
    token: &str,
    options: &ServerOptions,
) -> Vec<u8> {
    if request.path != "/mcp" {
        return plain(404, "Not Found");
    }

    let origin = header(request, "origin");
    if let Some(origin) = origin
        && !allowed_origin(origin)
    {
        return plain(403, "Forbidden origin");
    }

    if request.method == "OPTIONS" {
        let mut headers = vec![(
            "Access-Control-Allow-Methods".to_string(),
            "POST, OPTIONS".to_string(),
        )];
        headers.push((
            "Access-Control-Allow-Headers".to_string(),
            "content-type, authorization, mcp-protocol-version, mcp-session-id".to_string(),
        ));
        if let Some(origin) = origin {
            headers.push(("Access-Control-Allow-Origin".to_string(), origin.to_string()));
            headers.push(("Vary".to_string(), "Origin".to_string()));
        }
        return response(204, headers, b"");
    }

    if let Some(host) = header(request, "host")
        && !allowed_host(host)
    {
        return plain(403, "Forbidden host");
    }

    let presented = header(request, "authorization")
        .and_then(|value| {
            let (scheme, rest) = value.split_once(' ')?;
            scheme.eq_ignore_ascii_case("bearer").then_some(rest.trim())
        });
    if presented != Some(token) {
        return response(
            401,
            vec![
                ("WWW-Authenticate".to_string(), "Bearer realm=\"mml-mcp\"".to_string()),
                ("Content-Type".to_string(), "text/plain; charset=utf-8".to_string()),
            ],
            b"Unauthorized",
        );
    }

    if request.method != "POST" {
        return response(
            405,
            vec![
                ("Allow".to_string(), "POST, OPTIONS".to_string()),
                ("Content-Type".to_string(), "text/plain; charset=utf-8".to_string()),
            ],
            b"Method Not Allowed",
        );
    }

    match header(request, "content-type") {
        Some(value) if value.split(';').next().is_some_and(|part| part.trim().eq_ignore_ascii_case("application/json")) => {}
        _ => return plain(415, "Content-Type must be application/json"),
    }

    if let Some(version) = header(request, "mcp-protocol-version")
        && !SUPPORTED_PROTOCOL_VERSIONS.contains(&version.trim())
        && version.trim() != LATEST_PROTOCOL_VERSION
    {
        return json_rpc_response(400, Value::Null, Err((-32600, "Unsupported MCP-Protocol-Version".to_string())));
    }

    let message: Value = match serde_json::from_slice(&request.body) {
        Ok(value) => value,
        Err(_) => return json_rpc_response(400, Value::Null, Err((-32700, "Parse error".to_string()))),
    };
    if message.is_array() {
        return json_rpc_response(400, Value::Null, Err((-32600, "JSON-RPC batching is not supported".to_string())));
    }
    let id = message.get("id").cloned().unwrap_or(Value::Null);
    if !message.is_object() {
        return json_rpc_response(400, id, Err((-32600, "Invalid Request".to_string())));
    }

    match dispatch(handler, options, &message).await {
        Some(value) => {
            let payload = serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec());
            response(
                200,
                vec![("Content-Type".to_string(), "application/json".to_string())],
                &payload,
            )
        }
        None => response(202, Vec::new(), b""),
    }
}

fn header<'a>(request: &'a HttpRequest, name: &str) -> Option<&'a str> {
    request.headers.get(name).map(String::as_str)
}

fn allowed_host(host: &str) -> bool {
    let host = host.trim();
    let name = if host.starts_with('[') {
        host.split_once(']').map(|(name, _)| &name[1..]).unwrap_or(host)
    } else if let Some((name, port)) = host.rsplit_once(':') {
        if port.chars().all(|c| c.is_ascii_digit()) {
            name
        } else {
            host
        }
    } else {
        host
    };
    matches!(name.to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "::1")
}

fn allowed_origin(origin: &str) -> bool {
    let origin = origin.trim().to_ascii_lowercase();
    [
        "http://localhost",
        "http://127.0.0.1",
        "http://[::1]",
        "https://localhost",
        "https://127.0.0.1",
        "https://[::1]",
    ]
    .iter()
    .any(|prefix| origin == *prefix || origin.strip_prefix(prefix).is_some_and(|rest| rest.starts_with(':')))
}

fn status_text(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        _ => "Internal Server Error",
    }
}

fn response(status: u16, headers: Vec<(String, String)>, body: &[u8]) -> Vec<u8> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nConnection: close\r\nContent-Length: {}\r\n",
        status,
        status_text(status),
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}

fn plain(status: u16, text: &str) -> Vec<u8> {
    response(
        status,
        vec![("Content-Type".to_string(), "text/plain; charset=utf-8".to_string())],
        text.as_bytes(),
    )
}

fn json_rpc_response(status: u16, id: Value, outcome: Result<Value, (i64, String)>) -> Vec<u8> {
    let value = match outcome {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
    };
    let payload = serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec());
    response(
        status,
        vec![("Content-Type".to_string(), "application/json".to_string())],
        &payload,
    )
}

async fn read_request(stream: &mut TcpStream) -> Result<HttpRequest, u16> {
    let mut buffer: Vec<u8> = Vec::new();
    let header_end = loop {
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(431);
        }
        let mut chunk = [0u8; 4096];
        let read = timeout(IO_TIMEOUT, stream.read(&mut chunk))
            .await
            .map_err(|_| 408u16)?
            .map_err(|_| 400u16)?;
        if read == 0 {
            return Err(400);
        }
        buffer.extend_from_slice(&chunk[..read]);
    };

    let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next().unwrap_or("").split_whitespace();
    let method = request_line.next().unwrap_or("").to_ascii_uppercase();
    let target = request_line.next().unwrap_or("");
    if method.is_empty() || target.is_empty() {
        return Err(400);
    }
    let path = target.split('?').next().unwrap_or("").to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    if let Some(encoding) = headers.get("transfer-encoding")
        && !encoding.trim().eq_ignore_ascii_case("identity")
    {
        return Err(400);
    }
    let content_length = match headers.get("content-length") {
        Some(value) => value.trim().parse::<usize>().map_err(|_| 400u16)?,
        None => 0,
    };
    if content_length > MAX_BODY_BYTES {
        return Err(413);
    }

    let mut body = buffer[header_end + 4..].to_vec();
    while body.len() < content_length {
        let mut chunk = [0u8; 8192];
        let read = timeout(IO_TIMEOUT, stream.read(&mut chunk))
            .await
            .map_err(|_| 408u16)?
            .map_err(|_| 400u16)?;
        if read == 0 {
            return Err(400);
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);

    Ok(HttpRequest { method, path, headers, body })
}
