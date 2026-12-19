//! Minimal HTTP/1.1 server exposing `GET /metrics` (Prometheus scrape) and
//! `GET /healthz` (liveness). Hand-rolled on `tokio::net::TcpListener` to avoid
//! pulling in a web framework — the surface is two read-only GET routes.

use crate::metrics::Metrics;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Binds the listener (fail-fast at startup).
pub async fn bind(addr: SocketAddr) -> std::io::Result<TcpListener> {
    TcpListener::bind(addr).await
}

/// Accept loop; runs until the process exits. `threshold` is the `/healthz`
/// staleness bound (seconds).
pub async fn run(listener: TcpListener, metrics: Arc<Metrics>, threshold: i64) {
    loop {
        match listener.accept().await {
            Ok((stream, _peer)) => {
                let metrics = metrics.clone();
                tokio::spawn(async move {
                    let _ = handle(stream, metrics, threshold).await;
                });
            }
            Err(e) => crate::log::warn(format!("metrics server accept error: {e}")),
        }
    }
}

async fn handle(
    mut stream: TcpStream,
    metrics: Arc<Metrics>,
    threshold: i64,
) -> std::io::Result<()> {
    // Read just enough to see the request line ("GET /path HTTP/1.1").
    let mut buf = [0u8; 1024];
    let n = stream.read(&mut buf).await?;
    let path = parse_path(&buf[..n]);

    let (status, content_type, body) = match path.as_deref() {
        Some("/metrics") => (
            "200 OK",
            "text/plain; version=0.0.4; charset=utf-8",
            metrics.render(),
        ),
        Some("/healthz") => {
            let now = chrono::Local::now().timestamp();
            if metrics.is_healthy(now, threshold) {
                ("200 OK", "text/plain; charset=utf-8", "ok\n".to_string())
            } else {
                (
                    "503 Service Unavailable",
                    "text/plain; charset=utf-8",
                    "unhealthy\n".to_string(),
                )
            }
        }
        _ => ("404 Not Found", "text/plain; charset=utf-8", "not found\n".to_string()),
    };

    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

/// Extracts the request-target from the first line of an HTTP request.
fn parse_path(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let line = text.lines().next()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    if method != "GET" {
        return None;
    }
    let target = parts.next()?;
    // Strip any query string.
    Some(target.split('?').next().unwrap_or(target).to_string())
}
