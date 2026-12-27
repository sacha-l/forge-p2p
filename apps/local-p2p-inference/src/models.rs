//! Model catalog (`models.lock`) and SHA-256 verification.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::paths::{models_dir, models_lock_path};

#[derive(Debug, Clone, Deserialize)]
pub struct Catalog {
    #[serde(default)]
    pub models: Vec<ModelEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub repo: String,
    pub file: String,
    pub revision: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub local_name: String,
    #[serde(default)]
    pub purpose: String,
}

impl ModelEntry {
    pub fn download_url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.file
        )
    }

    pub fn local_path(&self) -> PathBuf {
        models_dir().join(&self.local_name)
    }
}

pub fn load_catalog(path: &Path) -> Result<Catalog> {
    let text =
        fs::read_to_string(path).with_context(|| format!("read catalog {}", path.display()))?;
    let cat: Catalog = toml::from_str(&text).context("parse models.lock")?;
    Ok(cat)
}

pub fn load_default_catalog() -> Result<Catalog> {
    load_catalog(&models_lock_path())
}

pub fn find_model<'a>(cat: &'a Catalog, id: &str) -> Result<&'a ModelEntry> {
    cat.models
        .iter()
        .find(|m| m.id == id)
        .ok_or_else(|| anyhow!("unknown model id {id:?}; try `models list`"))
}

/// Resolve `--model` as a catalog id or an existing path.
pub fn resolve_model_arg(arg: &Path) -> Result<PathBuf> {
    if arg.exists() {
        return Ok(arg.to_path_buf());
    }
    let id = arg.to_string_lossy();
    let cat = load_default_catalog()?;
    if let Ok(entry) = find_model(&cat, &id) {
        let p = entry.local_path();
        if p.is_file() {
            verify_sha256(&p, &entry.sha256)?;
            return Ok(p);
        }
        bail!(
            "model id {id} is not downloaded yet (expected {}). Run: local-p2p-inference models fetch {id}",
            p.display()
        );
    }
    bail!(
        "model not found: {} (not a file and not a catalog id)",
        arg.display()
    )
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn verify_sha256(path: &Path, expected: &str) -> Result<()> {
    let got = sha256_file(path)?;
    if got.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        bail!(
            "SHA-256 mismatch for {}: expected {expected}, got {got}",
            path.display()
        )
    }
}

pub fn list_models() -> Result<()> {
    let cat = load_default_catalog()?;
    for m in &cat.models {
        let present = m.local_path().is_file();
        println!(
            "{}\t{}:{}\t{} bytes\t{}\t{}",
            m.id,
            m.repo,
            m.file,
            m.size_bytes,
            if present { "present" } else { "missing" },
            m.purpose
        );
    }
    Ok(())
}

pub async fn fetch_model(id: &str) -> Result<PathBuf> {
    let cat = load_default_catalog()?;
    let entry = find_model(&cat, id)?.clone();
    let dest = entry.local_path();
    if dest.is_file() {
        verify_sha256(&dest, &entry.sha256)?;
        println!("model already present and hash-ok: {}", dest.display());
        return Ok(dest);
    }
    fs::create_dir_all(models_dir())?;
    let url = entry.download_url();
    println!("downloading {url}");
    println!("       into {}", dest.display());
    let tmp = dest.with_extension("gguf.partial");
    let resp = reqwest::get(&url)
        .await
        .with_context(|| format!("GET {url}"))?
        .error_for_status()
        .with_context(|| format!("GET {url}"))?;
    {
        let mut f = File::create(&tmp)?;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.context("download stream")?;
            f.write_all(&chunk)?;
        }
    }
    verify_sha256(&tmp, &entry.sha256).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    fs::rename(&tmp, &dest)?;
    println!("hash ok: {}", entry.sha256);
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn catalog_parses_tiny() {
        let cat = load_default_catalog().expect("models.lock");
        let tiny = find_model(&cat, "tiny").expect("tiny");
        assert_eq!(tiny.local_name, "tiny.gguf");
        assert_eq!(tiny.sha256.len(), 64);
        assert!(tiny.download_url().contains("TinyLlama"));
    }

    #[test]
    fn verify_rejects_wrong_hash() {
        let dir = std::env::temp_dir().join("lpi-hash-test");
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("blob.bin");
        {
            let mut f = File::create(&p).unwrap();
            f.write_all(b"hello").unwrap();
        }
        let good = sha256_file(&p).unwrap();
        verify_sha256(&p, &good).unwrap();
        assert!(verify_sha256(&p, "00".repeat(32).as_str()).is_err());
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn unknown_catalog_id_fails() {
        let cat = load_default_catalog().expect("models.lock");
        assert!(find_model(&cat, "not-a-model").is_err());
    }

    #[test]
    fn resolve_existing_path_skips_catalog() {
        let dir = std::env::temp_dir().join("lpi-resolve-path");
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("custom.gguf");
        fs::write(&p, b"not-a-real-model").unwrap();
        let got = resolve_model_arg(&p).unwrap();
        assert_eq!(got, p);
        let _ = fs::remove_file(&p);
    }
}
