//! Local fit check: can this machine hold the GGUF with headroom?
//!
//! Rule (documented in docs/split.md): model bytes + 20% + 512 MiB headroom
//! must be ≤ available RAM. If RAM cannot be probed, treat as **does not fit**
//! so `--split auto` prefers the pool rather than OOMing.

use std::fs;
use std::path::Path;

/// Extra bytes reserved for OS / KV / runtime on top of 20% of the file.
pub const HEADROOM_BYTES: u64 = 512 * 1024 * 1024;

/// True when `model` is expected to fit in available memory.
pub fn model_fits_locally(model: &Path) -> bool {
    let Ok(meta) = fs::metadata(model) else {
        return false;
    };
    match available_ram_bytes() {
        Some(avail) => fits(meta.len(), avail),
        None => false,
    }
}

/// Pure predicate used by tests.
pub fn fits(model_bytes: u64, available_bytes: u64) -> bool {
    let need = model_bytes
        .saturating_add(model_bytes / 5)
        .saturating_add(HEADROOM_BYTES);
    need <= available_bytes
}

/// Best-effort available RAM in bytes.
pub fn available_ram_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        linux_mem_available()
    }
    #[cfg(target_os = "macos")]
    {
        macos_mem_available()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "linux")]
fn linux_mem_available() -> Option<u64> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemAvailable:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb.saturating_mul(1024));
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn macos_mem_available() -> Option<u64> {
    // hw.memsize is total RAM, not free — still better than guessing.
    // Callers treat this as an upper bound; 20%+headroom still applies.
    let out = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiny_file_fits_in_8gib() {
        let model = 400 * 1024 * 1024;
        let ram = 8 * 1024 * 1024 * 1024;
        assert!(fits(model, ram));
    }

    #[test]
    fn seventeen_gib_model_does_not_fit_in_16gib() {
        let model = 17 * 1024 * 1024 * 1024;
        let ram = 16 * 1024 * 1024 * 1024;
        assert!(!fits(model, ram));
    }

    #[test]
    fn missing_model_does_not_fit() {
        assert!(!model_fits_locally(Path::new(
            "/no/such/local-p2p-inference-model.gguf"
        )));
    }
}
