use std::net::{Ipv4Addr, SocketAddr};

use axum::body::Body;
use axum::http::header::{
    CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE,
};
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use routeloom_server::{
    extract_profile_host, spawn_server, validate_loopback_upstream, validate_profile_id,
    PreviewProfile, RunningServer, ServerConfig, TOKEN_HEADER,
};
use routeloom_store::RepoStore;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

type HttpClient = Client<hyper_util::client::legacy::connect::HttpConnector, Full<Bytes>>;

struct MockUpstream {
    port: u16,
    shutdown_tx: oneshot::Sender<()>,
}

impl MockUpstream {
    async fn start() -> Self {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let (shutdown_tx, shutdown_rx) = oneshot::channel();

        let app = Router::new()
            .route(
                "/login",
                get(move || async move {
                    let mut res = (StatusCode::FOUND, "redirecting").into_response();
                    res.headers_mut().insert(
                        SET_COOKIE,
                        HeaderValue::from_static(
                            "session=abc; HttpOnly; Domain=localhost; Secure; Path=/",
                        ),
                    );
                    res.headers_mut().insert(
                        LOCATION,
                        HeaderValue::from_str(&format!("http://127.0.0.1:{port}/dashboard"))
                            .unwrap(),
                    );
                    res
                }),
            )
            .route("/logout", get(mock_logout))
            .route(
                "/dashboard",
                get(move |headers: HeaderMap| async move { mock_dashboard(&headers, port) }),
            )
            .route(
                "/action",
                get(move |headers: HeaderMap| async move { mock_action(&headers, port) }),
            )
            .route(
                "/api/graph",
                get(|| async { (StatusCode::OK, "upstream-api-graph") }),
            );

        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        Self { port, shutdown_tx }
    }

    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn shutdown(self) {
        let _ = self.shutdown_tx.send(());
    }
}

async fn mock_logout() -> Response {
    let mut res = (StatusCode::OK, "logged out").into_response();
    res.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_static("session=; Max-Age=0; Path=/"),
    );
    res
}

fn mock_dashboard(headers: &HeaderMap, upstream_port: u16) -> Response {
    let cookie = headers
        .get(COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        !cookie.contains("routeloom_token"),
        "routeloom_token leaked to upstream cookie header: {cookie}"
    );
    let host = headers
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(host, format!("127.0.0.1:{upstream_port}"));

    if has_cookie(cookie, "session", "abc") {
        let mut res = Response::new(Body::from("<html><body>dashboard ok</body></html>"));
        *res.status_mut() = StatusCode::OK;
        res.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        res.headers_mut()
            .insert("x-frame-options", HeaderValue::from_static("DENY"));
        res.headers_mut().insert(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'self'; frame-ancestors 'none'"),
        );
        res
    } else {
        (StatusCode::UNAUTHORIZED, "unauthorized").into_response()
    }
}

fn mock_action(headers: &HeaderMap, upstream_port: u16) -> Response {
    let origin = headers
        .get(ORIGIN)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(origin, format!("http://127.0.0.1:{upstream_port}"));
    let mut res = (StatusCode::OK, "action ok").into_response();
    res.headers_mut().insert(
        "x-nextjs-redirect",
        HeaderValue::from_str(&format!("http://127.0.0.1:{upstream_port}/quotes")).unwrap(),
    );
    res
}

fn has_cookie(header: &str, name: &str, expected: &str) -> bool {
    header.split(';').any(|part| {
        part.trim()
            .split_once('=')
            .is_some_and(|(k, v)| k.trim() == name && v.trim() == expected)
    })
}

async fn start_daemon(repo_dir: &TempDir, data_dir: &TempDir) -> RunningServer {
    let store = RepoStore::new(repo_dir.path());
    store.init("Proxy Test", "ADR-0007 test").unwrap();
    let mut config = ServerConfig::new(repo_dir.path());
    config.port = 0;
    config.fallback_random_port = false;
    config.data_dir_override = Some(data_dir.path().to_path_buf());
    spawn_server(config).await.unwrap()
}

fn new_client() -> HttpClient {
    Client::builder(TokioExecutor::new()).build_http()
}

async fn send_request(
    client: &HttpClient,
    addr: SocketAddr,
    method: Method,
    path: &str,
    host: &str,
    headers: &[(&str, &str)],
    json_body: Option<Value>,
) -> (StatusCode, HeaderMap, Bytes) {
    let uri = format!("http://{addr}{path}");
    let body = json_body.map_or_else(
        || Full::new(Bytes::new()),
        |v| Full::new(Bytes::from(serde_json::to_vec(&v).unwrap())),
    );
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(HOST, host);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let req = builder.body(body).unwrap();
    let res = client.request(req).await.unwrap();
    let status = res.status();
    let res_headers = res.headers().clone();
    let res_bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, res_headers, res_bytes)
}

async fn api_json(
    client: &HttpClient,
    server: &RunningServer,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let host = format!("127.0.0.1:{}", server.addr.port());
    let token_header = TOKEN_HEADER;
    let headers = if body.is_some() {
        vec![
            (token_header.as_str(), server.token.as_str()),
            ("content-type", "application/json"),
        ]
    } else {
        vec![(token_header.as_str(), server.token.as_str())]
    };
    let (status, _, bytes) =
        send_request(client, server.addr, method, path, &host, &headers, body).await;
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    (status, parsed)
}

#[test]
fn validates_loopback_upstreams_and_profile_hosts() {
    assert_eq!(
        validate_loopback_upstream("http://127.0.0.1:3000").unwrap(),
        "http://127.0.0.1:3000"
    );
    assert_eq!(
        validate_loopback_upstream("http://LocalHost:4001").unwrap(),
        "http://localhost:4001"
    );
    for bad in [
        "https://evil.example",
        "http://evil.example:3000",
        "http://127.0.0.1:3000/path",
        "http://127.0.0.1:3000?q=1",
        "http://127.0.0.1:3000#hash",
        "http://user@127.0.0.1:3000",
        "http://127.0.0.1",
        "http://127.0.0.1:0",
        "https://127.0.0.1:3000",
    ] {
        assert!(
            validate_loopback_upstream(bad).is_err(),
            "expected reject for {bad}"
        );
    }

    assert!(validate_profile_id("admin-user").is_ok());
    assert!(validate_profile_id("a1b").is_ok());
    for bad in ["ab", "-bad", "bad-", "Bad", "a.b", "a_b", &"a".repeat(33)] {
        assert!(
            validate_profile_id(bad).is_err(),
            "expected reject for {bad}"
        );
    }

    assert_eq!(
        extract_profile_host("Admin-1.localhost:4747", 4747),
        Some("admin-1".to_owned())
    );
    assert_eq!(extract_profile_host("admin-1.localhost:9999", 4747), None);
    assert_eq!(extract_profile_host("a.b.localhost:4747", 4747), None);
    assert_eq!(extract_profile_host("127.0.0.1:4747", 4747), None);
}

#[tokio::test]
async fn ssrf_and_invalid_profile_requests_are_rejected() {
    let repo_dir = TempDir::new().unwrap();
    let data_dir = TempDir::new().unwrap();
    let server = start_daemon(&repo_dir, &data_dir).await;
    let client = new_client();

    let (status, _) = api_json(
        &client,
        &server,
        Method::POST,
        "/api/preview-profiles",
        Some(json!({
            "id": "admin-user",
            "name": "Admin",
            "upstream_origin": "https://evil.example"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = api_json(
        &client,
        &server,
        Method::POST,
        "/api/preview-profiles",
        Some(json!({
            "id": "-invalid",
            "name": "Bad",
            "upstream_origin": "http://127.0.0.1:3000"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Ensure studio CSP allows *.localhost iframes.
    let host = format!("127.0.0.1:{}", server.addr.port());
    let (status, headers, _) =
        send_request(&client, server.addr, Method::GET, "/", &host, &[], None).await;
    if status == StatusCode::OK {
        let csp = headers
            .get(CONTENT_SECURITY_POLICY)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            csp.contains("http://*.localhost:*"),
            "missing *.localhost in CSP: {csp}"
        );
    }

    server.shutdown().await.unwrap();
}

async fn setup_profiles(client: &HttpClient, server: &RunningServer, upstream_origin: &str) {
    let (status, profile_a) = api_json(
        client,
        server,
        Method::POST,
        "/api/preview-profiles",
        Some(json!({
            "id": "admin-user",
            "name": "Admin",
            "persona_id": "pers_admin",
            "upstream_origin": upstream_origin
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let parsed_a: PreviewProfile = serde_json::from_value(profile_a).unwrap();
    assert_eq!(parsed_a.cookie_count, 0);

    let (status, _) = api_json(
        client,
        server,
        Method::POST,
        "/api/preview-profiles",
        Some(json!({
            "id": "guest-user",
            "name": "Guest",
            "upstream_origin": upstream_origin
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

fn assert_encrypted_jar_and_permissions(server: &RunningServer) {
    let jar_path = server.state.preview_profiles.jar_path("admin-user");
    assert!(jar_path.exists());
    let jar_bytes = std::fs::read(&jar_path).unwrap();
    let jar_lossy = String::from_utf8_lossy(&jar_bytes);
    assert!(!jar_lossy.contains("session"));
    assert!(!jar_lossy.contains("abc"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&jar_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let key_path = server.state.preview_profiles.repo_dir().join("master.key");
        assert_eq!(
            std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(server.state.preview_profiles.repo_dir())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
}

async fn assert_isolation_and_rewrites(client: &HttpClient, server: &RunningServer) {
    let proxy_port = server.addr.port();
    let host_a = format!("admin-user.localhost:{proxy_port}");
    let host_b = format!("guest-user.localhost:{proxy_port}");

    let (status, headers, body) = send_request(
        client,
        server.addr,
        Method::GET,
        "/dashboard",
        &host_a,
        &[("cookie", "routeloom_token=supersecret")],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        String::from_utf8(body.to_vec()).unwrap(),
        "<html><body>dashboard ok</body></html>"
    );
    assert!(headers.get("x-frame-options").is_none());
    assert_eq!(
        headers
            .get(CONTENT_SECURITY_POLICY)
            .and_then(|v| v.to_str().ok()),
        Some("default-src 'self'")
    );

    let (status, _, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/dashboard",
        &host_b,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let origin_a = format!("http://admin-user.localhost:{proxy_port}");
    let (status, headers, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/action",
        &host_a,
        &[("origin", origin_a.as_str())],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("x-nextjs-redirect")
            .and_then(|v| v.to_str().ok()),
        Some(format!("http://admin-user.localhost:{proxy_port}/quotes").as_str())
    );

    // Request to /api/graph with profile host MUST NOT reach RouteLoom's API.
    let (status, _, body) = send_request(
        client,
        server.addr,
        Method::GET,
        "/api/graph",
        &host_a,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        String::from_utf8(body.to_vec()).unwrap(),
        "upstream-api-graph"
    );

    let unknown_host = format!("unknown-prof.localhost:{proxy_port}");
    let (status, _, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/dashboard",
        &unknown_host,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

async fn assert_simulations(client: &HttpClient, server: &RunningServer, upstream_origin: &str) {
    let proxy_port = server.addr.port();
    let host_a = format!("admin-user.localhost:{proxy_port}");

    let (status, updated) = api_json(
        client,
        server,
        Method::PUT,
        "/api/preview-profiles/admin-user",
        Some(json!({
            "name": "Admin Updated",
            "upstream_origin": upstream_origin
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "Admin Updated");
    assert_eq!(updated["cookie_count"], 1);

    for (mode, expected_status) in [
        ("error_500", StatusCode::INTERNAL_SERVER_ERROR),
        ("unauthorized_403", StatusCode::FORBIDDEN),
        ("loading", StatusCode::OK),
    ] {
        let (status, _) = api_json(
            client,
            server,
            Method::POST,
            "/api/preview-profiles/admin-user/simulate",
            Some(json!({ "mode": mode })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, headers, body) = send_request(
            client,
            server.addr,
            Method::GET,
            "/dashboard",
            &host_a,
            &[],
            None,
        )
        .await;
        assert_eq!(status, expected_status);
        assert_eq!(
            headers
                .get("x-routeloom-simulated-state")
                .and_then(|v| v.to_str().ok()),
            Some(mode)
        );
        assert!(!String::from_utf8_lossy(&body).contains("<script"));
    }

    let (status, _) = api_json(
        client,
        server,
        Method::POST,
        "/api/preview-profiles/admin-user/simulate",
        Some(json!({ "mode": "normal" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/dashboard",
        &host_a,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

async fn assert_clear_logout_delete(client: &HttpClient, server: &RunningServer) {
    let proxy_port = server.addr.port();
    let host_a = format!("admin-user.localhost:{proxy_port}");
    let host_b = format!("guest-user.localhost:{proxy_port}");
    let jar_path = server.state.preview_profiles.jar_path("admin-user");

    let (status, cleared) = api_json(
        client,
        server,
        Method::POST,
        "/api/preview-profiles/admin-user/clear-cookies",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared["cookie_count"], 0);
    assert!(!jar_path.exists());
    let (status, _, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/dashboard",
        &host_a,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Login then logout (Max-Age=0) removes cookie from jar.
    let (status, _, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/login",
        &host_a,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    let (status, _, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/logout",
        &host_a,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/dashboard",
        &host_a,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, list) = api_json(client, server, Method::GET, "/api/preview-profiles", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 2);

    let (status, deleted) = api_json(
        client,
        server,
        Method::DELETE,
        "/api/preview-profiles/guest-user",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deleted, json!({ "deleted": "guest-user" }));

    let (status, _, _) = send_request(
        client,
        server.addr,
        Method::GET,
        "/dashboard",
        &host_b,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn end_to_end_origin_isolation_encryption_rewrites_and_simulations() {
    let repo_dir = TempDir::new().unwrap();
    let data_dir = TempDir::new().unwrap();
    let upstream = MockUpstream::start().await;
    let server = start_daemon(&repo_dir, &data_dir).await;
    let client = new_client();
    let proxy_port = server.addr.port();

    setup_profiles(&client, &server, &upstream.origin()).await;

    // Nothing auth-related may ever exist inside `.routeloom/`.
    assert!(!repo_dir.path().join(".routeloom/profiles.json").exists());
    assert!(!repo_dir
        .path()
        .join(".routeloom/local/profiles.json")
        .exists());
    assert!(!repo_dir.path().join(".routeloom/master.key").exists());

    // Login via profile A captures cookie into encrypted jar and rewrites Location.
    let host_a = format!("admin-user.localhost:{proxy_port}");
    let (status, headers, _) = send_request(
        &client,
        server.addr,
        Method::GET,
        "/login",
        &host_a,
        &[],
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FOUND);
    assert!(
        headers.get(SET_COOKIE).is_none(),
        "Set-Cookie must be stripped from proxied response"
    );
    assert_eq!(
        headers.get(LOCATION).and_then(|v| v.to_str().ok()),
        Some(format!("http://admin-user.localhost:{proxy_port}/dashboard").as_str())
    );

    assert_encrypted_jar_and_permissions(&server);
    assert_isolation_and_rewrites(&client, &server).await;
    assert_simulations(&client, &server, &upstream.origin()).await;
    assert_clear_logout_delete(&client, &server).await;

    server.shutdown().await.unwrap();
    upstream.shutdown();
}
