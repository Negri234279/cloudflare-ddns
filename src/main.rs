mod cloudflare;
mod config;
mod ip;
mod log;
mod metrics;
mod state;

use anyhow::{Context, Result};
use config::Config;
use std::time::Duration;

#[tokio::main]
async fn main() {
    // Healthcheck subcommand used by the Docker HEALTHCHECK. It only reads the
    // heartbeat file + interval, so it stays cheap and does not need full config.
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
    if cfg.metrics.is_some() {
        log::info("📈", "Prometheus Pushgateway metrics enabled");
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
        let updated = match run_once(&client, &cfg, &mut state).await {
            Ok(updated) => {
                if let Some(m) = &cfg.metrics {
                    metrics::push(
                        &client,
                        m,
                        &metrics::Snapshot {
                            success: true,
                            updated,
                            run_timestamp: chrono::Local::now().timestamp(),
                        },
                    )
                    .await;
                }
                updated
            }
            Err(e) => {
                log::error(format!("{e:#}"));
                if let Some(m) = &cfg.metrics {
                    metrics::push(
                        &client,
                        m,
                        &metrics::Snapshot {
                            success: false,
                            updated: false,
                            run_timestamp: chrono::Local::now().timestamp(),
                        },
                    )
                    .await;
                }
                false
            }
        };
        let _ = updated;

        // Liveness heartbeat: proves the loop is alive regardless of the result.
        touch_heartbeat(&cfg.heartbeat_file);

        tokio::select! {
            _ = tokio::time::sleep(cfg.interval) => {}
            _ = shutdown_signal() => {
                log::info("👋", "shutting down");
                break;
            }
        }
    }
}

/// Performs one check. Returns `Ok(true)` if an API write occurred.
async fn run_once(
    client: &reqwest::Client,
    cfg: &Config,
    state: &mut state::State,
) -> Result<bool> {
    // 1. Detect current public IP (the desired record content for A records).
    let ip = ip::detect_public_ipv4(client, &cfg.ip_providers)
        .await
        .context("could not determine public IP")?;
    let content = ip.to_string();
    config::validate_content(cfg.record_type, &content)?;

    // 2. Fast path: unchanged since last applied value -> no API calls at all.
    if state.last() == Some(content.as_str()) {
        log::info("ℹ️", format!("IP unchanged ({content})"));
        return Ok(false);
    }

    let cf = cloudflare::Cloudflare::new(
        client,
        cfg.api_token.clone(),
        cfg.zone_id.clone(),
    );

    // 3. Look up the existing record by name.
    let record = cf
        .find_record(cfg.record_type.as_str(), &cfg.domain)
        .await
        .context("failed to look up DNS record")?;

    match record {
        // Record already has the right content (e.g. first run after restart).
        Some(r) if r.content == content => {
            log::info(
                "✅",
                format!("record already up to date ({content}); caching state"),
            );
            state.save(&content);
            Ok(false)
        }
        // Record exists but differs -> update it.
        Some(r) => {
            let previous = state.last().unwrap_or(&r.content).to_string();
            log::info("🔄", format!("IP changed: {previous} → {content}"));
            cf.update_record(
                &r.id,
                cfg.record_type.as_str(),
                &cfg.domain,
                &content,
                cfg.ttl,
                cfg.proxied,
            )
            .await
            .context("failed to update DNS record")?;
            state.save(&content);
            log::info("✅", format!("DNS updated to {content}"));
            Ok(true)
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
            log::info(
                "➕",
                format!("record '{}' not found, creating it", cfg.domain),
            );
            cf.create_record(
                cfg.record_type.as_str(),
                &cfg.domain,
                &content,
                cfg.ttl,
                cfg.proxied,
            )
            .await
            .context("failed to create DNS record")?;
            state.save(&content);
            log::info("✅", format!("DNS record created with {content}"));
            Ok(true)
        }
    }
}

/// Writes the current Unix timestamp to the heartbeat file (best effort).
fn touch_heartbeat(path: &str) {
    let now = chrono::Local::now().timestamp();
    let _ = std::fs::write(path, now.to_string());
}

/// Healthcheck: the service is healthy if the heartbeat was written recently.
/// Returns a process exit code (0 = healthy, 1 = unhealthy).
///
/// The staleness threshold scales with `CF_INTERVAL` so slow polling intervals
/// don't produce false negatives: `interval * 2 + 30s` of grace.
fn healthcheck() -> i32 {
    let path = std::env::var("CF_HEARTBEAT_FILE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| config::DEFAULT_HEARTBEAT_FILE.to_string());

    let interval: i64 = std::env::var("CF_INTERVAL")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(300);
    let threshold = interval.saturating_mul(2).saturating_add(30);

    let contents = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("unhealthy: cannot read heartbeat {path}: {e}");
            return 1;
        }
    };

    let ts: i64 = match contents.trim().parse() {
        Ok(ts) => ts,
        Err(_) => {
            eprintln!("unhealthy: invalid heartbeat contents in {path}");
            return 1;
        }
    };

    let age = chrono::Local::now().timestamp() - ts;
    if age <= threshold {
        0
    } else {
        eprintln!("unhealthy: heartbeat is {age}s old (threshold {threshold}s)");
        1
    }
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
