//! M²L 启动器的 MCP 协议核心
//!
//! 提供 JSON-RPC 2.0 的 MCP 消息分发与本地 Streamable HTTP 传输（仅绑定回环地址、Bearer 鉴权）。
//! 具体工具由宿主通过 [`ToolHandler`] 注入，本 crate 不依赖 GUI。

mod http;

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};

pub use http::serve;

/// 当前实现对齐的 MCP 规范版本
pub const LATEST_PROTOCOL_VERSION: &str = "2025-06-18";

/// initialize 握手时可回显的协议版本；其余值统一回落到 [`LATEST_PROTOCOL_VERSION`]
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// MCP 服务端对外公布的名称与说明
#[derive(Debug, Clone)]
pub struct ServerOptions {
    /// 服务名，出现在 initialize 的 serverInfo.name
    pub name: String,
    /// 服务版本号，出现在 serverInfo.version
    pub version: String,
    /// initialize 返回给客户端的使用说明
    pub instructions: String,
}

/// 一条 MCP 工具声明
#[derive(Debug, Clone)]
pub struct ToolDefinition {
    /// 工具名，模型按此调用 tools/call
    pub name: String,
    /// 可选的展示标题
    pub title: Option<String>,
    /// 给模型看的工具用途说明
    pub description: String,
    /// JSON Schema（type: object）参数声明
    pub input_schema: Value,
}

impl ToolDefinition {
    /// 转成 tools/list 的 JSON 条目
    pub fn to_json(&self) -> Value {
        let mut value = json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input_schema,
        });
        if let Some(title) = &self.title {
            value["title"] = Value::String(title.clone());
        }
        value
    }
}

/// 一次工具调用的结果
#[derive(Debug, Clone)]
pub struct CallResult {
    /// 返回给客户端的文本内容
    pub text: String,
    /// 为 true 时表示工具执行失败，客户端按 isError 处理
    pub is_error: bool,
}

impl CallResult {
    /// 成功结果
    pub fn ok(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: false,
        }
    }

    /// 工具执行失败的结果
    pub fn err(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: true,
        }
    }
}

/// 宿主提供的工具集合与执行入口
#[async_trait]
pub trait ToolHandler: Send + Sync {
    /// 列出全部可调用工具
    fn tools(&self) -> Vec<ToolDefinition>;

    /// 执行一个工具；arguments 已由协议层保证是对象
    async fn call(&self, name: &str, arguments: Value) -> CallResult;
}

/// 把一条 JSON-RPC 消息转成响应；通知返回 None
pub(crate) async fn dispatch(handler: &Arc<dyn ToolHandler>, options: &ServerOptions, message: &Value) -> Option<Value> {
    let Some(object) = message.as_object() else {
        return Some(rpc_error(Value::Null, -32600, "Invalid Request"));
    };
    let has_id = object.contains_key("id");
    // 不带 id 的通知（notifications/initialized 等）不回消息
    if !has_id {
        return None;
    }
    let id = object.get("id").cloned().unwrap_or(Value::Null);
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(rpc_error(id, -32600, "Invalid Request"));
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return Some(rpc_error(id, -32600, "Invalid Request"));
    };
    let params = object.get("params").cloned().unwrap_or(Value::Null);

    let outcome: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(initialize_result(options, &params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": handler.tools().iter().map(ToolDefinition::to_json).collect::<Vec<_>>(),
        })),
        "tools/call" => call_tool(handler, &params).await,
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    Some(match outcome {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err((code, message)) => rpc_error(id, code, &message),
    })
}

/// 处理 initialize：回显客户端请求的受支持版本，否则回落到最新版本
fn initialize_result(options: &ServerOptions, params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    let version = requested
        .filter(|value| SUPPORTED_PROTOCOL_VERSIONS.contains(value))
        .unwrap_or(LATEST_PROTOCOL_VERSION);
    json!({
        "protocolVersion": version,
        "capabilities": {"tools": {"listChanged": false}},
        "serverInfo": {"name": options.name, "version": options.version},
        "instructions": options.instructions,
    })
}

/// 执行 tools/call 并包装为 MCP 的 content / isError 结构
async fn call_tool(handler: &Arc<dyn ToolHandler>, params: &Value) -> Result<Value, (i64, String)> {
    let Some(object) = params.as_object() else {
        return Err((-32602, "Invalid params".to_string()));
    };
    let Some(name) = object.get("name").and_then(Value::as_str) else {
        return Err((-32602, "Invalid params: name is required".to_string()));
    };
    if !handler.tools().iter().any(|tool| tool.name == name) {
        return Err((-32602, format!("Unknown tool: {name}")));
    }
    let arguments = object.get("arguments").cloned().unwrap_or_else(|| json!({}));
    if !arguments.is_object() {
        return Err((-32602, "Invalid params: arguments must be an object".to_string()));
    }

    let result = handler.call(name, arguments).await;
    let mut value = json!({
        "content": [{"type": "text", "text": result.text}],
    });
    if result.is_error {
        value["isError"] = Value::Bool(true);
    }
    Ok(value)
}

/// 标准 JSON-RPC 错误对象
fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    const CRLF: &str = "\x0d\x0a";

    struct Echo;

    #[async_trait]
    impl ToolHandler for Echo {
        fn tools(&self) -> Vec<ToolDefinition> {
            vec![ToolDefinition {
                name: "echo".into(),
                title: Some("Echo".into()),
                description: "echo text".into(),
                input_schema: json!({"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}),
            }]
        }

        async fn call(&self, _name: &str, arguments: Value) -> CallResult {
            CallResult::ok(arguments.get("text").and_then(Value::as_str).unwrap_or("").to_string())
        }
    }

    async fn start() -> std::net::SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler: Arc<dyn ToolHandler> = Arc::new(Echo);
        tokio::spawn(serve(
            listener,
            handler,
            "secret".to_string(),
            ServerOptions { name: "test-mcp".into(), version: "0.1.0".into(), instructions: "test only".into() },
        ));
        addr
    }

    async fn send(addr: std::net::SocketAddr, request: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        stream.read_to_end(&mut out).await.unwrap();
        let text = String::from_utf8_lossy(&out).to_string();
        let separator = format!("{CRLF}{CRLF}");
        let (head, body) = text.split_once(&separator).unwrap_or((text.as_str(), ""));
        let status = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|status| status.parse().ok())
            .unwrap_or(0);
        (status, body.to_string())
    }

    /// 拼一条标准 POST /mcp 请求；extra 是插在 Authorization 之前的附加头行
    fn post_with(addr: std::net::SocketAddr, method: &str, extra: &str, body: &str) -> String {
        let request = format!(
            "{method} /mcp HTTP/1.1{CRLF}Host: 127.0.0.1:{}{CRLF}Authorization: Bearer secret{CRLF}{extra}Content-Type: application/json{CRLF}Accept: application/json, text/event-stream{CRLF}Content-Length: {}{CRLF}Connection: close{CRLF}{CRLF}{body}",
            addr.port(),
            body.len()
        );
        request
    }

    fn post(addr: std::net::SocketAddr, body: &str) -> String {
        post_with(addr, "POST", "", body)
    }

    #[tokio::test]
    async fn initialize_list_call_and_errors() {
        let addr = start().await;

        let (status, body) = send(addr, &post(addr, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#)).await;
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(value["result"]["serverInfo"]["name"], "test-mcp");
        assert!(value["result"]["capabilities"]["tools"].is_object());
        assert_eq!(value["result"]["instructions"], "test only");

        let (status, body) = send(addr, &post(addr, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)).await;
        assert_eq!(status, 202);
        assert!(body.is_empty());

        let (status, body) = send(addr, &post(addr, r#"{"jsonrpc":"2.0","id":"t","method":"tools/list"}"#)).await;
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["result"]["tools"][0]["name"], "echo");
        assert_eq!(value["result"]["tools"][0]["title"], "Echo");
        assert!(value["result"]["tools"][0]["inputSchema"].is_object());

        let (status, body) = send(addr, &post(addr, r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"echo","arguments":{"text":"hi"}}}"#)).await;
        assert_eq!(status, 200);
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["result"]["content"][0]["text"], "hi");
        assert!(value["result"].get("isError").is_none());

        let (_, body) = send(addr, &post(addr, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"missing","arguments":{}}}"#)).await;
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["error"]["code"], -32602);

        let (_, body) = send(addr, &post(addr, r#"{"jsonrpc":"2.0","id":4,"method":"no/such"}"#)).await;
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["error"]["code"], -32601);

        let (_, body) = send(addr, &post(addr, r#"{"jsonrpc":"2.0","id":5,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#)).await;
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["result"]["protocolVersion"], LATEST_PROTOCOL_VERSION);
    }

    #[tokio::test]
    async fn auth_origin_and_host_are_checked() {
        let addr = start().await;
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

        // 缺令牌：把头行换掉后仍应因为鉴权失败直接 401
        let raw = post(addr, body).replace("Authorization: Bearer secret", "X-No-Auth: 1");
        assert_eq!(send(addr, &raw).await.0, 401);

        // 非回环 Origin（DNS rebinding）
        let raw = post_with(addr, "POST", &format!("Origin: https://evil.example{CRLF}"), body);
        assert_eq!(send(addr, &raw).await.0, 403);

        // 非回环 Host
        let raw = post(addr, body).replacen(&format!("Host: 127.0.0.1:{}", addr.port()), "Host: evil.example", 1);
        assert_eq!(send(addr, &raw).await.0, 403);

        // 本地 Origin 允许
        let raw = post_with(addr, "POST", &format!("Origin: http://localhost:6274{CRLF}"), body);
        assert_eq!(send(addr, &raw).await.0, 200);

        // 错误 MCP-Protocol-Version 头
        let raw = post_with(addr, "POST", &format!("MCP-Protocol-Version: 1999-01-01{CRLF}"), body);
        assert_eq!(send(addr, &raw).await.0, 400);

        // 不存在的路径
        let raw = post(addr, body).replacen("/mcp ", "/nope ", 1);
        assert_eq!(send(addr, &raw).await.0, 404);

        // 允许浏览器的本地跨域预检
        let preflight = format!(
            "OPTIONS /mcp HTTP/1.1{CRLF}Host: localhost:{}{CRLF}Origin: http://localhost:6274{CRLF}Connection: close{CRLF}{CRLF}",
            addr.port()
        );
        assert_eq!(send(addr, &preflight).await.0, 204);
    }
}
