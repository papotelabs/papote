//! TLS for the listener (`--tls-cert`, `--tls-key`): rustls with the aws-lc-rs provider,
//! HTTP/1.1 only, no client certificates.

use crate::network::TlsFiles;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, SystemTime};
use tokio_rustls::TlsAcceptor;

/// How often the certificate and key files are looked at for a renewal.
pub const RELOAD_EVERY: Duration = Duration::from_secs(5 * 60);

/// What a file was when it was read: its modified time and its length.
type FileStamp = Option<(SystemTime, u64)>;

fn stamp_of(path: &Path) -> FileStamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// What a look at the files found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reload {
    /// Neither file changed since the last look.
    Unchanged,
    /// The new certificate and key are in use for new connections.
    Swapped,
    /// A file changed but the pair is not usable (the text says why, never anything of the key):
    /// the old one is kept.
    Kept(String),
}

/// The acceptor new connections use, replaced when the certificate is renewed. A connection
/// running keeps what it began with.
pub struct TlsHandle {
    files: TlsFiles,
    current: RwLock<TlsAcceptor>,
    seen: Mutex<(FileStamp, FileStamp)>,
}

impl TlsHandle {
    /// Reads the files now (a wrong one fails the start). On Unix a key file readable by group or
    /// others is said once, not refused: a Docker secret's mode is the host's.
    pub fn open(files: &TlsFiles) -> Result<Self, String> {
        let stamps = (stamp_of(&files.cert), stamp_of(&files.key));
        let current = acceptor(files)?;
        #[cfg(unix)]
        {
            if let Some(warning) = key_mode_warning(&files.key) {
                eprintln!("{warning}");
            }
        }
        Ok(Self {
            files: files.clone(),
            current: RwLock::new(current),
            seen: Mutex::new(stamps),
        })
    }

    /// The acceptor for a new connection.
    pub fn current(&self) -> TlsAcceptor {
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// When the certificate's or the key's modified time or length changed since the last look,
    /// loads both: valid and fitting together, they replace the acceptor; else the old one stays.
    /// A change that failed is not tried again until a file changes once more, so it is said
    /// once.
    pub fn reload_if_changed(&self) -> Reload {
        let now = (stamp_of(&self.files.cert), stamp_of(&self.files.key));
        {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            if *seen == now {
                return Reload::Unchanged;
            }
            *seen = now;
        }
        match acceptor(&self.files) {
            Ok(next) => {
                *self.current.write().unwrap_or_else(PoisonError::into_inner) = next;
                Reload::Swapped
            }
            Err(why) => Reload::Kept(why),
        }
    }

    /// Looks every `every` until the task is aborted, and says what it did.
    pub async fn watch(self: Arc<Self>, every: Duration) {
        let mut tick = tokio::time::interval(every);
        // The first tick is now: the files were just read.
        tick.tick().await;
        loop {
            tick.tick().await;
            let handle = self.clone();
            match tokio::task::spawn_blocking(move || handle.reload_if_changed()).await {
                Ok(Reload::Swapped) => {
                    eprintln!("papote-server: the TLS certificate was renewed and is in use");
                }
                Ok(Reload::Kept(why)) => eprintln!(
                    "papote-server: the TLS files changed but are not usable, the old \
                     certificate stays in use: {why}"
                ),
                Ok(Reload::Unchanged) | Err(_) => {}
            }
        }
    }
}

/// A warning when `key` can be read by its group or by others; `None` when it is private (or
/// cannot be looked at).
#[cfg(unix)]
pub fn key_mode_warning(key: &Path) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(key).ok()?.permissions().mode() & 0o777;
    (mode & 0o077 != 0).then(|| {
        format!(
            "papote-server: --tls-key {} is readable by group or others (mode {mode:o}): \
             make it private to the server's user (chmod 600)",
            key.display()
        )
    })
}

/// Reads the certificate chain and the private key (PEM) and builds the acceptor. The error
/// says which file and why, never anything of the key.
pub fn acceptor(files: &TlsFiles) -> Result<TlsAcceptor, String> {
    let certs = CertificateDer::pem_file_iter(&files.cert)
        .map_err(|e| format!("--tls-cert {} cannot be read ({e})", files.cert.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| {
            format!(
                "--tls-cert {} is not PEM certificates ({e})",
                files.cert.display()
            )
        })?;
    if certs.is_empty() {
        return Err(format!(
            "--tls-cert {} holds no certificate",
            files.cert.display()
        ));
    }
    let key = PrivateKeyDer::from_pem_file(&files.key).map_err(|e| {
        format!(
            "--tls-key {} cannot be read as a PEM private key ({e})",
            files.key.display()
        )
    })?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS cannot be set up ({e})"))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| format!("--tls-cert and --tls-key do not fit together ({e})"))?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}
