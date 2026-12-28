//! A game's pictures: the gallery on its page, the form that adds to it,
//! and the queue of those that wait for staff.

use crate::app::components::{ConfirmButton, ErrorLine, error_text};
use crate::app::fns::*;
use crate::app::use_session;
use crate::model::{ImageInfo, ImageKind, ModImage};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use leptos::web_sys::FormData;
use leptos_router::components::A;

pub type Upload = Action<FormData, Result<ImageAdded, ServerFnError>>;

pub fn upload_action() -> Upload {
    Action::new_local(|data: &FormData| upload_image(data.clone().into()))
}

/// A thumbnail that opens the whole picture in a tab of its own.
#[component]
pub fn Shot(image: ImageInfo, #[prop(into)] alt: String) -> impl IntoView {
    view! {
        <a class=format!("shot shot-{}", image.kind.as_str()) href=image.url target="_blank" rel="noopener" title=format!("{}x{}", image.width, image.height)>
            <img src=image.thumb_url alt=alt loading="lazy" />
        </a>
    }
}

/// Staff's button that takes a shown picture back to those that wait.
#[component]
pub fn HideShot(id: i64, action: ServerAction<ApproveImage>) -> impl IntoView {
    let session = use_session();
    move || {
        session.is_staff().then(|| {
            view! {
                <ActionForm action attr:class="inline">
                    <input type="hidden" name="id" value=id.to_string() />
                    <input type="hidden" name="approved" value="false" />
                    <ConfirmButton
                        label="Hide"
                        question="Hide this picture from visitors? It goes back to those that wait for a moderator.".to_string()
                    />
                </ActionForm>
            }
        })
    }
}

#[component]
pub fn Gallery(name: String, screenshots: Vec<ImageInfo>, hide: ServerAction<ApproveImage>) -> impl IntoView {
    if screenshots.is_empty() {
        return view! { <p class="muted">"No screenshots yet."</p> }.into_any();
    }
    view! {
        <ul class="gallery" role="list">
            {screenshots
                .into_iter()
                .enumerate()
                .map(|(n, image)| {
                    let id = image.id;
                    view! {
                        <li>
                            <Shot image alt=format!("{name}, screenshot {}", n + 1) />
                            <HideShot id action=hide />
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
    .into_any()
}

/// What keeps the browser from sending the form, if anything: the server
/// stops reading a file that is too large, which looks like a lost
/// connection from here.
#[cfg(feature = "hydrate")]
fn problem(data: &FormData) -> Option<&'static str> {
    use wasm_bindgen::JsCast;
    let file = data.get("file").dyn_into::<leptos::web_sys::File>().ok();
    match file.map(|f| f.size()) {
        Some(size) if size > crate::model::MAX_IMAGE_BYTES as f64 => Some("The picture is larger than 8 MB."),
        Some(size) if size > 0.0 => None,
        _ => Some("Choose a picture first."),
    }
}

#[cfg(not(feature = "hydrate"))]
fn problem(_: &FormData) -> Option<&'static str> {
    None
}

/// Put the picture that `ev` pastes, if there is one, into the file field
/// `input`, as if it had been chosen there. Text pasted into a text field
/// stays a paste of text, whatever picture comes with it.
#[cfg(feature = "hydrate")]
fn take_pasted(ev: &leptos::web_sys::ClipboardEvent, input: &leptos::web_sys::HtmlInputElement) -> bool {
    use wasm_bindgen::JsCast;
    let Some(clipboard) = ev.clipboard_data() else { return false };
    let in_text = ev.target().and_then(|t| t.dyn_into::<leptos::web_sys::Element>().ok()).is_some_and(|el| {
        el.tag_name() == "TEXTAREA" || (el.tag_name() == "INPUT" && el.get_attribute("type").as_deref() != Some("file"))
    });
    if in_text && clipboard.get_data("text/plain").is_ok_and(|t| !t.is_empty()) {
        return false;
    }
    let Some(files) = clipboard.files() else { return false };
    let Some(picture) = (0..files.length()).filter_map(|n| files.get(n)).find(|f| f.type_().starts_with("image/")) else { return false };
    // A list of that one alone: several files may have been copied.
    let Ok(one) = web_sys::DataTransfer::new() else { return false };
    if one.items().add_with_file(&picture).is_err() {
        return false;
    }
    input.set_files(one.files().as_ref());
    ev.prevent_default();
    true
}

#[cfg(not(feature = "hydrate"))]
fn take_pasted(_: &leptos::web_sys::ClipboardEvent, _: &leptos::web_sys::HtmlInputElement) -> bool {
    false
}

#[component]
pub fn UploadForm(slug: String, action: Upload) -> impl IntoView {
    let session = use_session();
    let refused = RwSignal::new(None::<&'static str>);
    let pasted = RwSignal::new(false);
    let pending = action.pending();
    let details = NodeRef::<leptos::html::Details>::new();
    let file = NodeRef::<leptos::html::Input>::new();
    // Anywhere on the page, the form open or not. Effects run in the
    // browser only.
    Effect::new(move |_| {
        let listener = window_event_listener(leptos::ev::paste, move |ev| {
            if let (Some(details), Some(input)) = (details.get_untracked(), file.get_untracked())
                && take_pasted(&ev, &input)
            {
                refused.set(None);
                pasted.set(true);
                details.set_open(true);
                let _ = input.focus();
            }
        });
        on_cleanup(move || listener.remove());
    });
    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        pasted.set(false);
        let Ok(data) = FormData::new_with_form(&event_target(&ev)) else { return };
        refused.set(problem(&data));
        if refused.get_untracked().is_none() && !pending.get_untracked() {
            action.dispatch_local(data);
        }
    };
    let this = slug.clone();
    let outcome = move || {
        if let Some(why) = refused.get() {
            return Some(view! { <ErrorLine message=why /> }.into_any());
        }
        if pasted.get() {
            return Some(view! { <p class="ok">"Picture pasted. Select image type, then press Upload."</p> }.into_any());
        }
        match action.value().get()? {
            Ok(added) if added.slug != this => None,
            Ok(added) => {
                let text = if added.approved { "Added." } else { "Thank you. The picture shows once a moderator has seen it." };
                Some(view! { <p class="ok">{text}</p> }.into_any())
            }
            Err(e) => Some(view! { <ErrorLine message=error_text(&e) /> }.into_any()),
        }
    };
    view! {
        <details class="edit" node_ref=details>
            <summary class="btn small">"Add a picture"</summary>
            // The slug and the kind go before the file, which the server
            // reads last.
            <form class="form" method="post" action=UploadImage::url() enctype="multipart/form-data" on:submit=on_submit>
                <input type="hidden" name="slug" value=slug />
                <div class="field">
                    <label for="f-image-kind">"Picture type"</label>
                    <span class="select">
                        <select id="f-image-kind" name="kind" class="input">
                            <option value=ImageKind::Screenshot.as_str()>"Game screenshot"</option>
                            <option value=ImageKind::Box.as_str()>"Box image"</option>
                        </select>
                    </span>
                </div>
                <div class="field">
                    <label for="f-image-file">"Picture"</label>
                    <input id="f-image-file" type="file" name="file" required=true accept="image/png,image/jpeg,image/webp,image/gif" node_ref=file on:change=move |_| pasted.set(false) />
                </div>
                <p class="hint">
                    "Choose a file, or paste a picture from the clipboard. PNG, JPEG, WebP or GIF, up to 8 MB. Large ones are made smaller, and a photo's metadata is dropped."
                    {move || (!session.is_staff()).then_some(" The image has to be approved by a moderator before it is visible.")}
                </p>
                <p class="form-buttons">
                    <button type="submit" class="btn is-default" disabled=pending>
                        {move || if pending.get() { "Sending…" } else { "Upload" }}
                    </button>
                </p>
            </form>
        </details>
        <div role="status">{outcome}</div>
    }
}

/// The pictures that wait for staff.
#[component]
pub fn Waiting(images: Vec<ModImage>, approve: ServerAction<ApproveImage>, delete: ServerAction<DeleteImage>) -> impl IntoView {
    if images.is_empty() {
        return view! { <p class="muted">"None."</p> }.into_any();
    }
    view! {
        <ul class="gallery" role="list">
            {images
                .into_iter()
                .map(|m| {
                    let (id_a, id_b) = (m.image.id.to_string(), m.image.id.to_string());
                    let source = m.image.source.clone().unwrap_or_default();
                    let kind = m.image.kind.label();
                    let delete_question = format!("Delete this picture of {} for good? This can't be undone.", m.game_name);
                    view! {
                        <li>
                            <Shot image=m.image alt=format!("{kind} of {}", m.game_name) />
                            <p>
                                {kind} " of " <A href=format!("/games/{}", m.game_slug)>{m.game_name}</A> " · "
                                <A href=format!("/mod?source={source}") attr:class="source-link">
                                    {format!("src {}", source.chars().take(8).collect::<String>())}
                                </A>
                            </p>
                            <div class="staff-bar">
                                <ActionForm action=approve attr:class="inline">
                                    <input type="hidden" name="id" value=id_a />
                                    <input type="hidden" name="approved" value="true" />
                                    <button type="submit" class="btn small is-staff">
                                        "Show"
                                    </button>
                                </ActionForm>
                                <ActionForm action=delete attr:class="inline">
                                    <input type="hidden" name="id" value=id_b />
                                    <ConfirmButton label="Delete" question=delete_question />
                                </ActionForm>
                            </div>
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
    .into_any()
}
