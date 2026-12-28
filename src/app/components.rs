use crate::model::{Rating, RatingSummary, RecommendedSetting, Setting};
use crate::settings_schema;
use leptos::prelude::*;

/// A blue Turbo Vision window with a double frame and a centred title.
#[component]
pub fn Window(#[prop(into)] title: Signal<String>, #[prop(optional, into)] class: String, children: Children) -> impl IntoView {
    view! {
        <section class=format!("win is-active {class}")>
            <h2 class="win-title">{move || title.get()}</h2>
            <div class="win-body">{children()}</div>
        </section>
    }
}

/// A gray dialog window, for forms.
#[component]
pub fn Dialog(#[prop(into)] title: Signal<String>, #[prop(optional, into)] class: String, children: Children) -> impl IntoView {
    view! {
        <section class=format!("win dialog is-active {class}")>
            <h2 class="win-title">{move || title.get()}</h2>
            <div class="win-body">{children()}</div>
        </section>
    }
}

/// A staff button that asks first. It submits the form it is in or, given
/// `on_yes`, runs that instead. Without a `question` it acts at once, for
/// buttons that only sometimes do harm, as Hide and Unhide.
#[component]
pub fn ConfirmButton(
    #[prop(into)] label: String,
    #[prop(into)] question: Option<String>,
    #[prop(optional, into)] on_yes: Option<Callback<()>>,
) -> impl IntoView {
    let asking = RwSignal::new(false);
    let button = NodeRef::<leptos::html::Button>::new();
    let form = move || button.get_untracked().and_then(|b| b.form());
    let act = move || match on_yes {
        Some(f) => f.run(()),
        // Not through the button, whose click would ask again.
        None => {
            if let Some(form) = form() {
                let _ = form.request_submit();
            }
        }
    };
    let asks = question.is_some();
    let on_click = move |ev: leptos::ev::MouseEvent| {
        if asks {
            ev.prevent_default();
            // No point in asking about a form that can't be sent yet.
            if form().is_none_or(|f| f.report_validity()) {
                asking.set(true);
            }
        } else if on_yes.is_some() {
            act();
        }
    };
    view! {
        <button type=if on_yes.is_some() { "button" } else { "submit" } class="btn small is-staff" node_ref=button on:click=on_click>
            {label.clone()}
        </button>
        {move || asking.get().then(|| question.clone()).flatten().map(|q| view! { <Confirm question=q yes=label.clone() asking on_yes=Callback::new(move |()| act()) /> })}
    }
}

/// Turbo Vision's message box: a modal question, with the cautious answer
/// as the default. Y and N answer it, and Esc is No.
#[component]
fn Confirm(question: String, yes: String, asking: RwSignal<bool>, on_yes: Callback<()>) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let no = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if let Some(d) = dialog.get()
            && !d.open()
        {
            let _ = d.show_modal();
            if let Some(no) = no.get_untracked() {
                let _ = no.focus();
            }
        }
    });
    // Closing puts the focus back on the button that asked, so it comes
    // before the dialog leaves the page.
    let answer = move |agreed: bool| {
        if let Some(d) = dialog.get_untracked() {
            d.close();
        }
        asking.set(false);
        if agreed {
            on_yes.run(());
        }
    };
    let on_key = move |ev: leptos::ev::KeyboardEvent| {
        if ev.ctrl_key() || ev.alt_key() || ev.meta_key() || ev.repeat() {
            return;
        }
        let agreed = match ev.key().as_str() {
            "y" | "Y" => true,
            "n" | "N" => false,
            _ => return,
        };
        ev.prevent_default();
        answer(agreed);
    };
    view! {
        <dialog
            class="win dialog is-active confirm"
            role="alertdialog"
            aria-labelledby="confirm-title"
            aria-describedby="confirm-text"
            node_ref=dialog
            on:keydown=on_key
            on:close=move |_| asking.set(false)
        >
            <h2 id="confirm-title" class="win-title">"Confirm"</h2>
            <div class="win-body">
                <p id="confirm-text">{question}</p>
                <p class="form-buttons">
                    <button type="button" class="btn is-staff" title=yes on:click=move |_| answer(true)>
                        <span class="hk">"Y"</span>
                        "es"
                    </button>
                    <button type="button" class="btn is-default" node_ref=no on:click=move |_| answer(false)>
                        <span class="hk">"N"</span>
                        "o"
                    </button>
                </p>
            </div>
        </dialog>
    }
}

/// One stoplight lamp, with its meaning spelled out for screen readers
/// and for anyone who can't tell the colours apart.
#[component]
pub fn Light(rating: Option<Rating>, #[prop(optional)] label: bool) -> impl IntoView {
    let (class, text) = match rating {
        Some(r) => (format!("lamp light-{}", r.as_str()), r.label()),
        None => ("lamp light-none".to_string(), "No reports yet"),
    };
    view! {
        <span class="lamp-wrap" title=text>
            <span class=class aria-hidden="true"></span>
            {if label { view! { <span class="lamp-text">{text}</span> }.into_any() } else { view! { <span class="sr-only">{text}</span> }.into_any() }}
        </span>
    }
}

/// A traffic light drawn in box characters, each lamp beside its meaning.
#[component]
pub fn StopLight() -> impl IntoView {
    let lamp = |r: Rating, name: &'static str| {
        let class = format!("light-{}", r.as_str());
        view! {
            <span class="tl-frame">"║  "</span>
            <span class=class.clone()>"▄███▄"</span>
            <span class="tl-frame">"  ║"</span>
            "  "
            <span class=format!("tl-name {class}")>{name}</span>
            "\n"
            <span class="tl-frame">"║  "</span>
            <span class=class>"▀███▀"</span>
            <span class="tl-frame">"  ║"</span>
            "  "
            <span class="tl-text">{r.label()}</span>
            "\n"
        }
    };
    let divider = || view! { <span class="tl-frame">"╟─────────╢\n"</span> };
    view! {
        <pre class="traffic-light" role="img" aria-label="Stoplight: green runs great, yellow is playable with some problems, red is not playable">
            <span class="tl-frame">"   ▄▄▄▄▄\n╔═════════╗\n"</span>
            {lamp(Rating::Green, "GREEN")}
            {divider()}
            {lamp(Rating::Yellow, "YELLOW")}
            {divider()}
            {lamp(Rating::Red, "RED")}
            <span class="tl-frame">"╚════╤════╝\n     │\n     │\n   ▄▄█▄▄"</span>
        </pre>
    }
}

/// The overall lamp and how many reports gave each colour.
#[component]
pub fn RatingBar(summary: RatingSummary) -> impl IntoView {
    view! {
        <span class="rating-bar">
            <Light rating=summary.overall label=true />
            <Counts summary />
        </span>
    }
}

/// How many reports gave each colour.
#[component]
pub fn Counts(summary: RatingSummary) -> impl IntoView {
    view! {
        <span class="counts" aria-label="Reports by rating">
            <span class="c-green" title="Runs great">
                <span class="lamp light-green" aria-hidden="true"></span>
                " "
                {summary.green}
            </span>
            <span class="c-yellow" title="Playable">
                <span class="lamp light-yellow" aria-hidden="true"></span>
                " "
                {summary.yellow}
            </span>
            <span class="c-red" title="Not playable">
                <span class="lamp light-red" aria-hidden="true"></span>
                " "
                {summary.red}
            </span>
        </span>
    }
}

pub fn label_of(section: &str, key: &str) -> String {
    settings_schema::find(section, key).map(|d| d.label.to_string()).unwrap_or_else(|| format!("{section}.{key}"))
}

/// The recommended settings, with how many reports agree on each.
#[component]
pub fn RecommendedTable(settings: Vec<RecommendedSetting>) -> impl IntoView {
    view! {
        <table class="list kv">
            <thead>
                <tr>
                    <th scope="col">"Setting"</th>
                    <th scope="col">"Value"</th>
                    <th scope="col" class="num">
                        "Agree"
                    </th>
                </tr>
            </thead>
            <tbody>
                {settings
                    .into_iter()
                    .map(|s| {
                        let agree = match (s.agree, s.voters, s.implied) {
                            (_, _, true) => "platform".to_string(),
                            (Some(a), Some(v), _) => format!("{a}/{v}"),
                            _ => "★".to_string(),
                        };
                        let title = s.implied.then_some("A Windows program needs the built-in Windows; no report said otherwise");
                        view! {
                            <tr>
                                <td data-label="Setting">
                                    {label_of(&s.section, &s.key)}
                                    " "
                                    <span class="key">{s.key.clone()}</span>
                                </td>
                                <td data-label="Value" class="val">
                                    {s.value}
                                </td>
                                <td data-label="Agree" class="num" class:implied=s.implied title=title>
                                    {agree}
                                </td>
                            </tr>
                        }
                    })
                    .collect_view()}
            </tbody>
        </table>
    }
}

/// A report's settings as compact `key=value` chips. With `chosen_only`,
/// the others were at Rust-DOS's defaults.
#[component]
pub fn SettingChips(settings: Vec<Setting>, chosen_only: bool) -> impl IntoView {
    if settings.is_empty() {
        let none = if chosen_only { "Rust-DOS's default settings." } else { "No settings given." };
        return view! { <p class="muted">{none}</p> }.into_any();
    }
    view! {
        <ul class="chips">
            {settings
                .into_iter()
                .map(|s| {
                    let title = label_of(&s.section, &s.key);
                    view! {
                        <li title=title>
                            <span class="key">{s.key}</span>
                            "="
                            <span class="val">{s.value}</span>
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
    .into_any()
}

/// A report's gamepad mapping, folded; nothing without one.
#[component]
pub fn GamepadMapping(lines: Vec<String>) -> impl IntoView {
    (!lines.is_empty()).then(|| {
        view! {
            <details class="gamepad">
                <summary>"Gamepad mapping"</summary>
                <pre class="code">{lines.join("\n")}</pre>
            </details>
        }
    })
}

/// `text` as the child of a `<textarea>` or in the page's title. Leptos 0.8
/// writes both into the server's page as they are: every text area with a
/// value and the title take theirs through this. The browser sets the text
/// itself.
pub fn server_escaped(text: impl Into<String>) -> String {
    let text = text.into();
    if cfg!(feature = "ssr") {
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    } else {
        text
    }
}

/// A server error, as a red Turbo Vision message box line.
#[component]
pub fn ErrorLine(#[prop(into)] message: String) -> impl IntoView {
    let message = message.trim_start_matches("error running server function: ").to_string();
    view! {
        <p class="error" role="alert">
            <span class="hk">"Error: "</span>
            {message}
        </p>
    }
}

pub fn error_text(e: &ServerFnError) -> String {
    match e {
        ServerFnError::ServerError(m) => m.clone(),
        other => other.to_string(),
    }
}

/// The error of the last submission of `action`, if it failed.
#[component]
pub fn ActionError<I, O>(action: ServerAction<I>) -> impl IntoView
where
    I: leptos::server_fn::ServerFn<Output = O, Error = ServerFnError> + Clone + Send + Sync + 'static,
    O: Clone + Send + Sync + 'static,
{
    move || match action.value().get() {
        Some(Err(e)) => Some(view! { <ErrorLine message=error_text(&e) /> }),
        _ => None,
    }
}

pub fn date(ts: i64) -> String {
    crate::model::format_date(ts)
}

/// "DOS", "Win 3.1" or "Win 9x", as a small badge.
#[component]
pub fn PlatformBadge(platform: crate::model::Platform) -> impl IntoView {
    let class = format!("badge platform platform-{}", platform.as_str());
    view! { <span class=class title=platform.label()>{platform.badge()}</span> }
}

/// The platform drop-down of the version forms; empty means unknown.
#[component]
pub fn PlatformSelect(#[prop(default = None)] value: Option<crate::model::Platform>) -> impl IntoView {
    view! {
        <div class="field">
            <label for="f-platform">"Platform"</label>
            <span class="select">
                <select id="f-platform" name="platform" class="input">
                    <option value="" selected=value.is_none()>
                        "Unknown"
                    </option>
                    {crate::model::Platform::ALL
                        .map(|p| view! { <option value=p.as_str() selected=value == Some(p)>{p.label()}</option> })
                        .collect_view()}
                </select>
            </span>
        </div>
    }
}

/// A box that takes a Rust-DOS game profile (`games/<id>.conf`) or
/// configuration file, chosen as a file or pasted, and fills in the form
/// around it: the fields with the ids `PastedConfig` has values for
/// (`f-name`, `f-year`, `f-publisher`, `f-notes`, `f-key`, and
/// `s-<section>-<key>` for the settings). The text itself is never sent:
/// its controls have no `name`, so the form leaves them out. `hint` says
/// what the form around it takes.
#[component]
pub fn PasteConfig(hint: &'static str) -> impl IntoView {
    let outcome = RwSignal::new(None::<(String, bool)>);
    let file = NodeRef::<leptos::html::Input>::new();
    // The text stays in the box alone: a signal bound to it would empty a
    // box that was pasted into before the page finished loading.
    let text = NodeRef::<leptos::html::Textarea>::new();
    let fill = move || {
        if let Some(area) = text.get_untracked() {
            let pasted = crate::model::parse_config(&area.value());
            outcome.set(Some(fill_form(&pasted)));
        }
    };
    let on_file = move |_| {
        if let Some(input) = file.get_untracked() {
            read_file(&input, move |read| match read {
                Ok(t) => {
                    if let Some(area) = text.get_untracked() {
                        area.set_value(&t);
                    }
                    fill();
                }
                Err(e) => outcome.set(Some((e, true))),
            });
        }
    };
    let choose = move |_| {
        if let Some(input) = file.get_untracked() {
            input.click();
        }
    };
    view! {
        <fieldset class="paste-config">
            <legend>"Have a Rust-DOS .conf? Let it fill in the form"</legend>
            <p class="form-buttons">
                <button type="button" class="btn" aria-describedby="f-paste-hint" on:click=choose>
                    "Choose the .conf file"
                </button>
                <input type="file" hidden=true accept=".conf,.ini,.txt" aria-label="The .conf file" node_ref=file on:change=on_file />
            </p>
            <div class="field wide">
                <label for="f-paste">"Or paste all of it"</label>
                <textarea
                    id="f-paste"
                    class="input"
                    rows="4"
                    spellcheck="false"
                    placeholder="[game]
name=Commander Keen 4
[emulator]
cpu=486"
                    aria-describedby="f-paste-hint"
                    node_ref=text
                ></textarea>
                <p id="f-paste-hint" class="hint">{hint}</p>
            </div>
            <p class="form-buttons">
                <button type="button" class="btn" on:click=move |_| fill()>
                    "Fill in the form"
                </button>
            </p>
            <div role="status">
                {move || outcome.get().map(|(text, problem)| view! { <p class=if problem { "error" } else { "hint" }>{text}</p> })}
            </div>
        </fieldset>
    }
}

/// The largest file `read_file` takes. A configuration is a few KB; this
/// keeps a disc image picked by mistake out of the text box.
#[cfg(feature = "hydrate")]
const MAX_CONFIG_BYTES: f64 = 1024.0 * 1024.0;

/// Read the file chosen in `input` as text and hand it to `done`, or why
/// it couldn't be read. Clears `input`, so choosing the same file again
/// after editing it reads it again.
#[cfg(feature = "hydrate")]
fn read_file(input: &leptos::web_sys::HtmlInputElement, done: impl Fn(Result<String, String>) + 'static) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
    input.set_value("");
    let name = file.name();
    if file.size() > MAX_CONFIG_BYTES {
        done(Err(format!("{name} is too large for a configuration file.")));
        return;
    }
    let failed = format!("{name} couldn't be read.");
    let Ok(reader) = web_sys::FileReader::new() else {
        done(Err(failed));
        return;
    };
    // `loadend` follows a read that failed too, whose result is null.
    let on_end = {
        let reader = reader.clone();
        Closure::once_into_js(move || done(reader.result().ok().and_then(|r| r.as_string()).ok_or(failed)))
    };
    reader.set_onloadend(Some(on_end.unchecked_ref()));
    // Fails only while the reader is busy, and this one is new.
    let _ = reader.read_as_text(&file);
}

#[cfg(not(feature = "hydrate"))]
fn read_file<T>(_: &T, _: impl Fn(Result<String, String>) + 'static) {}

/// Put `pasted` into the form's fields, the settings' all set again so
/// the form has the profile's and no others, and the key too. What it did,
/// and whether something couldn't be taken.
#[cfg(feature = "hydrate")]
fn fill_form(pasted: &crate::model::PastedConfig) -> (String, bool) {
    use leptos::web_sys::{HtmlInputElement, HtmlOptionElement, HtmlSelectElement, HtmlTextAreaElement};
    use wasm_bindgen::JsCast;

    let doc = document();
    let set = |id: &str, value: &str| -> bool {
        let Some(el) = doc.get_element_by_id(id) else { return false };
        if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
            input.set_value(value);
        } else if let Some(area) = el.dyn_ref::<HtmlTextAreaElement>() {
            area.set_value(value);
        } else if let Some(select) = el.dyn_ref::<HtmlSelectElement>() {
            select.set_value(value);
            if select.value() != value {
                // A value outside the presets, such as memsize=24.
                if let Ok(option) = HtmlOptionElement::new_with_text_and_value(value, value) {
                    let _ = select.add_with_html_option_element(&option);
                }
                select.set_value(value);
            }
        } else {
            return false;
        }
        true
    };
    let has_settings = settings_schema::SETTINGS.iter().any(|d| doc.get_element_by_id(&format!("s-{}-{}", d.section, d.key)).is_some());
    if has_settings {
        for d in settings_schema::SETTINGS {
            set(&format!("s-{}-{}", d.section, d.key), "");
        }
    }
    // The key is in a hidden field, so nobody would see or clear the one of
    // a profile taken before this text.
    set("f-key", "");
    let mut filled = Vec::new();
    let settings = pasted.settings.iter().filter(|(s, k, v)| set(&format!("s-{s}-{k}"), v)).count();
    if settings > 0 {
        filled.push(format!("{settings} setting{}", if settings == 1 { "" } else { "s" }));
    }
    let year = pasted.year.map(|y| y.to_string());
    let gamepad = pasted.gamepad.join("\n");
    // As the settings: no mapping of a profile taken before this one stays.
    set("f-gamepad", "");
    set("f-speed-range", "");
    set("f-direct-touch", "");
    set("f-touch-hold", "");
    let touch = pasted.touch.clone().unwrap_or_default();
    let speed_range = pasted.speed_range.map(|r| r.to_string());
    let fields = [
        ("f-name", pasted.name.as_deref(), "the name"),
        ("f-year", year.as_deref(), "the year"),
        ("f-publisher", pasted.publisher.as_deref(), "the publisher"),
        ("f-notes", pasted.notes.as_deref(), "the notes"),
        ("f-gamepad", Some(gamepad.as_str()).filter(|g| !g.is_empty()), "the gamepad mapping"),
        ("f-speed-range", speed_range.as_deref(), "the speed range"),
        ("f-direct-touch", touch.direct_touch.as_deref(), "the touchscreen's use"),
        ("f-touch-hold", touch.touch_hold.as_deref(), "the long press"),
        ("f-key", pasted.key.as_deref(), "the UUID"),
    ];
    for (id, value, what) in fields {
        if let Some(v) = value
            && set(id, v)
        {
            filled.push(what.to_string());
        }
    }
    let mut text = if filled.is_empty() {
        "Nothing in it fits this form.".to_string()
    } else {
        format!("Filled in {}.", list(&filled))
    };
    if !pasted.ignored.is_empty() {
        let names: Vec<&str> = pasted.ignored.iter().map(|i| i.split_once('.').map_or(i.as_str(), |(_, k)| k)).collect();
        text.push_str(&format!(" Not for the almanac: {}.", names.join(", ")));
    }
    if !pasted.problems.is_empty() {
        text.push_str(&format!(" Left out: {}.", pasted.problems.join("; ")));
    }
    (text, !pasted.problems.is_empty() || filled.is_empty())
}

#[cfg(not(feature = "hydrate"))]
fn fill_form(_: &crate::model::PastedConfig) -> (String, bool) {
    ("The page is still loading.".to_string(), true)
}

/// "a, b and c".
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A game profile's UUID, the key that lets whoever added a game or
/// version correct it without a staff login.
#[component]
pub fn KeyField(id: &'static str, #[prop(optional)] required: bool, hint: &'static str) -> impl IntoView {
    view! {
        <div class="field wide">
            <label for=id>"Profile UUID"</label>
            <input
                id=id
                class="input"
                name="key"
                required=required
                minlength="16"
                maxlength="64"
                pattern="[A-Za-z0-9\\-]{16,64}"
                placeholder="0f8fad5b-d9cb-469f-a165-70867728950e"
                autocomplete="off"
                spellcheck="false"
            />
            <p class="hint">{hint}</p>
        </div>
    }
}

/// A version's or a report's launch: the kind, the two paths and the notes.
#[component]
pub fn LaunchView(launch: crate::model::LaunchInfo) -> impl IntoView {
    let kind = format!("Launch: {}", launch.kind.map_or("kind not given", |k| k.label()));
    let path = |label: &'static str, p: Option<String>| {
        p.map(|p| {
            view! {
                <p class="launch-path">
                    {label}
                    <span class="hash">{p}</span>
                </p>
            }
        })
    };
    view! {
        <div class="launch">
            <p class="platform-line">{kind}</p>
            {path("Program: ", launch.game)}
            {path("Installer: ", launch.installer)}
            {launch.notes.map(|n| view! { <p class="launch-notes">{n}</p> })}
        </div>
    }
}

/// The version form's launch fields: the two DOS paths, the kind and the
/// notes.
#[component]
pub fn LaunchFields(#[prop(default = None)] value: Option<crate::model::LaunchInfo>) -> impl IntoView {
    let l = value.unwrap_or_default();
    let text = |v: Option<String>| v.unwrap_or_default();
    view! {
        <div class="field wide">
            <label for="f-launch-game">"Game's program"</label>
            <input
                id="f-launch-game"
                class="input"
                name="launch_game"
                value=text(l.game)
                placeholder=r"C:\PROGRA~1\GAME\GAME.EXE"
                autocomplete="off"
                spellcheck="false"
            />
            <p class="hint">
                "For Rust-DOS's [launch]: full DOS paths with the drive, no spaces (short names such as PROGRA~1). The program needs its extension when there is an installer."
            </p>
        </div>
        <div class="field">
            <label for="f-launch-installer">"Installer"</label>
            <input
                id="f-launch-installer"
                class="input"
                name="launch_installer"
                value=text(l.installer)
                placeholder=r"D:\SETUP.EXE"
                autocomplete="off"
                spellcheck="false"
            />
        </div>
        <div class="field">
            <label for="f-launch-kind">"Launch"</label>
            <span class="select">
                <select id="f-launch-kind" name="launch_kind" class="input">
                    <option value="" selected=l.kind.is_none()>
                        "Unknown"
                    </option>
                    {crate::model::LaunchKind::ALL
                        .map(|k| view! { <option value=k.as_str() selected=l.kind == Some(k)>{k.label()}</option> })
                        .collect_view()}
                </select>
            </span>
        </div>
        <div class="field wide">
            <label for="f-launch-notes">"Launch notes"</label>
            <textarea id="f-launch-notes" name="launch_notes" class="input" rows="3">
                {server_escaped(text(l.notes))}
            </textarea>
        </div>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::server_escaped;

    #[test]
    fn text_for_a_field_ends_no_field() {
        assert_eq!(server_escaped("a </textarea> & <b>"), "a &lt;/textarea&gt; &amp; &lt;b&gt;");
    }
}
