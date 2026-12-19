//! Minimal Cloudflare API v4 client: find, create and update a single DNS record.
//!
//! API reference: https://developers.cloudflare.com/api/resources/dns/

use anyhow::{anyhow, bail, Result};
use serde::Deserialize;
use serde_json::json;

const API_BASE: &str = "https://api.cloudflare.com/client/v4";

pub struct Cloudflare<'a> {
    client: &'a reqwest::Client,
    api_token: String,
    zone_id: String,
}

/// A DNS record as returned by the API (only the fields we use).
#[derive(Debug, Deserialize)]
pub struct DnsRecord {
    pub id: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
struct ApiResponse<T> {
    success: bool,
    #[serde(default)]
    errors: Vec<ApiError>,
    result: Option<T>,
}

#[derive(Debug, Deserialize)]
struct ApiError {
    code: i64,
    message: String,
}

fn format_errors(errors: &[ApiError]) -> String {
    if errors.is_empty() {
        return "unknown error".to_string();
    }
    errors
        .iter()
        .map(|e| format!("[{}] {}", e.code, e.message))
        .collect::<Vec<_>>()
        .join("; ")
}

impl<'a> Cloudflare<'a> {
    pub fn new(client: &'a reqwest::Client, api_token: String, zone_id: String) -> Self {
        Cloudflare {
            client,
            api_token,
            zone_id,
        }
    }

    /// Finds a DNS record by type and exact name. Returns `None` if not found.
    pub async fn find_record(
        &self,
        record_type: &str,
        name: &str,
    ) -> Result<Option<DnsRecord>> {
        let url = format!("{API_BASE}/zones/{}/dns_records", self.zone_id);
        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.api_token)
            .query(&[("type", record_type), ("name", name), ("per_page", "1")])
            .send()
            .await?;

        let status = resp.status();
        let body: ApiResponse<Vec<DnsRecord>> = resp.json().await.map_err(|e| {
            anyhow!("failed to parse list-records response (HTTP {status}): {e}")
        })?;

        if !body.success {
            bail!("Cloudflare list records failed: {}", format_errors(&body.errors));
        }

        Ok(body.result.unwrap_or_default().into_iter().next())
    }

    /// Creates a new DNS record and returns its id.
    pub async fn create_record(
        &self,
        record_type: &str,
        name: &str,
        content: &str,
        ttl: u32,
        proxied: bool,
    ) -> Result<String> {
        let url = format!("{API_BASE}/zones/{}/dns_records", self.zone_id);
        let payload = json!({
            "type": record_type,
            "name": name,
            "content": content,
            "ttl": ttl,
            "proxied": proxied,
        });

        let resp = self
            .client
            .post(&url)
            .bearer_auth(&self.api_token)
            .json(&payload)
            .send()
            .await?;

        let status = resp.status();
        let body: ApiResponse<DnsRecord> = resp.json().await.map_err(|e| {
            anyhow!("failed to parse create-record response (HTTP {status}): {e}")
        })?;

        if !body.success {
            bail!("Cloudflare create record failed: {}", format_errors(&body.errors));
        }

        body.result
            .map(|r| r.id)
            .ok_or_else(|| anyhow!("create record succeeded but returned no record"))
    }

    /// Updates the content of an existing DNS record (PATCH, partial update).
    pub async fn update_record(
        &self,
        record_id: &str,
        record_type: &str,
        name: &str,
        content: &str,
        ttl: u32,
        proxied: bool,
    ) -> Result<()> {
        let url = format!(
            "{API_BASE}/zones/{}/dns_records/{}",
            self.zone_id, record_id
        );
        let payload = json!({
            "type": record_type,
            "name": name,
            "content": content,
            "ttl": ttl,
            "proxied": proxied,
        });

        let resp = self
            .client
            .patch(&url)
            .bearer_auth(&self.api_token)
            .json(&payload)
            .send()
            .await?;

        let status = resp.status();
        let body: ApiResponse<DnsRecord> = resp.json().await.map_err(|e| {
            anyhow!("failed to parse update-record response (HTTP {status}): {e}")
        })?;

        if !body.success {
            bail!("Cloudflare update record failed: {}", format_errors(&body.errors));
        }

        Ok(())
    }
}
