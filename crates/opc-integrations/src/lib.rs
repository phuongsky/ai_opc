//! External integrations for AI-OPC:
//! - Telegram Bot HTTP API
//! - Zalo Bot Platform HTTP API
//! - Zalo zca-js sidecar bridge client (per convert-to-rust.md Step 10)
//! - Text chunker & report exporter

use opc_types::{ExternalDbConfig, NotificationPreferences};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IntegrationError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Integration not configured: {0}")]
    NotConfigured(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Default)]
pub struct IntegrationConfig {
    pub telegram_bot_token: Option<String>,
    pub telegram_chat_id: Option<String>,
    pub zalo_bot_token: Option<String>,
    pub zalo_bot_chat_id: Option<String>,
    pub zalo_sidecar_url: Option<String>,
    pub exports_dir: String,
}

#[derive(Clone)]
pub struct Notifier {
    client: Client,
    pub cfg: IntegrationConfig,
}

impl Notifier {
    pub fn new(cfg: IntegrationConfig) -> Self {
        Self {
            client: Client::new(),
            cfg,
        }
    }

    pub async fn send_telegram(
        &self,
        token: Option<&str>,
        chat_id: Option<&str>,
        text: &str,
    ) -> Result<(), IntegrationError> {
        let tok = token
            .or(self.cfg.telegram_bot_token.as_deref())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| IntegrationError::NotConfigured("TELEGRAM_BOT_TOKEN".into()))?;
        let cid = chat_id
            .or(self.cfg.telegram_chat_id.as_deref())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| IntegrationError::NotConfigured("TELEGRAM_CHAT_ID".into()))?;

        let url = format!("https://api.telegram.org/bot{tok}/sendMessage");
        self.client
            .post(&url)
            .json(&serde_json::json!({
                "chat_id": cid,
                "text": text,
                "parse_mode": "HTML"
            }))
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    pub async fn send_zalo_bot(
        &self,
        token: Option<&str>,
        chat_id: Option<&str>,
        text: &str,
    ) -> Result<(), IntegrationError> {
        let tok = token
            .or(self.cfg.zalo_bot_token.as_deref())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| IntegrationError::NotConfigured("ZALO_BOT_TOKEN".into()))?;
        let cid = chat_id
            .or(self.cfg.zalo_bot_chat_id.as_deref())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| IntegrationError::NotConfigured("ZALO_CHAT_ID".into()))?;

        let url = format!("https://bot-api.zapps.me/bot{tok}/sendMessage");
        self.client
            .post(&url)
            .json(&serde_json::json!({
                "chat_id": cid,
                "text": text
            }))
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    /// Calls the optional Node zca-js sidecar bridge if configured.
    pub async fn send_zalo_sidecar(
        &self,
        phone_or_group: &str,
        text: &str,
    ) -> Result<(), IntegrationError> {
        let base = self
            .cfg
            .zalo_sidecar_url
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| IntegrationError::NotConfigured("ZALO_SIDECAR_URL".into()))?;
        let url = format!("{}/send", base.trim_end_matches('/'));
        self.client
            .post(&url)
            .json(&serde_json::json!({
                "target": phone_or_group,
                "message": text
            }))
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    pub async fn dispatch(
        &self,
        prefs: &NotificationPreferences,
        message: &str,
    ) -> Vec<String> {
        let mut results = Vec::new();
        if prefs.send_to_telegram {
            match self
                .send_telegram(None, prefs.custom_telegram_chat_id.as_deref(), message)
                .await
            {
                Ok(()) => results.push("telegram:ok".into()),
                Err(e) => results.push(format!("telegram:err:{e}")),
            }
        }
        if prefs.send_to_zalo_bot {
            match self.send_zalo_bot(None, None, message).await {
                Ok(()) => results.push("zalo_bot:ok".into()),
                Err(e) => results.push(format!("zalo_bot:err:{e}")),
            }
        }
        results
    }
}

/// Split text into overlapping chunks for Knowledge Base indexing (replaces `chunkText.ts`).
pub fn chunk_text(text: &str, max_chars: usize, overlap: usize) -> Vec<String> {
    let clean = text.trim();
    if clean.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= max_chars {
        return vec![clean.to_string()];
    }

    let step = max_chars.saturating_sub(overlap).max(1);
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let end = (start + max_chars).min(chars.len());
        let slice: String = chars[start..end].iter().collect();
        chunks.push(slice.trim().to_string());
        if end == chars.len() {
            break;
        }
        start += step;
    }
    chunks
}

/// Write a markdown/text report into `exports_dir` and return its filename.
pub fn write_report_file(
    exports_dir: &str,
    filename: &str,
    content: &str,
) -> Result<String, IntegrationError> {
    std::fs::create_dir_all(exports_dir)?;
    let safe_name = filename.replace(['/', '\\'], "_");
    let path = std::path::Path::new(exports_dir).join(&safe_name);
    std::fs::write(path, content)?;
    Ok(safe_name)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasourceTestResult {
    pub ok: bool,
    pub message: String,
}

pub fn validate_external_db_config(cfg: &ExternalDbConfig) -> DatasourceTestResult {
    if cfg.host.trim().is_empty() || cfg.database.trim().is_empty() || cfg.user.trim().is_empty() {
        return DatasourceTestResult {
            ok: false,
            message: "Missing host, database, or user".into(),
        };
    }
    DatasourceTestResult {
        ok: true,
        message: format!(
            "Validated {:?} datasource config ({}:{}/{})",
            cfg.engine, cfg.host, cfg.port, cfg.database
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_text_splits_with_overlap() {
        let text = "a".repeat(250);
        let chunks = chunk_text(&text, 100, 20);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0].len(), 100);
    }
}
