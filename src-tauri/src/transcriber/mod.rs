pub mod local;
pub mod openai_compat;

use std::path::Path;

use anyhow::Result;
use async_trait::async_trait;

use crate::config::{ModelProfile, ModelProvider};

use self::local::LocalTranscriber;
use self::openai_compat::OpenAiCompatTranscriber;

/// Unified Speech-to-Text backend interface implemented by every STT provider.
#[async_trait]
pub trait Transcriber: Send + Sync {
    async fn transcribe(&self, wav_bytes: Vec<u8>, language: Option<&str>) -> Result<String>;
}

/// Builds the appropriate `Transcriber` adapter for a configured `ModelProfile`.
/// `models_root` is the directory that holds downloaded on-device models.
pub fn create_transcriber(
    profile: &ModelProfile,
    models_root: &Path,
) -> Result<Box<dyn Transcriber>> {
    match profile.provider {
        ModelProvider::OpenAiCompat => Ok(Box::new(OpenAiCompatTranscriber::from_profile(profile)?)),
        ModelProvider::LocalOnnx => Ok(Box::new(LocalTranscriber::new(
            &profile.model,
            models_root.to_path_buf(),
        )?)),
    }
}
