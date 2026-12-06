#![allow(non_snake_case)]

use api::{Crypto, EncryptedBlob};
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine};

/// Android Keystore integration via JNI.
///
/// This module is only compiled on Android. It wraps calls to the Android
/// Keystore system so the Nostr private key can be encrypted with a
/// hardware-backed key and stored safely on the device.
#[cfg(target_os = "android")]
mod android_keystore {
    use jni::objects::{JByteArray, JObject, JValue};
    use jni::{jni_sig, jni_str, Env, JavaVM};
    use std::fmt;

    /// The alias used for the Librenostr key in the Android Keystore.
    const KEY_ALIAS: &str = "librenostr_keypair";
    /// AES-GCM with a 256-bit key and a 128-bit authentication tag.
    const AES_KEY_SIZE: i32 = 256;
    const GCM_TAG_BITS: i32 = 128;
    /// `Cipher.ENCRYPT_MODE | Cipher.DECRYPT_MODE`
    const KEY_PURPOSES: i32 = 3;

    /// A JNI/keystore failure with a human-readable context message.
    #[derive(Debug)]
    struct KeystoreError(String);

    impl fmt::Display for KeystoreError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(&self.0)
        }
    }

    impl std::error::Error for KeystoreError {}

    impl From<jni::errors::Error> for KeystoreError {
        fn from(e: jni::errors::Error) -> Self {
            Self(format!("Android keystore call failed: {e}"))
        }
    }

    /// Adds context to a failed JNI operation.
    trait JniResultExt<T> {
        fn jni(self, what: &str) -> Result<T, KeystoreError>;
    }

    impl<T, E: fmt::Display> JniResultExt<T> for Result<T, E> {
        fn jni(self, what: &str) -> Result<T, KeystoreError> {
            self.map_err(|e| KeystoreError(format!("Android keystore {what} failed: {e}")))
        }
    }

    /// The process-wide JavaVM.
    ///
    /// `tao` (used by the Dioxus webview runtime on Android) initializes
    /// `ndk-context` before it calls into `main`, so the VM is available by the
    /// time the UI can attempt a keystore call.
    ///
    /// jni 0.22 keeps its own per-crate singleton, so it must be initialized
    /// from the raw pointer even though other crates already use another jni
    /// version with the same JVM.
    fn vm() -> Result<JavaVM, String> {
        if let Ok(vm) = JavaVM::singleton() {
            return Ok(vm);
        }

        let ctx = ndk_context::android_context();
        // `from_raw` only checks for null and stores the pointer in jni's
        // process-wide singleton; it does not take ownership of the VM.
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
        Ok(vm)
    }

    /// Open (and load) the `AndroidKeyStore`.
    fn keystore<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, KeystoreError> {
        let provider = env
            .new_string("AndroidKeyStore")
            .jni("create provider name")?;
        let store = env
            .call_static_method(
                jni_str!("java/security/KeyStore"),
                jni_str!("getInstance"),
                jni_sig!("(Ljava/lang/String;)Ljava/security/KeyStore;"),
                &[JValue::Object(provider.as_ref())],
            )
            .jni("KeyStore.getInstance")?
            .l()
            .jni("KeyStore.getInstance result")?;

        let null = JObject::null();
        env.call_method(
            &store,
            jni_str!("load"),
            jni_sig!("(Ljava/security/KeyStore$LoadStoreParameter;)V"),
            &[JValue::Object(&null)],
        )
        .jni("KeyStore.load")?;
        Ok(store)
    }

    /// Fetch the AES key previously created by [`ensure_key`].
    fn load_key<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, KeystoreError> {
        let store = keystore(env)?;
        let alias = env
            .new_string(KEY_ALIAS)
            .jni("create key alias")?;
        let null = JObject::null();
        env.call_method(
            &store,
            jni_str!("getKey"),
            // KeyStore.getKey returns java.security.Key, not javax.crypto.SecretKey.
            jni_sig!("(Ljava/lang/String;[C)Ljava/security/Key;"),
            &[JValue::Object(alias.as_ref()), JValue::Object(&null)],
        )
        .jni("KeyStore.getKey")?
        .l()
        .jni("KeyStore.getKey result")
    }

    /// Create the keystore-backed AES key if it does not exist yet.
    ///
    /// The key is non-extractable: it never leaves the keystore. It is used to
    /// encrypt/decrypt the Nostr private key.
    fn ensure_key(env: &mut Env<'_>) -> Result<(), KeystoreError> {
        let store = keystore(env)?;
        let alias = env
            .new_string(KEY_ALIAS)
            .jni("create key alias")?;
        let exists = env
            .call_method(
                &store,
                jni_str!("containsAlias"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(alias.as_ref())],
            )
            .jni("KeyStore.containsAlias")?
            .z()
            .jni("KeyStore.containsAlias result")?;

        if exists {
            return Ok(());
        }

        // Java signature: getInstance(String algorithm, String provider).
        let algorithm = env
            .new_string("AES")
            .jni("create algorithm name")?;
        let provider = env
            .new_string("AndroidKeyStore")
            .jni("create provider name")?;
        let generator = env
            .call_static_method(
                jni_str!("javax/crypto/KeyGenerator"),
                jni_str!("getInstance"),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;"
                ),
                &[
                    JValue::Object(algorithm.as_ref()),
                    JValue::Object(provider.as_ref()),
                ],
            )
            .jni("KeyGenerator.getInstance")?
            .l()
            .jni("KeyGenerator.getInstance result")?;

        let alias = env
            .new_string(KEY_ALIAS)
            .jni("create key alias")?;
        let builder = env
            .new_object(
                jni_str!("android/security/keystore/KeyGenParameterSpec$Builder"),
                jni_sig!("(Ljava/lang/String;I)V"),
                &[JValue::Object(alias.as_ref()), JValue::Int(KEY_PURPOSES)],
            )
            .jni("create KeyGenParameterSpec.Builder")?;

        let gcm = env.new_string("GCM").jni("create block mode")?;
        let gcm_array = env
            .new_object_array(1, jni_str!("java/lang/String"), AsRef::<JObject>::as_ref(&gcm))
            .jni("create block mode array")?;
        env.call_method(
            &builder,
            jni_str!("setBlockModes"),
            jni_sig!(
                "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"
            ),
            &[JValue::Object(gcm_array.as_ref())],
        )
        .jni("setBlockModes")?;

        let padding = env
            .new_string("NoPadding")
            .jni("create padding")?;
        let padding_array = env
            .new_object_array(1, jni_str!("java/lang/String"), AsRef::<JObject>::as_ref(&padding))
            .jni("create padding array")?;
        env.call_method(
            &builder,
            jni_str!("setEncryptionPaddings"),
            jni_sig!(
                "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"
            ),
            &[JValue::Object(padding_array.as_ref())],
        )
        .jni("setEncryptionPaddings")?;

        env.call_method(
            &builder,
            jni_str!("setKeySize"),
            jni_sig!("(I)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
            &[JValue::Int(AES_KEY_SIZE)],
        )
        .jni("setKeySize")?;

        env.call_method(
            &builder,
            jni_str!("setUserAuthenticationRequired"),
            jni_sig!("(Z)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
            &[JValue::Bool(false)],
        )
        .jni("setUserAuthenticationRequired")?;

        let spec = env
            .call_method(
                &builder,
                jni_str!("build"),
                jni_sig!("()Landroid/security/keystore/KeyGenParameterSpec;"),
                &[],
            )
            .jni("build KeyGenParameterSpec")?
            .l()
            .jni("build KeyGenParameterSpec result")?;

        env.call_method(
            &generator,
            jni_str!("init"),
            jni_sig!("(Ljava/security/spec/AlgorithmParameterSpec;)V"),
            &[JValue::Object(spec.as_ref())],
        )
        .jni("KeyGenerator.init")?;
        env.call_method(
            &generator,
            jni_str!("generateKey"),
            jni_sig!("()Ljavax/crypto/SecretKey;"),
            &[],
        )
        .jni("KeyGenerator.generateKey")?;

        Ok(())
    }

    /// Create an AES/GCM cipher instance.
    fn cipher<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, KeystoreError> {
        let transformation = env
            .new_string("AES/GCM/NoPadding")
            .jni("create cipher transformation")?;
        env.call_static_method(
            jni_str!("javax/crypto/Cipher"),
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;)Ljavax/crypto/Cipher;"),
            &[JValue::Object(transformation.as_ref())],
        )
        .jni("Cipher.getInstance")?
        .l()
        .jni("Cipher.getInstance result")
    }

    /// Encrypt `plaintext`.
    ///
    /// Returns `(iv, ciphertext)`. The IV is generated by the keystore and must
    /// be stored alongside the ciphertext; it is needed to decrypt later.
    pub fn encrypt(plaintext: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
        let vm = vm()?;
        vm.attach_current_thread(|env| encrypt_in(env, plaintext))
            .map_err(|e: KeystoreError| e.0)
    }

    fn encrypt_in(
        env: &mut Env<'_>,
        plaintext: &[u8],
    ) -> Result<(Vec<u8>, Vec<u8>), KeystoreError> {
        ensure_key(env)?;

        let cipher = cipher(env)?;
        let key = load_key(env)?;

        let encrypt_mode = env
            .get_static_field(
                jni_str!("javax/crypto/Cipher"),
                jni_str!("ENCRYPT_MODE"),
                jni_sig!("I"),
            )
            .jni("read Cipher.ENCRYPT_MODE")?
            .i()
            .jni("Cipher.ENCRYPT_MODE value")?;
        env.call_method(
            &cipher,
            jni_str!("init"),
            jni_sig!("(ILjava/security/Key;)V"),
            &[JValue::Int(encrypt_mode), JValue::Object(key.as_ref())],
        )
        .jni("Cipher.init(encrypt)")?;

        let raw_iv = env
            .call_method(&cipher, jni_str!("getIV"), jni_sig!("()[B"), &[])
            .jni("Cipher.getIV")?
            .l()
            .jni("Cipher.getIV result")?;
        let iv = JByteArray::cast_local(env, raw_iv).jni("cast Cipher.getIV result")?;
        let iv = env.convert_byte_array(iv).jni("read IV")?;

        let input = env
            .byte_array_from_slice(plaintext)
            .jni("create plaintext array")?;
        let raw_output = env
            .call_method(
                &cipher,
                jni_str!("doFinal"),
                jni_sig!("([B)[B"),
                &[JValue::Object(input.as_ref())],
            )
            .jni("Cipher.doFinal")?
            .l()
            .jni("Cipher.doFinal result")?;
        let output =
            JByteArray::cast_local(env, raw_output).jni("cast Cipher.doFinal result")?;
        let ciphertext = env
            .convert_byte_array(output)
            .jni("read ciphertext")?;

        Ok((iv, ciphertext))
    }

    /// Decrypt `ciphertext` using the IV that was stored with it.
    pub fn decrypt(iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let vm = vm()?;
        vm.attach_current_thread(|env| decrypt_in(env, iv, ciphertext))
            .map_err(|e: KeystoreError| e.0)
    }

    fn decrypt_in(
        env: &mut Env<'_>,
        iv: &[u8],
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, KeystoreError> {
        let cipher = cipher(env)?;
        let key = load_key(env)?;

        let iv_array = env
            .byte_array_from_slice(iv)
            .jni("create IV array")?;
        let spec = env
            .new_object(
                jni_str!("javax/crypto/spec/GCMParameterSpec"),
                jni_sig!("(I[B)V"),
                &[
                    JValue::Int(GCM_TAG_BITS),
                    JValue::Object(iv_array.as_ref()),
                ],
            )
            .jni("create GCMParameterSpec")?;

        let decrypt_mode = env
            .get_static_field(
                jni_str!("javax/crypto/Cipher"),
                jni_str!("DECRYPT_MODE"),
                jni_sig!("I"),
            )
            .jni("read Cipher.DECRYPT_MODE")?
            .i()
            .jni("Cipher.DECRYPT_MODE value")?;
        env.call_method(
            &cipher,
            jni_str!("init"),
            jni_sig!(
                "(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V"
            ),
            &[
                JValue::Int(decrypt_mode),
                JValue::Object(key.as_ref()),
                JValue::Object(spec.as_ref()),
            ],
        )
        .jni("Cipher.init(decrypt)")?;

        let input = env
            .byte_array_from_slice(ciphertext)
            .jni("create ciphertext array")?;
        let raw_output = env
            .call_method(
                &cipher,
                jni_str!("doFinal"),
                jni_sig!("([B)[B"),
                &[JValue::Object(input.as_ref())],
            )
            .jni("Cipher.doFinal(decrypt)")?
            .l()
            .jni("Cipher.doFinal(decrypt) result")?;
        let output =
            JByteArray::cast_local(env, raw_output).jni("cast plaintext result")?;
        env.convert_byte_array(output)
            .jni("read plaintext")
    }
}

/// Non-Android stubs so the rest of the code compiles on other targets.
#[cfg(not(target_os = "android"))]
mod android_keystore {
    pub fn encrypt(_plaintext: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
        Err("Keystore is only available on Android".into())
    }
    pub fn decrypt(_iv: &[u8], _ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Err("Keystore is only available on Android".into())
    }
}

/// Mobile `Crypto` backed by the Android Keystore.
///
/// The passphrase is ignored on purpose: the actual encryption key is
/// generated inside the hardware-backed keystore and never leaves it.
#[derive(Clone, Default)]
pub struct MobileCrypto;

impl MobileCrypto {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait(?Send)]
impl Crypto for MobileCrypto {
    async fn encrypt_nsec(
        &self,
        nsec: &str,
        npub: &str,
        _passphrase: &str,
    ) -> Result<EncryptedBlob, String> {
        let (iv, ciphertext) = android_keystore::encrypt(nsec.as_bytes())?;
        Ok(EncryptedBlob {
            npub: npub.to_string(),
            ciphertext_b64: STANDARD.encode(ciphertext),
            salt_b64: String::new(),
            iv_b64: STANDARD.encode(iv),
            iterations: 0,
        })
    }

    async fn decrypt_nsec(
        &self,
        blob: &EncryptedBlob,
        _passphrase: &str,
    ) -> Result<String, String> {
        let ciphertext = STANDARD
            .decode(&blob.ciphertext_b64)
            .map_err(|e| format!("bad ciphertext encoding: {e}"))?;
        if blob.iv_b64.is_empty() {
            return Err("saved session is missing its encryption IV".into());
        }
        let iv = STANDARD
            .decode(&blob.iv_b64)
            .map_err(|e| format!("bad IV encoding: {e}"))?;
        let plaintext = android_keystore::decrypt(&iv, &ciphertext)?;
        String::from_utf8(plaintext)
            .map_err(|e| format!("decrypted data wasn't valid utf8: {e}"))
    }
}
