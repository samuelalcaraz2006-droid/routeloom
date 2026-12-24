//! Read-only static Next.js App Router scanner implementing [`routeloom_ports::ScannerPort`].

pub mod adr;
pub mod advanced;
pub mod ast;
pub mod backend;
pub mod design;
pub mod e2e;
pub mod glossary;
pub mod middleware;
pub mod resolver;
pub mod routes;
pub mod scanner;
pub mod security;

pub use adr::{scan_adr_decisions, DiscoveredDecision};
pub use advanced::{
    parse_intercept_segment, scan_nextjs_advanced, DiscoveredInterceptingRoute,
    DiscoveredParallelRoute, DiscoveredServerAction, InterceptKind, NextjsAdvancedSummary,
    ServerActionScope,
};
pub use backend::{scan_api_endpoints, scan_email_surfaces, DiscoveredApiEndpoint};
pub use design::{parse_css_tokens, scan_design_contract};
pub use e2e::{scan_e2e_scenarios, DiscoveredScenario, DiscoveredScenarioStep};
pub use glossary::{
    find_glossary_violations, parse_design_glossary_rules, GlossaryRule, GlossaryViolation,
};
pub use middleware::MiddlewareAuthInfo;
pub use routes::{
    dir_to_route_pattern, extract_zone, is_auth_route, is_external_entry_route,
    is_static_public_route, route_pattern_to_title,
};
pub use scanner::NextjsScanner;
pub use security::is_denied_path;
