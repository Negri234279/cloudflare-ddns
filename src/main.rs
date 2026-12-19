mod cloudflare;
mod config;
mod http;
mod ip;
mod log;
mod metrics;
mod state;

use anyhow::{Context, Result};
use config::Config;
use metrics::{Metrics, Stage};
use std::sync::Arc;
use std::time::Duration;

#[tokio::main]
async fn main() {
    // Healthcheck subcommand used by the Docker HEALTHCHECK: probes the local
    // /healthz endpoint over HTTP. Cheap and needs no full config.
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        std::process::exit(healthcheck());
    }

    let cfg = match Config::from_env() {
        Ok(cfg) => cfg,
        Err(e) => {
            log::error(format!("configuration error: {e:#}"));
            std::process::exit(1);
        }
    };

    let arch = std::env::consts::ARCH;
    log::info(
        "🚀",
        format!(
            "Cloudflare DDNS v{} running on {arch} (domain={}, type={}, interval={}s)",
            env!("CARGO_PKG_VERSION"),
            cfg.domain,
            cfg.record_type.as_str(),
            cfg.interval.as_secs(),
        ),
    );

    let metrics = Arc::new(Metrics::new(
        env!("CARGO_PKG_VERSION"),
        arch,
        &cfg.domain,
        cfg.record_type.as_str(),
    ));

    // Start the metrics/health HTTP server (fail-fast on bind).
    let health_threshold = (cfg.interval.as_secs() as i64).saturating_mul(2).saturating_add(30);
    match http::bind(cfg.metrics_addr).await {
        Ok(listener) => {
            log::info("📈", format!("metrics/health server on http://{}", cfg.metrics_addr));
            tokio::spawn(http::run(listener, metrics.clone(), health_threshold));
        }
        Err(e) => {
            log::error(format!("failed to bind metrics server on {}: {e}", cfg.metrics_addr));
            std::process::exit(1);
        }
    }

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("cloudflare-ddns/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            log::error(format!("failed to build HTTP client: {e}"));
            std::process::exit(1);
        }
    };

    let mut state = state::State::load(&cfg.state_file);

    // Main loop: run immediately, then every `interval`, until Ctrl-C / SIGTERM.
    loop {
        let now = chrono::Local::now().timestamp();
        metrics.record_run(now);

        match run_once(&client, &cfg, &mut state, &metrics).await {
            Ok(()) => metrics.record_success(now),
            Err(e) => log::error(format!("{e:#}")),
        }

        tokio::select! {
            _ = tokio::time::sleep(cfg.interval) => {}
            _ = shutdown_signal() => {
                log::info("👋", "shutting down");
                break;
            }
        }
    }
}

/// Performs one check, updating metrics as it goes.
async fn run_once(
    client: &reqwest::Client,
    cfg: &Config,
    state: &mut state::State,
    metrics: &Metrics,
) -> Result<()> {
    // 1. Detect current public IP (the desired record content for A records).
    let ip = match ip::detect_public_ipv4(client, &cfg.ip_providers).await {
        Ok(ip) => ip,
        Err(e) => {
            metrics.inc_error(Stage::Ip);
            return Err(e).context("could not determine public IP");
        }
    };
    let content = ip.to_string();
    config::validate_content(cfg.record_type, &content)?;
    metrics.set_current_ip(&content);

    // 2. Fast path: unchanged since last applied value -> no API calls at all.
    if state.last() == Some(content.as_str()) {
        log::info("ℹ️", format!("IP unchanged ({content})"));
        return Ok(());
    }

    let cf = cloudflare::Cloudflare::new(client, cfg.api_token.clone(), cfg.zone_id.clone());

    // 3. Look up the existing record by name.
    metrics.inc_api_call();
    let record = match cf.find_record(cfg.record_type.as_str(), &cfg.domain).await {
        Ok(r) => r,
        Err(e) => {
            metrics.inc_error(Stage::Lookup);
            return Err(e).context("failed to look up DNS record");
        }
    };

    match record {
        // Record already has the right content (e.g. first run after restart).
        Some(r) if r.content == content => {
            log::info("✅", format!("record already up to date ({content}); caching state"));
            state.save(&content);
            Ok(())
        }
        // Record exists but differs -> update it.
        Some(r) => {
            let previous = state.last().unwrap_or(&r.content).to_string();
            log::info("🔄", format!("IP changed: {previous} → {content}"));
            metrics.inc_api_call();
            if let Err(e) = cf
                .update_record(&r.id, cfg.record_type.as_str(), &cfg.domain, &content, cfg.ttl, cfg.proxied)
                .await
            {
                metrics.inc_error(Stage::Update);
                return Err(e).context("failed to update DNS record");
            }
            state.save(&content);
            metrics.record_update(chrono::Local::now().timestamp());
            log::info("✅", format!("DNS updated to {content}"));
            Ok(())
        }
        // Record missing -> create it (if allowed).
        None => {
            if !cfg.create_if_missing {
                anyhow::bail!(
                    "DNS record '{}' ({}) not found and CF_CREATE_IF_MISSING is false",
                    cfg.domain,
                    cfg.record_type.as_str()
                );
            }
            log::info("➕", format!("record '{}' not found, creating it", cfg.domain));
            metrics.inc_api_call();
            if let Err(e) = cf
                .create_record(cfg.record_type.as_str(), &cfg.domain, &content, cfg.ttl, cfg.proxied)
                .await
            {
                metrics.inc_error(Stage::Create);
                return Err(e).context("failed to create DNS record");
            }
            state.save(&content);
            metrics.record_update(chrono::Local::now().timestamp());
            log::info("✅", format!("DNS record created with {content}"));
            Ok(())
        }
    }
}

/// Healthcheck subcommand: HTTP GET to the local `/healthz`. Exit 0 if 200.
fn healthcheck() -> i32 {
    let addr = std::env::var("METRICS_ADDR")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| config::DEFAULT_METRICS_ADDR.to_string());

    let port = match addr.rsplit(':').next().and_then(|p| p.trim().parse::<u16>().ok()) {
        Some(p) => p,
        None => {
            eprintln!("unhealthy: invalid METRICS_ADDR '{addr}'");
            return 1;
        }
    };

    match http_get_status(port) {
        Ok(200) => 0,
        Ok(code) => {
            eprintln!("unhealthy: /healthz returned HTTP {code}");
            1
        }
        Err(e) => {
            eprintln!("unhealthy: {e}");
            1
        }
    }
}

/// Blocking HTTP GET of `/healthz` on loopback; returns the status code.
fn http_get_status(port: u16) -> std::io::Result<u16> {
    use std::io::{Read, Write};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};

    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    stream.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;

    let mut resp = String::new();
    stream.read_to_string(&mut resp)?;
    resp.lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad status line"))
}

/// Resolves when the process receives Ctrl-C or (on Unix) SIGTERM.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }

    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
