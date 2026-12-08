//! The Motore's models (#14, #27): the catalog, and what is on disk.
//!
//! The catalog is fixed in the code: every entry pins a Hugging Face
//! revision, so its URL, size and SHA-256 never change under us. The files sit
//! in the models folder (`app_local_data_dir/models`), under their catalog
//! file names:
//!
//! - `<file>.part`: a download in progress, resumed with HTTP Range;
//! - `<file>`: the model;
//! - `<file>.sha256`: written once the model's SHA-256 matched the catalog.
//!   At startup only the size is compared, and the marker says the hash was
//!   already checked. A file put there by hand has no marker: it is accepted
//!   once [`verify`] has hashed it.
//!
//! What is downloaded is never in the settings: it is read from the folder.

pub mod download;

use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// One model of the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Model {
    /// The id in `settings.toml` (`model.active`).
    pub id: &'static str,
    /// A short name for the UI and the tray, e.g. "turbo Q8_0".
    pub name: &'static str,
    /// The Hugging Face repository.
    pub repo: &'static str,
    /// The commit the URL is pinned to: the hash holds for this one only.
    pub revision: &'static str,
    pub file: &'static str,
    /// In bytes.
    pub size: u64,
    /// Lower-case hex.
    pub sha256: &'static str,
    pub license: &'static str,
}

impl Model {
    /// The download URL, pinned to [`Model::revision`].
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.file
        )
    }
}

/// The models Parsel offers (#14), the default first.
pub const CATALOG: &[Model] = &[
    Model {
        id: "whisper-large-v3-turbo-q8_0",
        name: "turbo Q8_0",
        repo: "handy-computer/whisper-large-v3-turbo-gguf",
        revision: "18ada752005f5fddef499256f9a458d0b37a203a",
        file: "whisper-large-v3-turbo-Q8_0.gguf",
        size: 886_381_728,
        sha256: "257aa7ec9121c22c167d5e2c49e3e76b4ba0e6e27ebc13074eba0a80f8190220",
        license: "MIT",
    },
    Model {
        id: "whisper-large-v3-turbo-q5_k_m",
        name: "turbo Q5_K_M",
        repo: "handy-computer/whisper-large-v3-turbo-gguf",
        revision: "18ada752005f5fddef499256f9a458d0b37a203a",
        file: "whisper-large-v3-turbo-Q5_K_M.gguf",
        size: 619_628_096,
        sha256: "06fc9923c09fb3ae878ea12c34d1be3ed18fad039ab14b4b045c7b6c40af56b2",
        license: "MIT",
    },
    Model {
        id: "whisper-small-q5_k_m",
        name: "small Q5_K_M",
        repo: "handy-computer/whisper-small-gguf",
        revision: "4afdc7942ecf1997f359deae48a63506b062eac4",
        file: "whisper-small-Q5_K_M.gguf",
        size: 193_749_056,
        sha256: "326cd00c3e7217c751667c7c1600eaf7e0de174e186ca2c16b4bf590251c3c3b",
        license: "Apache-2.0",
    },
    Model {
        id: "whisper-base-q5_k_m",
        name: "base Q5_K_M",
        repo: "handy-computer/whisper-base-gguf",
        revision: "42fcd2077de47c36d779309e0e91b76ec620f56d",
        file: "whisper-base-Q5_K_M.gguf",
        size: 63_786_048,
        sha256: "8e0feb7bc35780353cf31821018e601bb7b7cff6c9a0e17ada5a5db23f4db867",
        license: "Apache-2.0",
    },
];

/// The language identifier of the "Automatica" safety net (#43): VoxLingua107
/// ECAPA-TDNN, run on the CPU only when Whisper detects a language the user
/// does not speak. Not a Motore choice, so not in [`CATALOG`]: it is
/// downloaded in the background next to the active model.
pub const LANGID: Model = Model {
    id: "lang-id-voxlingua107-ecapa-q8_0",
    name: "VoxLingua107 Q8_0",
    repo: "handy-computer/lang-id-voxlingua107-ecapa-gguf",
    revision: "e59f0f3847e77723b7d58447ef9456fa0c7e9436",
    file: "lang-id-voxlingua107-ecapa-Q8_0.gguf",
    size: 26_693_632,
    sha256: "063e6cb0af3d53085fc7d68356dfde5ecee2ffa7bc79855f7e4ff930081bfe3a",
    license: "Apache-2.0",
};

/// The default model (#14).
pub const DEFAULT: &str = "whisper-large-v3-turbo-q8_0";
/// The model preselected when the Motore finds no GPU: turbo is too slow on
/// a CPU.
pub const CPU_DEFAULT: &str = "whisper-small-q5_k_m";

/// The catalog entry with this id.
pub fn find(id: &str) -> Option<&'static Model> {
    CATALOG.iter().find(|m| m.id == id)
}

/// Where `model` lives in the models folder `dir`.
pub fn path(dir: &Path, model: &Model) -> PathBuf {
    dir.join(model.file)
}

/// The download in progress.
pub fn part_path(dir: &Path, model: &Model) -> PathBuf {
    dir.join(format!("{}.part", model.file))
}

/// Says the model's hash was checked.
pub fn marker_path(dir: &Path, model: &Model) -> PathBuf {
    dir.join(format!("{}.sha256", model.file))
}

/// What the models folder holds of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnDisk {
    /// Nothing.
    Missing,
    /// A download stopped after this many bytes: it can be resumed.
    Partial(u64),
    /// The file, the right size, with no proof its hash was checked (put
    /// there by hand): [`verify`] it before use.
    Unverified,
    /// The file, the right size, its hash checked.
    Ready,
    /// A file of the wrong size, or whose hash did not match: unusable.
    Corrupt,
}

/// Looks at the models folder. Only compares sizes: never hashes.
pub fn scan(dir: &Path, model: &Model) -> OnDisk {
    match std::fs::metadata(path(dir, model)) {
        Ok(meta) if meta.len() != model.size => OnDisk::Corrupt,
        Ok(_) => {
            let marker = std::fs::read_to_string(marker_path(dir, model)).unwrap_or_default();
            if marker.trim() == model.sha256 {
                OnDisk::Ready
            } else {
                OnDisk::Unverified
            }
        }
        Err(_) => match std::fs::metadata(part_path(dir, model)) {
            Ok(meta) => OnDisk::Partial(meta.len()),
            Err(_) => OnDisk::Missing,
        },
    }
}

/// Hashes the model file. If it matches the catalog, writes the marker and
/// returns `true`.
pub fn verify(dir: &Path, model: &Model) -> std::io::Result<bool> {
    let mut hasher = Sha256::new();
    hash_file(&path(dir, model), &mut hasher)?;
    let ok = hex(&hasher.finalize()) == model.sha256;
    if ok {
        mark_verified(dir, model)?;
    }
    Ok(ok)
}

/// Writes the marker that says the model's hash was checked.
pub(crate) fn mark_verified(dir: &Path, model: &Model) -> std::io::Result<()> {
    std::fs::write(marker_path(dir, model), model.sha256)
}

/// Removes the model, its marker and any partial download.
pub fn delete(dir: &Path, model: &Model) -> std::io::Result<()> {
    for p in [
        path(dir, model),
        marker_path(dir, model),
        part_path(dir, model),
    ] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Feeds the whole file at `path` to `hasher`.
pub(crate) fn hash_file(path: &Path, hasher: &mut Sha256) -> std::io::Result<()> {
    let mut file = std::fs::File::open(path)?;
    let mut buf = vec![0; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        hasher.update(&buf[..n]);
    }
}

/// Lower-case hex of a digest.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
