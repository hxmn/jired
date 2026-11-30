//! Envelope encryption for the headless credential fallback.
//!
//! scrypt(passphrase, random salt) → XChaCha20-Poly1305. The KDF parameters and
//! salt travel with the ciphertext as JSON so a future parameter change stays
//! backward compatible.

use crate::error::{JiredError, Result};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};

const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct KdfParams {
    pub algorithm: String,
    pub log_n: u8,
    pub r: u32,
    pub p: u32,
    pub salt: String,
    pub nonce: String,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            algorithm: "scrypt-xchacha20poly1305".into(),
            // ~16 MiB of memory: enough to make offline guessing costly without
            // making a CI run feel stalled.
            log_n: 14,
            r: 8,
            p: 1,
            salt: String::new(),
            nonce: String::new(),
        }
    }
}

fn random_bytes(len: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    getrandom(&mut buf)?;
    Ok(buf)
}

fn getrandom(buf: &mut [u8]) -> Result<()> {
    use rand::TryRngCore;
    rand::rngs::OsRng.try_fill_bytes(buf).map_err(|e| {
        JiredError::generic(format!("no secure randomness available: {e}"))
            .with_hint("jired will not store a credential without it")
    })
}

/// The key a passphrase and a salt make, wiped from memory when dropped.
///
/// The parameters come from the stored JSON, so they are bounded: a file
/// someone edited to `log_n = 30` would otherwise ask scrypt for gigabytes
/// before anything said the file was wrong.
fn derive(passphrase: &str, params: &KdfParams) -> Result<zeroize::Zeroizing<[u8; KEY_LEN]>> {
    if params.log_n > 20 || params.r > 32 || params.p > 16 {
        return Err(JiredError::auth(format!(
            "the stored credential asks for key-derivation work far past what jired writes \
             (log_n {}, r {}, p {})",
            params.log_n, params.r, params.p
        ))
        .with_hint("run `jired init --force` to store it again"));
    }
    let salt = hex::decode(&params.salt).map_err(|_| {
        JiredError::auth("the stored credential is damaged (malformed salt)")
            .with_hint("run `jired init --force` to store it again")
    })?;
    let sp = scrypt::Params::new(params.log_n, params.r, params.p, KEY_LEN)
        .map_err(|e| JiredError::auth(format!("invalid key-derivation parameters: {e}")))?;
    let mut key = zeroize::Zeroizing::new([0u8; KEY_LEN]);
    scrypt::scrypt(passphrase.as_bytes(), &salt, &sp, key.as_mut())
        .map_err(|e| JiredError::auth(format!("key derivation failed: {e}")))?;
    Ok(key)
}

/// Encrypt `plaintext`, returning the ciphertext and its JSON parameters.
pub fn seal(plaintext: &[u8], passphrase: &str) -> Result<(Vec<u8>, String)> {
    let mut params = KdfParams {
        salt: hex::encode(random_bytes(SALT_LEN)?),
        nonce: hex::encode(random_bytes(NONCE_LEN)?),
        ..Default::default()
    };
    let key = derive(passphrase, &params)?;
    let cipher = XChaCha20Poly1305::new((&*key).into());
    let nonce = stored_nonce(&params).expect("just encoded");
    let ciphertext = cipher.encrypt(&nonce, plaintext).map_err(|_| {
        JiredError::generic("failed to encrypt the credential")
            .with_hint("report this: encryption should not fail once a key is derived")
    })?;
    params.algorithm = "scrypt-xchacha20poly1305".into();
    Ok((ciphertext, serde_json::to_string(&params)?))
}

/// Decrypt a blob produced by [`seal`].
pub fn open(ciphertext: &[u8], kdf_json: &str, passphrase: &str) -> Result<Vec<u8>> {
    let params: KdfParams = serde_json::from_str(kdf_json)
        .map_err(|e| JiredError::auth(format!("stored credential metadata is unreadable: {e}")))?;
    if params.algorithm != "scrypt-xchacha20poly1305" {
        return Err(JiredError::auth(format!(
            "unsupported credential encryption `{}`",
            params.algorithm
        )));
    }
    let key = derive(passphrase, &params)?;
    let nonce = stored_nonce(&params)?;
    let cipher = XChaCha20Poly1305::new((&*key).into());
    cipher.decrypt(&nonce, ciphertext).map_err(|_| {
        JiredError::auth("cannot decrypt the stored credential").with_hint(format!(
            "check {} — it must match the value used at init",
            super::SECRET_KEY_ENV
        ))
    })
}

/// The nonce the parameters carry, as the cipher takes it.
///
/// Hex of the wrong length is as damaged as text that is not hex: the file is
/// one anyone can edit, and the cipher's nonce type is exactly `NONCE_LEN`
/// bytes wide.
fn stored_nonce(params: &KdfParams) -> Result<XNonce> {
    hex::decode(&params.nonce)
        .ok()
        .and_then(|bytes| XNonce::try_from(bytes.as_slice()).ok())
        .ok_or_else(|| {
            JiredError::auth("the stored credential is damaged (malformed nonce)")
                .with_hint("run `jired init --force` to store it again")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parameters past what jired writes are refused before scrypt runs.
    #[test]
    fn key_derivation_work_is_bounded() {
        let params = KdfParams {
            log_n: 30,
            salt: "00".into(),
            ..Default::default()
        };
        assert!(derive("pass", &params).is_err());
    }

    #[test]
    fn round_trips() {
        let (blob, kdf) = seal(b"my-token", "hunter2").unwrap();
        assert_ne!(blob, b"my-token");
        assert_eq!(open(&blob, &kdf, "hunter2").unwrap(), b"my-token");
    }

    #[test]
    fn wrong_passphrase_is_an_auth_error_not_garbage() {
        let (blob, kdf) = seal(b"my-token", "right").unwrap();
        let err = open(&blob, &kdf, "wrong").unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 3);
    }

    #[test]
    fn tampering_is_detected() {
        let (mut blob, kdf) = seal(b"my-token", "pw").unwrap();
        blob[0] ^= 0xff;
        assert!(open(&blob, &kdf, "pw").is_err());
    }

    /// The nonce is read back from a file anyone can edit. One cut short used
    /// to panic inside the cipher instead of naming the file as damaged.
    #[test]
    fn a_nonce_of_the_wrong_length_is_a_damaged_credential_not_a_panic() {
        let (blob, kdf) = seal(b"my-token", "pw").unwrap();
        let mut params: KdfParams = serde_json::from_str(&kdf).unwrap();
        params.nonce.truncate(NONCE_LEN);
        let kdf = serde_json::to_string(&params).unwrap();

        let err = open(&blob, &kdf, "pw").unwrap_err();
        assert_eq!(err.exit_code().as_i32(), 3);
        assert!(err.message.contains("malformed nonce"), "{}", err.message);
    }

    /// Sealed by jired 0.39.21, on scrypt 0.11 and chacha20poly1305 0.10.
    ///
    /// Every other test here seals and opens with the same build, which holds
    /// however the two crates change together. This one is what a person's
    /// stored credential is: bytes written by an earlier jired, which a later
    /// one has to open or everyone is asked for their token again.
    #[test]
    fn a_credential_sealed_by_an_earlier_jired_still_opens() {
        let blob = hex::decode(
            "b71b49c24984c29e85bf612f642342ec38ffaf75cf637f3657211cfd870c0e16d327f17545",
        )
        .unwrap();
        let kdf = r#"{"algorithm":"scrypt-xchacha20poly1305","log_n":14,"r":8,"p":1,"salt":"f28970e2c80d5c2064f14940bda5567e","nonce":"a5f202f0ce890bb9bcb6e3778059b4e0e5482b0accb305c4"}"#;
        assert_eq!(
            open(&blob, kdf, "correct horse").unwrap(),
            b"a-token-sealed-before"
        );
    }

    #[test]
    fn each_seal_uses_a_fresh_salt_and_nonce() {
        let (a, ka) = seal(b"same", "pw").unwrap();
        let (b, kb) = seal(b"same", "pw").unwrap();
        assert_ne!(a, b, "identical ciphertexts leak equality of secrets");
        assert_ne!(ka, kb);
    }
}
