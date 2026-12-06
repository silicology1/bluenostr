use dioxus::prelude::*;
use nostr_sdk::prelude::*;
use std::collections::HashMap;
use std::time::Duration;

use crate::hooks::Session;

/// Cached profile info (kind:0 metadata) for a pubkey, keyed by hex pubkey.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileInfo {
    pub name: String,
    pub npub: String,
    pub picture: Option<String>,
    pub about: Option<String>,
}

pub type ProfileCache = Signal<HashMap<String, ProfileInfo>>;

/// Call once at the app root (alongside `provide_session`) to make a shared
/// profile cache available to every descendant via `use_profile_cache`. This
/// means the same author's name/avatar is only fetched once no matter how
/// many notes of theirs show up across the app.
pub fn provide_profile_cache() {
    use_context_provider(|| Signal::new(HashMap::<String, ProfileInfo>::new()));
}

pub fn use_profile_cache() -> ProfileCache {
    use_context::<ProfileCache>()
}

fn shorten(s: &str) -> String {
    if s.len() <= 16 {
        s.to_string()
    } else {
        format!("{}…{}", &s[..8], &s[s.len() - 6..])
    }
}

fn fallback_profile(pubkey_hex: &str) -> ProfileInfo {
    let npub = PublicKey::from_hex(pubkey_hex)
        .map(|pk| pk.to_bech32().unwrap_or_default())
        .unwrap_or_else(|_| pubkey_hex.to_string());
    ProfileInfo {
        name: shorten(&npub),
        npub,
        picture: None,
        about: None,
    }
}

/// Ensures profile metadata for `pubkey_hex` is present in `cache`,
/// fetching kind:0 metadata from relays if we haven't already.
pub async fn ensure_profile(
    session: &Session,
    pubkey_hex: &str,
    mut cache: ProfileCache,
) {
    if !cache.peek().contains_key(pubkey_hex) {
        cache
            .write()
            .insert(pubkey_hex.to_string(), fallback_profile(pubkey_hex));
    }

    let Ok(pubkey) = PublicKey::from_hex(pubkey_hex) else {
        return;
    };
    let filter = Filter::new().author(pubkey).kind(Kind::Metadata).limit(1);

    if let Ok(events) = session
        .client
        .fetch_events(filter, Duration::from_secs(8))
        .await
    {
        if let Some(event) = events.into_iter().max_by_key(|e| e.created_at) {
            if let Ok(meta) = Metadata::from_json(&event.content) {
                let fallback = fallback_profile(pubkey_hex);
                let name = meta
                    .display_name
                    .filter(|s| !s.is_empty())
                    .or_else(|| meta.name.clone().filter(|s| !s.is_empty()))
                    .unwrap_or(fallback.name);
                cache.write().insert(
                    pubkey_hex.to_string(),
                    ProfileInfo {
                        name,
                        npub: fallback.npub,
                        picture: meta.picture,
                        about: meta.about.filter(|s| !s.is_empty()),
                    },
                );
            }
        }
    }
}

/// Publishes updated kind:0 profile metadata (name, about, picture) for the
/// current session's identity, and immediately updates the local cache.
pub async fn publish_profile(
    session: &Session,
    name: &str,
    about: &str,
    picture: &str,
    mut cache: ProfileCache,
) -> std::result::Result<(), String> {
    let name = name.trim();
    let about = about.trim();
    let picture = picture.trim();

    let mut metadata = Metadata::new();
    if !name.is_empty() {
        metadata = metadata.name(name);
    }
    if !about.is_empty() {
        metadata = metadata.about(about);
    }
    if !picture.is_empty() {
        let url = Url::parse(picture).map_err(|e| format!("Invalid avatar URL: {e}"))?;
        metadata = metadata.picture(url);
    }

    let event = EventBuilder::metadata(&metadata)
        .sign_with_keys(&session.keys)
        .map_err(|e| format!("Couldn't sign profile: {e}"))?;

    session
        .client
        .send_event(&event)
        .await
        .map_err(|e| format!("Couldn't publish profile: {e}"))?;

    let pubkey_hex = session.keys.public_key().to_hex();
    let fallback = fallback_profile(&pubkey_hex);
    cache.write().insert(
        pubkey_hex,
        ProfileInfo {
            name: if name.is_empty() {
                fallback.name
            } else {
                name.to_string()
            },
            npub: fallback.npub,
            picture: if picture.is_empty() {
                None
            } else {
                Some(picture.to_string())
            },
            about: if about.is_empty() {
                None
            } else {
                Some(about.to_string())
            },
        },
    );

    Ok(())
}
