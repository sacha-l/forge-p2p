//! Default cache locations shared by CLI `join` / `preflight` / `models`.
//!
//! Scripts use the same layout via `scripts/lib.sh` (`LLAMA_CACHE`, `.cache/`).

use std::path::{Path, PathBuf};

/// App crate directory (`apps/local-p2p-inference`).
pub fn app_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Repo root (two levels above the app crate).
pub fn repo_root() -> PathBuf {
    app_dir()
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(app_dir)
}

/// `.cache` unless `LLAMA_CACHE` is set.
pub fn cache_dir() -> PathBuf {
    std::env::var_os("LLAMA_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root().join(".cache"))
}

/// llama.cpp binaries: `LLAMA_BIN_DIR` or `.cache/llama.cpp/build/bin`.
pub fn default_bin_dir() -> PathBuf {
    std::env::var_os("LLAMA_BIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| cache_dir().join("llama.cpp/build/bin"))
}

/// Directory for downloaded GGUF files.
pub fn models_dir() -> PathBuf {
    cache_dir().join("models")
}

/// Catalog file shipped with the app.
pub fn models_lock_path() -> PathBuf {
    app_dir().join("models.lock")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_lock_lives_next_to_cargo_toml() {
        assert!(models_lock_path().ends_with("models.lock"));
        assert!(app_dir().join("Cargo.toml").is_file());
    }
}
