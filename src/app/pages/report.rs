use crate::app::components::{ActionError, Dialog, ErrorLine, Light, PasteConfig, Window, error_text, server_escaped};
use crate::app::pages::game::Field;
use crate::app::fns::{EditReport, SubmitReport, get_game, get_report};
use crate::app::use_session;
use crate::model::{GameDetail, Rating, ReportInfo};
use crate::settings_schema::{Domain, GROUPS, SETTINGS, SettingDef, VESA_MODES_PRESETS};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_params_map, use_query_map};

/// One of the touch settings (`touch::Touch`), empty for not given.
#[component]
fn TouchInput(
    id: &'static str,
    name: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    value: Option<String>,
) -> impl IntoView {
    let chosen = move |v: &str| value.as_deref() == Some(v);
    view! {
        <div class="field">
            <label for=id>{label}</label>
            <select id=id name=name class="input">
                <option value="">"—"</option>
                {values.iter().map(|&(v, words)| view! { <option value=v selected=chosen(v)>{words}</option> }).collect_view()}
            </select>
        </div>
    }
}

/// The fields of a report, empty or filled from `existing`.
#[component]
fn ReportFields(game: GameDetail, version: Option<i64>, existing: Option<ReportInfo>) -> impl IntoView {
    let session = use_session();
    let version = existing.as_ref().map_or(version, |r| r.version_id);
    // A new report on a Windows version starts with the built-in Windows on.
    let windows = match version {
        Some(v) => game.versions.iter().find(|x| x.id == v).and_then(|x| x.platform).is_some_and(|p| p.is_windows()),
        None => !game.platforms.is_empty() && game.platforms.iter().all(|p| p.is_windows()),
    };
    let value_of = {
        let existing = existing.clone();
        move |d: &SettingDef| match &existing {
            Some(r) => r.settings.iter().find(|s| s.section == d.section && s.key == d.key).map(|s| s.value.clone()).unwrap_or_default(),
            None if windows && d.section == "emulator" && d.key == "builtin_windows" => "true".to_string(),
            None => String::new(),
        }
    };
    let rating = existing.as_ref().map(|r| r.rating);
    let rdv = existing.as_ref().and_then(|r| r.rust_dos_version.clone()).unwrap_or_default();
    let description = existing.as_ref().and_then(|r| r.description.clone()).unwrap_or_default();
    let notes = existing.as_ref().and_then(|r| r.notes.clone()).unwrap_or_default();
    let fixes = existing.as_ref().map(|r| r.game_fixes.join(", ")).unwrap_or_default();
    let gamepad = existing.as_ref().map(|r| r.gamepad.join("\n")).unwrap_or_default();
    let speed_range = existing.as_ref().and_then(|r| r.speed_range).map(|r| r.to_string()).unwrap_or_default();
    let touch = existing.as_ref().and_then(|r| r.touch.clone()).unwrap_or_default();
    // A new report may fill in what the almanac doesn't know of the game.
    let new = existing.is_none();
    let ask_year = new && game.year.is_none();
    let ask_publisher = new && game.publisher.is_none();

    view! {
        {new.then(|| view! { <PasteConfig hint="Use the game's .conf from the games folder beside rust-dos.conf, or rust-dos.conf itself. Only the game's details, the machine's settings, the gamepad mapping and the touch settings are taken; drives, commands and paths stay with you. With a profile's UUID, this report replaces the one the profile sent before." /> })}
        <input type="hidden" name="game" value=game.slug.clone() />
        {new.then(|| view! { <input type="hidden" id="f-key" name="key" value="" /> })}
        <fieldset class="stoplight">
            <legend>"How well does it run?"</legend>
            <div class="cluster">
            {Rating::ALL
                .map(|r| {
                    view! {
                        <label class="radio">
                            <input type="radio" name="rating" value=r.as_str() required=true checked=rating == Some(r) />
                            <span>
                                <Light rating=Some(r) label=true />
                            </span>
                        </label>
                    }
                })
                .collect_view()}
            </div>
        </fieldset>
        <div class="field">
            <label for="f-version">"Version"</label>
            <span class="select">
                <select id="f-version" name="version" class="input">
                    <option value="" selected=version.is_none()>
                        "Any / not sure"
                    </option>
                    {game
                        .versions
                        .iter()
                        .map(|v| view! { <option value=v.id.to_string() selected=version == Some(v.id)>{v.label.clone()}</option> })
                        .collect_view()}
                </select>
            </span>
        </div>
        <div class="field">
            <label for="f-rdv">"Rust-DOS version"</label>
            <input id="f-rdv" name="rust_dos_version" class="input" value=rdv placeholder="1.7.5" autocomplete="off" />
        </div>
        // Only Rust-DOS names the fixes that applied; staff may correct them.
        {(!new)
            .then(|| {
                view! {
                    <div class="field wide">
                        <label for="f-fixes">"Game fixes"</label>
                        <input
                            id="f-fixes"
                            name="game_fixes"
                            class="input"
                            value=fixes
                            placeholder="nfl-football-win31-ticks"
                            autocomplete="off"
                        />
                    </div>
                }
            })}
        {(ask_year || ask_publisher)
            .then(|| {
                view! {
                    <fieldset>
                        <legend>"The game, if you know"</legend>
                        {ask_year.then(|| view! { <Field label="Year" name="year" kind="number" placeholder="1991" /> })}
                        {ask_publisher.then(|| view! { <Field label="Publisher" name="publisher" placeholder="Apogee" /> })}
                    </fieldset>
                }
            })}
        <div class="field wide">
            <label for="f-notes">"Notes"</label>
            <textarea id="f-notes" name="notes" class="input" rows="3" maxlength="2000" placeholder="What worked, what didn't, what you had to change">
                {server_escaped(notes)}
            </textarea>
        </div>
        <div class="field wide">
            <label for="f-gamepad">"Gamepad mapping"</label>
            <textarea id="f-gamepad" name="gamepad" class="input" rows="4" maxlength=crate::gamepad::MAX_TEXT placeholder="x=space Jump">
                {server_escaped(gamepad)}
            </textarea>
        </div>
        <p class="hint">"The lines of the profile's [gamepad] section, if you made one for this game. Other players see them, with your words for what each button does."</p>
        <div class="field">
            <label for="f-speed-range">"Speed range (cycles)"</label>
            <input id="f-speed-range" name="speed_range" class="input" value=speed_range placeholder="10000-60000" />
        </div>
        <p class="hint">"Only if you played the game at both speeds: the lowest that was worth playing, and the one it ran as it should at. Leave Cycles at “—” or auto then."</p>
        <TouchInput id="f-direct-touch" name="direct_touch" label="Touchscreen" values=&crate::touch::DIRECT value=touch.direct_touch />
        <TouchInput id="f-touch-hold" name="touch_hold" label="Long press" values=&crate::touch::HOLD value=touch.touch_hold />
        <p class="hint">"Only if you played the game on a touchscreen. A long press counts only where the pointer goes where you tap."</p>
        <p class="hint">"Settings you leave at “—” count as not given. Only fill in what you actually used."</p>
        <div class="settings-grid">
            {GROUPS
                .iter()
                .map(|(group, title)| {
                    let defs: Vec<&SettingDef> = SETTINGS.iter().filter(|d| d.group() == *group).collect();
                    let mut sections: Vec<&str> = defs.iter().map(|d| d.section).collect();
                    sections.dedup();
                    let hint = (*group == "windows").then(|| {
                        view! { <p class="hint">"For Windows 3.1 and 95/98 programs, run on Rust-DOS's built-in Windows."</p> }
                    });
                    view! {
                        <fieldset class="settings">
                            <legend>{*title} <span class="key">{format!(" [{}]", sections.join("] ["))}</span></legend>
                            {hint}
                            {defs.into_iter().map(|d| view! { <SettingInput def=*d value=value_of(d) /> }).collect_view()}
                        </fieldset>
                    }
                })
                .collect_view()}
        </div>
        {move || {
            session
                .is_staff()
                .then(|| {
                    view! {
                        <div class="field wide">
                            <label for="f-desc">"Experience (staff)"</label>
                            <textarea id="f-desc" name="description" class="input" rows="5">
                                {server_escaped(description.clone())}
                            </textarea>
                        </div>
                    }
                })
        }}
    }
}

#[component]
fn SettingInput(def: SettingDef, value: String) -> impl IntoView {
    let id = format!("s-{}-{}", def.section, def.key);
    let name = format!("settings[{}.{}]", def.section, def.key);
    let control = match (def.options(), def.domain) {
        (Some(options), _) => {
            let known = value.is_empty() || options.contains(&value);
            view! {
                <span class="select">
                    <select id=id.clone() name=name class="input">
                        <option value="" selected=value.is_empty()>
                            "—"
                        </option>
                        // A stored value outside the presets (e.g. memsize 24) stays selectable.
                        {(!known).then(|| view! { <option value=value.clone() selected=true>{value.clone()}</option> })}
                        {options
                            .into_iter()
                            .map(|o| {
                                let sel = o == value;
                                let text = o.clone();
                                view! { <option value=o selected=sel>{text}</option> }
                            })
                            .collect_view()}
                    </select>
                </span>
            }
            .into_any()
        }
        (None, Domain::Cycles) => view! {
            <input id=id.clone() name=name class="input" value=value list="cycles-presets" placeholder="max, auto, 20000" autocomplete="off" />
            <datalist id="cycles-presets">
                {["max", "auto", "auto 20000", "3000", "8000", "20000", "50000", "100000"].map(|c| view! { <option value=c /> }).collect_view()}
            </datalist>
        }
        .into_any(),
        (None, Domain::VesaModes) => view! {
            <input id=id.clone() name=name class="input" value=value list="vesa-modes-presets" placeholder="auto, none, 1920x1080" autocomplete="off" />
            <datalist id="vesa-modes-presets">
                {VESA_MODES_PRESETS.iter().map(|c| view! { <option value=*c /> }).collect_view()}
            </datalist>
        }
        .into_any(),
        (None, _) => view! { <input id=id.clone() name=name class="input" value=value autocomplete="off" /> }.into_any(),
    };
    view! {
        <div class="field">
            <label for=id>{def.label}</label>
            {control}
        </div>
    }
}

#[component]
pub fn NewReportPage() -> impl IntoView {
    let params = use_params_map();
    let query = use_query_map();
    let slug = move || params.read().get("slug").unwrap_or_default();
    let version = move || query.read().get("v").and_then(|v| v.parse::<i64>().ok());
    let game = Resource::new(slug, get_game);
    let submit = ServerAction::<SubmitReport>::new();

    view! {
        <Title text="Report" />
        <Transition fallback=|| view! { <p class="loading">"Loading…"</p> }>
            {move || Suspend::new(async move {
                match game.await {
                    Ok(g) => {
                        let back = format!("/games/{}", g.slug);
                        view! {
                            <Dialog title=format!("Report: {}", g.name) class="form-dialog report-form">
                                <ActionForm action=submit attr:class="form">
                                    <ReportFields game=g.clone() version=version() existing=None />
                                    <ActionError action=submit />
                                    <p class="form-buttons">
                                        <button type="submit" class="btn is-default">
                                            "Submit report"
                                        </button>
                                        <A href=back attr:class="btn">
                                            "Cancel"
                                        </A>
                                    </p>
                                </ActionForm>
                            </Dialog>
                        }
                            .into_any()
                    }
                    Err(e) => view! { <Window title="Error"><ErrorLine message=error_text(&e) /></Window> }.into_any(),
                }
            })}
        </Transition>
    }
}

#[component]
pub fn EditReportPage() -> impl IntoView {
    let params = use_params_map();
    let query = use_query_map();
    let id = move || params.read().get("id").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let slug = move || query.read().get("game").unwrap_or_default();
    let report = Resource::new(id, get_report);
    let game = Resource::new(slug, get_game);
    let edit = ServerAction::<EditReport>::new();

    view! {
        <Title text="Edit report" />
        <Transition fallback=|| view! { <p class="loading">"Loading…"</p> }>
            {move || Suspend::new(async move {
                match (report.await, game.await) {
                    (Ok(r), Ok(g)) => {
                        let back = format!("/games/{}#report-{}", g.slug, r.id);
                        view! {
                            <Dialog title=format!("Edit report #{}: {}", r.id, g.name) class="form-dialog report-form">
                                <ActionForm action=edit attr:class="form">
                                    <input type="hidden" name="id" value=r.id.to_string() />
                                    <ReportFields game=g.clone() version=r.version_id existing=Some(r.clone()) />
                                    <ActionError action=edit />
                                    <p class="form-buttons">
                                        <button type="submit" class="btn is-default is-staff">
                                            "Save"
                                        </button>
                                        <A href=back attr:class="btn">
                                            "Cancel"
                                        </A>
                                    </p>
                                </ActionForm>
                            </Dialog>
                        }
                            .into_any()
                    }
                    (Err(e), _) | (_, Err(e)) => view! { <Window title="Error"><ErrorLine message=error_text(&e) /></Window> }.into_any(),
                }
            })}
        </Transition>
    }
}
