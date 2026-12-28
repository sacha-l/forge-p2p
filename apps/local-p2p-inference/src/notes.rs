//! Household notes pool: ingest text/photos, search, retrieve into a prompt.
//!
//! Keyword search only. Weights are not updated. OCR is a pluggable command
//! (`NOTES_OCR`, then `tesseract`, then a sidecar `.txt` next to the image).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

/// One ingested note.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteRecord {
    pub id: String,
    pub device: String,
    pub title: String,
    pub source: String,
    pub text: String,
    pub ingested_unix: u64,
}

/// Search hit with a simple overlap score.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NoteHit {
    pub record: NoteRecord,
    pub score: u32,
}

/// In-memory index persisted as JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NotesIndex {
    pub notes: BTreeMap<String, NoteRecord>,
}

impl NotesIndex {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        serde_json::from_str(&text).context("parse notes index")
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    pub fn upsert(&mut self, rec: NoteRecord) {
        self.notes.insert(rec.id.clone(), rec);
    }

    pub fn list(&self) -> Vec<NoteRecord> {
        self.notes.values().cloned().collect()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<NoteHit> {
        let q = tokens(query);
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<NoteHit> = self
            .notes
            .values()
            .filter_map(|rec| {
                let hay = tokens(&format!("{} {} {}", rec.title, rec.device, rec.text));
                let score = q.iter().filter(|t| hay.iter().any(|h| h == *t)).count() as u32;
                if score == 0 {
                    None
                } else {
                    Some(NoteHit {
                        record: rec.clone(),
                        score,
                    })
                }
            })
            .collect();
        hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.record.id.cmp(&b.record.id)));
        hits.truncate(limit);
        hits
    }
}

/// Retrieve snippets that fit in `max_chars` and format a context block.
pub fn retrieve_block(index: &NotesIndex, query: &str, max_chars: usize) -> (String, Vec<NoteHit>) {
    let hits = index.search(query, 5);
    let mut block = String::new();
    let mut used = Vec::new();
    for hit in hits {
        let piece = format!(
            "[{} / {}] {}\n",
            hit.record.device, hit.record.title, hit.record.text
        );
        if block.len() + piece.len() > max_chars {
            break;
        }
        block.push_str(&piece);
        used.push(hit);
    }
    (block, used)
}

/// Wrap the user question with retrieved notes. Stays extractive-friendly.
pub fn augment_prompt(query: &str, block: &str) -> String {
    if block.trim().is_empty() {
        return query.to_string();
    }
    format!(
        "Use the household notes below. If the answer is in the notes, cite the device and title.\n\nNotes:\n{block}\nQuestion: {query}"
    )
}

/// Extractive answer when no language model is loaded (notes demo).
pub fn extractive_answer(hits: &[NoteHit]) -> String {
    if hits.is_empty() {
        return "No matching notes in the pool. No language model is loaded.".into();
    }
    let quotes = hits
        .iter()
        .map(|h| {
            format!(
                "From {} / {}:\n{}",
                h.record.device, h.record.title, h.record.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    format!(
        "Quoted notes (no language model loaded):\n\n{quotes}"
    )
}

/// Default fixture tree shipped with the app (`computer-a`, `laptop-b`, `phone`).
pub fn fixture_notes_dir() -> PathBuf {
    crate::paths::app_dir().join("fixtures/notes")
}

/// Ingest a household tree: each first-level directory is a device name.
/// Files sitting directly in `dir` use `default_device`.
pub fn ingest_household(index: &mut NotesIndex, dir: &Path, default_device: &str) -> Result<usize> {
    if !dir.is_dir() {
        bail!("notes dir missing: {}", dir.display());
    }
    let mut n = 0;
    let mut saw_device_dir = false;
    for entry in fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            saw_device_dir = true;
            let device = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(default_device);
            n += ingest_dir(index, &path, device)?;
        }
    }
    if !saw_device_dir {
        n += ingest_dir(index, dir, default_device)?;
    } else {
        // Also pick up loose files at the household root.
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_file() {
                n += ingest_file(index, dir, &path, default_device)?;
            }
        }
    }
    Ok(n)
}

fn ingest_file(index: &mut NotesIndex, root: &Path, path: &Path, device: &str) -> Result<usize> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let text = match ext.as_str() {
        "txt" | "md" => fs::read_to_string(path).unwrap_or_default(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" => ocr_or_sidecar(path)?,
        _ => return Ok(0),
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return Ok(0);
    }
    let rel = path
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned();
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("note")
        .to_string();
    index.upsert(NoteRecord {
        id: format!("{device}:{rel}"),
        device: device.to_string(),
        title,
        source: rel,
        text,
        ingested_unix: now_unix(),
    });
    Ok(1)
}

/// Walk `dir` and ingest `.txt` / `.md` and images (OCR or sidecar).
pub fn ingest_dir(index: &mut NotesIndex, dir: &Path, device: &str) -> Result<usize> {
    if !dir.is_dir() {
        bail!("notes dir missing: {}", dir.display());
    }
    let mut n = 0;
    ingest_walk(index, dir, dir, device, &mut n)?;
    Ok(n)
}

fn ingest_walk(
    index: &mut NotesIndex,
    root: &Path,
    dir: &Path,
    device: &str,
    n: &mut usize,
) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            ingest_walk(index, root, &path, device, n)?;
            continue;
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let text = match ext.as_str() {
            "txt" | "md" => fs::read_to_string(&path).unwrap_or_default(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" => ocr_or_sidecar(&path)?,
            _ => continue,
        };
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("note")
            .to_string();
        let id = format!("{device}:{rel}");
        index.upsert(NoteRecord {
            id,
            device: device.to_string(),
            title,
            source: rel,
            text,
            ingested_unix: now_unix(),
        });
        *n += 1;
    }
    Ok(())
}

fn ocr_or_sidecar(path: &Path) -> Result<String> {
    if let Ok(cmd) = std::env::var("NOTES_OCR") {
        let out = Command::new(&cmd)
            .arg(path)
            .output()
            .with_context(|| format!("NOTES_OCR {cmd}"))?;
        if out.status.success() {
            return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
        }
    }
    if which("tesseract") {
        let out = Command::new("tesseract")
            .args([path.to_str().unwrap_or(""), "stdout"])
            .output();
        if let Ok(out) = out {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !text.is_empty() {
                    return Ok(text);
                }
            }
        }
    }
    let sidecar = path.with_extension("txt");
    if sidecar.is_file() {
        return Ok(fs::read_to_string(sidecar)?);
    }
    let dotted = PathBuf::from(format!("{}.txt", path.display()));
    if dotted.is_file() {
        return Ok(fs::read_to_string(dotted)?);
    }
    Ok(format!(
        "[photo {} — OCR unavailable; add a sidecar .txt or install tesseract]",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("image")
    ))
}

fn which(name: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {name} >/dev/null 2>&1")])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn tokens(s: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "and", "for", "are", "was", "were", "what", "when", "where", "who", "how", "is",
        "in", "on", "of", "to", "a", "an", "my", "our", "did", "does", "do", "be", "this", "that",
        "with", "from",
    ];
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2 && !STOP.contains(t))
        .map(|t| t.to_string())
        .collect()
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Default index path under the app cache.
pub fn default_index_path() -> PathBuf {
    crate::paths::cache_dir().join("notes-index.json")
}

/// Random hex token for LAN UI password (8 bytes from `/dev/urandom`).
pub fn random_token() -> String {
    let mut buf = [0u8; 8];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut buf);
    } else {
        let t = now_unix().to_le_bytes();
        buf[..8.min(t.len())].copy_from_slice(&t[..8.min(t.len())]);
    }
    hex::encode(buf)
}

/// True for localhost UI binds. Anything else is a LAN/phone bind.
pub fn is_loopback_bind(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "::1" | "localhost")
}

fn notes_http_client(ca_cert: Option<&Path>, tls_insecure: bool) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder();
    if let Some(path) = ca_cert {
        let pem = fs::read(path).with_context(|| format!("read CA cert {}", path.display()))?;
        let cert = reqwest::Certificate::from_pem(&pem).context("parse --ca-cert PEM")?;
        builder = builder.add_root_certificate(cert);
    }
    if tls_insecure {
        builder = builder.danger_accept_invalid_certs(true);
    }
    builder.build().context("build notes sync HTTP client")
}

fn index_path(explicit: Option<PathBuf>) -> PathBuf {
    explicit.unwrap_or_else(default_index_path)
}

/// CLI: `notes ingest|list|search|sync`.
pub async fn run_cli(cmd: crate::cli::NotesCmd) -> Result<()> {
    match cmd {
        crate::cli::NotesCmd::Ingest {
            dir,
            device,
            index,
            household,
        } => {
            let path = index_path(index);
            let mut idx = NotesIndex::load(&path)?;
            let n = if household {
                ingest_household(&mut idx, &dir, &device)?
            } else {
                ingest_dir(&mut idx, &dir, &device)?
            };
            idx.save(&path)?;
            println!("ingested {n} note(s) into {}", path.display());
            Ok(())
        }
        crate::cli::NotesCmd::List { index } => {
            let path = index_path(index);
            let idx = NotesIndex::load(&path)?;
            for rec in idx.list() {
                println!("{}  [{}] {}", rec.id, rec.device, rec.title);
            }
            println!("{} note(s)", idx.notes.len());
            Ok(())
        }
        crate::cli::NotesCmd::Search {
            query,
            index,
            limit,
        } => {
            let path = index_path(index);
            let idx = NotesIndex::load(&path)?;
            for hit in idx.search(&query, limit) {
                println!(
                    "score={}  {} / {}\n{}\n",
                    hit.score, hit.record.device, hit.record.title, hit.record.text
                );
            }
            Ok(())
        }
        crate::cli::NotesCmd::Sync {
            to,
            dir,
            device,
            index,
            token,
            household,
            ca_cert,
            tls_insecure,
        } => {
            let path = index_path(index);
            let mut idx = NotesIndex::load(&path)?;
            if let Some(dir) = dir {
                if household {
                    ingest_household(&mut idx, &dir, &device)?;
                } else {
                    ingest_dir(&mut idx, &dir, &device)?;
                }
                idx.save(&path)?;
            }
            let records: Vec<NoteRecord> = idx
                .list()
                .into_iter()
                .filter(|r| r.device == device || household)
                .collect();
            let url = format!("{}/api/notes/sync", to.trim_end_matches('/'));
            let client = notes_http_client(ca_cert.as_deref(), tls_insecure)?;
            let mut req = client.post(&url).json(&serde_json::json!({
                "device": device,
                "records": records,
            }));
            if let Some(tok) = token {
                req = req.header("X-Notes-Token", tok);
            }
            let res = req.send().await.context("POST /api/notes/sync")?;
            let status = res.status();
            let body = res.text().await.unwrap_or_default();
            if !status.is_success() {
                bail!("sync failed {status}: {body}");
            }
            println!("synced {} record(s) to {url}: {body}", records.len());
            Ok(())
        }
    }
}

/// Compare secrets without leaking a matching prefix through early exit.
///
/// Both sides are hashed first so the compare always walks 32 bytes, even when
/// the candidate and the expected token have different lengths.
pub fn secret_eq(expected: &str, candidate: &str) -> bool {
    use sha2::{Digest, Sha256};
    use subtle::ConstantTimeEq;
    let left = Sha256::digest(expected.as_bytes());
    let right = Sha256::digest(candidate.as_bytes());
    bool::from(left.ct_eq(&right))
}

/// True when `Authorization: Bearer` or `X-Notes-Token` matches.
///
/// Query-string tokens are not accepted: they land in browser history and logs.
pub fn token_ok(expected: &str, authorization: Option<&str>, header_token: Option<&str>) -> bool {
    let header_match = header_token
        .map(|h| secret_eq(expected, h))
        .unwrap_or(false);
    let auth_match = authorization
        .map(|a| {
            let a = a.trim();
            if let Some(rest) = a
                .strip_prefix("Bearer ")
                .or_else(|| a.strip_prefix("bearer "))
            {
                secret_eq(expected, rest)
            } else {
                secret_eq(expected, a)
            }
        })
        .unwrap_or(false);
    header_match | auth_match
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_index() -> NotesIndex {
        let mut idx = NotesIndex::default();
        idx.upsert(NoteRecord {
            id: "a:kitchen".into(),
            device: "computer-a".into(),
            title: "kitchen".into(),
            source: "kitchen.txt".into(),
            text: "The spare key is in the blue tin.".into(),
            ingested_unix: 1,
        });
        idx.upsert(NoteRecord {
            id: "b:garden".into(),
            device: "laptop-b".into(),
            title: "garden".into(),
            source: "garden.txt".into(),
            text: "Tomatoes were planted on 12 April.".into(),
            ingested_unix: 1,
        });
        idx
    }

    #[test]
    fn search_finds_laptop_b_garden_fact() {
        let idx = fixture_index();
        let hits = idx.search("When were the tomatoes planted?", 3);
        assert_eq!(hits[0].record.device, "laptop-b");
        assert!(hits[0].record.text.contains("12 April"));
        assert!(
            hits.iter().all(|h| h.record.device == "laptop-b"),
            "stopwords must not pull unrelated notes: {hits:?}"
        );
    }

    #[test]
    fn retrieve_block_respects_budget_and_cites_device() {
        let idx = fixture_index();
        let (block, hits) = retrieve_block(&idx, "tomatoes planted", 400);
        assert!(!hits.is_empty());
        assert!(block.contains("laptop-b"));
        assert!(block.len() <= 400);
        let prompt = augment_prompt("When were the tomatoes planted?", &block);
        assert!(prompt.contains("Question:"));
        assert!(prompt.len() < 800);
    }

    #[test]
    fn ingest_txt_dir() {
        let dir = std::env::temp_dir().join(format!("notes-ingest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("phone")).unwrap();
        fs::write(
            dir.join("phone/wifi.txt"),
            "Guest wifi password is maple-leaf.",
        )
        .unwrap();
        let mut idx = NotesIndex::default();
        let n = ingest_dir(&mut idx, &dir, "phone").unwrap();
        assert_eq!(n, 1);
        let hits = idx.search("wifi password", 2);
        assert_eq!(hits[0].record.device, "phone");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidecar_ocr_for_photo() {
        let dir = std::env::temp_dir().join(format!("notes-ocr-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("slip.png"), b"not-a-real-png").unwrap();
        fs::write(dir.join("slip.txt"), "Call the plumber on Tuesday.").unwrap();
        let mut idx = NotesIndex::default();
        ingest_dir(&mut idx, &dir, "computer-a").unwrap();
        let hits = idx.search("plumber Tuesday", 2);
        assert!(hits.iter().any(|h| h.record.text.contains("plumber")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_record_becomes_searchable() {
        let mut idx = NotesIndex::default();
        idx.upsert(NoteRecord {
            id: "laptop-b:garden.txt".into(),
            device: "laptop-b".into(),
            title: "garden".into(),
            source: "garden.txt".into(),
            text: "Tomatoes were planted on 12 April.".into(),
            ingested_unix: 2,
        });
        assert_eq!(idx.search("April tomatoes", 1)[0].record.device, "laptop-b");
    }

    #[test]
    fn token_check() {
        assert!(token_ok("secret", Some("Bearer secret"), None));
        assert!(token_ok("secret", None, Some("secret")));
        assert!(!token_ok("secret", Some("Bearer nope"), None));
        assert!(!token_ok("secret", None, None));
        assert!(secret_eq("secret", "secret"));
        assert!(!secret_eq("secret", "secreT"));
        assert!(!secret_eq("secret", "secret-longer"));
        assert!(!secret_eq("short", "much-longer-candidate"));
    }

    #[test]
    fn household_ingest_keeps_device_names() {
        let root = fixture_notes_dir();
        if !root.is_dir() {
            return;
        }
        let mut idx = NotesIndex::default();
        let n = ingest_household(&mut idx, &root, "coordinator").unwrap();
        assert!(n >= 3, "fixtures should yield at least three notes, got {n}");
        let hits = idx.search("When were the tomatoes planted?", 3);
        assert_eq!(hits[0].record.device, "laptop-b");
        assert!(hits[0].record.text.contains("12 April"));
        let wifi = idx.search("wifi password", 2);
        assert_eq!(wifi[0].record.device, "phone");
    }

    #[test]
    fn loopback_bind_defaults() {
        assert!(is_loopback_bind("127.0.0.1"));
        assert!(!is_loopback_bind("0.0.0.0"));
    }
}
