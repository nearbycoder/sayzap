//! The on-device model catalog, machine-based recommendations and a resumable, checksum-verified
//! downloader. Every URL is pinned to a repository revision and every file to its SHA-256.

use std::io::{BufWriter, Read, Write};
#[cfg(feature = "net")]
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
#[cfg(feature = "net")]
use std::sync::LazyLock;
#[cfg(feature = "net")]
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Stt,
    Llm,
    Vad,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSpec {
    pub id: &'static str,
    pub kind: Kind,
    pub name: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    pub multilingual: bool,
    /// Rough working memory while loaded.
    pub ram_mb: u32,
    pub license: &'static str,
    pub source: &'static str,
    /// 1–5, for the UI.
    pub speed: u8,
    pub accuracy: u8,
    pub blurb: &'static str,
}

const WHISPER_REV: &str = "5359861c739e955e79d9a303bcbc70fb988958b1";

pub static CATALOG: &[ModelSpec] = &[
    ModelSpec {
        id: "whisper-base",
        kind: Kind::Stt,
        name: "Whisper Base",
        file: "ggml-base-q5_1.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin",
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        size: 59_707_625,
        multilingual: true,
        ram_mb: 300,
        license: "MIT",
        source: "OpenAI Whisper, ggml conversion by ggerganov/whisper.cpp",
        speed: 5,
        accuracy: 2,
        blurb: "Tiny and instant. Good for older or low-memory machines.",
    },
    ModelSpec {
        id: "whisper-small",
        kind: Kind::Stt,
        name: "Whisper Small",
        file: "ggml-small-q5_1.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        size: 190_085_487,
        multilingual: true,
        ram_mb: 600,
        license: "MIT",
        source: "OpenAI Whisper, ggml conversion by ggerganov/whisper.cpp",
        speed: 4,
        accuracy: 3,
        blurb: "Balanced. The best choice for laptops without a strong GPU.",
    },
    ModelSpec {
        id: "whisper-turbo",
        kind: Kind::Stt,
        name: "Whisper Large v3 Turbo",
        file: "ggml-large-v3-turbo-q5_0.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        size: 574_041_195,
        multilingual: true,
        ram_mb: 1200,
        license: "MIT",
        source: "OpenAI Whisper, ggml conversion by ggerganov/whisper.cpp",
        speed: 3,
        accuracy: 5,
        blurb: "Near large-model accuracy at a fraction of the cost. Best with a GPU.",
    },
    ModelSpec {
        id: "whisper-turbo-q8",
        kind: Kind::Stt,
        name: "Whisper Large v3 Turbo (high precision)",
        file: "ggml-large-v3-turbo-q8_0.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q8_0.bin",
        sha256: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
        size: 874_188_075,
        multilingual: true,
        ram_mb: 1600,
        license: "MIT",
        source: "OpenAI Whisper, ggml conversion by ggerganov/whisper.cpp",
        speed: 3,
        accuracy: 5,
        blurb: "8-bit weights for the last bit of accuracy. Needs a GPU.",
    },
    ModelSpec {
        id: "qwen3.5-0.8b",
        kind: Kind::Llm,
        name: "Qwen3.5 0.8B",
        file: "Qwen3.5-0.8B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF/resolve/6ab461498e2023f6e3c1baea90a8f0fe38ab64d0/Qwen3.5-0.8B-Q4_K_M.gguf",
        sha256: "bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517",
        size: 532_517_120,
        multilingual: true,
        ram_mb: 1000,
        license: "Apache-2.0",
        source: "Qwen team (Alibaba Cloud), GGUF quantization by Unsloth",
        speed: 5,
        accuracy: 2,
        blurb: "Light cleanup. Fast everywhere.",
    },
    ModelSpec {
        id: "qwen3.5-2b",
        kind: Kind::Llm,
        name: "Qwen3.5 2B",
        file: "Qwen3.5-2B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf",
        sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
        size: 1_280_835_840,
        multilingual: true,
        ram_mb: 2200,
        license: "Apache-2.0",
        source: "Qwen team (Alibaba Cloud), GGUF quantization by Unsloth",
        speed: 4,
        accuracy: 4,
        blurb: "Smarter rewrites: self-corrections, emails, notes.",
    },
    ModelSpec {
        id: "qwen3.5-4b",
        kind: Kind::Llm,
        name: "Qwen3.5 4B",
        file: "Qwen3.5-4B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        size: 2_740_937_888,
        multilingual: true,
        ram_mb: 3800,
        license: "Apache-2.0",
        source: "Qwen team (Alibaba Cloud), GGUF quantization by Unsloth",
        speed: 3,
        accuracy: 5,
        blurb: "The most careful rewrites: catches every “scratch that”. Needs a GPU and 24 GB+.",
    },
    ModelSpec {
        id: "silero-vad",
        kind: Kind::Vad,
        name: "Silero VAD v6.2",
        file: "ggml-silero-v6.2.0.bin",
        url: "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v6.2.0.bin",
        sha256: "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
        size: 885_098,
        multilingual: true,
        ram_mb: 10,
        license: "MIT",
        source: "Silero VAD (snakers4), ggml conversion by ggml-org",
        speed: 5,
        accuracy: 4,
        blurb: "Finds the speech in your recording so silence never becomes text.",
    },
];

pub fn get(id: &str) -> Option<&'static ModelSpec> {
    CATALOG.iter().find(|m| m.id == id)
}

pub fn of_kind(kind: Kind) -> impl Iterator<Item = &'static ModelSpec> {
    CATALOG.iter().filter(move |m| m.kind == kind)
}

pub fn whisper_revision() -> &'static str {
    WHISPER_REV
}

/// What the machine can do, from the OS (RAM, cores) and the engine (GPU).
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub ram_mb: u64,
    pub cpu_threads: u32,
    /// e.g. "Metal", "Vulkan".
    pub gpu_backend: Option<String>,
    pub gpu_name: Option<String>,
    pub gpu_memory_mb: u64,
    /// GPU shares system memory (Apple silicon, integrated GPUs).
    pub unified_memory: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recommendation {
    pub stt: &'static str,
    pub llm: Option<&'static str>,
    pub reason: String,
}

/// Picks defaults sized to the machine. The first-run benchmark may step the speech model down.
pub fn recommend(m: &Machine) -> Recommendation {
    let gb = m.ram_mb as f64 / 1024.0;
    let gpu_mem = if m.unified_memory { m.ram_mb / 2 } else { m.gpu_memory_mb };
    let strong_gpu = m.gpu_backend.is_some() && gpu_mem >= 3500;
    let some_gpu = m.gpu_backend.is_some() && gpu_mem >= 1500;
    let stt = if strong_gpu && gb >= 7.5 {
        "whisper-turbo"
    } else if (some_gpu || m.cpu_threads >= 8) && gb >= 7.5 {
        "whisper-small"
    } else {
        "whisper-base"
    };
    let llm = if gb >= 23.5 && strong_gpu {
        Some("qwen3.5-4b")
    } else if gb >= 15.0 && (strong_gpu || m.cpu_threads >= 8) {
        Some("qwen3.5-2b")
    } else if gb >= 7.5 {
        Some("qwen3.5-0.8b")
    } else {
        None
    };
    let gpu_text = match (&m.gpu_backend, &m.gpu_name) {
        (Some(b), Some(n)) => format!("{n} ({b})"),
        (Some(b), None) => b.clone(),
        _ => "no GPU acceleration".into(),
    };
    Recommendation { stt, llm, reason: format!("{gb:.0} GB memory, {} CPU threads, {gpu_text}", m.cpu_threads) }
}

/// A model is installed when its file exists with the catalog size and passed a checksum once
/// (recorded in a `.verified` marker so multi-GB files aren't re-hashed at every launch).
pub fn is_installed(spec: &ModelSpec, dir: &Path) -> bool {
    let path = dir.join(spec.file);
    let ok_size = std::fs::metadata(&path).map(|m| m.len() == spec.size).unwrap_or(false);
    ok_size && std::fs::read_to_string(marker(dir, spec)).map(|s| s.trim() == spec.sha256).unwrap_or(false)
}

fn marker(dir: &Path, spec: &ModelSpec) -> PathBuf {
    dir.join(format!("{}.verified", spec.file))
}

pub fn path_of(spec: &ModelSpec, dir: &Path) -> PathBuf {
    dir.join(spec.file)
}

pub fn remove(spec: &ModelSpec, dir: &Path) -> std::io::Result<()> {
    for p in [dir.join(spec.file), marker(dir, spec), dir.join(format!("{}.part", spec.file))] {
        if p.exists() {
            std::fs::remove_file(p)?;
        }
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("Download cancelled.")]
    Cancelled,
    #[error("Couldn't reach the download server: {0}")]
    Network(String),
    #[error("The server answered {0}.")]
    Http(u16),
    #[error("The downloaded file didn't match its checksum, so it was deleted. Please try again.")]
    Checksum,
    #[error("Couldn't write the model file: {0}")]
    Io(#[from] std::io::Error),
    #[error("Not enough disk space: need {need_mb} MB, {free_mb} MB free.")]
    Disk { need_mb: u64, free_mb: u64 },
}

/// Copies a file that's already on disk (e.g. bundled with the app) into the models folder,
/// hashing and staging to a `.part` file in a single pass before atomically renaming into place.
pub fn install_from_file(spec: &ModelSpec, src: &Path, dir: &Path) -> Result<PathBuf, DownloadError> {
    std::fs::create_dir_all(dir)?;
    let dest = dir.join(spec.file);
    let tmp = dir.join(format!("{}.part", spec.file));
    let mut reader = std::fs::File::open(src)?;
    let mut hasher = Sha256::new();
    let mut copied = 0u64;
    let copy_res = (|| -> std::io::Result<()> {
        let mut writer = BufWriter::with_capacity(256 * 1024, std::fs::File::create(&tmp)?);
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            writer.write_all(&buf[..n])?;
            copied += n as u64;
        }
        let file = writer.into_inner().map_err(std::io::IntoInnerError::into_error)?;
        file.sync_all()
    })();
    if let Err(e) = copy_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(DownloadError::Io(e));
    }
    let digest = hex::encode(hasher.finalize());
    if copied != spec.size || digest != spec.sha256 {
        let _ = std::fs::remove_file(&tmp);
        return Err(DownloadError::Checksum);
    }
    std::fs::rename(&tmp, &dest)?;
    crate::write_atomic(&marker(dir, spec), spec.sha256.as_bytes())?;
    Ok(dest)
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

#[cfg(feature = "net")]
fn download_agent() -> &'static ureq::Agent {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::Agent::config_builder()
            .user_agent(concat!("Sayzap/", env!("CARGO_PKG_VERSION"), " (model downloader)"))
            .timeout_connect(Some(std::time::Duration::from_secs(20)))
            .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
            .timeout_per_read(Some(std::time::Duration::from_secs(15)))
            .build()
            .into()
    });
    &AGENT
}

#[cfg(feature = "net")]
fn content_range_matches(header: Option<&str>, expected_start: u64, expected_total: u64) -> bool {
    let Some(raw) = header else {
        return false;
    };
    let Some(rest) = raw.trim().strip_prefix("bytes ") else {
        return false;
    };
    let Some((range, total_str)) = rest.split_once('/') else {
        return false;
    };
    let Some((start_str, _end_str)) = range.split_once('-') else {
        return false;
    };
    let Ok(start) = start_str.parse::<u64>() else {
        return false;
    };
    if start != expected_start {
        return false;
    }
    if total_str != "*" {
        let Ok(total) = total_str.parse::<u64>() else {
            return false;
        };
        if total != expected_total {
            return false;
        }
    }
    true
}

#[cfg(feature = "net")]
/// Downloads `spec` into `dir`, resuming a previous partial download, verifying the SHA-256.
/// `progress(done, total)` is called as bytes arrive. Blocking: run it on a worker thread.
pub fn download(spec: &ModelSpec, dir: &Path, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, DownloadError> {
    std::fs::create_dir_all(dir)?;
    let dest = dir.join(spec.file);
    let part = dir.join(format!("{}.part", spec.file));
    let mut hasher = Sha256::new();
    let mut have = 0u64;
    let part_len = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    // Check free disk space BEFORE synchronously hashing a multi-GB `.part` file.
    if let Some(free) = free_space_mb(dir) {
        let valid_existing = if part_len <= spec.size { part_len } else { 0 };
        let remaining = spec.size.saturating_sub(valid_existing);
        let need = remaining / (1024 * 1024) + 64;
        if free < need {
            return Err(DownloadError::Disk { need_mb: need, free_mb: free });
        }
    }
    if part_len > 0 {
        if part_len <= spec.size {
            // Re-hash what we already have so the final checksum covers the whole file.
            let mut f = std::fs::File::open(&part)?;
            let mut buf = vec![0u8; 1 << 20];
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(DownloadError::Cancelled);
                }
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                have += n as u64;
            }
        } else {
            std::fs::remove_file(&part)?;
        }
    }
    progress(have, spec.size);

    if have < spec.size {
        let agent = download_agent();
        let mut retried_416 = false;
        let resp = loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(DownloadError::Cancelled);
            }
            let mut req = agent.get(spec.url);
            if have > 0 {
                req = req.header("Range", &format!("bytes={have}-"));
            }
            match req.call() {
                Ok(r) => break r,
                Err(ureq::Error::StatusCode(416)) if have > 0 && !retried_416 => {
                    // Stale/out-of-range `.part`: clear it once and retry cleanly from byte 0.
                    let _ = std::fs::remove_file(&part);
                    hasher = Sha256::new();
                    have = 0;
                    retried_416 = true;
                    progress(0, spec.size);
                }
                Err(ureq::Error::StatusCode(code)) => return Err(DownloadError::Http(code)),
                Err(other) => return Err(DownloadError::Network(other.to_string())),
            }
        };
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let status = resp.status().as_u16();
        let content_range = resp.headers().get("content-range").and_then(|v| v.to_str().ok()).map(str::to_owned);
        if status == 206 && !content_range_matches(content_range.as_deref(), have, spec.size) {
            let _ = std::fs::remove_file(&part);
            return Err(DownloadError::Network(format!(
                "unexpected Content-Range ({}) while resuming at byte {have}",
                content_range.as_deref().unwrap_or("missing")
            )));
        }
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&part)?;
        if status == 200 && have > 0 {
            // The server ignored the range: start over.
            file.set_len(0)?;
            file.seek(SeekFrom::Start(0))?;
            hasher = Sha256::new();
            have = 0;
        } else if status != 200 && status != 206 {
            return Err(DownloadError::Http(status));
        }
        let mut writer = BufWriter::with_capacity(256 * 1024, file);
        let mut body = resp.into_body().into_reader();
        let mut buf = vec![0u8; 1 << 16];
        let mut since_report = 0usize;
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = writer.flush();
                return Err(DownloadError::Cancelled);
            }
            let n = body.read(&mut buf).map_err(|e| {
                let _ = writer.flush();
                DownloadError::Network(e.to_string())
            })?;
            if n == 0 {
                break;
            }
            have = have.saturating_add(n as u64);
            if have > spec.size {
                drop(writer);
                let _ = std::fs::remove_file(&part);
                return Err(DownloadError::Checksum);
            }
            writer.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            since_report += n;
            if since_report >= 1 << 20 {
                since_report = 0;
                progress(have, spec.size);
            }
        }
        let file = writer.into_inner().map_err(std::io::IntoInnerError::into_error)?;
        file.sync_all()?;
        if have < spec.size {
            // Preserve the valid `.part` prefix so the user can resume instead of losing GBs of progress.
            return Err(DownloadError::Network(format!("connection ended early at {have} of {} bytes", spec.size)));
        }
    }
    progress(have, spec.size);
    let digest = hex::encode(hasher.finalize());
    if have != spec.size || digest != spec.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(DownloadError::Checksum);
    }
    std::fs::rename(&part, &dest)?;
    crate::write_atomic(&marker(dir, spec), spec.sha256.as_bytes())?;
    Ok(dest)
}

/// Free space on the volume holding `dir`, in MB (best effort; `None` when unknown).
pub fn free_space_mb(dir: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        // `-Pk` forces single-line POSIX 1024-byte blocks so long device names never wrap lines.
        let out = std::process::Command::new("df").args(["-Pk"]).arg(dir).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text.lines().nth(1)?;
        // Parse from the right (`... <blocks> <used> <avail> <cap%> <mount>`) so filesystem names
        // with spaces cannot shift the Available column.
        let mut cols = line.split_whitespace();
        let _fs = cols.next()?;
        let nums: Vec<&str> = cols.collect();
        let avail_kb: u64 = nums.iter().position(|c| c.ends_with('%')).and_then(|pct| pct.checked_sub(1)).and_then(|i| nums.get(i))?.parse().ok()?;
        Some(avail_kb / 1024)
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(ram_gb: u64, threads: u32, gpu: Option<&str>, gpu_mb: u64, unified: bool) -> Machine {
        Machine {
            ram_mb: ram_gb * 1024,
            cpu_threads: threads,
            gpu_backend: gpu.map(String::from),
            gpu_name: None,
            gpu_memory_mb: gpu_mb,
            unified_memory: unified,
        }
    }

    #[test]
    fn recommendations_scale_with_the_machine() {
        let mac = recommend(&machine(16, 10, Some("Metal"), 0, true));
        assert_eq!((mac.stt, mac.llm), ("whisper-turbo", Some("qwen3.5-2b")));
        let mac8 = recommend(&machine(8, 8, Some("Metal"), 0, true));
        assert_eq!((mac8.stt, mac8.llm), ("whisper-turbo", Some("qwen3.5-0.8b")));
        let gamer = recommend(&machine(32, 16, Some("Vulkan"), 8192, false));
        assert_eq!((gamer.stt, gamer.llm), ("whisper-turbo", Some("qwen3.5-4b")));
        let laptop = recommend(&machine(16, 8, Some("Vulkan"), 6144, false));
        assert_eq!((laptop.stt, laptop.llm), ("whisper-turbo", Some("qwen3.5-2b")));
        let office = recommend(&machine(8, 8, None, 0, false));
        assert_eq!((office.stt, office.llm), ("whisper-small", Some("qwen3.5-0.8b")));
        let old = recommend(&machine(4, 4, None, 0, false));
        assert_eq!((old.stt, old.llm), ("whisper-base", None));
        let igpu = recommend(&machine(16, 8, Some("Vulkan"), 1024, false));
        assert_eq!(igpu.stt, "whisper-small");
    }

    #[test]
    fn catalog_is_well_formed() {
        let mut ids = std::collections::HashSet::new();
        for m in CATALOG {
            assert!(ids.insert(m.id), "duplicate id {}", m.id);
            assert_eq!(m.sha256.len(), 64);
            assert!(m.url.starts_with("https://huggingface.co/"));
            assert!(m.url.ends_with(m.file));
            assert!(m.url.contains("/resolve/") && !m.url.contains("/resolve/main/"), "{} must pin a revision", m.id);
        }
        assert!(get("whisper-turbo").is_some());
    }

    #[test]
    fn install_from_file_checks_the_hash() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src.bin");
        std::fs::write(&src, b"not the model").unwrap();
        let spec = get("silero-vad").unwrap();
        assert!(matches!(install_from_file(spec, &src, &dir.path().join("models")), Err(DownloadError::Checksum)));
        assert!(!is_installed(spec, &dir.path().join("models")));
    }

    #[test]
    #[cfg(feature = "net")]
    #[ignore = "network: downloads the 885 KB VAD model from Hugging Face"]
    fn downloads_and_resumes_the_vad_model() {
        let dir = tempfile::tempdir().unwrap();
        let spec = get("silero-vad").unwrap();
        let cancel = AtomicBool::new(false);
        // Simulate an interrupted download: fetch, then truncate into a .part and resume.
        let path = download(spec, dir.path(), &cancel, |_, _| {}).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(dir.path().join(format!("{}.verified", spec.file))).unwrap();
        std::fs::write(dir.path().join(format!("{}.part", spec.file)), &bytes[..300_000]).unwrap();
        let mut last = 0;
        let path = download(spec, dir.path(), &cancel, |done, _| last = done).unwrap();
        assert_eq!(last, spec.size);
        assert!(is_installed(spec, dir.path()));
        assert_eq!(sha256_file(&path).unwrap(), spec.sha256);
    }
}
