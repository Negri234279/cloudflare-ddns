//! In-memory metrics registry rendered as Prometheus text on scrape.
//!
//! The loop updates counters/gauges through the `&self` methods (interior
//! mutability via a `Mutex`); the HTTP server renders a snapshot on each
//! `GET /metrics`. Deliberately dependency-free — no `prometheus` crate.

use std::sync::Mutex;

/// Stage label for `cloudflare_ddns_errors_total`.
#[derive(Clone, Copy)]
pub enum Stage {
    Ip,
    Lookup,
    Update,
    Create,
}

impl Stage {
    fn as_str(self) -> &'static str {
        match self {
            Stage::Ip => "ip",
            Stage::Lookup => "lookup",
            Stage::Update => "update",
            Stage::Create => "create",
        }
    }
}

#[derive(Default)]
struct Inner {
    last_run_ts: i64,
    last_success_ts: i64,
    last_update_ts: i64,
    checks_total: u64,
    updates_total: u64,
    api_calls_total: u64,
    errors_ip: u64,
    errors_lookup: u64,
    errors_update: u64,
    errors_create: u64,
    current_ip: Option<String>,
}

pub struct Metrics {
    // Immutable build info, set once at startup.
    version: String,
    arch: String,
    domain: String,
    record_type: String,
    inner: Mutex<Inner>,
}

impl Metrics {
    pub fn new(version: &str, arch: &str, domain: &str, record_type: &str) -> Self {
        Metrics {
            version: version.to_string(),
            arch: arch.to_string(),
            domain: domain.to_string(),
            record_type: record_type.to_string(),
            inner: Mutex::new(Inner::default()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // Poisoned only if a holder panicked; recover the data regardless.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records the start/liveness of a loop tick. `checks_total` counts ticks.
    pub fn record_run(&self, ts: i64) {
        let mut i = self.lock();
        i.last_run_ts = ts;
        i.checks_total += 1;
    }

    pub fn record_success(&self, ts: i64) {
        self.lock().last_success_ts = ts;
    }

    pub fn record_update(&self, ts: i64) {
        let mut i = self.lock();
        i.last_update_ts = ts;
        i.updates_total += 1;
    }

    pub fn inc_api_call(&self) {
        self.lock().api_calls_total += 1;
    }

    pub fn inc_error(&self, stage: Stage) {
        let mut i = self.lock();
        match stage {
            Stage::Ip => i.errors_ip += 1,
            Stage::Lookup => i.errors_lookup += 1,
            Stage::Update => i.errors_update += 1,
            Stage::Create => i.errors_create += 1,
        }
    }

    pub fn set_current_ip(&self, ip: &str) {
        self.lock().current_ip = Some(ip.to_string());
    }

    /// Liveness for `/healthz`: the last tick must be within `threshold` seconds.
    /// Before the first tick (`last_run_ts == 0`) we report healthy so the
    /// container's start-period isn't flagged.
    pub fn is_healthy(&self, now: i64, threshold: i64) -> bool {
        let last = self.lock().last_run_ts;
        last == 0 || now - last <= threshold
    }

    /// Renders the Prometheus text exposition format.
    pub fn render(&self) -> String {
        let i = self.lock();
        let mut out = String::with_capacity(1024);

        out.push_str("# HELP cloudflare_ddns_build_info Build/runtime info (constant 1).\n");
        out.push_str("# TYPE cloudflare_ddns_build_info gauge\n");
        out.push_str(&format!(
            "cloudflare_ddns_build_info{{version=\"{}\",arch=\"{}\",domain=\"{}\",record_type=\"{}\"}} 1\n",
            esc(&self.version), esc(&self.arch), esc(&self.domain), esc(&self.record_type),
        ));

        gauge(&mut out, "cloudflare_ddns_last_run_timestamp_seconds",
            "Unix time of the last loop tick.", i.last_run_ts);
        gauge(&mut out, "cloudflare_ddns_last_success_timestamp_seconds",
            "Unix time of the last successful check.", i.last_success_ts);
        gauge(&mut out, "cloudflare_ddns_last_update_timestamp_seconds",
            "Unix time of the last DNS write.", i.last_update_ts);

        counter(&mut out, "cloudflare_ddns_checks_total",
            "Total IP checks (loop ticks).", i.checks_total);
        counter(&mut out, "cloudflare_ddns_updates_total",
            "Total DNS writes (create/update).", i.updates_total);
        counter(&mut out, "cloudflare_ddns_api_calls_total",
            "Total Cloudflare API calls made.", i.api_calls_total);

        out.push_str("# HELP cloudflare_ddns_errors_total Errors by stage.\n");
        out.push_str("# TYPE cloudflare_ddns_errors_total counter\n");
        for (stage, v) in [
            (Stage::Ip, i.errors_ip),
            (Stage::Lookup, i.errors_lookup),
            (Stage::Update, i.errors_update),
            (Stage::Create, i.errors_create),
        ] {
            out.push_str(&format!(
                "cloudflare_ddns_errors_total{{stage=\"{}\"}} {v}\n",
                stage.as_str()
            ));
        }

        if let Some(ip) = &i.current_ip {
            out.push_str("# HELP cloudflare_ddns_current_ip_info Current applied IP (as label, constant 1).\n");
            out.push_str("# TYPE cloudflare_ddns_current_ip_info gauge\n");
            out.push_str(&format!(
                "cloudflare_ddns_current_ip_info{{ip=\"{}\"}} 1\n",
                esc(ip)
            ));
        }

        out
    }
}

fn gauge(out: &mut String, name: &str, help: &str, value: i64) {
    out.push_str(&format!("# HELP {name} {help}\n# TYPE {name} gauge\n{name} {value}\n"));
}

fn counter(out: &mut String, name: &str, help: &str, value: u64) {
    out.push_str(&format!("# HELP {name} {help}\n# TYPE {name} counter\n{name} {value}\n"));
}

/// Escapes a Prometheus label value (backslash, double-quote, newline).
fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}
