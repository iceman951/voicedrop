//! Open-weight speech models that VoiceDrop can download and run in-process.
//!
//! Every file is pinned to a Hugging Face revision and a SHA-256 digest, so a
//! changed or tampered upload is rejected instead of being loaded.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tauri::{AppHandle, Manager};

pub const PAXA_POOPEYASR: &str = "paxa-poopeyasr-streaming";
pub const PRUKSA_STREAMING: &str = "pruksa-streaming";
pub const PATHUMMA_STREAMING: &str = "pathumma-streaming";
pub const OPENTHAI_EDGE: &str = "openthai-asr-edge";
pub const VISAI_OPENSPEECH: &str = "visai-openspeech";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    PoopeyAsr,
    Pruksa,
    Pathumma,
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

/// The first entry is the default model of a new installation.
pub static CATALOG: &[LocalModel] = &[
    LocalModel {
        id: PAXA_POOPEYASR,
        name: "Paxa PoopeyASR (streaming)",
        engine: EngineKind::PoopeyAsr,
        description: "Smallest download. Thai, English and Isan. Numbers are written as words.",
        languages: &[],
        credit: "Paxa PoopeyASR by Paxa Labs; ONNX conversion by PyThaiNLP",
        license: "CC BY-SA 4.0",
        homepage: "https://huggingface.co/paxalabs/paxa-poopeyasr-50m",
        repo: "pythainlp/pythaiasr-paxa-poopeyasr-50m-onnx",
        revision: "59dc57be3c56be657fcafa72cbf0951a9038e3cb",
        files: &[
            ModelFile {
                name: "config.json",
                remote_path: "config.json",
                size: 1_109,
                sha256: "78358f5c3641330c906baa889367943c5d7d145d3c88a234f4112a7b24c4ca4b",
            },
            ModelFile {
                name: "front.fp32.onnx",
                remote_path: "front.fp32.onnx",
                size: 1_615_657,
                sha256: "555d29d5c69e048fbc3c33ed23375638d245dfec1493da6d5c0edb9926233b28",
            },
            ModelFile {
                name: "pos.fp32.onnx",
                remote_path: "pos.fp32.onnx",
                size: 1_146_067,
                sha256: "94ae5f8ba1491bf4c3bea9b5229bf993636f1ed3484e5998e4cdebb6677c1367",
            },
            ModelFile {
                name: "cut.fp32.onnx",
                remote_path: "cut.fp32.onnx",
                size: 5_254_751,
                sha256: "5de13f6d64a6483872cb107cba45ba9d15ef95c1852b2797618cc69d587b3552",
            },
            ModelFile {
                name: "frame_encoder.int8.onnx",
                remote_path: "frame_encoder.int8.onnx",
                size: 14_459_287,
                sha256: "1bf00da2300473c3f8091a259a18afd3a764c59003057a7be7c2371fb0983192",
            },
            ModelFile {
                name: "syllable_reader.int8.onnx",
                remote_path: "syllable_reader.int8.onnx",
                size: 34_775_520,
                sha256: "56414283640ddf05bcf035c879ee6d9b4537d8dce3c0e244784dcadc86a37ad7",
            },
        ],
    },
    LocalModel {
        id: PRUKSA_STREAMING,
        name: "Genius-Tree Pruksa v3.0 (streaming)",
        engine: EngineKind::Pruksa,
        description: "The most accurate of the streaming models here. Thai and English. Large download.",
        languages: &[],
        credit: "Pruksa-Stream Thai ASR by Genius-Tree Co., Ltd.",
        license: "CC BY-SA 4.0",
        homepage: "https://huggingface.co/geniustree/pruksa-stream",
        repo: "geniustree/pruksa-stream",
        revision: "e00293fd407158a3045ddd25a1693c4cc42108fe",
        files: &[
            ModelFile {
                name: "encoder_int8.onnx",
                remote_path: "onnx_int8/encoder_int8.onnx",
                size: 652_669_635,
                sha256: "75b996bb0299e35e01de79976cc9ff4d68446edf3a6d09032f9cdfc037f5987f",
            },
            ModelFile {
                name: "decoder_joint_int8.onnx",
                remote_path: "onnx_int8/decoder_joint_int8.onnx",
                size: 10_309_881,
                sha256: "8f3239cad32a7d23062e977e1011a20b28a3d6204ff4e2bedde7ca6041d99890",
            },
            ModelFile {
                name: "tokens.txt",
                remote_path: "onnx_int8/tokens.txt",
                size: 31_888,
                sha256: "4db0575d9abb9b053b4c1c4211865968e90c694fa4dfd9c21f0626d55b1dc94d",
            },
        ],
    },
    LocalModel {
        id: PATHUMMA_STREAMING,
        name: "Pathumma ASR Streaming 0.6B",
        engine: EngineKind::Pathumma,
        description: "By NECTEC. Thai and English, with English words in Latin letters. Large download.",
        languages: &[],
        credit: "Pathumma ASR Streaming by NECTEC; 8-bit ONNX conversion by reclusive908",
        license: "NVIDIA Open Model License. Licensed by NVIDIA Corporation under the NVIDIA Open Model License",
        homepage: "https://huggingface.co/nectec/Pathumma-asr-streaming-th-0.6b",
        repo: "reclusive908/pathumma-asr-0.6b-web",
        revision: "5dc4bbcc1455020722bd16878ca3cacf77021789",
        files: &[
            ModelFile {
                name: "encoder_q8.onnx",
                remote_path: "onnx/encoder_q8.onnx",
                size: 731_254_970,
                sha256: "56950bbaf6a62fbdc56b7884ebb6326b3ab689400312d3698ff9b3af70c18749",
            },
            ModelFile {
                name: "decoder.onnx",
                remote_path: "onnx/decoder.onnx",
                size: 33_146_032,
                sha256: "ecef805fd61065fd9dc8f4f5b14a658d01d54ba81442b33c01bc829dede334f2",
            },
            ModelFile {
                name: "joiner.onnx",
                remote_path: "onnx/joiner.onnx",
                size: 5_254_044,
                sha256: "8f2cc6c300678c3fa99c3a9e34843d4ea4605dd74fe95b5eadbfaf69b420bdb5",
            },
            ModelFile {
                name: "vocab.json",
                remote_path: "vocab.json",
                size: 28_995,
                sha256: "483f92e326029639e4fba2afd5736b333d5cafaf7b060625f7111b5247426ee6",
            },
        ],
    },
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
