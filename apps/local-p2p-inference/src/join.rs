//! `join` fills household defaults, then calls the existing helper/main runtimes.

use std::net::UdpSocket;
use std::path::PathBuf;

use anyhow::Result;

use crate::helper::HelperOpts;
use crate::main_role::MainOpts;
use crate::models::resolve_model_arg;
use crate::paths::{default_bin_dir, models_dir};
use crate::split::{should_split, wait_helpers_for};

/// Best-effort LAN IPv4 (not loopback). Falls back to 127.0.0.1.
pub fn detect_lan_ip() -> String {
    let sock = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => return "127.0.0.1".into(),
    };
    if sock.connect("1.1.1.1:80").is_err() {
        return "127.0.0.1".into();
    }
    match sock.local_addr() {
        Ok(addr) if !addr.ip().is_loopback() => addr.ip().to_string(),
        _ => "127.0.0.1".into(),
    }
}

pub fn fill_helper_defaults(opts: &mut HelperOpts, join: bool) {
    if opts.llama_bin_dir.is_none() {
        opts.llama_bin_dir = Some(default_bin_dir());
    }
    if join {
        opts.spawn_rpc_server = true;
        if opts.rpc_host == "127.0.0.1" {
            // Announce a LAN address so another machine can be told where we are.
            // Bind stays --rpc-bind (default localhost) until a tunnel is up.
            opts.rpc_host = detect_lan_ip();
        }
    }
}

pub fn fill_main_defaults(opts: &mut MainOpts) -> Result<()> {
    if opts.llama_bin_dir.is_none() {
        opts.llama_bin_dir = Some(default_bin_dir());
    }
    if opts.notes_demo {
        opts.interactive = true;
        if opts.notes_dir.is_none() {
            opts.notes_dir = Some(crate::notes::fixture_notes_dir());
        }
        if opts.model.as_os_str() == "notes-demo" || opts.model.as_os_str().is_empty() {
            opts.model = PathBuf::from("notes-demo");
        } else if let Ok(resolved) = resolve_model_arg(&opts.model) {
            opts.model = resolved;
        }
        opts.use_split = false;
        opts.wait_for_helpers = wait_helpers_for(
            false,
            opts.wait_for_helpers,
            opts.wait_for_helpers_explicit,
        );
        opts.ngl_when_local = true;
        ensure_lan_password(opts)?;
        return Ok(());
    }
    if opts.model.as_os_str() == "notes-demo" || opts.model.as_os_str().is_empty() {
        anyhow::bail!("--model is required unless --notes-demo is set");
    }
    opts.model = resolve_model_arg(&opts.model)?;
    let fits = crate::fit::model_fits_locally(&opts.model);
    let split = should_split(opts.split, fits);
    opts.use_split = split;
    opts.wait_for_helpers =
        wait_helpers_for(split, opts.wait_for_helpers, opts.wait_for_helpers_explicit);
    if !split {
        opts.ngl_when_local = true;
    }
    ensure_lan_password(opts)?;
    Ok(())
}

/// LAN UI binds must carry a password. Generate one when the user did not pass `--ui-password`.
fn ensure_lan_password(opts: &mut MainOpts) -> Result<()> {
    if crate::notes::is_loopback_bind(&opts.ui_bind) {
        return Ok(());
    }
    if opts.ui_password.as_deref().unwrap_or("").is_empty() {
        let token = crate::notes::random_token();
        println!(
            "LAN UI bind {}: generated --ui-password {token}",
            opts.ui_bind
        );
        opts.ui_password = Some(token);
    }
    Ok(())
}

pub fn default_model_path() -> PathBuf {
    models_dir().join("tiny.gguf")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_ip_is_nonempty() {
        let ip = detect_lan_ip();
        assert!(!ip.is_empty());
    }

    #[test]
    fn join_helper_spawns_rpc_and_keeps_bind_default() {
        let mut opts = crate::helper::HelperOpts {
            tcp_port: 53000,
            udp_port: 53001,
            ui_port: 8080,
            rpc_host: "127.0.0.1".into(),
            rpc_bind: "127.0.0.1".into(),
            rpc_port: 50152,
            free_ram_mb: None,
            free_vram_mb: None,
            announce_every: std::time::Duration::from_secs(3),
            boot_peer_id: None,
            boot_addr: None,
            spawn_rpc_server: false,
            llama_bin_dir: None,
        };
        fill_helper_defaults(&mut opts, true);
        assert!(opts.spawn_rpc_server);
        assert_eq!(opts.rpc_bind, "127.0.0.1");
        assert!(opts.llama_bin_dir.is_some());
    }

    #[test]
    fn auto_local_when_tiny_file_fits() {
        let dir = std::env::temp_dir().join(format!("lpi-fit-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let model = dir.join("small.gguf");
        std::fs::write(&model, vec![0u8; 1024]).unwrap();
        let fits = crate::fit::model_fits_locally(&model);
        // Probe can fail on exotic hosts; if it succeeds a 1 KiB file must fit
        // unless the machine has almost no RAM.
        if crate::fit::available_ram_bytes().is_some() {
            assert!(fits, "1 KiB model should fit when RAM is probeable");
            assert!(!should_split(crate::split::SplitMode::Auto, fits));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
