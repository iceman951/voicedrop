use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use reqwest::multipart::{Form, Part};
use reqwest::Client;
use serde::Deserialize;

use crate::config::ModelProfile;

use super::Transcriber;

/// Generic OpenAI-compatible multipart transcription client.
///
/// Supports Groq Whisper, OpenAI (`whisper-1`, `gpt-4o-mini-transcribe`,
/// `gpt-4o-transcribe`), and local OpenAI-compatible ASR servers such as
/// `faster-whisper-server`, `whisper-server`, `mlx-whisper`, and custom HTTP endpoints.
pub struct OpenAiCompatTranscriber {
    client: Client,
    endpoint_url: String,
    base_url: String,
    model: String,
    api_key: Option<String>,
    prompt: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TranscriptionResponse {
    text: String,
}

impl OpenAiCompatTranscriber {
    pub fn from_profile(profile: &ModelProfile) -> Result<Self> {
        let trimmed_base = profile.base_url.trim().trim_end_matches('/').to_string();
        if trimmed_base.is_empty() {
            return Err(anyhow!(
                "Model profile '{}' is missing a base_url",
                profile.name
            ));
        }

        let endpoint_url = resolve_transcription_endpoint(&trimmed_base);
        let client = Client::builder()
            .timeout(Duration::from_secs(profile.timeout_secs.max(5)))
            .build()
            .context("Failed to initialize HTTP client")?;

        let api_key = profile
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let prompt = profile
            .prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        Ok(Self {
            client,
            endpoint_url,
            base_url: trimmed_base,
            model: profile.model.trim().to_string(),
            api_key,
            prompt,
        })
    }

    /// Performs a lightweight connectivity and authentication check against
    /// `{base_url}/models` (or the configured endpoint host).
    pub async fn test_connection(&self) -> Result<String> {
        let models_url = if self.base_url.ends_with("/audio/transcriptions") {
            self.base_url
                .trim_end_matches("/audio/transcriptions")
                .to_string()
                + "/models"
        } else {
            format!("{}/models", self.base_url)
        };

        let mut req = self.client.get(&models_url);
        if let Some(key) = &self.api_key {
            req = req.bearer_auth(key);
        }

        let resp = req
            .send()
            .await
            .with_context(|| format!("Could not reach {models_url}"))?;

        let status = resp.status();
        if status.is_success() {
            Ok(format!("Connected ({status}) via {models_url}"))
        } else if status.as_u16() == 404 || status.as_u16() == 405 {
            // Many minimal local whisper HTTP servers only implement /audio/transcriptions or /inference.
            Ok(format!(
                "Server reachable (HTTP {status} on /models; transcription endpoint: {})",
                self.endpoint_url
            ))
        } else {
            let body = resp.text().await.unwrap_or_default();
            let snippet: String = body.chars().take(180).collect();
            Err(anyhow!("HTTP {status}: {snippet}"))
        }
    }
}

#[async_trait]
impl Transcriber for OpenAiCompatTranscriber {
    async fn transcribe(&self, wav_bytes: Vec<u8>, language: Option<&str>) -> Result<String> {
        let file_part = Part::bytes(wav_bytes)
            .file_name("audio.wav")
            .mime_str("audio/wav")
            .context("Failed to attach audio.wav multipart payload")?;

        let mut form = Form::new()
            .part("file", file_part)
            .text("model", self.model.clone())
            .text("response_format", "json");

        if let Some(lang) = language.map(str::trim).filter(|l| !l.is_empty() && *l != "auto") {
            form = form.text("language", lang.to_string());
        }

        if let Some(prompt) = &self.prompt {
            form = form.text("prompt", prompt.clone());
        }

        let mut request = self.client.post(&self.endpoint_url).multipart(form);
        if let Some(api_key) = &self.api_key {
            request = request.bearer_auth(api_key);
        }

        tracing::debug!(
            endpoint = %self.endpoint_url,
            model = %self.model,
            "Sending transcription request"
        );

        let response = request
            .send()
            .await
            .with_context(|| format!("Transcription request failed to {}", self.endpoint_url))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .context("Failed to read transcription response body")?;

        if !status.is_success() {
            let snippet: String = body.chars().take(240).collect();
            return Err(anyhow!("STT API error ({status}): {snippet}"));
        }

        // Standard OpenAI/Groq/local servers return JSON `{"text": "..."}`.
        // Fallback to plain text if a local server returns raw text directly.
        let text = match serde_json::from_str::<TranscriptionResponse>(&body) {
            Ok(parsed) => parsed.text,
            Err(_) => body,
        };

        Ok(text.trim().to_string())
    }
}

fn resolve_transcription_endpoint(base_url: &str) -> String {
    let trimmed = base_url.trim_end_matches('/');
    if trimmed.ends_with("/audio/transcriptions") || trimmed.ends_with("/inference") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/audio/transcriptions")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_endpoint_urls_cleanly() {
        assert_eq!(
            resolve_transcription_endpoint("https://api.groq.com/openai/v1"),
            "https://api.groq.com/openai/v1/audio/transcriptions"
        );
        assert_eq!(
            resolve_transcription_endpoint("https://api.openai.com/v1/"),
            "https://api.openai.com/v1/audio/transcriptions"
        );
        assert_eq!(
            resolve_transcription_endpoint("http://127.0.0.1:8000/v1/audio/transcriptions"),
            "http://127.0.0.1:8000/v1/audio/transcriptions"
        );
        assert_eq!(
            resolve_transcription_endpoint("http://127.0.0.1:8080/inference"),
            "http://127.0.0.1:8080/inference"
        );
    }
}
