use api::{Crypto, EncryptedBlob};
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine};
use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AesGcmParams, CryptoKey, Pbkdf2Params, SubtleCrypto};

const PBKDF2_ITERATIONS: u32 = 600_000;
const SALT_LEN: usize = 16;
const IV_LEN: usize = 12;

/// Web platform encryption implementation using the Web Crypto API
/// (PBKDF2-SHA256 + AES-256-GCM).
#[derive(Clone, Default)]
pub struct WebCrypto;

impl WebCrypto {
    pub fn new() -> Self {
        Self
    }
}

fn subtle() -> Result<SubtleCrypto, String> {
    let crypto = web_sys::window()
        .ok_or("no window")?
        .crypto()
        .map_err(|_| "crypto unavailable".to_string())?;
    Ok(crypto.subtle())
}

fn random_bytes(len: usize) -> Result<Vec<u8>, String> {
    let crypto = web_sys::window()
        .ok_or("no window")?
        .crypto()
        .map_err(|_| "crypto unavailable".to_string())?;
    let mut buf = vec![0u8; len];
    crypto
        .get_random_values_with_u8_array(&mut buf)
        .map_err(|e| format!("failed to generate random bytes: {e:?}"))?;
    Ok(buf)
}

fn usages(names: &[&str]) -> JsValue {
    let arr = Array::new();
    for n in names {
        arr.push(&JsValue::from_str(n));
    }
    arr.into()
}

fn algorithm_named(name: &str) -> Object {
    let obj = Object::new();
    Reflect::set(&obj, &"name".into(), &name.into()).ok();
    obj
}

async fn derive_aes_key(
    subtle: &SubtleCrypto,
    passphrase: &str,
    salt: &[u8],
    iterations: u32,
) -> Result<CryptoKey, String> {
    let key_material_bytes = Uint8Array::from(passphrase.as_bytes());
    let import_algorithm = algorithm_named("PBKDF2");

    let base_key_promise = subtle
        .import_key_with_object("raw", &key_material_bytes.into(), &import_algorithm, false, &usages(&["deriveKey"]))
        .map_err(|e| format!("import_key failed: {e:?}"))?;

    let base_key: CryptoKey = JsFuture::from(base_key_promise)
        .await
        .map_err(|e| format!("import_key await failed: {e:?}"))?
        .dyn_into()
        .map_err(|_| "import_key did not return a CryptoKey".to_string())?;

    let salt_array = Uint8Array::from(salt);
    let pbkdf2_params = Pbkdf2Params::new("PBKDF2", &JsValue::from_str("SHA-256"), iterations, &salt_array);

    let aes_params = {
        let obj = Object::new();
        Reflect::set(&obj, &"name".into(), &"AES-GCM".into()).ok();
        Reflect::set(&obj, &"length".into(), &256.into()).ok();
        obj
    };

    let derive_promise = subtle
        .derive_key_with_object_and_object(&pbkdf2_params, &base_key, &aes_params, false, &usages(&["encrypt", "decrypt"]))
        .map_err(|e| format!("derive_key failed: {e:?}"))?;

    JsFuture::from(derive_promise)
        .await
        .map_err(|e| format!("derive_key await failed: {e:?}"))?
        .dyn_into()
        .map_err(|_| "derive_key did not return a CryptoKey".to_string())
}

#[async_trait(?Send)]
impl Crypto for WebCrypto {
    async fn encrypt_nsec(
        &self,
        nsec: &str,
        npub: &str,
        passphrase: &str,
    ) -> Result<EncryptedBlob, String> {
        let subtle = subtle()?;
        let salt = random_bytes(SALT_LEN)?;
        let iv = random_bytes(IV_LEN)?;

        let key = derive_aes_key(&subtle, passphrase, &salt, PBKDF2_ITERATIONS).await?;

        let iv_array = Uint8Array::from(iv.as_slice());
        let gcm_params = AesGcmParams::new("AES-GCM", &iv_array);

        let encrypt_promise = subtle
            .encrypt_with_object_and_u8_array(&gcm_params, &key, &nsec.as_bytes().to_vec())
            .map_err(|e| format!("encrypt failed: {e:?}"))?;

        let ciphertext_buf = JsFuture::from(encrypt_promise)
            .await
            .map_err(|e| format!("encrypt await failed: {e:?}"))?;
        let ciphertext_bytes = Uint8Array::new(&ciphertext_buf).to_vec();

        Ok(EncryptedBlob {
            npub: npub.to_string(),
            ciphertext_b64: STANDARD.encode(&ciphertext_bytes),
            salt_b64: STANDARD.encode(&salt),
            iv_b64: STANDARD.encode(&iv),
            iterations: PBKDF2_ITERATIONS,
        })
    }

    async fn decrypt_nsec(
        &self,
        blob: &EncryptedBlob,
        passphrase: &str,
    ) -> Result<String, String> {
        let subtle = subtle()?;
        let salt = STANDARD
            .decode(&blob.salt_b64)
            .map_err(|e| format!("bad salt encoding: {e}"))?;
        let iv = STANDARD
            .decode(&blob.iv_b64)
            .map_err(|e| format!("bad iv encoding: {e}"))?;
        let ciphertext = STANDARD
            .decode(&blob.ciphertext_b64)
            .map_err(|e| format!("bad ciphertext encoding: {e}"))?;

        let key = derive_aes_key(&subtle, passphrase, &salt, blob.iterations).await?;

        let iv_array = Uint8Array::from(iv.as_slice());
        let gcm_params = AesGcmParams::new("AES-GCM", &iv_array);

        let decrypt_promise = subtle
            .decrypt_with_object_and_u8_array(&gcm_params, &key, &ciphertext)
            .map_err(|_| "Incorrect passphrase.".to_string())?;

        let plaintext_buf = JsFuture::from(decrypt_promise)
            .await
            .map_err(|_| "Incorrect passphrase.".to_string())?;
        let plaintext_bytes = Uint8Array::new(&plaintext_buf).to_vec();
        String::from_utf8(plaintext_bytes).map_err(|e| format!("decrypted data wasn't valid utf8: {e}"))
    }
}
