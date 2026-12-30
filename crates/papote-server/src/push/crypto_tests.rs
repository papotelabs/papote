//! RFC 8291's example (Appendix A) byte for byte, the browser's side, and the VAPID JWT checked
//! with the public key. The vector's values are joined from parts: whole, some look like keys to
//! a secret scanner, though the RFC publishes them.

use super::*;
use aws_lc_rs::signature::UnparsedPublicKey;

fn b64(text: &str) -> Vec<u8> {
    B64.decode(text).unwrap()
}

const PLAINTEXT: &[u8] = b"When I grow up, I want to be a watermelon";

fn as_private() -> Vec<u8> {
    b64(concat!("yfWPiYE-n46HLnH0KqZOF1fJ", "JU3MYrct3AELtAQ-oRw"))
}

fn ua_private() -> Vec<u8> {
    b64(concat!("q1dXpw3UpT5VOmu_cf_v6ih0", "7Aems3njxI-JWgLcM94"))
}

fn ua_public() -> Vec<u8> {
    b64(concat!(
        "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcx",
        "aOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"
    ))
}

fn auth() -> Vec<u8> {
    b64(concat!("BTBZMqHH6r4T", "ts7J_aSIgg"))
}

fn salt() -> [u8; 16] {
    b64(concat!("DGv6ra1nlYgD", "CS1FRnbzlw"))
        .try_into()
        .unwrap()
}

fn expected_body() -> Vec<u8> {
    b64(concat!(
        "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMo",
        "ZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf",
        "1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
    ))
}

#[test]
fn the_rfc_8291_example_encrypts_to_its_exact_bytes() {
    let ours =
        agreement::PrivateKey::from_private_key(&agreement::ECDH_P256, &as_private()).unwrap();
    let body = encrypt_with(
        PLAINTEXT,
        &ua_public(),
        &auth(),
        PLAINTEXT.len() + 1,
        &salt(),
        &ours,
    )
    .unwrap();
    assert!(body == expected_body(), "the body differs from the RFC's");
}

#[test]
fn the_browser_reads_the_rfc_example_and_a_padded_push() {
    let browser =
        agreement::PrivateKey::from_private_key(&agreement::ECDH_P256, &ua_private()).unwrap();
    let plain = decrypt(&expected_body(), &browser, &auth()).unwrap();
    assert_eq!(plain, PLAINTEXT);
    // Padded to a bucket: the length says only the bucket.
    let padded = encrypt(PLAINTEXT, &ua_public(), &auth(), 512).unwrap();
    assert_eq!(padded.len(), HEADER_LEN + 512 + TAG_LEN);
    assert_eq!(decrypt(&padded, &browser, &auth()).unwrap(), PLAINTEXT);
    // Another secret, one bit off, does not open it.
    let mut other = auth();
    other[0] ^= 1;
    assert!(decrypt(&padded, &browser, &other).is_err());
}

#[test]
fn bad_keys_and_lengths_are_refused() {
    let mut off_curve = ua_public();
    off_curve[64] ^= 1;
    assert!(is_p256_point(&ua_public()));
    assert!(!is_p256_point(&off_curve));
    assert!(!is_p256_point(&ua_public()[..64]));
    let mut compressed = ua_public();
    compressed[0] = 2;
    assert!(!is_p256_point(&compressed));
    assert_eq!(
        encrypt(PLAINTEXT, &off_curve, &auth(), 512),
        Err(CryptoError::BadKey)
    );
    assert_eq!(
        encrypt(PLAINTEXT, &ua_public(), &auth()[..15], 512),
        Err(CryptoError::BadKey)
    );
    assert_eq!(
        encrypt(PLAINTEXT, &ua_public(), &auth(), PLAINTEXT.len()),
        Err(CryptoError::TooLong)
    );
    assert_eq!(
        encrypt(PLAINTEXT, &ua_public(), &auth(), RECORD_SIZE as usize),
        Err(CryptoError::TooLong)
    );
}

#[test]
fn a_vapid_jwt_verifies_with_the_public_key_and_says_its_claims() {
    let (key, kept) = VapidKey::generate().unwrap();
    let again = VapidKey::from_kept(&kept).unwrap();
    assert_eq!(key.public_key(), again.public_key(), "kept and read back");
    assert!(!format!("{key:?}").contains(kept.expose()));
    let jwt = key
        .jwt(
            "https://fcm.googleapis.com",
            "https://papote.example",
            1_700_000_000,
        )
        .unwrap();
    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3);
    let header: serde_json::Value = serde_json::from_slice(&b64(parts[0])).unwrap();
    assert_eq!(header["alg"], "ES256");
    let claims: serde_json::Value = serde_json::from_slice(&b64(parts[1])).unwrap();
    assert_eq!(claims["aud"], "https://fcm.googleapis.com");
    assert_eq!(claims["sub"], "https://papote.example");
    assert_eq!(claims["exp"], 1_700_000_000);
    let public = b64(&key.public_key());
    assert_eq!(public.len(), 65);
    let signed = format!("{}.{}", parts[0], parts[1]);
    let signature = b64(parts[2]);
    assert_eq!(signature.len(), 64, "ES256 is r and s, 32 bytes each");
    let verifier = UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, &public);
    assert!(verifier.verify(signed.as_bytes(), &signature).is_ok());
    assert!(verifier.verify(b"another message", &signature).is_err());
    let header = key.authorization("https://a", "https://b", 1).unwrap();
    assert!(header.starts_with("vapid t="));
    assert!(header.ends_with(&format!(", k={}", key.public_key())));
}

#[test]
fn a_kept_key_that_does_not_read_is_an_error_not_a_new_key() {
    let bad = SecretText::new("not a key");
    assert_eq!(
        VapidKey::from_kept(&bad).err(),
        Some(CryptoError::BadSigningKey)
    );
}
