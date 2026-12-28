#![allow(non_snake_case)]

mod download;
mod login;
mod storage;
use crate::document::eval;
use crate::login::WebCrypto;
use crate::storage::WebStorage;
use api::hooks::{provide_notifications, provide_profile_cache, provide_redirect_target};
use api::{provide_crypto, provide_file_saver, provide_session};
use std::sync::Arc;
use ui::constants::{APP_DESCRIPTION, APP_TITLE};
use ui::{
    CollaborationAgreements, CollaborationCommitmentForm, CommitmentsByNpub, CuratedFeedPage,
    Followers, Following, FollowingUsers, Home, Login, MyFeedsHome, MyListEditor, MyListHome, Nav,
    PageMeta, Post, Profile, Public, PublicBsky, PublicBskyFeed, PublicBskyFeedList, QuizHome,
    QuizStudyNotes, QuizUpload, QuizViewer, Thread, TypstQuizHome, TypstQuizStudyNotes,
    TypstQuizUpload, TypstQuizViewer, Unlock,
};

use dioxus::prelude::*;
use dioxus_logger::tracing::Level;

fn main() {
    dioxus_logger::init(Level::DEBUG).expect("logger failed to init");
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let theme = use_signal(|| "dark".to_string());

    use_context_provider(|| theme);
    provide_session(WebStorage::new());
    provide_crypto(Arc::new(WebCrypto::new()));
    provide_file_saver(Arc::new(download::WebFileSaver::new()));
    provide_profile_cache();
    provide_redirect_target();
    provide_notifications();

    // Update the HTML class via JS when theme changes
    use_effect(move || {
        let mode = theme.read().clone();
        spawn(async move {
            let js = format!(
                "document.documentElement.classList.toggle('dark', {});",
                if mode == "dark" { "true" } else { "false" }
            );
            eval(&js);
        });
    });

    use_effect(|| {
        eval("document.body.classList.add('bg-white', 'dark:bg-gray-900');");
    });
    rsx! {
        PageMeta {
            title: APP_TITLE.to_string(),
            description: APP_DESCRIPTION.to_string(),
            image: format!("og-image.jpg"),

        }
        ui::Styles {}
        document::Title { "BlueNostr" }
        Router::<Route> {}
    }
}

#[derive(Routable, Clone, PartialEq)]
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

#[component]
fn Layout() -> Element {
    rsx! {
        div { class: "min-h-screen bg-white dark:bg-gray-950 text-gray-900 dark:text-gray-100 font-sans antialiased",
            Nav {}
            Outlet::<Route> {}
        }
    }
}

/// Web wrapper around the shared `Unlock` view that supplies the Web
/// Crypto implementation.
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

#[component]
pub fn ThemeToggleButton() -> Element {
    let mut theme = use_context::<Signal<String>>();

    let toggle = move |_| {
        theme.set(if theme() == "light" {
            "dark".into()
        } else {
            "light".into()
        });
    };

    rsx! {
        button { onclick: toggle, class: "px-3 text-gray-800 dark:text-gray-100",
            if theme() == "light" {
                "🌙 Dark"
            } else {
                "☀️ Light"
            }
        }
    }
}
