//! This crate contains all shared UI for the workspace.
//!
//! It depends on `api` for Nostr business logic and exposes platform-
//! agnostic components (Hero, Navbar, shared views, NoteCard, etc.).

use dioxus::prelude::*;

pub mod components;
pub mod constants;
pub mod hero;
pub mod navbar;
pub mod views;

/// The Tailwind stylesheet shared by every platform.
///
/// Generated from `tailwind/input.css` at the workspace root into
/// `packages/ui/assets/tailwind.css`. Platform crates should render
/// [`Styles`] once at their root instead of linking the asset directly.
pub const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

/// Loads the shared Tailwind stylesheet.
///
/// Render this once at the root of every platform's `App`:
///
/// ```ignore
/// rsx! {
///     ui::Styles {}
///     Router::<Route> {}
/// }
/// ```
#[component]
pub fn Styles() -> Element {
    rsx! {
        document::Stylesheet { href: TAILWIND_CSS }
    }
}

pub use constants::{APP_DESCRIPTION, APP_NAME, APP_TITLE};
pub use components::{ArticleBody, ChapterNav, ContentEncoding, LinkPreview, Markdown, Nav, NoteCard, NotificationBell, PageMeta, QuizBlock, RichText, TypstContent};
pub use hero::Hero;
pub use navbar::Navbar;
pub use views::{Blog, CollaborationAgreements, CollaborationCommitmentForm, CommitmentsByNpub, CuratedFeedPage, Followers, Following, FollowingUsers, Home, Login, MyFeedsHome, MyListEditor, MyListHome, Post, Profile, Public, PublicBsky, PublicBskyFeed, PublicBskyFeedList, QuizHome, QuizStudyNotes, QuizUpload, QuizViewer, Thread, TypstQuizHome, TypstQuizStudyNotes, TypstQuizUpload, TypstQuizViewer, Unlock};
