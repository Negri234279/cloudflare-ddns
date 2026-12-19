//! Configuration loaded from environment variables.
//!
//! Backwards compatible with the previous shell version's variables, minus
//! `CF_DNS_RECORD_ID` (the record is now auto-discovered by name).

use anyhow::{anyhow, bail, Context, Result};
use std::net::SocketAddr;
use std::time::Duration;

/// Supported DNS record types.
///
/// Only `A` is implemented for now. The enum exists so CNAME (and others) can be
/// added with a localized change: parse here, validate content in `ip`/record
/// handling, and set `content` accordingly in `main`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordType {
    A,
}

impl RecordType {
    pub fn as_str(&self) -> &'static str {
        match self {
            RecordType::A => "A",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "A" => Ok(RecordType::A),
            "CNAME" => bail!(
                "CF_RECORD_TYPE=CNAME is not supported yet (only A). \
                 CNAME support is planned; see README."
            ),
            other => bail!("Unsupported CF_RECORD_TYPE '{other}' (expected 'A')"),
        }
    }
}

/// Default address the metrics/health HTTP server binds to.
pub const DEFAULT_METRICS_ADDR: &str = "0.0.0.0:8080";

#[derive(Debug, Clone)]
pub struct Config {
    pub api_token: String,
    pub zone_id: String,
    pub domain: String,
    pub record_type: RecordType,
    pub ttl: u32,
    pub proxied: bool,
    pub interval: Duration,
    pub create_if_missing: bool,
    pub ip_providers: Vec<String>,
    pub state_file: String,
    /// Address for the `/metrics` + `/healthz` HTTP server (Prometheus scrapes it).
    pub metrics_addr: SocketAddr,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let api_token = required("CF_API_TOKEN")?;
        let zone_id = required("CF_ZONE_ID")?;
        let domain = required("CF_DOMAIN")?;

        let record_type = match optional("CF_RECORD_TYPE") {
            Some(v) => RecordType::parse(&v)?,
            None => RecordType::A,
        };

        let ttl = parse_or("CF_TTL", 1u32)?;
        let proxied = parse_bool_or("CF_PROXIED", false)?;
        let interval_secs = parse_or("CF_INTERVAL", 300u64)?;
        if interval_secs == 0 {
            bail!("CF_INTERVAL must be greater than 0");
        }
        let create_if_missing = parse_bool_or("CF_CREATE_IF_MISSING", true)?;

        let ip_providers = match optional("CF_IP_PROVIDERS") {
            Some(v) => v
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>(),
            None => vec![
                "https://api.ipify.org".to_string(),
                "https://ipv4.icanhazip.com".to_string(),
            ],
        };
        if ip_providers.is_empty() {
            bail!("CF_IP_PROVIDERS resolved to an empty list");
        }

        let state_file =
            optional("CF_STATE_FILE").unwrap_or_else(|| "/data/last_ip".to_string());

        let metrics_addr_raw =
            optional("METRICS_ADDR").unwrap_or_else(|| DEFAULT_METRICS_ADDR.to_string());
        let metrics_addr = metrics_addr_raw
            .parse::<SocketAddr>()
            .with_context(|| format!("invalid METRICS_ADDR '{metrics_addr_raw}' (expected host:port)"))?;

        Ok(Config {
            api_token,
            zone_id,
            domain,
            record_type,
            ttl,
            proxied,
            interval: Duration::from_secs(interval_secs),
            create_if_missing,
            ip_providers,
            state_file,
            metrics_addr,
        })
    }
}

fn required(key: &str) -> Result<String> {
    match std::env::var(key) {
        Ok(v) if !v.trim().is_empty() => Ok(v.trim().to_string()),
        _ => Err(anyhow!("missing required environment variable {key}")),
    }
}

fn optional(key: &str) -> Option<String> {
    std::env::var(key).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn parse_or<T>(key: &str, default: T) -> Result<T>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    match optional(key) {
        Some(v) => v
            .parse::<T>()
            .map_err(|e| anyhow!("invalid value for {key}: {e}")),
        None => Ok(default),
    }
}

fn parse_bool_or(key: &str, default: bool) -> Result<bool> {
    match optional(key) {
        Some(v) => match v.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            other => Err(anyhow!("invalid boolean for {key}: '{other}'")),
        },
        None => Ok(default),
    }
}

/// Validates the detected content against the configured record type.
/// For `A` records this must be a valid IPv4 address.
pub fn validate_content(record_type: RecordType, content: &str) -> Result<()> {
    match record_type {
        RecordType::A => {
            content
                .parse::<std::net::Ipv4Addr>()
                .with_context(|| format!("'{content}' is not a valid IPv4 address for an A record"))?;
            Ok(())
        }
    }
}
