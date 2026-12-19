//! Public IPv4 detection with provider fallback.

use anyhow::{anyhow, Result};
use std::net::Ipv4Addr;

/// Tries each provider in order and returns the first valid IPv4 address.
///
/// Providers are expected to return the IP as plain text (optionally with
/// surrounding whitespace), e.g. `https://api.ipify.org`.
pub async fn detect_public_ipv4(
    client: &reqwest::Client,
    providers: &[String],
) -> Result<Ipv4Addr> {
    let mut last_err = String::new();

    for provider in providers {
        match fetch_ipv4(client, provider).await {
            Ok(ip) => return Ok(ip),
            Err(e) => {
                last_err = format!("{provider}: {e}");
                crate::log::warn(format!("IP provider failed ({last_err})"));
            }
        }
    }

    Err(anyhow!(
        "could not determine public IPv4 from any provider (last error: {last_err})"
    ))
}

async fn fetch_ipv4(client: &reqwest::Client, url: &str) -> Result<Ipv4Addr> {
    let resp = client.get(url).send().await?.error_for_status()?;
    let body = resp.text().await?;
    let trimmed = body.trim();
    trimmed
        .parse::<Ipv4Addr>()
        .map_err(|_| anyhow!("unexpected response '{trimmed}'"))
}
