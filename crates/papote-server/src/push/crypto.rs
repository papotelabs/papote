//! Web Push's cryptography, all with aws-lc-rs (no other crypto crate):
//!
//! - The payload is encrypted for one browser alone (RFC 8291 over RFC 8188, `aes128gcm`):
//!   ECDH P-256 between a fresh key of ours and the browser's `p256dh`, HKDF-SHA256 with its
//!   `auth` secret, AES-128-GCM, one record padded to the length asked.
//! - The server signs a VAPID JWT (RFC 8292, ES256) with its own P-256 key, so a push service
//!   takes pushes for a subscription only from the server the browser subscribed with.
//!
//! No key, secret or derived value is ever in a `Debug`, a log or an error.

use aws_lc_rs::signature::{self, EcdsaKeyPair, KeyPair};
use aws_lc_rs::{aead, agreement, hkdf, rand};
use base64::Engine;
use base64::alphabet::URL_SAFE;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use papote_core::secret_store::SecretText;
use std::fmt;

/// The record size written in the header: the one record is never longer.
pub const RECORD_SIZE: u32 = 4096;

/// Bytes of the `aes128gcm` header: salt (16), record size (4), key id length (1), our public
/// key (65).
pub const HEADER_LEN: usize = 16 + 4 + 1 + 65;

/// Bytes of the AES-GCM tag.
pub const TAG_LEN: usize = 16;

const KEY_INFO: &[u8] = b"WebPush: info\0";
const CEK_INFO: &[u8] = b"Content-Encoding: aes128gcm\0";
const NONCE_INFO: &[u8] = b"Content-Encoding: nonce\0";

/// base64url as browsers write it: no padding, though one sent with it is read too.
pub const B64: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// What failed; never says a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    /// The browser's key is not a P-256 point, or its secret not 16 bytes.
    #[error("the browser's push keys are not valid")]
    BadKey,
    /// The kept signing key does not read.
    #[error("the kept Web Push signing key does not read")]
    BadSigningKey,
    /// The payload does not fit the length asked or the record.
    #[error("the push payload is too long")]
    TooLong,
    /// The library failed (no randomness).
    #[error("the cryptography failed")]
    Failed,
    /// What was received does not decrypt.
    #[error("the push does not decrypt")]
    Undecryptable,
}

/// Whether `bytes` is an uncompressed P-256 point on the curve (65 bytes, `0x04` first).
pub fn is_p256_point(bytes: &[u8]) -> bool {
    bytes.len() == 65
        && bytes[0] == 4
        && agreement::ParsedPublicKey::try_from(&agreement::UnparsedPublicKey::new(
            &agreement::ECDH_P256,
            bytes,
        ))
        .is_ok()
}

struct Len(usize);

impl hkdf::KeyType for Len {
    fn len(&self) -> usize {
        self.0
    }
}

/// HKDF-SHA256 of `ikm` under `salt`, expanded with `info` into `out`.
fn hkdf_into(salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]) -> Result<(), CryptoError> {
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(ikm);
    let info = [info];
    prk.expand(&info, Len(out.len()))
        .and_then(|okm| okm.fill(out))
        .map_err(|_| CryptoError::Failed)
}

/// The content key and nonce of a message, from the ECDH secret, the browser's keys, ours and
/// the salt (RFC 8291 section 3.4, RFC 8188 section 2.2).
fn derive(
    ecdh: &[u8],
    auth: &[u8],
    ua_public: &[u8],
    as_public: &[u8],
    salt: &[u8],
) -> Result<([u8; 16], [u8; 12]), CryptoError> {
    let key_info = [KEY_INFO, ua_public, as_public].concat();
    let mut ikm = [0u8; 32];
    hkdf_into(auth, ecdh, &key_info, &mut ikm)?;
    let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
    hkdf_into(salt, &ikm, CEK_INFO, &mut cek)?;
    hkdf_into(salt, &ikm, NONCE_INFO, &mut nonce)?;
    Ok((cek, nonce))
}

/// `plaintext` encrypted for the browser of `ua_public` and `auth`, its record padded so the
/// plaintext, its delimiter and the padding take `padded` bytes: the body of the push.
pub fn encrypt(
    plaintext: &[u8],
    ua_public: &[u8],
    auth: &[u8],
    padded: usize,
) -> Result<Vec<u8>, CryptoError> {
    let salt: [u8; 16] = rand::generate(&rand::SystemRandom::new())
        .map_err(|_| CryptoError::Failed)?
        .expose();
    let ours =
        agreement::PrivateKey::generate(&agreement::ECDH_P256).map_err(|_| CryptoError::Failed)?;
    encrypt_with(plaintext, ua_public, auth, padded, &salt, &ours)
}

/// [`encrypt`] with the salt and our key given: the tests' known vectors.
pub(crate) fn encrypt_with(
    plaintext: &[u8],
    ua_public: &[u8],
    auth: &[u8],
    padded: usize,
    salt: &[u8; 16],
    ours: &agreement::PrivateKey,
) -> Result<Vec<u8>, CryptoError> {
    if auth.len() != 16 || !is_p256_point(ua_public) {
        return Err(CryptoError::BadKey);
    }
    if padded < plaintext.len() + 1 || padded + TAG_LEN > RECORD_SIZE as usize {
        return Err(CryptoError::TooLong);
    }
    let as_public = ours.compute_public_key().map_err(|_| CryptoError::Failed)?;
    let as_public = as_public.as_ref();
    let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, ua_public);
    let ecdh = agreement::agree(ours, peer, CryptoError::BadKey, |s| Ok(s.to_vec()))?;
    let (cek, nonce) = derive(&ecdh, auth, ua_public, as_public, salt)?;
    let mut record = Vec::with_capacity(padded + TAG_LEN);
    record.extend_from_slice(plaintext);
    record.push(2); // the last (and only) record
    record.resize(padded, 0);
    let key = aead::UnboundKey::new(&aead::AES_128_GCM, &cek).map_err(|_| CryptoError::Failed)?;
    aead::LessSafeKey::new(key)
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::empty(),
            &mut record,
        )
        .map_err(|_| CryptoError::Failed)?;
    let key_len = u8::try_from(as_public.len()).map_err(|_| CryptoError::Failed)?;
    let mut body = Vec::with_capacity(HEADER_LEN + record.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(key_len);
    body.extend_from_slice(as_public);
    body.extend_from_slice(&record);
    Ok(body)
}

/// The browser's side: the plaintext of a push `body` for the browser holding `ua_private`
/// (whose public key is `ua_public`) and `auth`, its padding removed. What a service worker's
/// browser does; here for the tests and the fake push services of a test.
pub fn decrypt(
    body: &[u8],
    ua_private: &agreement::PrivateKey,
    auth: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let bad = CryptoError::Undecryptable;
    let salt = body.get(..16).ok_or(bad)?;
    let key_len = usize::from(*body.get(20).ok_or(bad)?);
    let as_public = body.get(21..21 + key_len).ok_or(bad)?;
    let mut record = body.get(21 + key_len..).ok_or(bad)?.to_vec();
    let ua_public = ua_private.compute_public_key().map_err(|_| bad)?;
    let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, as_public);
    let ecdh = agreement::agree(ua_private, peer, bad, |s| Ok(s.to_vec()))?;
    let (cek, nonce) = derive(&ecdh, auth, ua_public.as_ref(), as_public, salt)?;
    let key = aead::UnboundKey::new(&aead::AES_128_GCM, &cek).map_err(|_| bad)?;
    let plain = aead::LessSafeKey::new(key)
        .open_in_place(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::empty(),
            &mut record,
        )
        .map_err(|_| bad)?;
    let end = plain.iter().rposition(|b| *b != 0).ok_or(bad)?;
    if plain[end] != 2 {
        return Err(bad);
    }
    Ok(plain[..end].to_vec())
}

/// The server's VAPID signing key (P-256). Its `Debug` shows nothing of it.
pub struct VapidKey {
    pair: EcdsaKeyPair,
}

impl fmt::Debug for VapidKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("VapidKey(‹redacted›)")
    }
}

impl VapidKey {
    /// A new key, and the text to keep it as (its PKCS#8 document, base64url).
    pub fn generate() -> Result<(Self, SecretText), CryptoError> {
        let rng = rand::SystemRandom::new();
        let doc = EcdsaKeyPair::generate_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| CryptoError::Failed)?;
        let kept = SecretText::new(B64.encode(doc.as_ref()));
        Ok((Self::from_kept(&kept)?, kept))
    }

    /// The key as [`VapidKey::generate`] gave it to keep.
    pub fn from_kept(kept: &SecretText) -> Result<Self, CryptoError> {
        let der = B64
            .decode(kept.expose())
            .map_err(|_| CryptoError::BadSigningKey)?;
        let pair = EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &der)
            .map_err(|_| CryptoError::BadSigningKey)?;
        Ok(Self { pair })
    }

    /// The public key, uncompressed, in base64url: the `applicationServerKey` a browser
    /// subscribes with.
    pub fn public_key(&self) -> String {
        B64.encode(self.pair.public_key().as_ref())
    }

    /// The VAPID JWT for a push service of origin `audience`, from `subject` (the public
    /// origin), expiring at `expires` (seconds since the epoch).
    pub fn jwt(&self, audience: &str, subject: &str, expires: i64) -> Result<String, CryptoError> {
        let header = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = serde_json::json!({ "aud": audience, "exp": expires, "sub": subject });
        let signing = format!("{header}.{}", B64.encode(claims.to_string()));
        let rng = rand::SystemRandom::new();
        let signed = self
            .pair
            .sign(&rng, signing.as_bytes())
            .map_err(|_| CryptoError::Failed)?;
        Ok(format!("{signing}.{}", B64.encode(signed.as_ref())))
    }

    /// The `Authorization` header's value (RFC 8292 section 3): `vapid t=<jwt>, k=<key>`.
    pub fn authorization(
        &self,
        audience: &str,
        subject: &str,
        expires: i64,
    ) -> Result<String, CryptoError> {
        let jwt = self.jwt(audience, subject, expires)?;
        Ok(format!("vapid t={jwt}, k={}", self.public_key()))
    }
}

#[cfg(test)]
#[path = "crypto_tests.rs"]
mod tests;
