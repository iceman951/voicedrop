//! Downloads, verifies and removes the files of catalog models.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::catalog::{file_is_complete, LocalModel, ModelFile, CATALOG};

#[derive(Debug, Clone, Serialize)]
pub struct LocalModelStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub languages: &'static [&'static str],
    pub credit: &'static str,
    pub license: &'static str,
    pub homepage: &'static str,
    pub total_bytes: u64,
    pub installed: bool,
    pub downloading: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadProgress {
    pub id: &'static str,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

/// Ids being downloaded, with a flag that asks the download to stop.
static ACTIVE: Mutex<Vec<(&'static str, bool)>> = Mutex::new(Vec::new());

fn active() -> MutexGuard<'static, Vec<(&'static str, bool)>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn is_active(id: &str) -> bool {
    active().iter().any(|(a, _)| *a == id)
}

fn is_cancelled(id: &str) -> bool {
    active().iter().any(|(a, cancelled)| *a == id && *cancelled)
}

pub fn cancel(id: &str) {
    for (a, cancelled) in active().iter_mut() {
        if *a == id {
            *cancelled = true;
        }
    }
}

struct ActiveGuard(&'static str);

impl ActiveGuard {
    fn start(id: &'static str) -> Result<Self> {
        let mut ids = active();
        if ids.iter().any(|(a, _)| *a == id) {
            bail!("This model is already being downloaded");
        }
        ids.push((id, false));
        Ok(Self(id))
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        active().retain(|(a, _)| *a != self.0);
    }
}

pub fn statuses(root: &Path) -> Vec<LocalModelStatus> {
    CATALOG
        .iter()
        .map(|m| LocalModelStatus {
            id: m.id,
            name: m.name,
            description: m.description,
            languages: m.languages,
            credit: m.credit,
            license: m.license,
            homepage: m.homepage,
            total_bytes: m.total_bytes(),
            installed: m.is_installed(root),
            downloading: is_active(m.id),
        })
        .collect()
}

/// Fetches the missing files of a model. Files that were already verified are kept, so a
/// failed or cancelled download continues with the next file instead of starting over.
pub async fn download(
    model: &'static LocalModel,
    root: &Path,
    on_progress: impl Fn(DownloadProgress) + Send + Sync,
) -> Result<()> {
    let _guard = ActiveGuard::start(model.id)?;
    let dir = model.dir(root);
    fs::create_dir_all(&dir).with_context(|| format!("Failed to create {}", dir.display()))?;

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .context("Failed to initialize HTTP client")?;

    let mut finished = 0;
    for file in model.files {
        if !file_is_complete(&dir, file) {
            let report = |in_file: u64| {
                on_progress(DownloadProgress {
                    id: model.id,
                    downloaded_bytes: finished + in_file,
                    total_bytes: model.total_bytes(),
                })
            };
            let partial = dir.join(format!("{}.part", file.name));
            if let Err(err) = fetch(&client, model, file, &partial, report).await {
                let _ = fs::remove_file(&partial);
                return Err(err);
            }
            fs::rename(&partial, dir.join(file.name))
                .with_context(|| format!("Failed to store {}", file.name))?;
        }
        finished += file.size;
    }
    Ok(())
}

async fn fetch(
    client: &reqwest::Client,
    model: &LocalModel,
    file: &ModelFile,
    partial: &Path,
    report: impl Fn(u64) + Send + Sync,
) -> Result<()> {
    let mut response = client
        .get(model.file_url(file))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .with_context(|| format!("Failed to download {}", file.name))?;

    let mut out =
        File::create(partial).with_context(|| format!("Failed to write {}", partial.display()))?;
    let mut hasher = Sha256::new();
    let mut written = 0u64;
    let mut last_report = Instant::now();
    report(0);
    while let Some(chunk) = response
        .chunk()
        .await
        .with_context(|| format!("Download of {} was interrupted", file.name))?
    {
        if is_cancelled(model.id) {
            bail!("Download cancelled");
        }
        written += chunk.len() as u64;
        if written > file.size {
            bail!("{} is larger than expected", file.name);
        }
        hasher.update(&chunk);
        out.write_all(&chunk)
            .with_context(|| format!("Failed to write {}", partial.display()))?;
        if last_report.elapsed() >= Duration::from_millis(200) {
            report(written);
            last_report = Instant::now();
        }
    }
    out.sync_all().context("Failed to flush the model file")?;

    if format!("{:x}", hasher.finalize()) != file.sha256 {
        bail!("{} failed its checksum. Please try again.", file.name);
    }
    report(written);
    Ok(())
}

pub fn delete(model: &LocalModel, root: &Path) -> Result<()> {
    if is_active(model.id) {
        bail!("Cancel the download first");
    }
    super::unload(model.id);
    let dir = model.dir(root);
    if dir.exists() {
        fs::remove_dir_all(&dir).with_context(|| format!("Failed to delete {}", dir.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcriber::local::{catalog, LocalTranscriber};

    /// Fetches about 140 MB: `cargo test downloads_and_deletes -- --ignored`
    #[tokio::test]
    #[ignore = "downloads a model"]
    async fn downloads_and_deletes() {
        let root = std::env::temp_dir().join("voicedrop-download-test");
        let model = catalog::find(catalog::OPENTHAI_EDGE).expect("in catalog");

        // Cancelling leaves nothing half-written behind.
        let err = download(model, &root, |_| cancel(model.id))
            .await
            .expect_err("cancelled");
        assert!(err.to_string().contains("cancelled"));
        assert!(!is_active(model.id));
        assert!(!model.is_installed(&root));

        let last = Mutex::new(0);
        download(model, &root, |p| *last.lock().unwrap() = p.downloaded_bytes)
            .await
            .expect("download");
        assert_eq!(*last.lock().unwrap(), model.total_bytes());
        assert!(model.is_installed(&root));

        // Deleting must work while the model is loaded.
        let transcriber = LocalTranscriber::new(model.id, root.clone()).expect("installed");
        transcriber.preload().expect("load");
        delete(model, &root).expect("delete");
        assert!(!model.is_installed(&root));
        let _ = fs::remove_dir(&root);
    }
}
