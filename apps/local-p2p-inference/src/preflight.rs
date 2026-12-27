//! Preflight checks before joining the mesh or starting a demo.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Result};

use crate::command::rpc_server_binary;
use crate::models::resolve_model_arg;
use crate::paths::default_bin_dir;

/// Minimum llama.cpp tag that fixes CVE-2026-137567.
pub const MIN_LLAMA_TAG: u32 = 12658;

#[derive(Debug, Clone)]
pub struct PreflightOpts {
    pub llama_bin_dir: Option<PathBuf>,
    pub model: Option<PathBuf>,
    pub ports: Vec<u16>,
}

#[derive(Debug, Default)]
pub struct PreflightReport {
    pub notes: Vec<String>,
}

pub fn run_preflight(opts: &PreflightOpts) -> Result<PreflightReport> {
    let mut report = PreflightReport::default();
    let bin_dir = opts.llama_bin_dir.clone().unwrap_or_else(default_bin_dir);

    let rpc = rpc_server_binary(Some(&bin_dir));
    if !rpc.is_file() {
        bail!(
            "missing {} (or rpc-server). Build with ./scripts/build-llama.sh",
            rpc.display()
        );
    }
    report.notes.push(format!("rpc binary: {}", rpc.display()));

    match detect_llama_tag(&bin_dir) {
        Some(tag) => {
            if let Some(n) = parse_b_tag(&tag) {
                if n < MIN_LLAMA_TAG {
                    bail!("llama.cpp {tag} is older than b{MIN_LLAMA_TAG} (CVE-2026-137567)");
                }
            }
            report.notes.push(format!("llama.cpp tag: {tag}"));
        }
        None => report
            .notes
            .push("llama.cpp tag: not detectable (need >= b12658)".into()),
    }

    for name in ["llama-server", "llama-cli"] {
        let p = bin_dir.join(name);
        if p.is_file() {
            report.notes.push(format!("{name}: {}", p.display()));
        } else {
            report
                .notes
                .push(format!("{name}: missing (needed for that mode)"));
        }
    }

    if let Some(model) = &opts.model {
        let path = resolve_model_arg(model)?;
        if !path.is_file() {
            bail!("model file missing: {}", path.display());
        }
        report.notes.push(format!("model: {}", path.display()));
    }

    for port in &opts.ports {
        if TcpListener::bind(("127.0.0.1", *port)).is_err() {
            bail!("port {port} is already in use on 127.0.0.1");
        }
        report.notes.push(format!("port {port}: free"));
    }

    Ok(report)
}

pub fn print_report(report: &PreflightReport) {
    println!("preflight ok");
    for n in &report.notes {
        println!("  {n}");
    }
}

/// True if `path` looks like an existing file.
pub fn file_exists(path: &Path) -> bool {
    path.is_file()
}

/// Parse `b12699` → `12699`.
pub fn parse_b_tag(tag: &str) -> Option<u32> {
    let t = tag.trim().trim_start_matches('v');
    let rest = t.strip_prefix('b')?;
    rest.parse().ok()
}

fn detect_llama_tag(bin_dir: &Path) -> Option<String> {
    let src = bin_dir.parent()?.parent()?;
    if !src.join(".git").exists() {
        return None;
    }
    let out = Command::new("git")
        .args(["-C", src.to_str()?, "describe", "--tags", "--always"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let tag = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if tag.is_empty() {
        None
    } else {
        Some(tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_rpc_binary_fails() {
        let opts = PreflightOpts {
            llama_bin_dir: Some(PathBuf::from("/no/such/llama/bin")),
            model: None,
            ports: vec![],
        };
        assert!(run_preflight(&opts).is_err());
    }

    #[test]
    fn missing_model_fails() {
        let opts = PreflightOpts {
            llama_bin_dir: Some(PathBuf::from("/no/such/llama/bin")),
            model: Some(PathBuf::from("/no/such/model.gguf")),
            ports: vec![],
        };
        // Fails on missing bin first, which is still a failed preflight.
        assert!(run_preflight(&opts).is_err());
    }

    #[test]
    fn parse_release_tags() {
        assert_eq!(parse_b_tag("b12699"), Some(12699));
        assert_eq!(parse_b_tag("b12658"), Some(12658));
        assert_eq!(parse_b_tag("master"), None);
    }

    #[test]
    fn missing_model_fails_when_bins_exist() {
        let dir = std::env::temp_dir().join(format!("lpi-preflight-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let rpc = dir.join("ggml-rpc-server");
        std::fs::write(&rpc, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&rpc).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&rpc, perms).unwrap();
        }
        let opts = PreflightOpts {
            llama_bin_dir: Some(dir.clone()),
            model: Some(PathBuf::from("/no/such/model.gguf")),
            ports: vec![],
        };
        let err = run_preflight(&opts).unwrap_err().to_string();
        assert!(
            err.contains("model") || err.contains("not found"),
            "unexpected error: {err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
