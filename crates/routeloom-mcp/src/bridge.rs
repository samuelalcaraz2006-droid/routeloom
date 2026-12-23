use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use http::{header, Method, Request};
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use routeloom_server::{read_daemon_info, DaemonInfo, TOKEN_HEADER};
use routeloom_store::RepoStore;
use serde_json::Value;
use tokio::net::TcpStream;

const BRIDGE_TIMEOUT: Duration = Duration::from_millis(500);

/// Loopback HTTP/1.1 relay targeting ONLY `127.0.0.1:<daemon_port>`.
#[derive(Debug, Clone)]
pub struct LoopbackBridge {
    info: DaemonInfo,
}

impl LoopbackBridge {
    /// Probes `.routeloom/local/daemon.json` and checks `GET /api/health` on `127.0.0.1`.
    /// Returns `None` if no live daemon is reachable.
    pub async fn connect_if_alive(store: &RepoStore) -> Option<Self> {
        let info = read_daemon_info(store)?;
        let bridge = Self { info };
        match bridge.request(Method::GET, "/api/health", None).await {
            Ok((status, _)) if status.is_success() => Some(bridge),
            _ => None,
        }
    }

    /// Sends a single loopback HTTP/1.1 request carrying `Host` and `X-RouteLoom-Token`.
    pub async fn request(
        &self,
        method: Method,
        path_and_query: &str,
        body: Option<&Value>,
    ) -> Result<(http::StatusCode, Value), String> {
        // Hard invariant: connect strictly to IPv4 loopback, never a hostname or remote IP.
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, self.info.port));
        let stream = tokio::time::timeout(BRIDGE_TIMEOUT, TcpStream::connect(addr))
            .await
            .map_err(|_| "loopback connect timed out".to_owned())?
            .map_err(|err| err.to_string())?;

        let io = TokioIo::new(stream);
        let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
            .await
            .map_err(|err| err.to_string())?;
        tokio::spawn(async move {
            let _ = conn.await;
        });

        let payload_bytes = if let Some(val) = body {
            serde_json::to_vec(val).map_err(|err| err.to_string())?
        } else {
            Vec::new()
        };

        let mut builder = Request::builder()
            .method(method)
            .uri(path_and_query)
            .header(header::HOST, format!("127.0.0.1:{}", self.info.port))
            .header(TOKEN_HEADER, &self.info.token);

        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }

        let req = builder
            .body(Full::new(Bytes::from(payload_bytes)))
            .map_err(|err| err.to_string())?;

        let resp = tokio::time::timeout(BRIDGE_TIMEOUT, sender.send_request(req))
            .await
            .map_err(|_| "loopback request timed out".to_owned())?
            .map_err(|err| err.to_string())?;

        let status = resp.status();
        let collected = resp
            .into_body()
            .collect()
            .await
            .map_err(|err| err.to_string())?
            .to_bytes();
        let json: Value = if collected.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&collected).map_err(|err| err.to_string())?
        };
        Ok((status, json))
    }
}
