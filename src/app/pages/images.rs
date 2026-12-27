//! A game's pictures: the gallery on its page, the form that adds to it,
//! and the queue of those that wait for staff.

use crate::app::components::{ErrorLine, error_text};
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
                    <button type="submit" class="btn small">
                        "Hide"
                    </button>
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

#[component]
pub fn UploadForm(slug: String, action: Upload) -> impl IntoView {
    let session = use_session();
    let refused = RwSignal::new(None::<&'static str>);
    let pending = action.pending();
    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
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
        <details class="edit">
            <summary class="btn small">"Add a picture"</summary>
            // The slug and the kind go before the file, which the server
            // reads last.
            <form class="form" method="post" action=UploadImage::url() enctype="multipart/form-data" on:submit=on_submit>
                <input type="hidden" name="slug" value=slug />
                <div class="field">
                    <label for="f-image-kind">"It shows"</label>
                    <span class="select">
                        <select id="f-image-kind" name="kind" class="input">
                            <option value=ImageKind::Screenshot.as_str()>"A screenshot of the game"</option>
                            <option value=ImageKind::Box.as_str()>"The game's box"</option>
                        </select>
                    </span>
                </div>
                <div class="field">
                    <label for="f-image-file">"Picture"</label>
                    <input id="f-image-file" type="file" name="file" required=true accept="image/png,image/jpeg,image/webp,image/gif" />
                </div>
                <p class="hint">
                    "PNG, JPEG, WebP or GIF, up to 8 MB. Large ones are made smaller, and a photo's metadata is dropped."
                    {move || (!session.is_staff()).then_some(" A moderator looks at it before everybody sees it.")}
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
                                    <button type="submit" class="btn small">
                                        "Show"
                                    </button>
                                </ActionForm>
                                <ActionForm action=delete attr:class="inline">
                                    <input type="hidden" name="id" value=id_b />
                                    <button type="submit" class="btn small">
                                        "Delete"
                                    </button>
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
