//! 本地 MCP 服务状态

use serde::{Deserialize, Serialize};

/// 设置页显示与 MCP 客户端配置用的服务状态
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatusDto {
    /// 用户是否启用了本地 MCP 服务
    pub enabled: bool,
    /// 服务是否正在监听
    pub running: bool,
    /// 监听端口，仅绑定 127.0.0.1
    pub port: u16,
    /// MCP 客户端要带的 Bearer 令牌
    pub token: String,
    /// 客户端可直接填写的 Streamable HTTP 地址
    pub url: String,
    /// 最近一次启动失败的原因；正常时为 null
    pub error: Option<String>,
}
