//! Desktop platform login support.
//!
//! The login *page* is shared (`ui::Login`). This module only provides
//! the desktop `Crypto` implementation, using PBKDF2-SHA256 + AES-256-GCM
//! in pure Rust (no OS keychain yet).

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use api::{Crypto, EncryptedBlob};
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use sha2::Sha256;

const ITERATIONS: u32 = 600_000;
const SALT_LEN: usize = 16;

/// Desktop `Crypto`: derives a key from the passphrase with PBKDF2 and
/// encrypts the nsec with AES-256-GCM.
#[derive(Clone, Default)]
pub struct DesktopCrypto;

impl DesktopCrypto {
    pub fn new() -> Self {
        Self
    }
}

fn derive_key(passphrase: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, iterations, &mut key);
    key
}

#[async_trait(?Send)]
impl Crypto for DesktopCrypto {
    async fn encrypt_nsec(
        &self,
        nsec: &str,
        npub: &str,
        passphrase: &str,
    ) -> Result<EncryptedBlob, String> {
        let mut salt = [0u8; SALT_LEN];
        rand::thread_rng().fill_bytes(&mut salt);

        let key = derive_key(passphrase, &salt, ITERATIONS);
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);

        let ciphertext = cipher
            .encrypt(&nonce, nsec.as_bytes())
            .map_err(|e| e.to_string())?;

        Ok(EncryptedBlob {
            npub: npub.to_string(),
            ciphertext_b64: STANDARD.encode(ciphertext),
            salt_b64: STANDARD.encode(salt),
            iv_b64: STANDARD.encode(nonce.as_slice()),
            iterations: ITERATIONS,
        })
    }

    async fn decrypt_nsec(
        &self,
        blob: &EncryptedBlob,
        passphrase: &str,
    ) -> Result<String, String> {
        let salt = STANDARD
            .decode(&blob.salt_b64)
            .map_err(|e| format!("bad salt encoding: {e}"))?;
        let nonce_bytes = STANDARD
            .decode(&blob.iv_b64)
            .map_err(|e| format!("bad iv encoding: {e}"))?;
        let ciphertext = STANDARD
            .decode(&blob.ciphertext_b64)
            .map_err(|e| format!("bad ciphertext encoding: {e}"))?;

        let key = derive_key(passphrase, &salt, blob.iterations);
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
        let nonce = Nonce::from_slice(&nonce_bytes);

        let plaintext = cipher
            .decrypt(nonce, ciphertext.as_ref())
            .map_err(|_| "Incorrect passphrase.".to_string())?;

        String::from_utf8(plaintext).map_err(|e| format!("decrypted data wasn't valid utf8: {e}"))
    }
}
