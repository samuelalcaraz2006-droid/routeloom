use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use routeloom_model::StateCoverage;
use routeloom_ports::{ScanOptions, ScannerPort};
use routeloom_scanner_nextjs::{dir_to_route_pattern, is_denied_path, NextjsScanner};
use tempfile::TempDir;

fn demo_saas_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/demo-saas")
        .canonicalize()
        .expect("demo-saas fixture exists")
}

#[test]
fn scans_demo_saas_routes_states_edges_and_resolved_components() {
    let scanner = NextjsScanner;
    let result = scanner
        .scan(&demo_saas_root(), &ScanOptions::default())
        .expect("scan succeeds");

    let routes: BTreeSet<&str> = result
        .surfaces
        .iter()
        .map(|s| s.route_pattern.as_str())
        .collect();
    assert_eq!(routes.len(), 13);
    for expected in [
        "/",
        "/pricing",
        "/login",
        "/signup",
        "/onboarding",
        "/dashboard",
        "/quotes",
        "/quotes/new",
        "/quotes/[id]",
        "/clients",
        "/invoices",
        "/settings",
        "/settings/billing",
    ] {
        assert!(routes.contains(expected), "missing route {expected}");
    }

    // `/quotes` inherits loading + error + not-found AND resolves `@/components/QuoteDrawer`.
    let quotes = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/quotes")
        .expect("quotes surface");
    assert_eq!(quotes.states.loading, StateCoverage::Covered);
    assert_eq!(quotes.states.error, StateCoverage::Covered);
    assert!(quotes.has_not_found);
    assert_eq!(quotes.overlays, vec!["Drawer".to_owned()]);
    assert!(
        quotes.edges.iter().any(|e| e.target_route == "/quotes/new"),
        "expected /quotes -> /quotes/new edge"
    );
    assert!(
        quotes
            .edges
            .iter()
            .any(|e| e.target_route == "/quotes/[id]"),
        "expected dynamic /quotes/[id] edge from QuoteDrawer template literal"
    );

    // `/login` captures `router.push("/dashboard")`.
    let login = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/login")
        .expect("login surface");
    assert!(login.edges.iter().any(|e| e.target_route == "/dashboard"));

    // `/` does not inherit `(app)/loading.tsx`.
    let home = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/")
        .expect("home surface");
    assert_eq!(home.states.loading, StateCoverage::Missing);
    assert_eq!(home.states.error, StateCoverage::Covered);
}

#[test]
fn strips_route_groups_and_parallel_slots() {
    let app = PathBuf::from("/repo/src/app");
    assert_eq!(dir_to_route_pattern(&app, &app.join("(marketing)")), "/");
    assert_eq!(
        dir_to_route_pattern(&app, &app.join("(app)/@modal/quotes/[id]")),
        "/quotes/[id]"
    );
}

#[test]
fn denies_sensitive_files_and_rejects_traversal_and_escaping_symlinks() {
    assert!(is_denied_path(PathBuf::from(".env").as_path()));
    assert!(is_denied_path(
        PathBuf::from("src/app/.env.local").as_path()
    ));
    assert!(is_denied_path(PathBuf::from("src/app/cert.pem").as_path()));
    assert!(is_denied_path(PathBuf::from("src/app/priv.key").as_path()));
    assert!(is_denied_path(PathBuf::from(".git/config").as_path()));
    assert!(is_denied_path(
        PathBuf::from(".routeloom/local/daemon.json").as_path()
    ));

    let repo = TempDir::new().expect("repo tempdir");
    let outside = TempDir::new().expect("outside tempdir");
    let secret = outside.path().join("secret.tsx");
    fs::write(
        &secret,
        "export default function Secret() { return null; }\n",
    )
    .expect("write secret");

    let app_dir = repo.path().join("src/app");
    fs::create_dir_all(app_dir.join("ok")).expect("mkdir ok");
    fs::write(
        app_dir.join("ok/page.tsx"),
        "export default function Ok() { return <div />; }\n",
    )
    .expect("write ok page");
    fs::write(app_dir.join(".env.local"), "SECRET=1\n").expect("write env");
    fs::write(app_dir.join("cert.pem"), "PEM\n").expect("write pem");
    fs::create_dir_all(app_dir.join("huge")).expect("mkdir huge");
    fs::write(app_dir.join("huge/page.tsx"), "x".repeat(4096)).expect("write huge");
    fs::create_dir_all(app_dir.join("broken")).expect("mkdir broken");
    fs::write(
        app_dir.join("broken/page.tsx"),
        "export default function ( { return <div>",
    )
    .expect("write broken");
    fs::write(
        repo.path().join("next.config.mjs"),
        "throw new Error('must never execute');\n",
    )
    .expect("write next config");

    #[cfg(unix)]
    {
        fs::create_dir_all(app_dir.join("evil")).expect("mkdir evil");
        std::os::unix::fs::symlink(&secret, app_dir.join("evil/page.tsx")).expect("create symlink");
    }

    let options = ScanOptions {
        app_roots: vec!["../outside".to_owned(), "src/app".to_owned()],
        max_file_bytes: 1024,
        ..ScanOptions::default()
    };

    let result = NextjsScanner
        .scan(repo.path(), &options)
        .expect("scan completes safely");
    let routes: BTreeSet<&str> = result
        .surfaces
        .iter()
        .map(|s| s.route_pattern.as_str())
        .collect();
    assert!(routes.contains("/ok"));
    assert!(!routes.contains("/evil"));
    assert!(!routes.contains("/huge"));
    assert!(result.warnings.iter().any(|w| w.message.contains("`..`")));
    assert!(result
        .warnings
        .iter()
        .any(|w| w.message.contains("denied sensitive")));
    assert!(result
        .warnings
        .iter()
        .any(|w| w.message.contains("exceeds max size")));
    #[cfg(unix)]
    assert!(result
        .warnings
        .iter()
        .any(|w| w.message.contains("escapes repository root")));
}

#[test]
fn scans_monorepo_apps_web_with_local_tsconfig_alias() {
    let repo = TempDir::new().expect("repo tempdir");
    let web_dir = repo.path().join("apps/web");
    fs::create_dir_all(web_dir.join("src/app/pricing")).expect("mkdir pricing");
    fs::create_dir_all(web_dir.join("src/components")).expect("mkdir components");

    fs::write(
        web_dir.join("tsconfig.json"),
        r#"{
  "compilerOptions": {
    "paths": {
      "@/*": ["./src/*"]
    }
  }
}"#,
    )
    .expect("write tsconfig");

    fs::write(
        web_dir.join("src/components/Nav.tsx"),
        r#"import Link from "next/link";
export function Nav() {
  return <Link href="/pricing">Pricing</Link>;
}
"#,
    )
    .expect("write Nav");

    fs::write(
        web_dir.join("src/app/page.tsx"),
        r#"import { Nav } from "@/components/Nav";
export default function Home() {
  return <Nav />;
}
"#,
    )
    .expect("write home page");

    fs::write(
        web_dir.join("src/app/pricing/page.tsx"),
        "export default function Pricing() { return <div />; }\n",
    )
    .expect("write pricing page");

    let result = NextjsScanner
        .scan(repo.path(), &ScanOptions::default())
        .expect("monorepo scan succeeds");

    let routes: BTreeSet<&str> = result
        .surfaces
        .iter()
        .map(|s| s.route_pattern.as_str())
        .collect();
    assert_eq!(routes.len(), 2);
    assert!(routes.contains("/"));
    assert!(routes.contains("/pricing"));

    let home = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/")
        .expect("home surface");
    assert!(
        home.edges.iter().any(|e| e.target_route == "/pricing"),
        "expected / -> /pricing edge resolved via apps/web/tsconfig.json alias"
    );
}
