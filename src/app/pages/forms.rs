use super::game::Field;
use crate::app::components::{ActionError, Dialog, KeyField, PasteConfig, PlatformSelect, Window, server_escaped};
use crate::app::fns::{AddVersion, CreateGame, GameCreated};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;

/// The textarea for a version's files, with how to fill it in.
#[component]
pub fn FilesField(#[prop(optional, into)] value: String) -> impl IntoView {
    view! {
        <div class="field wide">
            <label for="f-files">"Files"</label>
            <textarea id="f-files" name="files" class="input" rows="6" spellcheck="false" placeholder="KEEN4E.EXE 263046 1a2b3c4d
MOTORACE.EXE 1404928 9f3e0c21">
                {server_escaped(value)}
            </textarea>
            <p class="hint">"One file per line: NAME [SIZE] [CRC32] [MD5] [SHA1]. Hashes are recognised by length; write size= before an 8-digit size."</p>
        </div>
    }
}

#[component]
pub fn NewGamePage() -> impl IntoView {
    let create = ServerAction::<CreateGame>::new();
    view! {
        <Title text="New game" />
        <div class="row-form">
            <Dialog title="New game" class="form-dialog">
                <ActionForm action=create attr:class="form">
                    <PasteConfig hint="Use the game's .conf from the games folder beside rust-dos.conf. This form takes the game's name, year, publisher and UUID. The settings go in a report: once the game is added, use the same file there." />
                    <input type="hidden" id="f-key" name="key" value="" />
                    <fieldset>
                        <legend>"Game"</legend>
                        <Field label="Name" name="name" required=true placeholder="Commander Keen 4" />
                        <Field label="Year" name="year" kind="number" placeholder="1991" />
                        <Field label="Publisher" name="publisher" placeholder="Apogee" />
                        <Field label="Aliases" name="aliases" placeholder="Other names, comma-separated" />
                    </fieldset>
                    <fieldset>
                        <legend>"First version (optional)"</legend>
                        <Field label="Label" name="label" placeholder="1.4 shareware" />
                        <PlatformSelect />
                        <FilesField />
                        <Field label="Archive hash" name="ra_md5" placeholder="RetroAchievements MD5 from Rust-DOS" />
                    </fieldset>
                    <ActionError action=create />
                    {move || match create.value().get() {
                        Some(Ok(GameCreated::Exists(slug))) => {
                            Some(view! {
                                <p class="error" role="alert">
                                    <span class="hk">"Already here: "</span>
                                    "a game of that name is in the almanac. "
                                    <A href=format!("/games/{slug}/report")>"Report how it runs"</A>
                                    " on it, "
                                    <A href=format!("/games/{slug}/version")>"add your release as a version"</A>
                                    ", or "
                                    <A href=format!("/games/{slug}")>"look at it first"</A>
                                    "."
                                </p>
                            })
                        }
                        _ => None,
                    }}
                    <p class="form-buttons">
                        <button type="submit" class="btn is-default">
                            "Create"
                        </button>
                        <A href="/" attr:class="btn">
                            "Cancel"
                        </A>
                    </p>
                </ActionForm>
            </Dialog>
            <FormHelp />
        </div>
    }
}

#[component]
fn FormHelp() -> impl IntoView {
    view! {
        <Window title="Help" class="help">
            <p>"Search first, so the game isn't added twice. A different release (CD-ROM, a patch, a GOG copy) is a new version of the same game."</p>
            <p>"The platform is what the game's program is: a DOS program, or a Windows 3.1 or 95/98 one that Rust-DOS runs on its built-in Windows. Rust-DOS fills it in when it adds a version itself."</p>
            <p>"Checksums let Rust-DOS recognise the game on disk. Any of CRC32, MD5 or SHA-1 will do. List a few characteristic files, such as the main executable and its data files."</p>
        </Window>
    }
}

#[component]
pub fn NewVersionPage() -> impl IntoView {
    let params = use_params_map();
    let slug = move || params.read().get("slug").unwrap_or_default();
    let add = ServerAction::<AddVersion>::new();
    view! {
        <Title text="New version" />
        <div class="row-form">
            <Dialog title="New version" class="form-dialog">
                <ActionForm action=add attr:class="form">
                    <input type="hidden" name="slug" value=slug />
                    <Field label="Label" name="label" required=true placeholder="1.1 CD-ROM" />
                    <PlatformSelect />
                    <FilesField />
                    <Field label="Archive hash" name="ra_md5" placeholder="RetroAchievements MD5 from Rust-DOS" />
                    <KeyField
                        id="f-key"
                        hint="Optional: the uuid= in the [game] section of your Rust-DOS game profile. With it, you can correct this version later, on the game's page."
                    />
                    <ActionError action=add />
                    <p class="form-buttons">
                        <button type="submit" class="btn is-default">
                            "Add version"
                        </button>
                        <A href=move || format!("/games/{}", slug()) attr:class="btn">
                            "Cancel"
                        </A>
                    </p>
                </ActionForm>
            </Dialog>
            <FormHelp />
        </div>
    }
}
