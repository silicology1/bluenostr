use dioxus::prelude::*;

/// Shared blog view.
///
/// `id` is the current blog post number. `prev_path` and `next_path` are the
/// URL paths for the previous/next navigation links, provided by the platform
/// so this component stays independent of any platform-specific `Route` enum.
#[component]
pub fn Blog(
    id: i32,
    #[props(default = None)] prev_path: Option<String>,
    #[props(default = None)] next_path: Option<String>,
) -> Element {
    rsx! {
        document::Link { rel: "stylesheet", href: asset!("/assets/blog.css") }

        div {
            id: "blog",

            // Content
            h1 { "This is blog #{id}!" }
            p { "In blog #{id}, we show how the Dioxus router works and how URL parameters can be passed as props to our route components." }

            // Navigation links
            div {
                class: "blog-nav",
                if let Some(path) = prev_path {
                    Link { to: path, "Previous" }
                }
                span { " <---> " }
                if let Some(path) = next_path {
                    Link { to: path, "Next" }
                }
            }
        }
    }
}
