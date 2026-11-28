//! This machine's TLS identity: a self-signed certificate generated on first
//! run. Machines pair by exchanging certificate fingerprints, like SSH host
//! keys, so no certificate authority is involved.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};

const CERT_FILE: &str = "identity-cert.der";
const KEY_FILE: &str = "identity-key.der";

pub struct Identity {
    pub cert: CertificateDer<'static>,
    pub key: PrivateKeyDer<'static>,
    /// SHA-256 of the certificate, as `AB:CD:...`.
    pub fingerprint: String,
}

/// Where DeskBridge keeps its config and identity.
/// `DESKBRIDGE_DIR` overrides it, which is handy for running two instances.
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = env::var("DESKBRIDGE_DIR") {
        return PathBuf::from(dir);
    }
    if let Ok(appdata) = env::var("APPDATA") {
        return Path::new(&appdata).join("DeskBridge");
    }
    if let Ok(home) = env::var("HOME") {
        return Path::new(&home).join(".config").join("deskbridge");
    }
    PathBuf::from(".")
}

pub fn load_or_create(dir: &Path) -> anyhow::Result<Identity> {
    let cert_path = dir.join(CERT_FILE);
    let key_path = dir.join(KEY_FILE);

    let (cert, key) = if cert_path.exists() && key_path.exists() {
        (
            fs::read(&cert_path).with_context(|| format!("reading {}", cert_path.display()))?,
            fs::read(&key_path).with_context(|| format!("reading {}", key_path.display()))?,
        )
    } else {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let generated = rcgen::generate_simple_self_signed(vec!["deskbridge".to_string()])
            .context("generating the TLS identity")?;
        let cert = generated.cert.der().to_vec();
        let key = generated.signing_key.serialize_der();
        fs::write(&cert_path, &cert)?;
        fs::write(&key_path, &key)?;
        (cert, key)
    };

    Ok(Identity {
        fingerprint: fingerprint(&cert),
        cert: CertificateDer::from(cert),
        key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
    })
}

pub fn fingerprint(der: &[u8]) -> String {
    Sha256::digest(der)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Accepts a fingerprint pasted with or without colons or spaces, in any case.
pub fn normalize(fp: &str) -> String {
    let hex: String = fp
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    hex.as_bytes()
        .chunks(2)
        .map(|pair| String::from_utf8_lossy(pair).into_owned())
        .collect::<Vec<_>>()
        .join(":")
}

/// A six-digit code both machines show for the same pair, to confirm they
/// are talking to each other before adding (like Bluetooth pairing). It
/// comes from both fingerprints, so a stranger in the middle gets a
/// different code.
pub fn pairing_code(a: &str, b: &str) -> String {
    use sha2::{Digest, Sha256};
    let (a, b) = (normalize(a), normalize(b));
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let digest = Sha256::digest(format!("deskbridge-pair:{lo}|{hi}").as_bytes());
    let n = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_code_is_the_same_on_both_sides() {
        let (a, b) = ("AA:BB:CC", "11:22:33");
        let code = pairing_code(a, b);
        assert_eq!(code, pairing_code(b, a));
        // Formatting of the fingerprints does not matter.
        assert_eq!(code, pairing_code("aabbcc", "112233"));
        assert_eq!(code.len(), 7);
        assert_ne!(code, pairing_code(a, "11:22:34"));
    }

    #[test]
    fn fingerprint_format() {
        let fp = fingerprint(b"hello");
        assert_eq!(fp.len(), 32 * 3 - 1);
        assert!(fp.starts_with("2C:F2:4D:BA"));
    }

    #[test]
    fn normalize_accepts_pasted_variants() {
        let fp = fingerprint(b"hello");
        assert_eq!(normalize(&fp.to_lowercase()), fp);
        assert_eq!(normalize(&fp.replace(':', " ")), fp);
        assert_eq!(normalize(&fp.replace(':', "")), fp);
    }

    #[test]
    fn identity_is_created_once_and_reloaded() {
        let dir = std::env::temp_dir().join(format!("deskbridge-id-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let a = load_or_create(&dir).unwrap();
        let b = load_or_create(&dir).unwrap();
        assert_eq!(a.fingerprint, b.fingerprint);
        let _ = fs::remove_dir_all(&dir);
    }
}
