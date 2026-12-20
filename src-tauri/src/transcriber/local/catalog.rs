//! Open-weight speech models that VoiceDrop can download and run in-process.
//!
//! Every file is pinned to a Hugging Face revision and a SHA-256 digest, so a
//! changed or tampered upload is rejected instead of being loaded.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tauri::{AppHandle, Manager};

pub const OPENTHAI_EDGE: &str = "openthai-asr-edge";
pub const VISAI_OPENSPEECH: &str = "visai-openspeech";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    OpenThaiEdge,
    VisaiOpenSpeech,
}

#[derive(Debug)]
pub struct ModelFile {
    /// File name on disk, inside the model's own directory.
    pub name: &'static str,
    /// Path inside the Hugging Face repository.
    pub remote_path: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

#[derive(Debug)]
pub struct LocalModel {
    pub id: &'static str,
    pub name: &'static str,
    pub engine: EngineKind,
    pub description: &'static str,
    /// Language hints the model understands. Empty: it takes none.
    pub languages: &'static [&'static str],
    pub credit: &'static str,
    pub license: &'static str,
    pub homepage: &'static str,
    pub repo: &'static str,
    pub revision: &'static str,
    pub files: &'static [ModelFile],
}

impl LocalModel {
    pub fn dir(&self, root: &Path) -> PathBuf {
        root.join(self.id)
    }

    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Files only get their final name after their checksum matched, so name and size are enough here.
    pub fn is_installed(&self, root: &Path) -> bool {
        let dir = self.dir(root);
        self.files.iter().all(|f| file_is_complete(&dir, f))
    }

    pub fn file_url(&self, file: &ModelFile) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, file.remote_path
        )
    }
}

pub fn file_is_complete(dir: &Path, file: &ModelFile) -> bool {
    std::fs::metadata(dir.join(file.name)).is_ok_and(|m| m.is_file() && m.len() == file.size)
}

pub static CATALOG: &[LocalModel] = &[
    LocalModel {
        id: OPENTHAI_EDGE,
        name: "OpenThai 2.1 ASR Edge",
        engine: EngineKind::OpenThaiEdge,
        description: "Fastest. Thai, with English words mostly in Latin letters. Numbers are written as words.",
        languages: &[],
        credit: "OpenThai2.1 ASR Edge by iApp Technology",
        license: "OpenThai Community License 1.1 (commercial use is free up to USD 10M yearly revenue)",
        homepage: "https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205",
        repo: "iapp/OpenThai2.1-ASR-Edge-20261205",
        revision: "3791e157165e9f72d1c7010858de5228203be860",
        files: &[
            ModelFile {
                name: "encoder.onnx",
                remote_path: "onnx/encoder.onnx",
                size: 115_283_854,
                sha256: "8a0ea0e3d1b840b69cbc2feeabbf00e11a7c15ca9acc5928b88788cdaa7917e1",
            },
            ModelFile {
                name: "decoder_joint.onnx",
                remote_path: "onnx/decoder_joint.onnx",
                size: 25_941_828,
                sha256: "e6639872668e2707c9af28f59abca759940e5b5d308972df3fa077d25456c9e2",
            },
            ModelFile {
                name: "tokenizer.model",
                remote_path: "onnx/tokenizer.model",
                size: 41_929,
                sha256: "c822212df292d1f21ed12733a45e5c6dc646e9cb566026f88f47ec7827b6f3a6",
            },
        ],
    },
    LocalModel {
        id: VISAI_OPENSPEECH,
        name: "VISAI OpenSpeech",
        engine: EngineKind::VisaiOpenSpeech,
        description: "More accurate, slower. Thai, English and Chinese. Research preview.",
        languages: &["th", "en", "zh"],
        credit: "VISAI OpenSpeech by VISAI AI; int8 conversion by OhMeet",
        license: "CC BY-SA 4.0",
        homepage: "https://huggingface.co/VISAI-AI/visai-openspeech-offline-flash-preview",
        repo: "ohmeet-com/visai-openspeech-offline-flash-onnx-int8",
        revision: "fbadff1b28029baf4715a5f79da3aef180d83647",
        files: &[
            ModelFile {
                name: "encoder5.int8.onnx",
                remote_path: "encoder5.int8.onnx",
                size: 269_840_787,
                sha256: "c77105f98fa18d60e0934fb07e04d504c2d3f23decfa29dfde11f7f9669341e7",
            },
            ModelFile {
                name: "cross_kv3.int8.onnx",
                remote_path: "cross_kv3.int8.onnx",
                size: 7_208_073,
                sha256: "defb872bc71085d8076fd5e667a079ba4895e7a84f8a341cae338d37d16ee90c",
            },
            ModelFile {
                name: "dec_lean_argmax.int8.onnx",
                remote_path: "dec_lean_argmax.int8.onnx",
                size: 84_513_500,
                sha256: "cac062ceb33523d81d9c04276aa9d3e8ffade94908e9dca50b328d30d8099fc2",
            },
            ModelFile {
                name: "tokenizer.model",
                remote_path: "tokenizer.model",
                size: 437_113,
                sha256: "09932f3fff6cd869cc91de5bfb4f76599bff373e22bc1d26fe334a21dba3775f",
            },
        ],
    },
];

pub fn find(id: &str) -> Option<&'static LocalModel> {
    CATALOG.iter().find(|m| m.id == id)
}

/// Model weights are large, so they live in the per-machine data directory rather than the roaming config one.
pub fn models_root(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .app_local_data_dir()
        .context("Failed to resolve the local data directory")?
        .join("models"))
}
