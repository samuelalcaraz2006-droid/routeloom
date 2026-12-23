//! Hardened loopback HTTP/SSE daemon for RouteLoom (`axum 0.8`).

pub mod daemon_info;
pub mod error;
pub mod routes;
pub mod security;
pub mod server;
pub mod state;
pub mod studio_assets;

pub use daemon_info::{
    generate_session_token, read_daemon_info, write_daemon_info, DaemonInfo, DaemonInfoGuard,
};
pub use error::ServerError;
pub use security::{constant_time_eq, TOKEN_COOKIE, TOKEN_HEADER};
pub use server::{
    build_router, serve_until_ctrl_c, spawn_server, RunningServer, ServerConfig, DEFAULT_PORT,
};
pub use state::{event_name, event_seq, AppState};
