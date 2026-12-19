use dioxus::prelude::*;
use dioxus_logger::tracing::error;
use nostr_sdk::prelude::*;
use std::rc::Rc;
use std::sync::Arc;

use crate::{Crypto, Storage};

/// The key under which the encrypted session blob is persisted.
const ENCRYPTED_SESSION_KEY: &str = "encrypted_session";

/// The unlocked, in-memory-only session data. This type is intentionally
/// never serialized to storage — that's the entire point.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionData {
    pub nsec: String,
    pub npub: String,
}

pub enum AuthRedirect {
    Unlock,
    Login,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub keys: Keys,
    pub client: Client,
}

impl Session {
    pub async fn new(nsec: &str) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let keys = Keys::parse(nsec)?;
        let client = Client::new(keys.clone());
        let relays = [
            "wss://relay.damus.io",
            "wss://offchain.pub",
            "wss://nos.lol",
            "wss://purplepag.es",
            "wss://relay.primal.net",
            "wss://relay.snort.social",
            "wss://nostr.bitcoiner.social",
            "wss://nostr.mom",
            "wss://relay.nostr.info",
            "wss://relay.nos.social",
            "wss://purplerelay.com",
        ];
        for relay in relays {
            let _ = client.add_relay(relay).await;
        }
        client.connect().await;
        Ok(Self { keys, client })
    }
}

#[derive(Clone)]
pub struct SessionHandle(pub Rc<Session>);

impl PartialEq for SessionHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl From<Session> for SessionHandle {
    fn from(session: Session) -> Self {
        SessionHandle(Rc::new(session))
    }
}

/// Reads the persisted encrypted blob from storage.
fn read_blob_from_storage<S: Storage>(storage: &S) -> Option<crate::EncryptedBlob> {
    let raw = storage.get(ENCRYPTED_SESSION_KEY)?;
    serde_json::from_str(&raw)
        .map_err(|e| {
            dioxus_logger::tracing::error!("failed to deserialize encrypted session: {e}");
        })
        .ok()
}

/// Writes the persisted encrypted blob to storage.
fn write_blob_to_storage<S: Storage>(storage: &S, blob: &Option<crate::EncryptedBlob>) {
    match blob {
        Some(b) => match serde_json::to_string(b) {
            Ok(json) => storage.set(ENCRYPTED_SESSION_KEY, &json),
            Err(e) => dioxus_logger::tracing::error!("failed to serialize encrypted session: {e}"),
        },
        None => storage.remove(ENCRYPTED_SESSION_KEY),
    }
}

/// Call once at the app root. Registers the session and encrypted-blob
/// signals and loads any persisted blob from storage.
pub fn provide_session<S: Storage>(storage: S) {
    let storage: Arc<dyn Storage> = Arc::new(storage);
    use_context_provider(|| Signal::new(Option::<SessionData>::None));
    use_context_provider(|| Signal::new(read_blob_from_storage(&storage)));
    use_context_provider(|| storage);
}

/// The platform storage implementation registered by `provide_session`.
pub fn use_storage() -> Arc<dyn Storage> {
    use_context::<Arc<dyn Storage>>()
}

pub fn use_session() -> Signal<Option<SessionData>> {
    use_context::<Signal<Option<SessionData>>>()
}

pub fn use_encrypted_blob() -> Signal<Option<crate::EncryptedBlob>> {
    use_context::<Signal<Option<crate::EncryptedBlob>>>()
}

/// True if there's a persisted (locked) session waiting for a passphrase,
/// with nothing currently unlocked in memory. Drives the "Unlock" screen.
pub fn has_locked_session(
    session: Signal<Option<SessionData>>,
    encrypted_blob: Signal<Option<crate::EncryptedBlob>>,
) -> bool {
    session().is_none() && encrypted_blob().is_some()
}

/// First-time login / account creation: encrypts `nsec` under
/// `passphrase`, persists only the ciphertext, and unlocks the session
/// in memory immediately so the user doesn't have to re-enter anything
/// this run.
pub async fn create_encrypted_session(
    mut session: Signal<Option<SessionData>>,
    mut encrypted_blob: Signal<Option<crate::EncryptedBlob>>,
    crypto: Arc<dyn Crypto>,
    nsec: String,
    npub: String,
    passphrase: &str,
) -> std::result::Result<(), String> {
    let blob = crypto.encrypt_nsec(&nsec, &npub, passphrase).await?;
    encrypted_blob.set(Some(blob.clone()));
    session.set(Some(SessionData { nsec, npub }));
    Ok(())
}

/// Returning-user flow: decrypts the persisted blob with `passphrase`
/// and, on success, unlocks the session in memory.
pub async fn unlock_session(
    mut session: Signal<Option<SessionData>>,
    encrypted_blob: Signal<Option<crate::EncryptedBlob>>,
    crypto: Arc<dyn Crypto>,
    passphrase: &str,
) -> std::result::Result<(), String> {
    let blob = encrypted_blob().ok_or("No saved session to unlock.")?;
    let nsec = crypto.decrypt_nsec(&blob, passphrase).await?;
    session.set(Some(SessionData {
        npub: blob.npub.clone(),
        nsec,
    }));
    Ok(())
}

/// Clears the in-memory session only — the encrypted blob stays in
/// storage so the user can unlock again with their passphrase. This is
/// "lock", the everyday action; it's what a reload effectively does too.
pub fn lock_session(mut session: Signal<Option<SessionData>>) {
    session.set(None);
}

/// Full logout: wipes both the in-memory session and the persisted
/// encrypted blob. There's no getting back in without the original nsec.
pub fn logout(
    mut session: Signal<Option<SessionData>>,
    mut encrypted_blob: Signal<Option<crate::EncryptedBlob>>,
    storage: Arc<dyn Storage>,
) {
    session.set(None);
    encrypted_blob.set(None);
    write_blob_to_storage(&storage, &None);
}

pub fn auth_redirect(
    session: Signal<Option<SessionData>>,
    encrypted_blob: Signal<Option<crate::EncryptedBlob>>,
) -> AuthRedirect {
    if has_locked_session(session, encrypted_blob) {
        AuthRedirect::Unlock
    } else {
        AuthRedirect::Login
    }
}

pub fn provide_redirect_target() {
    use_context_provider(|| Signal::new(Option::<String>::None));
}

pub fn use_redirect_target() -> Signal<Option<String>> {
    use_context::<Signal<Option<String>>>()
}

pub fn auth_redirect_with_target(
    session: Signal<Option<SessionData>>,
    encrypted_blob: Signal<Option<crate::EncryptedBlob>>,
    mut redirect_target: Signal<Option<String>>,
    current_path: String,
) -> AuthRedirect {
    redirect_target.set(Some(current_path));
    auth_redirect(session, encrypted_blob)
}
