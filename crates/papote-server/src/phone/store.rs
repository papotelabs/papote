//! What the phone listener keeps in the data folder ([`crate::phone`]): its access key
//! (`phone-access-key`, 64 hex, made once), its self-signed certificate and key
//! (`phone-cert.pem`, `phone-key.pem`, made again when the machine's addresses change) and its
//! port (`phone.json`). The key files are created private to the user on Unix (mode 0600); on
//! Windows they take the data folder's own access rules (the user's profile). Blocking.

use crate::atomic_file;
use crate::auth::Token;
use crate::network::TlsFiles;
use crate::phone::cert;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

/// The access key's length in bytes (64 hex characters).
const KEY_BYTES: usize = 32;

/// The files of one data folder.
pub(crate) struct PhoneFiles {
    dir: PathBuf,
}

/// `phone.json`.
#[derive(Serialize, Deserialize)]
struct Saved {
    port: u16,
}

/// A certificate and key in use, with the certificate's fingerprint.
pub(crate) struct Tls {
    pub files: TlsFiles,
    pub fingerprint: String,
}

impl PhoneFiles {
    /// The files kept in `dir`, which must exist.
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
        }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// The access key: read from its file, or made (and saved private) when there is none or
    /// it is no longer a usable key.
    pub fn access_key(&self) -> Result<Token, String> {
        let path = self.file("phone-access-key");
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(token) = Token::parse(&text)
            && !token.is_plainly_not_random()
        {
            return Ok(token);
        }
        loop {
            let mut bytes = [0u8; KEY_BYTES];
            getrandom::fill(&mut bytes).map_err(|_| "the system has no randomness".to_owned())?;
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            let Ok(token) = Token::parse(&hex) else {
                continue;
            };
            if token.is_plainly_not_random() {
                continue;
            }
            write_private(&path, token.expose().as_bytes())
                .map_err(|e| format!("the phone access key cannot be saved ({e})"))?;
            return Ok(token);
        }
    }

    /// The port kept, if any.
    pub fn port(&self) -> Option<u16> {
        let text = std::fs::read_to_string(self.file("phone.json")).ok()?;
        serde_json::from_str::<Saved>(&text)
            .ok()
            .map(|s| s.port)
            .filter(|p| *p != 0)
    }

    /// Keeps `port`.
    pub fn save_port(&self, port: u16) -> Result<(), String> {
        let text = serde_json::to_string(&Saved { port }).map_err(|e| e.to_string())?;
        atomic_file::write(&self.file("phone.json"), text.as_bytes())
            .map_err(|e| format!("phone.json cannot be written ({e})"))
    }

    /// The certificate and key for `ips`: those kept when they fit together and the certificate
    /// names exactly `ips`; else new ones, saved.
    pub fn tls(&self, ips: &[Ipv4Addr]) -> Result<Tls, String> {
        let files = TlsFiles {
            cert: self.file("phone-cert.pem"),
            key: self.file("phone-key.pem"),
        };
        if let Some(kept) = self.kept(&files, ips) {
            return Ok(kept);
        }
        let made = cert::generate(ips)?;
        // The key first: a stop between the two leaves a pair that does not fit, which the next
        // look finds and replaces.
        write_private(&files.key, made.key_pem.as_bytes())
            .map_err(|e| format!("the phone certificate's key cannot be saved ({e})"))?;
        atomic_file::write(&files.cert, made.cert_pem.as_bytes())
            .map_err(|e| format!("the phone certificate cannot be saved ({e})"))?;
        self.kept(&files, ips)
            .ok_or_else(|| "the phone certificate just made is not usable".to_owned())
    }

    /// The pair on disk, when it fits together (as TLS reads it) and names `ips`.
    fn kept(&self, files: &TlsFiles, ips: &[Ipv4Addr]) -> Option<Tls> {
        crate::tls::acceptor(files).ok()?;
        let der = CertificateDer::from_pem_file(&files.cert).ok()?;
        let mut have = cert::san_ips(der.as_ref());
        let mut want = ips.to_vec();
        have.sort();
        want.sort();
        (have == want).then(|| Tls {
            files: files.clone(),
            fingerprint: cert::fingerprint(der.as_ref()),
        })
    }
}

/// Writes `bytes` as the whole of `path`, private to the user on Unix: created beside it with
/// mode 0600, then renamed over it.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}.tmp", ulid::Ulid::new()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options
        .open(&tmp)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
