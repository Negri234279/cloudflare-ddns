//! Optional Prometheus Pushgateway integration.
//!
//! Pushes a small set of gauges after every tick so a scrape of the Pushgateway
//! reflects the latest run. Failures to push are logged but never fatal.

use crate::config::MetricsConfig;

/// Outcome of a single tick, used to shape the pushed metrics.
pub struct Snapshot {
    /// 1 if the last run completed without error, 0 otherwise.
    pub success: bool,
    /// 1 if an API write (create/update) happened this run, 0 otherwise.
    pub updated: bool,
    /// Unix timestamp (seconds) of the run.
    pub run_timestamp: i64,
}

/// Builds the Prometheus text exposition payload for a snapshot.
fn render(snapshot: &Snapshot) -> String {
    let up = if snapshot.success { 1 } else { 0 };
    let updated = if snapshot.updated { 1 } else { 0 };
    format!(
        "# TYPE cloudflare_ddns_up gauge\n\
         cloudflare_ddns_up {up}\n\
         # TYPE cloudflare_ddns_last_run_timestamp_seconds gauge\n\
         cloudflare_ddns_last_run_timestamp_seconds {}\n\
         # TYPE cloudflare_ddns_record_updated gauge\n\
         cloudflare_ddns_record_updated {updated}\n",
        snapshot.run_timestamp
    )
}

/// Pushes the snapshot to the configured Pushgateway.
///
/// Uses PUT so the grouping key (`job`/`instance`) is fully replaced on each run.
pub async fn push(client: &reqwest::Client, cfg: &MetricsConfig, snapshot: &Snapshot) {
    let url = format!(
        "{}/metrics/job/{}/instance/{}",
        cfg.pushgateway_url,
        url_encode(&cfg.job),
        url_encode(&cfg.instance),
    );

    let body = render(snapshot);
    match client
        .put(&url)
        .header(reqwest::header::CONTENT_TYPE, "text/plain")
        .body(body)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {}
        Ok(resp) => crate::log::warn(format!(
            "pushgateway returned HTTP {} ({url})",
            resp.status()
        )),
        Err(e) => crate::log::warn(format!("failed to push metrics to {url}: {e}")),
    }
}

/// Minimal percent-encoding for path segments (job/instance names).
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
