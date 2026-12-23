//! Read-only static Next.js App Router scanner implementing [`routeloom_ports::ScannerPort`].

pub mod ast;
pub mod resolver;
pub mod routes;
pub mod scanner;
pub mod security;

pub use routes::{dir_to_route_pattern, route_pattern_to_title};
pub use scanner::NextjsScanner;
pub use security::is_denied_path;
