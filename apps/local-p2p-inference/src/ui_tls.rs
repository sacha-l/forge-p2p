//! TLS material for a LAN-bound forge-ui.
//!
//! Loopback stays plain HTTP. Any other `--ui-bind` serves HTTPS so the UI
//! password and notes do not travel in cleartext. This uses rustls via
//! forge-ui; it is not a homemade protocol.

use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, SanType};

use crate::paths::cache_dir;

/// Cert + key paths passed to forge-ui.
#[derive(Debug, Clone)]
pub struct UiTlsFiles {
    pub cert: PathBuf,
    pub key: PathBuf,
}

/// Default directory for a generated self-signed UI certificate.
pub fn default_tls_dir() -> PathBuf {
    cache_dir().join("ui-tls")
}

/// Resolve TLS files for this bind.
///
/// - Loopback and no cert flags: `None` (HTTP).
/// - Non-loopback: HTTPS is required. Generate a self-signed cert when the
///   user did not pass `--ui-tls-cert` / `--ui-tls-key`.
pub fn ensure_ui_tls(
    bind: &str,
    cert: Option<PathBuf>,
    key: Option<PathBuf>,
) -> Result<Option<UiTlsFiles>> {
    let loopback = crate::notes::is_loopback_bind(bind);
    match (cert, key) {
        (Some(cert), Some(key)) => {
            if !cert.is_file() {
                bail!("UI TLS cert missing: {}", cert.display());
            }
            if !key.is_file() {
                bail!("UI TLS key missing: {}", key.display());
            }
            Ok(Some(UiTlsFiles { cert, key }))
        }
        (None, None) if loopback => Ok(None),
        (None, None) => Ok(Some(load_or_generate_self_signed(bind)?)),
        _ => bail!("pass both --ui-tls-cert and --ui-tls-key, or neither"),
    }
}

fn load_or_generate_self_signed(bind: &str) -> Result<UiTlsFiles> {
    let dir = default_tls_dir();
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let cert = dir.join("cert.pem");
    let key = dir.join("key.pem");
    let sans_path = dir.join("sans.txt");
    let sans = desired_sans(bind);
    let sans_txt = sans.join(",");
    let reuse = cert.is_file()
        && key.is_file()
        && fs::read_to_string(&sans_path).ok().as_deref() == Some(sans_txt.as_str());
    if !reuse {
        generate_self_signed(&cert, &key, &sans)?;
        fs::write(&sans_path, &sans_txt).with_context(|| format!("write {}", sans_path.display()))?;
        restrict_key_perms(&key)?;
    }
    Ok(UiTlsFiles { cert, key })
}

fn desired_sans(bind: &str) -> Vec<String> {
    let mut sans = vec![
        "localhost".into(),
        "127.0.0.1".into(),
        bind.to_string(),
        crate::join::detect_lan_ip(),
    ];
    sans.sort();
    sans.dedup();
    sans.retain(|s| !s.is_empty());
    sans
}

fn generate_self_signed(cert: &Path, key: &Path, sans: &[String]) -> Result<()> {
    let mut params = CertificateParams::new(Vec::<String>::new())
        .context("init UI TLS certificate params")?;
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, "local-p2p-inference UI");
    params.distinguished_name = dn;
    for name in sans {
        if let Ok(ip) = name.parse::<IpAddr>() {
            params.subject_alt_names.push(SanType::IpAddress(ip));
        } else if name.parse::<Ipv4Addr>().is_err() {
            params
                .subject_alt_names
                .push(SanType::DnsName(name.clone().try_into().context("DNS SAN")?));
        }
    }
    let key_pair = KeyPair::generate().context("generate UI TLS key")?;
    let issued = params
        .self_signed(&key_pair)
        .context("self-sign UI TLS certificate")?;
    fs::write(cert, issued.pem()).with_context(|| format!("write {}", cert.display()))?;
    fs::write(key, key_pair.serialize_pem()).with_context(|| format!("write {}", key.display()))?;
    Ok(())
}

fn restrict_key_perms(key: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(key, fs::Permissions::from_mode(0o600))
            .with_context(|| format!("chmod 600 {}", key.display()))?;
    }
    let _ = key;
    Ok(())
}

/// SHA-256 fingerprint of the PEM certificate file, hex with colons omitted.
pub fn cert_fingerprint_sha256(cert: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let pem = fs::read(cert).with_context(|| format!("read {}", cert.display()))?;
    Ok(hex::encode(Sha256::digest(&pem)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_without_certs_is_http() {
        let tls = ensure_ui_tls("127.0.0.1", None, None).unwrap();
        assert!(tls.is_none());
    }

    #[test]
    fn lan_bind_generates_https_material() {
        let tls = ensure_ui_tls("0.0.0.0", None, None).unwrap().expect("tls");
        assert!(tls.cert.is_file());
        assert!(tls.key.is_file());
        let pem = fs::read_to_string(&tls.cert).unwrap();
        assert!(pem.contains("BEGIN CERTIFICATE"));
    }

    #[test]
    fn half_configured_tls_flags_fail() {
        let err = ensure_ui_tls("127.0.0.1", Some(PathBuf::from("cert.pem")), None).unwrap_err();
        assert!(err.to_string().contains("both"));
    }
}
