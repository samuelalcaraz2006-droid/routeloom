use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use routeloom_model::{BindingOrigin, EdgeKind, OffAppChannel, StateCoverage, SurfaceKind};
use routeloom_ports::{ScanOptions, ScannerPort};
use routeloom_scanner_nextjs::ast::{analyze_source, is_chrome_file};
use routeloom_scanner_nextjs::middleware::{parse_middleware_source, scan_middleware};
use routeloom_scanner_nextjs::routes::{classify_convention_file, ConventionKind};
use routeloom_scanner_nextjs::{
    dir_to_route_pattern, extract_zone, is_auth_route, is_denied_path, is_external_entry_route,
    is_static_public_route, route_pattern_to_title, scan_api_endpoints, NextjsScanner,
};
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

#[test]
fn classifies_layout_and_formats_multi_param_titles_without_repetition() {
    assert_eq!(
        classify_convention_file(Path::new("src/app/layout.tsx")),
        Some(ConventionKind::Layout)
    );
    assert_eq!(
        classify_convention_file(Path::new("src/app/(app)/layout.js")),
        Some(ConventionKind::Layout)
    );
    assert_eq!(
        classify_convention_file(Path::new("src/app/layout.css")),
        None
    );

    assert_eq!(route_pattern_to_title("/"), "Home");
    assert_eq!(route_pattern_to_title("/quotes/[id]"), "Quotes Detail");
    assert_eq!(route_pattern_to_title("/blog/[slug]"), "Blog Detail");
    assert_eq!(route_pattern_to_title("/d/[devisId]/[sig]"), "D Devis");
    assert_eq!(route_pattern_to_title("/a/lot/[lotId]/[sig]"), "A Lot");
    assert_eq!(
        route_pattern_to_title("/partage/[token]/facture/[factureId]/voir"),
        "Partage Facture Voir"
    );
    assert_eq!(
        route_pattern_to_title("/orders/[id]/[slug]"),
        "Orders Detail"
    );
    assert_eq!(route_pattern_to_title("/[token]"), "Detail");
}

#[test]
fn extracts_zones_and_classifies_external_static_and_auth_routes() {
    let app = Path::new("/repo/src/app");
    assert_eq!(
        extract_zone(app, &app.join("(app)/(auth)/login"), "/login"),
        Some("auth".to_owned())
    );
    assert_eq!(
        extract_zone(app, &app.join("(site)/about"), "/about"),
        Some("site".to_owned())
    );
    assert_eq!(
        extract_zone(app, &app.join("(public)/terms"), "/terms"),
        Some("public".to_owned())
    );
    assert_eq!(
        extract_zone(app, &app.join("dashboard/orders"), "/dashboard/orders"),
        Some("dashboard".to_owned())
    );
    assert_eq!(extract_zone(app, app, "/"), Some("root".to_owned()));

    for ext_route in [
        "/orders/[token]",
        "/invoices/[sig]",
        "/contracts/[signature]",
        "/confirm-email",
        "/confirmer-envoi-email",
        "/verify",
        "/invite/[inviteToken]",
        "/invitation",
        "/auth/callback",
        "/unsubscribe",
        "/oauth/start",
    ] {
        assert!(
            is_external_entry_route(ext_route),
            "expected external entry: {ext_route}"
        );
    }
    for non_ext in ["/dashboard", "/orders", "/design-system", "/sign-in"] {
        assert!(
            !is_external_entry_route(non_ext),
            "unexpected external entry: {non_ext}"
        );
    }

    assert!(is_static_public_route(Some("site"), "/"));
    assert!(is_static_public_route(None, "/pricing"));
    assert!(is_static_public_route(None, "/terms"));
    assert!(is_static_public_route(None, "/design-system"));
    assert!(is_static_public_route(None, "/support"));
    assert!(!is_static_public_route(Some("auth"), "/support"));
    assert!(!is_static_public_route(Some("public"), "/orders/[token]"));
    assert!(!is_static_public_route(Some("app"), "/dashboard"));

    assert!(is_auth_route(Some("auth"), "/anything"));
    assert!(is_auth_route(None, "/login"));
    assert!(is_auth_route(None, "/sign-in"));
    assert!(is_auth_route(None, "/connexion"));
    assert!(is_auth_route(None, "/register"));
    assert!(is_auth_route(None, "/reset-password"));
    assert!(!is_auth_route(Some("app"), "/orders"));
}

#[test]
fn detects_ast_state_table_api_and_chrome_signals() {
    let source = r#"
'use server';
import { db } from "./db";
export async function OrderPage() {
  const { data: { user } } = await supabase.auth.getUser();
  if (!user) return redirect("/connexion");
  const rows = await supabase.from("public.orders").select("*");
  const item = await prisma.invoice.findFirst();
  await fetch(`/api/orders/${item.id}`);
  const sql = "SELECT * FROM customers WHERE id = 1";
  const prose = "Message from admin";
  const isLoading = false;
  if (rows.length === 0) return <EmptyState />;
  return (
    <ErrorBoundary>
      <Suspense fallback={<OrderSkeleton />}>
        <form>{prose}</form>
      </Suspense>
    </ErrorBoundary>
  );
}
export async function GET() { return null; }
export const POST = () => null;
"#;
    let signals = analyze_source(
        Path::new("src/app/orders/page.tsx"),
        source,
        &["Link".to_owned()],
        &["Drawer".to_owned()],
    );
    assert!(signals.is_use_server);
    assert!(signals.has_auth_guard_hint);
    assert!(signals.has_loading_hint);
    assert!(signals.has_empty_hint);
    assert!(signals.has_error_boundary_hint);
    assert!(signals.has_data_or_form_hint);
    assert!(signals.table_refs.contains("orders"));
    assert!(signals.table_refs.contains("invoice"));
    assert!(signals.table_refs.contains("customers"));
    assert!(!signals.table_refs.contains("admin"));
    assert!(signals.api_calls.contains("/api/orders/[*]"));
    assert!(signals.exported_http_methods.contains("GET"));
    assert!(signals.exported_http_methods.contains("POST"));

    assert!(is_chrome_file(Path::new("src/components/Navbar.tsx")));
    assert!(is_chrome_file(Path::new("src/components/app-shell.tsx")));
    assert!(is_chrome_file(Path::new("src/components/SideMenu.tsx")));
    assert!(is_chrome_file(Path::new("src/app/layout.tsx")));
    assert!(!is_chrome_file(Path::new("src/components/OrderList.tsx")));
    assert!(!is_chrome_file(Path::new("src/lib/navigate.ts")));
}

#[test]
fn parses_middleware_and_proxy_auth_protection() {
    let mw_src = r#"
import { createServerClient } from "@supabase/ssr";
const PUBLIC_PATHS = ["/login", "/pricing"];
export function middleware(req: Request) {
  const supabase = createServerClient("url", "key");
  const user = supabase.auth.getUser();
  if (!user) return NextResponse.redirect("/login");
}
export const config = {
  matcher: ["/((?!_next/static|_next/image|favicon.ico).*)"],
};
"#;
    let info = parse_middleware_source(Path::new("src/middleware.ts"), mw_src);
    assert!(info.has_auth_logic);
    assert!(info.protects_route("/dashboard"));
    assert!(info.protects_route("/orders/123"));
    assert!(!info.protects_route("/login"));
    assert!(!info.protects_route("/pricing"));

    let prefix_src = r#"
export const middleware = clerkMiddleware((auth, req) => {
  if (req.nextUrl.pathname.startsWith("/orders")) {
    auth().protect();
  }
});
"#;
    let prefix_info = parse_middleware_source(Path::new("src/middleware.ts"), prefix_src);
    assert!(prefix_info.protects_route("/orders"));
    assert!(prefix_info.protects_route("/orders/42"));
    assert!(!prefix_info.protects_route("/orders-public"));
    assert!(!prefix_info.protects_route("/pricing"));

    let repo = TempDir::new().expect("tempdir");
    fs::create_dir_all(repo.path().join("src/app")).expect("mkdir app");
    fs::write(
        repo.path().join("src/proxy.ts"),
        "export function proxy() { return getSession(); }\nexport const config = { matcher: ['/dashboard/:path*'] };\n",
    )
    .expect("write proxy");
    let canonical = repo.path().canonicalize().expect("canonical");
    let found =
        scan_middleware(&canonical, &canonical.join("src/app"), 512 * 1024).expect("proxy found");
    assert!(found.protects_route("/dashboard"));
    assert!(!found.protects_route("/pricing"));
}

#[test]
fn scans_full_fixture_with_layout_chrome_middleware_api_actions_and_emails() {
    let repo = TempDir::new().expect("tempdir");
    let src = repo.path().join("src");
    fs::create_dir_all(src.join("app/(app)/dashboard")).expect("mkdir dashboard");
    fs::create_dir_all(src.join("app/(app)/orders/[id]")).expect("mkdir orders id");
    fs::create_dir_all(src.join("app/(app)/invoices")).expect("mkdir invoices");
    fs::create_dir_all(src.join("app/(auth)/login")).expect("mkdir login");
    fs::create_dir_all(src.join("app/(site)/pricing")).expect("mkdir pricing");
    fs::create_dir_all(src.join("app/orders/confirm/[token]")).expect("mkdir confirm");
    fs::create_dir_all(src.join("app/verify/[token]")).expect("mkdir verify");
    fs::create_dir_all(src.join("app/api/orders/[id]")).expect("mkdir api orders");
    fs::create_dir_all(src.join("components")).expect("mkdir components");
    fs::create_dir_all(src.join("lib/actions")).expect("mkdir actions");
    fs::create_dir_all(src.join("lib/db")).expect("mkdir db");
    fs::create_dir_all(src.join("emails")).expect("mkdir emails");

    fs::write(
        repo.path().join("tsconfig.json"),
        r#"{ "compilerOptions": { "paths": { "@/*": ["./src/*"] } } }"#,
    )
    .expect("write tsconfig");

    fs::write(
        src.join("middleware.ts"),
        r#"
const PUBLIC_ROUTES = ["/login", "/pricing"];
export function middleware() {
  const session = getSession();
  if (!session) return redirect("/login");
}
export const config = {
  matcher: ["/dashboard/:path*", "/orders/:path*", "/invoices/:path*"],
};
"#,
    )
    .expect("write middleware");

    fs::write(
        src.join("components/Navbar.tsx"),
        r#"
import Link from "next/link";
export function Navbar() {
  return <nav><Link href="/dashboard">Dashboard</Link><Link href="/invoices">Invoices</Link></nav>;
}
"#,
    )
    .expect("write Navbar");

    fs::write(
        src.join("app/(app)/layout.tsx"),
        r#"
import { Navbar } from "@/components/Navbar";
export default function AppLayout({ children }: { children: React.ReactNode }) {
  return <div><Navbar />{children}</div>;
}
"#,
    )
    .expect("write layout");

    fs::write(
        src.join("lib/db/orders-repo.ts"),
        r#"export async function listOrders() { return db.from("orders").select("*"); }"#,
    )
    .expect("write repo");

    fs::write(
        src.join("lib/actions/orders.ts"),
        r#"'use server';
import { listOrders } from "@/lib/db/orders-repo";
export async function loadOrdersAction() { return listOrders(); }
"#,
    )
    .expect("write actions");

    fs::write(
        src.join("app/(app)/dashboard/page.tsx"),
        r#"
import Link from "next/link";
import { loadOrdersAction } from "@/lib/actions/orders";
export default async function Dashboard() {
  const orders = await loadOrdersAction();
  await fetch("/api/orders/123");
  if (!orders.length) return <EmptyState />;
  return <div><Suspense fallback={<Spinner />}><Link href="/invoices">Open invoices</Link></Suspense></div>;
}
"#,
    )
    .expect("write dashboard");

    fs::write(
        src.join("app/(app)/orders/[id]/page.tsx"),
        "export default function OrderDetail() { return <div />; }\n",
    )
    .expect("write order detail");

    fs::write(
        src.join("app/(app)/invoices/page.tsx"),
        "export default function Invoices() { return <div />; }\n",
    )
    .expect("write invoices");

    fs::write(
        src.join("app/(auth)/login/page.tsx"),
        "export default function Login() { return <form />; }\n",
    )
    .expect("write login");

    fs::write(
        src.join("app/(site)/pricing/page.tsx"),
        "export default function Pricing() { return <section>Plans</section>; }\n",
    )
    .expect("write pricing");

    fs::write(
        src.join("app/orders/confirm/[token]/page.tsx"),
        "export default function ConfirmOrder() { return <main>Confirmed</main>; }\n",
    )
    .expect("write confirm");

    fs::write(
        src.join("app/verify/[token]/page.tsx"),
        "export default function VerifyAccount() { return <main>Verified</main>; }\n",
    )
    .expect("write verify");

    fs::write(
        src.join("app/api/orders/[id]/route.ts"),
        r#"
import { listOrders } from "@/lib/db/orders-repo";
export async function GET() {
  await prisma.shipment.findFirst();
  return listOrders();
}
export async function DELETE() { return null; }
"#,
    )
    .expect("write api route");

    fs::write(
        src.join("emails/order-confirm.tsx"),
        r"
export function OrderConfirmEmail({ id }: { id: string }) {
  return <a href={`/orders/${id}`}>View order</a>;
}
",
    )
    .expect("write email template");

    fs::write(
        src.join("emails/order-confirm.test.tsx"),
        r#"export const link = <a href="/invoices">ignored</a>;"#,
    )
    .expect("write email test");

    fs::write(
        src.join("emails/no-links.tsx"),
        "export function EmptyEmail() { return <p>Hello</p>; }\n",
    )
    .expect("write unlinked email");

    let api_endpoints =
        scan_api_endpoints(repo.path(), &ScanOptions::default()).expect("api scan succeeds");
    assert_eq!(api_endpoints.len(), 2);
    assert!(api_endpoints.iter().any(|e| e.method == "GET"
        && e.path == "/api/orders/[id]"
        && e.tables.contains(&"orders".to_owned())
        && e.tables.contains(&"shipment".to_owned())));
    assert!(api_endpoints
        .iter()
        .any(|e| e.method == "DELETE" && e.path == "/api/orders/[id]"));

    let result = NextjsScanner
        .scan(repo.path(), &ScanOptions::default())
        .expect("scan succeeds");

    let dashboard = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/dashboard")
        .expect("dashboard surface");
    assert_eq!(dashboard.zone.as_deref(), Some("app"));
    assert!(!dashboard.external_entry);
    assert_eq!(dashboard.states.loading, StateCoverage::Covered);
    assert_eq!(dashboard.states.empty, StateCoverage::Covered);
    assert_eq!(dashboard.states.unauthorized, StateCoverage::Covered);
    assert!(dashboard.object_hints.contains(&"orders".to_owned()));
    assert!(dashboard.object_hints.contains(&"shipment".to_owned()));

    // `/dashboard` has chrome link from Navbar via layout, while `/invoices` is BOTH in Navbar
    // and directly in dashboard page -> `Navigation` must win.
    let dash_self_edge = dashboard
        .edges
        .iter()
        .find(|e| e.target_route == "/dashboard")
        .expect("chrome self edge");
    assert_eq!(dash_self_edge.kind, EdgeKind::NavigationChrome);
    let inv_edge = dashboard
        .edges
        .iter()
        .find(|e| e.target_route == "/invoices")
        .expect("invoices edge");
    assert_eq!(inv_edge.kind, EdgeKind::Navigation);

    let pricing = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/pricing")
        .expect("pricing surface");
    assert_eq!(pricing.zone.as_deref(), Some("site"));
    assert_eq!(pricing.states.loading, StateCoverage::Na);
    assert_eq!(pricing.states.empty, StateCoverage::Na);
    assert_eq!(pricing.states.unauthorized, StateCoverage::Na);

    let login = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/login")
        .expect("login surface");
    assert_eq!(login.zone.as_deref(), Some("auth"));
    assert_eq!(login.states.empty, StateCoverage::Na);
    assert_eq!(login.states.unauthorized, StateCoverage::Na);

    let confirm = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/orders/confirm/[token]")
        .expect("confirm surface");
    assert!(confirm.external_entry);
    assert_eq!(confirm.states.unauthorized, StateCoverage::Covered);

    let verify = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "/verify/[token]")
        .expect("verify surface");
    assert!(verify.external_entry);
    assert_eq!(verify.states.unauthorized, StateCoverage::Na);

    let email = result
        .surfaces
        .iter()
        .find(|s| s.route_pattern == "email://order-confirm")
        .expect("email surface");
    assert_eq!(email.kind, SurfaceKind::OffApp);
    assert_eq!(email.channel, Some(OffAppChannel::Email));
    assert_eq!(email.zone.as_deref(), Some("off-app/email"));
    assert_eq!(email.origin, BindingOrigin::ScannerEmail);
    assert_eq!(email.states.normal, StateCoverage::Covered);
    assert_eq!(email.states.empty, StateCoverage::Na);
    assert_eq!(email.states.loading, StateCoverage::Na);
    assert_eq!(email.states.error, StateCoverage::Missing);
    assert_eq!(email.states.unauthorized, StateCoverage::Na);
    assert!(email.edges.iter().any(|e| e.target_route == "/orders/[id]"));
    assert!(!result
        .surfaces
        .iter()
        .any(|s| s.route_pattern == "email://no-links"));
    assert!(!result
        .surfaces
        .iter()
        .any(|s| s.route_pattern == "email://order-confirm.test"));
}
