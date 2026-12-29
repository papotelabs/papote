//! The store's file and its cryptography. Pure: no file or vault access here.
//!
//! The file is JSON, readable as to its shape and nothing else:
//!
//! ```json
//! { "format": 1, "mode": "password",
//!   "kdf": { "algorithm": "argon2id", "version": 19, "memoryKib": 65536, "iterations": 3,
//!            "parallelism": 1, "salt": "…" },
//!   "wrappedKey": { "nonce": "…", "ciphertext": "…" },
//!   "data": { "nonce": "…", "ciphertext": "…" } }
//! ```
//!
//! - `data` is the values, a JSON object keyed `secret:<owner>/<id>`, sealed with
//!   XChaCha20-Poly1305 under the **file key** (32 random bytes) and a fresh random 24-byte
//!   nonce on every write. The keys (names) are sealed too.
//! - In `vault` mode the file key is in the OS vault under `vaultAccount`; the file holds no
//!   key material.
//! - In `password` mode the file key is sealed (`wrappedKey`) under a key derived from the
//!   master password with Argon2id (`kdf`, its salt random per derivation). A wrong password
//!   fails the seal's authentication: there is no separate check value to attack.
//!
//! Each seal binds a fixed associated text, so a wrapped key can never be opened as data or
//! the reverse.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use papote_core::secret_store::KeyMode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use zeroize::Zeroizing;

/// The format this build reads and writes.
pub const FORMAT: u32 = 1;

/// Bytes of the file key and of a derived key.
pub const KEY_BYTES: usize = 32;

/// Bytes of an Argon2id salt.
const SALT_BYTES: usize = 16;

/// The most a file may ask of Argon2id: 1 GiB, 10 passes, 16 lanes, far above what this build
/// writes (64 MiB, 3 passes, 1 lane). A damaged or planted file asking more is malformed,
/// rather than an allocation that aborts the server.
const MAX_MEMORY_KIB: u32 = 1024 * 1024;
const MAX_ITERATIONS: u32 = 10;
const MAX_PARALLELISM: u32 = 16;

/// The least a file may ask of Argon2id: 8 MiB, 1 pass, 1 lane. A file written (or edited) with
/// less would let a copy of it be guessed at far above Argon2id's pace, so it is refused.
pub const MIN_MEMORY_KIB: u32 = 8 * 1024;
const MIN_ITERATIONS: u32 = 1;
const MIN_PARALLELISM: u32 = 1;

const DATA_AAD: &[u8] = b"papote-secrets/1/data";
const KEY_AAD: &[u8] = b"papote-secrets/1/key";

/// A 32-byte key, wiped when dropped.
pub type Key = Zeroizing<[u8; KEY_BYTES]>;

/// The values, wiped when dropped: by `secret:<owner>/<id>`.
pub type Values = BTreeMap<String, Zeroizing<String>>;

/// The file, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Envelope {
    /// [`FORMAT`].
    pub format: u32,
    /// Where the file key is.
    pub mode: KeyMode,
    /// `vault` mode: the vault entry's account name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault_account: Option<String>,
    /// `password` mode: how the wrapping key is derived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kdf: Option<Kdf>,
    /// `password` mode: the file key, sealed under the derived key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapped_key: Option<Sealed>,
    /// The values, sealed under the file key.
    pub data: Sealed,
}

/// Argon2id's parameters and salt, as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Kdf {
    /// Always `argon2id`.
    pub algorithm: String,
    /// Argon2's version, 19 (0x13).
    pub version: u32,
    /// Memory, in KiB.
    pub memory_kib: u32,
    /// Passes.
    pub iterations: u32,
    /// Lanes.
    pub parallelism: u32,
    /// Base64.
    pub salt: String,
}

/// A nonce and a ciphertext (with its tag), both base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sealed {
    /// 24 bytes.
    pub nonce: String,
    /// The ciphertext followed by the 16-byte tag.
    pub ciphertext: String,
}

/// Argon2id's cost, for new derivations; a file keeps the parameters it was written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    /// Memory, in KiB.
    pub memory_kib: u32,
    /// Passes.
    pub iterations: u32,
    /// Lanes.
    pub parallelism: u32,
}

impl Default for KdfParams {
    /// RFC 9106's second recommended option: 64 MiB, 3 passes, 1 lane.
    fn default() -> Self {
        Self {
            memory_kib: 64 * 1024,
            iterations: 3,
            parallelism: 1,
        }
    }
}

/// Why something could not be opened or made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoError {
    /// Authentication failed: a wrong key or password, or a changed file.
    Mismatch,
    /// The stored shape is wrong (base64, lengths, parameters).
    Malformed(String),
    /// No randomness from the OS.
    Random(String),
}

fn random<const N: usize>() -> Result<Zeroizing<[u8; N]>, CryptoError> {
    let mut bytes = Zeroizing::new([0u8; N]);
    getrandom::fill(bytes.as_mut()).map_err(|e| CryptoError::Random(e.to_string()))?;
    Ok(bytes)
}

/// A new random file key.
pub fn new_key() -> Result<Key, CryptoError> {
    random::<KEY_BYTES>()
}

/// A new random vault account name, so two data folders never share an entry.
pub fn new_account() -> Result<String, CryptoError> {
    let id = random::<12>()?;
    let hex: String = id.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("secret-store-{hex}"))
}

fn cipher(key: &[u8; KEY_BYTES]) -> Result<XChaCha20Poly1305, CryptoError> {
    XChaCha20Poly1305::new_from_slice(key).map_err(|e| CryptoError::Malformed(e.to_string()))
}

fn seal(key: &[u8; KEY_BYTES], plaintext: &[u8], aad: &[u8]) -> Result<Sealed, CryptoError> {
    let nonce_bytes = random::<24>()?;
    let nonce = XNonce::from(*nonce_bytes);
    let ciphertext = cipher(key)?
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CryptoError::Malformed("encryption failed".into()))?;
    Ok(Sealed {
        nonce: B64.encode(*nonce_bytes),
        ciphertext: B64.encode(ciphertext),
    })
}

fn open(
    key: &[u8; KEY_BYTES],
    sealed: &Sealed,
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let nonce: [u8; 24] = B64
        .decode(&sealed.nonce)
        .ok()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(|| CryptoError::Malformed("a nonce is not 24 bytes of base64".into()))?;
    let ciphertext = B64
        .decode(&sealed.ciphertext)
        .map_err(|_| CryptoError::Malformed("a ciphertext is not base64".into()))?;
    cipher(key)?
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: &ciphertext,
                aad,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| CryptoError::Mismatch)
}

/// Seals `values` under `key`.
pub fn seal_values(key: &[u8; KEY_BYTES], values: &Values) -> Result<Sealed, CryptoError> {
    let plain: BTreeMap<&str, &str> = values
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let json = Zeroizing::new(
        serde_json::to_vec(&plain).map_err(|e| CryptoError::Malformed(e.to_string()))?,
    );
    seal(key, &json, DATA_AAD)
}

/// Opens the values sealed under `key`.
pub fn open_values(key: &[u8; KEY_BYTES], sealed: &Sealed) -> Result<Values, CryptoError> {
    let json = open(key, sealed, DATA_AAD)?;
    let plain: BTreeMap<String, String> = serde_json::from_slice(&json)
        .map_err(|_| CryptoError::Malformed("the values are not a JSON object".into()))?;
    Ok(plain
        .into_iter()
        .map(|(k, v)| (k, Zeroizing::new(v)))
        .collect())
}

impl Kdf {
    /// New parameters with a fresh salt.
    pub fn fresh(params: KdfParams) -> Result<Self, CryptoError> {
        let salt = random::<SALT_BYTES>()?;
        Ok(Self {
            algorithm: "argon2id".into(),
            version: 0x13,
            memory_kib: params.memory_kib,
            iterations: params.iterations,
            parallelism: params.parallelism,
            salt: B64.encode(*salt),
        })
    }

    /// The key `password` derives. Slow on purpose: call it off the async threads.
    pub fn derive(&self, password: &str) -> Result<Key, CryptoError> {
        if self.algorithm != "argon2id" || self.version != 0x13 {
            return Err(CryptoError::Malformed(format!(
                "unknown key derivation {} v{}",
                self.algorithm, self.version
            )));
        }
        if self.memory_kib > MAX_MEMORY_KIB
            || self.iterations > MAX_ITERATIONS
            || self.parallelism > MAX_PARALLELISM
        {
            return Err(CryptoError::Malformed(format!(
                "the key derivation asks too much: {} KiB, {} passes, {} lanes",
                self.memory_kib, self.iterations, self.parallelism
            )));
        }
        if self.memory_kib < MIN_MEMORY_KIB
            || self.iterations < MIN_ITERATIONS
            || self.parallelism < MIN_PARALLELISM
        {
            return Err(CryptoError::Malformed(format!(
                "the key derivation asks too little: {} KiB, {} passes, {} lanes",
                self.memory_kib, self.iterations, self.parallelism
            )));
        }
        let salt = B64
            .decode(&self.salt)
            .map_err(|_| CryptoError::Malformed("the salt is not base64".into()))?;
        let params = argon2::Params::new(
            self.memory_kib,
            self.iterations,
            self.parallelism,
            Some(KEY_BYTES),
        )
        .map_err(|e| CryptoError::Malformed(e.to_string()))?;
        let argon =
            argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut out = Zeroizing::new([0u8; KEY_BYTES]);
        argon
            .hash_password_into(password.as_bytes(), &salt, out.as_mut())
            .map_err(|e| CryptoError::Malformed(e.to_string()))?;
        Ok(out)
    }
}

/// Wraps `file_key` under a key derived from `password` with new parameters.
pub fn wrap_key(
    file_key: &[u8; KEY_BYTES],
    password: &str,
    params: KdfParams,
) -> Result<(Kdf, Sealed), CryptoError> {
    let kdf = Kdf::fresh(params)?;
    let wrapping = kdf.derive(password)?;
    let sealed = seal(&wrapping, file_key, KEY_AAD)?;
    Ok((kdf, sealed))
}

/// The file key `password` unwraps; [`CryptoError::Mismatch`] for a wrong password.
pub fn unwrap_key(kdf: &Kdf, wrapped: &Sealed, password: &str) -> Result<Key, CryptoError> {
    let wrapping = kdf.derive(password)?;
    let bytes = open(&wrapping, wrapped, KEY_AAD)?;
    let mut key = Zeroizing::new([0u8; KEY_BYTES]);
    if bytes.len() != KEY_BYTES {
        return Err(CryptoError::Malformed(
            "the wrapped key is not 32 bytes".into(),
        ));
    }
    key.copy_from_slice(&bytes);
    Ok(key)
}

/// A key from the vault's bytes.
pub fn key_from(bytes: &[u8]) -> Result<Key, CryptoError> {
    if bytes.len() != KEY_BYTES {
        return Err(CryptoError::Malformed(
            "the vault's key is not 32 bytes".into(),
        ));
    }
    let mut key = Zeroizing::new([0u8; KEY_BYTES]);
    key.copy_from_slice(bytes);
    Ok(key)
}
