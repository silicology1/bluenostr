use std::sync::Arc;

use dioxus::prelude::*;

use api::hooks::{provide_notifications, provide_profile_cache, provide_redirect_target};
use api::{provide_crypto, provide_file_saver, provide_session};
use ui::{
    CollaborationAgreements, CollaborationCommitmentForm, CommitmentsByNpub, CuratedFeedPage,
    Followers, Following, FollowingUsers, Home, Login, MyFeedsHome, MyListEditor, MyListHome, Nav,
    Post, Profile, Public, PublicBsky, PublicBskyFeed, PublicBskyFeedList, QuizHome, QuizStudyNotes, QuizUpload,
    QuizViewer, Styles, Thread, TypstQuizHome, TypstQuizStudyNotes, TypstQuizUpload, TypstQuizViewer,
    Unlock,
};

mod download;
mod login;
mod storage;

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
enum Route {
    #[layout(Layout)]
        #[route("/")]
        Home {},
        #[route("/public")]
        Public {},
        #[route("/following")]
        Following {},
        #[route("/post")]
        Post {},
        #[route("/login")]
        Login {},
        #[route("/unlock")]
        UnlockPage {},
        #[route("/note/:id")]
        Thread { id: String },
        #[route("/profile/:npub")]
        Profile { npub: String },
        #[route("/profile/:npub/followers")]
        Followers { npub: String },
        #[route("/profile/:npub/following")]
        FollowingUsers { npub: String },
        #[route("/lists")]
        MyListHome {},
        #[route("/lists/:keyword")]
        MyListEditor { keyword: String },
        #[route("/feeds")]
        MyFeedsHome {},
        #[route("/list/:creator_npub/:keyword")]
        CuratedFeedPage { creator_npub: String, keyword: String },
        #[route("/collaboration-commitments")]
        CollaborationCommitmentForm {},
        #[route("/collaboration-agreements")]
        CollaborationAgreements {},
        #[route("/commitments/:npub")]
        CommitmentsByNpub { npub: String },
        #[route("/public-bsky-feed")]
        PublicBsky {},
        #[route("/public-bsky-feed/:handle/:rkey")]
        PublicBskyFeed { handle: String, rkey: String },
        #[route("/public-bsky-feeds")]
        PublicBskyFeedList {},
        #[route("/quiz/upload")]
        QuizUpload {},
        #[route("/quizzes")]
        QuizHome {},
        #[route("/quiz/:npub/:slug")]
        QuizViewer { npub: String, slug: String },
        #[route("/quiz/:npub/:slug/study-notes")]
        QuizStudyNotes { npub: String, slug: String },
        #[route("/typst-quiz/upload")]
        TypstQuizUpload {},
        #[route("/typst-quizzes")]
        TypstQuizHome {},
        #[route("/typst-quiz/:npub/:slug")]
        TypstQuizViewer { npub: String, slug: String },
        #[route("/typst-quiz/:npub/:slug/study-notes")]
        TypstQuizStudyNotes { npub: String, slug: String },
}

fn main() {
    // rustls is compiled with both the `ring` (nostr-sdk's websocket stack)
    // and `aws-lc-rs` (reqwest) providers, which means it cannot pick a
    // default on its own and panics on the first TLS connection. Choose one
    // explicitly before anything opens a relay or HTTPS connection.
    let _ = rustls::crypto::ring::default_provider().install_default();

    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let theme = use_signal(|| "dark".to_string());
    use_context_provider(|| theme);

    provide_session(storage::MobileStorage::new());
    provide_crypto(Arc::new(login::MobileCrypto::new()));
    provide_file_saver(Arc::new(download::MobileFileSaver::new()));
    provide_profile_cache();
    provide_redirect_target();
    provide_notifications();

    rsx! {
        Styles {}
        Router::<Route> {}
    }
}

#[component]
fn Layout() -> Element {
    rsx! {
        div { class: "min-h-screen bg-white dark:bg-gray-950 text-gray-900 dark:text-gray-100 font-sans antialiased",
            Nav {}
            Outlet::<Route> {}
        }
    }
}

/// Mobile wrapper around the shared `Unlock` view that supplies the
/// Android Keystore `Crypto` implementation.
#[component]
fn UnlockPage() -> Element {
    let session = api::use_session();
    let encrypted_blob = api::use_encrypted_blob();
    let crypto = api::use_crypto();

    rsx! {
        Unlock {
            on_unlock_passphrase: move |passphrase: String| {
                let crypto = crypto.clone();
                spawn(async move {
                    let _ = api::unlock_session(session, encrypted_blob, crypto, &passphrase)
                        .await;
                });
            },
        }
    }
}
