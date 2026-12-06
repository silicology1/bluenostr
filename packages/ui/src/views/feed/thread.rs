#![allow(non_snake_case)]

use dioxus::prelude::*;
use nostr_sdk::prelude::*;
use std::collections::HashMap;
use std::time::Duration;

use api::hooks::{use_encrypted_blob, use_session, Session, SessionHandle};
use crate::components::NoteCard;

const MAX_VISIBLE_DEPTH: usize = 2;
const MAX_VISIBLE_SIBLINGS: usize = 3;
const MAX_TREE_DEPTH: usize = 64;
const INDENT_PER_LEVEL_PX: usize = 8;
const MAX_INDENT_LEVELS: usize = 4;

#[derive(Clone, PartialEq)]
struct NoteData {
    id: String,
    author_hex: String,
    content: String,
    created_at: u64,
}

#[derive(Clone, PartialEq)]
struct ThreadNode {
    note: NoteData,
    children: Vec<ThreadNode>,
}

fn parent_id_of(tags: &Tags) -> Option<String> {
    let e_tags: Vec<Vec<String>> = tags
        .iter()
        .map(|t| t.clone().to_vec())
        .filter(|v| v.first().map(|k| k == "e").unwrap_or(false))
        .collect();

    if let Some(t) = e_tags
        .iter()
        .find(|v| v.get(3).map(|m| m == "reply").unwrap_or(false))
    {
        return t.get(1).cloned();
    }
    if let Some(t) = e_tags
        .iter()
        .find(|v| v.get(3).map(|m| m == "root").unwrap_or(false))
    {
        return t.get(1).cloned();
    }
    e_tags.last().and_then(|v| v.get(1).cloned())
}

fn root_id_of(tags: &Tags) -> Option<String> {
    let e_tags: Vec<Vec<String>> = tags
        .iter()
        .map(|t| t.clone().to_vec())
        .filter(|v| v.first().map(|k| k == "e").unwrap_or(false))
        .collect();

    if let Some(t) = e_tags
        .iter()
        .find(|v| v.get(3).map(|m| m == "root").unwrap_or(false))
    {
        return t.get(1).cloned();
    }
    e_tags.first().and_then(|v| v.get(1).cloned())
}

fn build_tree(
    parent_id: &str,
    by_parent: &HashMap<String, Vec<String>>,
    by_id: &HashMap<String, NoteData>,
    depth_guard: usize,
) -> Vec<ThreadNode> {
    if depth_guard == 0 {
        return Vec::new();
    }
    let Some(child_ids) = by_parent.get(parent_id) else {
        return Vec::new();
    };
    let mut nodes: Vec<ThreadNode> = child_ids
        .iter()
        .filter_map(|cid| {
            by_id.get(cid).map(|note| ThreadNode {
                note: note.clone(),
                children: build_tree(cid, by_parent, by_id, depth_guard - 1),
            })
        })
        .collect();
    nodes.sort_by_key(|n| n.note.created_at);
    nodes
}

/// Shared Thread view — works on web, desktop, and mobile.
#[component]
pub fn Thread(id: String) -> Element {
    let session_data = use_session();
    let nav = use_navigator();
    let encrypted_blob = use_encrypted_blob();

    use_effect(move || {
        if session_data().is_none() {
            nav.push("/login");
        }
    });

    if session_data().is_none() {
        return rsx! { div { class: "text-gray-500 dark:text-gray-400 text-center py-8", "Redirecting..." } };
    }

    let session = use_resource(move || {
        let data = session_data();
        async move {
            match data {
                Some(session_data) => Session::new(&session_data.nsec)
                    .await
                    .ok()
                    .map(SessionHandle::from),
                None => None,
            }
        }
    });

    let mut root = use_signal(|| Option::<NoteData>::None);
    let mut reply_tree: Signal<Vec<ThreadNode>> = use_signal(Vec::new);
    let mut reply_total = use_signal(|| 0usize);
    let mut loading = use_signal(|| true);
    let mut status = use_signal(|| Option::<String>::None);
    let mut reply_text = use_signal(String::new);
    let mut posting = use_signal(|| false);
    let mut active_target = use_signal(|| id.clone());
    let mut active_target_author = use_signal(String::new);
    let mut thread_root_id: Signal<Option<String>> = use_signal(|| None);

    let load = use_callback(move |note_id: String| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        loading.set(true);
        status.set(None);
        spawn(async move {
            let Ok(event_id) = EventId::from_hex(&note_id) else {
                status.set(Some("That doesn't look like a valid note id.".to_string()));
                loading.set(false);
                return;
            };

            let root_filter = Filter::new().id(event_id);
            match session
                .0
                .client
                .fetch_events(root_filter, Duration::from_secs(10))
                .await
            {
                Ok(events) => {
                    let event = events.into_iter().next();

                    let true_root = event
                        .as_ref()
                        .and_then(|e| root_id_of(&e.tags))
                        .filter(|rid| rid != &note_id);
                    thread_root_id.set(true_root);

                    let fetched_root = event.map(|e| NoteData {
                        id: e.id.to_hex(),
                        author_hex: e.pubkey.to_hex(),
                        content: e.content.clone(),
                        created_at: e.created_at.as_secs(),
                    });
                    if active_target.peek().as_str() == note_id {
                        if let Some(root_note) = &fetched_root {
                            active_target_author.set(root_note.author_hex.clone());
                        }
                    }
                    root.set(fetched_root);
                }
                Err(e) => status.set(Some(format!("Couldn't load note: {e}"))),
            }

            let reply_filter = Filter::new()
                .kind(Kind::TextNote)
                .event(event_id)
                .limit(500);
            match session
                .0
                .client
                .fetch_events(reply_filter, Duration::from_secs(10))
                .await
            {
                Ok(events) => {
                    let mut by_id: HashMap<String, NoteData> = HashMap::new();
                    let mut by_parent: HashMap<String, Vec<String>> = HashMap::new();

                    for e in events.iter() {
                        let event_id_hex = e.id.to_hex();
                        let parent = parent_id_of(&e.tags).unwrap_or_else(|| note_id.clone());
                        by_parent
                            .entry(parent)
                            .or_default()
                            .push(event_id_hex.clone());
                        by_id.insert(
                            event_id_hex.clone(),
                            NoteData {
                                id: event_id_hex,
                                author_hex: e.pubkey.to_hex(),
                                content: e.content.clone(),
                                created_at: e.created_at.as_secs(),
                            },
                        );
                    }

                    reply_total.set(by_id.len());
                    reply_tree.set(build_tree(&note_id, &by_parent, &by_id, MAX_TREE_DEPTH));
                }
                Err(e) => status.set(Some(format!("Couldn't load replies: {e}"))),
            }
            loading.set(false);
        });
    });

    let id_for_effect = id.clone();
    use_effect(move || {
        let id = id_for_effect.clone();
        root.set(None);
        reply_tree.set(Vec::new());
        reply_total.set(0);
        reply_text.set(String::new());
        active_target.set(id.clone());
        active_target_author.set(String::new());
        thread_root_id.set(None);
        load(id);
    });

    let root_id_string = id.clone();
    let on_post_reply = use_callback(move |()| {
        let Some(session) = session.peek().clone().flatten() else {
            return;
        };
        let text = reply_text().trim().to_string();
        if text.is_empty() {
            return;
        }
        let target = active_target();
        let Ok(root_event_id) = EventId::from_hex(&root_id_string) else {
            return;
        };
        let is_root = target == root_id_string;
        let parent_event_id = if is_root {
            None
        } else {
            EventId::from_hex(&target).ok()
        };
        let reset_target = root_id_string.clone();
        let root_note_snapshot = root.peek().clone();
        let parent_author_snapshot = active_target_author.peek().clone();

        posting.set(true);
        spawn(async move {
            let mut builder = EventBuilder::new(Kind::TextNote, text);

            let root_tag = match Tag::parse(["e", &root_event_id.to_hex(), "", "root"]) {
                Ok(tag) => tag,
                Err(e) => {
                    status.set(Some(format!("Couldn't build reply: {e}")));
                    posting.set(false);
                    return;
                }
            };
            builder = builder.tag(root_tag);

            let mut notify_hex: Vec<String> = Vec::new();
            if let Some(root_note) = &root_note_snapshot {
                notify_hex.push(root_note.author_hex.clone());
            }
            if !parent_author_snapshot.is_empty() && !notify_hex.contains(&parent_author_snapshot) {
                notify_hex.push(parent_author_snapshot.clone());
            }
            for hex in notify_hex {
                match PublicKey::from_hex(&hex) {
                    Ok(pk) => builder = builder.tag(Tag::public_key(pk)),
                    Err(e) => {
                        status.set(Some(format!("Couldn't build reply: {e}")));
                        posting.set(false);
                        return;
                    }
                }
            }

            if let Some(parent_event_id) = parent_event_id {
                match Tag::parse(["e", &parent_event_id.to_hex(), "", "reply"]) {
                    Ok(tag) => builder = builder.tag(tag),
                    Err(e) => {
                        status.set(Some(format!("Couldn't build reply: {e}")));
                        posting.set(false);
                        return;
                    }
                }
            }

            match builder.sign_with_keys(&session.0.keys) {
                Ok(event) => match session.0.client.send_event(&event).await {
                    Ok(_) => {
                        reply_text.set(String::new());
                        active_target.set(reset_target.clone());
                        active_target_author
                            .set(root_note_snapshot.map(|n| n.author_hex).unwrap_or_default());
                        load(reset_target);
                    }
                    Err(e) => status.set(Some(format!("Couldn't publish reply: {e}"))),
                },
                Err(e) => status.set(Some(format!("Couldn't sign reply: {e}"))),
            }
            posting.set(false);
        });
    });

    let session_for_cards = session.peek().clone().flatten();
    let root_id_for_toggle = id.clone();
    let root_id_for_composer = id.clone();

    rsx! {
        div { class: "max-w-2xl mx-auto px-4 py-8",
            button {
                class: "text-xs text-purple-600 dark:text-purple-400 hover:text-purple-500 mb-4",
                onclick: move |_| { nav.go_back(); },
                "← Back"
            }

            if let Some(msg) = status() {
                div { class: "mb-4 text-sm text-purple-700 dark:text-purple-300 bg-purple-50 dark:bg-purple-950 border border-purple-200 dark:border-purple-900 rounded-lg p-3",
                    "{msg}"
                }
            }

            if let Some(true_root_id) = thread_root_id() {
                Link { to: format!("/note/{true_root_id}"), class: "inline-block text-xs text-purple-600 dark:text-purple-400 hover:text-purple-500 hover:underline mb-3",
                    "↑ View full thread"
                }
            }

            if let Some(note) = root() {
                NoteCard {
                    id: note.id.clone(),
                    author_hex: note.author_hex.clone(),
                    content: note.content.clone(),
                    created_at: note.created_at,
                    session: session_for_cards.clone(),
                    clickable: false,
                    on_reply: {
                        let note_author = note.author_hex.clone();
                        move |_| {
                            if active_target() == root_id_for_toggle {
                                active_target.set(String::new());
                                active_target_author.set(String::new());
                            } else {
                                active_target.set(root_id_for_toggle.clone());
                                active_target_author.set(note_author.clone());
                                reply_text.set(String::new());
                            }
                        }
                    },
                }
            } else if loading() {
                p { class: "text-sm text-gray-500 dark:text-gray-500", "Loading..." }
            }

            if active_target() == root_id_for_composer || active_target().is_empty() {
                ReplyComposer {
                    reply_text: reply_text,
                    posting: posting,
                    on_submit: move |_| on_post_reply(()),
                    on_cancel: None,
                }
            }

            h2 { class: "text-sm font-medium text-gray-500 dark:text-gray-400 uppercase tracking-wide mb-3 mt-4",
                "Replies ({reply_total()})"
            }
            div { class: "space-y-1 pb-8",
                if reply_tree().is_empty() && !loading() {
                    p { class: "text-sm text-gray-500 dark:text-gray-500", "No replies yet." }
                }
                RepliesList {
                    nodes: reply_tree(),
                    depth: 0,
                    session: session_for_cards.clone(),
                    active_target: active_target,
                    active_target_author: active_target_author,
                    reply_text: reply_text,
                    posting: posting,
                    on_post_reply: on_post_reply,
                }
            }
        }
    }
}

#[component]
fn ReplyComposer(
    reply_text: Signal<String>,
    posting: Signal<bool>,
    on_submit: EventHandler<()>,
    #[props(default)] on_cancel: Option<EventHandler<()>>,
) -> Element {
    rsx! {
        div { class: "bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-800 rounded-xl p-2.5 my-1",
            textarea {
                class: "w-full bg-gray-50 dark:bg-gray-800 border border-gray-300 dark:border-gray-700 text-gray-900 dark:text-gray-100 rounded-lg px-3 py-2 text-sm resize-none focus:outline-none focus:ring-2 focus:ring-purple-600",
                rows: "2",
                placeholder: "Write a reply...",
                value: "{reply_text}",
                oninput: move |e| reply_text.set(e.value()),
            }
            div { class: "flex justify-end gap-2 mt-1.5",
                if let Some(cancel) = on_cancel {
                    button {
                        class: "text-xs text-gray-500 dark:text-gray-400 hover:text-gray-700 dark:hover:text-gray-200 px-3 py-1.5",
                        onclick: move |_| cancel.call(()),
                        "Cancel"
                    }
                }
                button {
                    class: "bg-purple-600 hover:bg-purple-500 disabled:opacity-50 disabled:cursor-not-allowed text-white rounded-lg px-4 py-1.5 text-sm font-medium transition-colors",
                    disabled: posting() || reply_text().trim().is_empty(),
                    onclick: move |_| on_submit.call(()),
                    if posting() { "Replying..." } else { "Reply" }
                }
            }
        }
    }
}

#[component]
fn RepliesList(
    nodes: Vec<ThreadNode>,
    depth: usize,
    session: Option<SessionHandle>,
    active_target: Signal<String>,
    active_target_author: Signal<String>,
    reply_text: Signal<String>,
    posting: Signal<bool>,
    on_post_reply: EventHandler<()>,
) -> Element {
    let mut show_all = use_signal(|| false);
    let total = nodes.len();
    let visible = if show_all() || total <= MAX_VISIBLE_SIBLINGS {
        total
    } else {
        MAX_VISIBLE_SIBLINGS
    };
    let hidden = total - visible;
    let more_label = if hidden == 1 {
        "Show 1 more reply".to_string()
    } else {
        format!("Show {hidden} more replies")
    };

    rsx! {
        div { class: "space-y-1",
            for node in nodes.into_iter().take(visible) {
                ReplyNodeView {
                    key: "{node.note.id}",
                    node: node,
                    depth: depth,
                    session: session.clone(),
                    active_target: active_target,
                    active_target_author: active_target_author,
                    reply_text: reply_text,
                    posting: posting,
                    on_post_reply: on_post_reply,
                }
            }
            if hidden > 0 {
                button {
                    class: "text-xs text-purple-600 dark:text-purple-400 hover:text-purple-500 pl-1",
                    onclick: move |_| show_all.set(true),
                    "{more_label}"
                }
            }
        }
    }
}

#[component]
fn ReplyNodeView(
    node: ThreadNode,
    depth: usize,
    session: Option<SessionHandle>,
    active_target: Signal<String>,
    active_target_author: Signal<String>,
    reply_text: Signal<String>,
    posting: Signal<bool>,
    on_post_reply: EventHandler<()>,
) -> Element {
    let mut expanded = use_signal(|| false);
    let has_children = !node.children.is_empty();
    let collapsed = has_children && depth >= MAX_VISIBLE_DEPTH && !expanded();
    let note_id = node.note.id.clone();
    let note_author = node.note.author_hex.clone();
    let indent: usize = if depth < MAX_INDENT_LEVELS {
        INDENT_PER_LEVEL_PX
    } else {
        0
    };
    let expand_label = if node.children.len() == 1 {
        "Show 1 more reply".to_string()
    } else {
        format!("Show {} more replies", node.children.len())
    };

    rsx! {
        div {
            style: "margin-left: {indent}px;",
            class: "border-l-2 border-gray-100 dark:border-gray-800 pl-2",

            NoteCard {
                id: node.note.id.clone(),
                author_hex: node.note.author_hex.clone(),
                content: node.note.content.clone(),
                created_at: node.note.created_at,
                session: session.clone(),
                clickable: false,
                on_reply: {
                    let target_id = note_id.clone();
                    let target_author = note_author.clone();
                    move |_| {
                        if active_target() == target_id {
                            active_target.set(String::new());
                            active_target_author.set(String::new());
                        } else {
                            active_target.set(target_id.clone());
                            active_target_author.set(target_author.clone());
                            reply_text.set(String::new());
                        }
                    }
                },
            }

            if active_target() == note_id {
                ReplyComposer {
                    reply_text: reply_text,
                    posting: posting,
                    on_submit: move |_| on_post_reply.call(()),
                    on_cancel: move |_| {
                        active_target.set(String::new());
                        active_target_author.set(String::new());
                    },
                }
            }

            if has_children {
                if collapsed {
                    button {
                        class: "text-xs text-purple-600 dark:text-purple-400 hover:text-purple-500 mt-0.5 mb-1",
                        onclick: move |_| expanded.set(true),
                        "{expand_label}"
                    }
                } else {
                    div { class: "mt-1",
                        RepliesList {
                            nodes: node.children.clone(),
                            depth: depth + 1,
                            session: session.clone(),
                            active_target: active_target,
                            active_target_author: active_target_author,
                            reply_text: reply_text,
                            posting: posting,
                            on_post_reply: on_post_reply,
                        }
                    }
                }
            }
        }
    }
}
