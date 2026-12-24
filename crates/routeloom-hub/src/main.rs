//! Binary entry point for the optional `routeloom-hub` ephemeral coordination service.

#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

use routeloom_hub::{build_router, HubState, BIND_ADDR_ENV, DEFAULT_BIND_ADDR};
use tokio::net::TcpListener;

fn resolve_bind_addr() -> Result<SocketAddr, String> {
    let raw = std::env::var(BIND_ADDR_ENV).unwrap_or_else(|_| DEFAULT_BIND_ADDR.to_owned());
    raw.parse::<SocketAddr>()
        .map_err(|err| format!("invalid {BIND_ADDR_ENV} value '{raw}': {err}"))
}

fn run_healthcheck(addr: SocketAddr) -> ExitCode {
    let probe_addr = if addr.ip().is_unspecified() {
        SocketAddr::from(([127, 0, 0, 1], addr.port()))
    } else {
        addr
    };
    let mut stream = match TcpStream::connect_timeout(&probe_addr, Duration::from_secs(2)) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("routeloom-hub healthcheck connect failed ({probe_addr}): {err}");
            return ExitCode::FAILURE;
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req =
        format!("GET /hub/health HTTP/1.1\r\nHost: {probe_addr}\r\nConnection: close\r\n\r\n");
    if let Err(err) = stream.write_all(req.as_bytes()) {
        eprintln!("routeloom-hub healthcheck write failed: {err}");
        return ExitCode::FAILURE;
    }
    let mut buf = [0_u8; 256];
    let n = match stream.read(&mut buf) {
        Ok(n) => n,
        Err(err) => {
            eprintln!("routeloom-hub healthcheck read failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let head = String::from_utf8_lossy(&buf[..n]);
    if head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200") {
        ExitCode::SUCCESS
    } else {
        eprintln!("routeloom-hub healthcheck unexpected response: {head}");
        ExitCode::FAILURE
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let addr = match resolve_bind_addr() {
        Ok(addr) => addr,
        Err(err) => {
            eprintln!("routeloom-hub: {err}");
            return ExitCode::FAILURE;
        }
    };

    if std::env::args().nth(1).as_deref() == Some("--healthcheck") {
        return run_healthcheck(addr);
    }

    let listener = match TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("routeloom-hub failed to bind {addr}: {err}");
            return ExitCode::FAILURE;
        }
    };

    eprintln!(
        "routeloom-hub listening on http://{addr} (mode=ephemeral-no-source, git-is-source-of-truth)"
    );

    let router = build_router(HubState::new());
    if let Err(err) = axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        eprintln!("routeloom-hub server error: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
