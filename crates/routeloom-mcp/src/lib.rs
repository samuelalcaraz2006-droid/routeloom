//! JSON-RPC 2.0 `stdio` MCP server with live loopback daemon bridge and standalone fallback.

pub mod bridge;
pub mod server;
pub mod tools;

pub use server::{McpServer, DEFAULT_RATE_LIMIT_PER_MIN, MAX_REQUEST_BYTES};
pub use tools::McpMode;
