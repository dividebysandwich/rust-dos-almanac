use crate::app::components::{ActionError, ConfirmButton, ErrorLine, GamepadMapping, KeyField, LaunchFields, LaunchView, Light, PlatformBadge, PlatformSelect, RatingBar, RecommendedTable, SettingChips, Window, date, error_text, server_escaped};
use crate::app::fns::*;
use crate::app::pages::images::{Gallery, HideShot, Shot, Upload, UploadForm, upload_action};
use crate::app::use_session;
use crate::model::{GameDetail, Recommendation, RecommendationSource, ReportInfo, Scope, VersionInfo, file_lines};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_params_map, use_query_map};

/// The actions on this page, staff's and the edits an adder may make with
/// their key; any of them finishing reloads the data.
#[derive(Clone, Copy)]
struct PageActions {
    hide_report: ServerAction<SetReportHidden>,
    bless: ServerAction<BlessReport>,
    unbless: ServerAction<Unbless>,
    edit_game: ServerAction<EditGame>,
    hide_game: ServerAction<SetGameHidden>,
    edit_version: ServerAction<EditVersion>,
    hide_version: ServerAction<SetVersionHidden>,
    upload: Upload,
    hide_image: ServerAction<ApproveImage>,
}

impl PageActions {
    fn new() -> Self {
        Self {
            hide_report: ServerAction::new(),
            bless: ServerAction::new(),
            unbless: ServerAction::new(),
            edit_game: ServerAction::new(),
            hide_game: ServerAction::new(),
            edit_version: ServerAction::new(),
            hide_version: ServerAction::new(),
            upload: upload_action(),
            hide_image: ServerAction::new(),
        }
    }

    fn generation(&self) -> usize {
        self.hide_report.version().get()
            + self.bless.version().get()
            + self.unbless.version().get()
            + self.edit_game.version().get()
            + self.hide_game.version().get()
            + self.edit_version.version().get()
            + self.hide_version.version().get()
            + self.upload.version().get()
            + self.hide_image.version().get()
    }
}

#[component]
pub fn GamePage() -> impl IntoView {
    let params = use_params_map();
    let query = use_query_map();
    let slug = move || params.read().get("slug").unwrap_or_default();
    let version = move || query.read().get("v").and_then(|v| v.parse::<i64>().ok());
    let actions = PageActions::new();
    provide_context(actions);

    let game = Resource::new(move || (slug(), actions.generation()), |(s, _)| get_game(s));
    let reports = Resource::new(move || (slug(), actions.generation()), |(s, _)| get_reports(s));
    let config = Resource::new(move || (slug(), version(), actions.generation()), |(s, v, _)| get_config(s, v));

    view! {
        <Transition fallback=|| view! { <p class="loading">"Loading…"</p> }>
            {move || Suspend::new(async move {
                let g = match game.await {
                    Ok(g) => g,
                    Err(e) => return view! { <Window title="Error"><ErrorLine message=error_text(&e) /></Window> }.into_any(),
                };
                let reports = reports.await;
                let config = config.await;
                view! { <GameView game=g reports config version=version() /> }.into_any()
            })}
        </Transition>
    }
}

#[component]
fn GameView(
    game: GameDetail,
    reports: Result<Vec<ReportInfo>, ServerFnError>,
    config: Result<Recommendation, ServerFnError>,
    version: Option<i64>,
) -> impl IntoView {
    let actions = expect_context::<PageActions>();
    let selected: Option<VersionInfo> = version.and_then(|v| game.versions.iter().find(|x| x.id == v).cloned());
    let slug = game.slug.clone();
    let report_href = match version {
        Some(v) => format!("/games/{slug}/report?v={v}"),
        None => format!("/games/{slug}/report"),
    };
    let title = game.name.clone();
    let reports = reports.map(|rs| match version {
        Some(v) => rs.into_iter().filter(|r| r.version_id == Some(v)).collect(),
        None => rs,
    });

    let (shots_name, shots_slug, screenshots) = (game.name.clone(), game.slug.clone(), game.screenshots.clone());
    let shots = view! {
        <Window title="Screenshots" class="shots-win">
            <Gallery name=shots_name screenshots hide=actions.hide_image />
            <ActionError action=actions.hide_image />
            <UploadForm slug=shots_slug action=actions.upload />
        </Window>
    };

    view! {
        <Title text=title.clone() />
        <div class="row-top">
            <GameHeader game=game.clone() report_href=report_href.clone() />
            <Versions game=game.clone() selected=version />
        </div>
        {shots}
        {selected.map(|v| view! { <VersionFiles slug=slug.clone() version=v /> })}
        <div class="row-2">
            <ConfigWindow slug=slug.clone() config />
            <Reports slug=slug.clone() reports report_href />
        </div>
    }
}

#[component]
fn GameHeader(game: GameDetail, report_href: String) -> impl IntoView {
    let session = use_session();
    let actions = expect_context::<PageActions>();
    let slug = game.slug.clone();
    let version_href = format!("/games/{slug}/version");
    let meta: Vec<String> = [game.year.map(|y| y.to_string()), game.publisher.clone()].into_iter().flatten().collect();
    let aliases = game.aliases.join(" · ");
    let hidden = game.hidden;
    let edit = game.clone();
    view! {
        <Window title=game.name.to_uppercase() class="game-head">
            <div class="head-row">
            {game.box_shot.clone().map(|image| {
                let id = image.id;
                view! {
                    <div class="head-box">
                        <Shot image alt=format!("The box of {}", game.name) />
                        <HideShot id action=actions.hide_image />
                    </div>
                }
            })}
            <div class="head-body">
                <h1 class="game-name">
                    {game.name.clone()}
                    {game.platforms.iter().map(|p| view! { <PlatformBadge platform=*p /> }).collect_view()}
                    {hidden.then(|| view! { <span class="badge">"hidden"</span> })}
                </h1>
                {(!meta.is_empty()).then(|| view! { <p class="meta">{meta.join(" · ")}</p> })}
                {(!aliases.is_empty()).then(|| view! { <p class="aliases">"Also known as: " {aliases}</p> })}
                <p class="rating-line">
                    <RatingBar summary=game.rating.clone() />
                </p>
                <p class="buttons">
                    <A href=report_href attr:class="btn is-default" attr:accesskey="r">
                        <span class="hk">"R"</span>
                        "eport how it runs"
                    </A>
                    <A href=version_href attr:class="btn" attr:accesskey="v">
                        "Add "
                        <span class="hk">"v"</span>
                        "ersion"
                    </A>
                </p>
                {move || {
                    let staff = session.is_staff();
                    let g = edit.clone();
                    let (slug_a, slug_b) = (g.slug.clone(), g.slug.clone());
                    let year = g.year.map(|y| y.to_string()).unwrap_or_default();
                    let publisher = g.publisher.clone().unwrap_or_default();
                    let aliases = g.aliases.join(", ");
                    let name = g.name.clone();
                    view! {
                                <div class="staff-bar">
                                    {staff.then(|| view! {
                                    <ActionForm action=actions.hide_game attr:class="inline">
                                        <input type="hidden" name="slug" value=slug_a />
                                        <input type="hidden" name="hidden" value=(!hidden).to_string() />
                                        <ConfirmButton
                                            label=if hidden { "Unhide game" } else { "Hide game" }
                                            question=(!hidden).then(|| format!("Hide {} and everything about it from visitors?", g.name))
                                        />
                                    </ActionForm>
                                    })}
                                    <details class="edit">
                                        <summary class="btn small" class:is-staff=staff>{if staff { "Edit game" } else { "Correct game details" }}</summary>
                                        <ActionForm action=actions.edit_game attr:class="form">
                                            <input type="hidden" name="slug" value=slug_b />
                                            {(!staff).then(|| view! {
                                                <KeyField
                                                    id="f-game-key"
                                                    required=true
                                                    hint="The uuid= in the [game] section of the Rust-DOS game profile that added this game. Otherwise, only staff can change it."
                                                />
                                            })}
                                            <Field label="Name" name="name" value=name />
                                            <Field label="Year" name="year" value=year />
                                            <Field label="Publisher" name="publisher" value=publisher />
                                            <Field label="Aliases" name="aliases" value=aliases />
                                            <p class="form-buttons">
                                                <button type="submit" class="btn is-default" class:is-staff=staff>
                                                    "Save"
                                                </button>
                                            </p>
                                        </ActionForm>
                                    </details>
                                    <ActionError action=actions.edit_game />
                                    <ActionError action=actions.hide_game />
                                </div>
                    }
                }}
            </div>
            </div>
        </Window>
    }
}

/// A labelled one-line input.
#[component]
pub fn Field(
    label: &'static str,
    name: &'static str,
    #[prop(optional, into)] value: String,
    #[prop(optional)] required: bool,
    #[prop(optional)] placeholder: &'static str,
    #[prop(optional, into)] kind: Option<&'static str>,
) -> impl IntoView {
    let id = format!("f-{name}");
    view! {
        <div class="field">
            <label for=id.clone()>{label}</label>
            <input
                id=id
                class="input"
                name=name
                type=kind.unwrap_or("text")
                value=value
                required=required
                placeholder=placeholder
                autocomplete="off"
            />
        </div>
    }
}

#[component]
fn Versions(game: GameDetail, selected: Option<i64>) -> impl IntoView {
    let slug = game.slug.clone();
    let all_href = format!("/games/{slug}");
    view! {
        <Window title="Versions" class="versions">
            <ul class="vlist" role="list">
                <li class:is-sel=selected.is_none()>
                    <A href=all_href>
                        <Light rating=game.rating.overall />
                        " All versions"
                    </A>
                </li>
                {game
                    .versions
                    .into_iter()
                    .map(|v| {
                        let href = format!("/games/{slug}?v={}", v.id);
                        view! {
                            <li class:is-sel=selected == Some(v.id) class:is-hidden=v.hidden>
                                <A href=href>
                                    <Light rating=v.rating.overall />
                                    " "
                                    {v.label}
                                    <span class="muted">{format!(" {} files", v.files.len())}</span>
                                </A>
                                {v.platform.map(|p| view! { <PlatformBadge platform=p /> })}
                                {v.hidden.then(|| view! { <span class="badge">"hidden"</span> })}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        </Window>
    }
}

#[component]
fn VersionFiles(slug: String, version: VersionInfo) -> impl IntoView {
    let session = use_session();
    let actions = expect_context::<PageActions>();
    let v = version.clone();
    view! {
        <Window title=format!("Files: {}", version.label) class="files-win">
            {version.platform.map(|p| view! { <p class="platform-line">{format!("Platform: {}", p.label())}{p.is_windows().then_some(" · runs on Rust-DOS's built-in Windows (builtin_windows=true)")}</p> })}
            {if version.files.is_empty() {
                view! { <p class="muted">"No files listed for this version."</p> }.into_any()
            } else {
                view! {
                    <div class="scroll-x">
                        <table class="list files">
                            <thead>
                                <tr>
                                    <th scope="col">"File"</th>
                                    <th scope="col" class="num">"Size"</th>
                                    <th scope="col">"CRC32"</th>
                                    <th scope="col">"MD5"</th>
                                    <th scope="col">"SHA-1"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {version
                                    .files
                                    .iter()
                                    .map(|f| {
                                        view! {
                                            <tr>
                                                <td>{f.name.to_uppercase()}</td>
                                                <td class="num">{f.size.map(|s| s.to_string()).unwrap_or_default()}</td>
                                                <td class="hash">{f.crc32.clone().unwrap_or_default()}</td>
                                                <td class="hash">{f.md5.clone().unwrap_or_default()}</td>
                                                <td class="hash">{f.sha1.clone().unwrap_or_default()}</td>
                                            </tr>
                                        }
                                    })
                                    .collect_view()}
                            </tbody>
                        </table>
                    </div>
                }
                    .into_any()
            }}
            {(!version.ra_md5.is_empty()).then(|| view! { <p class="ra">"Archive hash: " <span class="hash">{version.ra_md5.join(", ")}</span></p> })}
            {version.launch.clone().map(|l| view! { <LaunchView launch=l /> })}
            {move || {
                let staff = session.is_staff();
                let v = v.clone();
                let (id_a, id_b) = (v.id.to_string(), v.id.to_string());
                let hide_question = (!v.hidden).then(|| format!("Hide the version \"{}\" from visitors?", v.label));
                view! {
                            <div class="staff-bar">
                                {staff.then(|| view! {
                                <ActionForm action=actions.hide_version attr:class="inline">
                                    <input type="hidden" name="id" value=id_a />
                                    <input type="hidden" name="hidden" value=(!v.hidden).to_string() />
                                    <ConfirmButton label=if v.hidden { "Unhide version" } else { "Hide version" } question=hide_question />
                                </ActionForm>
                                })}
                                <details class="edit">
                                    <summary class="btn small" class:is-staff=staff>{if staff { "Edit version" } else { "Correct this version" }}</summary>
                                    <ActionForm action=actions.edit_version attr:class="form">
                                        <input type="hidden" name="id" value=id_b />
                                        {(!staff).then(|| view! {
                                            <KeyField
                                                id="f-version-key"
                                                required=true
                                                hint="The uuid= in the [game] section of the Rust-DOS game profile that added this version. Files need a CRC32, MD5 or SHA-1. Otherwise, only staff can change it."
                                            />
                                        })}
                                        <Field label="Label" name="label" value=v.label.clone() required=true />
                                        <PlatformSelect value=v.platform />
                                        <div class="field wide">
                                            <label for="f-files">"Files"</label>
                                            <textarea id="f-files" name="files" class="input" rows="8">
                                                {server_escaped(file_lines(&v.files))}
                                            </textarea>
                                        </div>
                                        <Field label="Archive hashes" name="ra_md5" value=v.ra_md5.join(", ") />
                                        <LaunchFields value=v.launch.clone() />
                                        <p class="form-buttons">
                                            <button type="submit" class="btn is-default" class:is-staff=staff>
                                                "Save"
                                            </button>
                                        </p>
                                    </ActionForm>
                                </details>
                                <ActionError action=actions.edit_version />
                                <ActionError action=actions.hide_version />
                            </div>
                }
            }}
            <p class="muted small">{format!("Version id {} · /games/{slug}?v={}", version.id, version.id)}</p>
        </Window>
    }
}

#[component]
fn ConfigWindow(slug: String, config: Result<Recommendation, ServerFnError>) -> impl IntoView {
    let session = use_session();
    let actions = expect_context::<PageActions>();
    let rec = match config {
        Ok(r) => r,
        Err(e) => return view! { <Window title="Recommended settings"><ErrorLine message=error_text(&e) /></Window> }.into_any(),
    };
    let scope = match (rec.scope, rec.version_id) {
        (Scope::Version, _) => "from reports for this version",
        (Scope::Game, Some(_)) => "from reports for all versions (too few for this one)",
        (Scope::Game, None) => "from reports for all versions",
    };
    let api = match rec.version_id {
        Some(v) => format!("/api/v1/games/{slug}/config?version={v}&format=ini"),
        None => format!("/api/v1/games/{slug}/config?format=ini"),
    };
    let blessed = matches!(rec.source, RecommendationSource::Blessed { .. });
    let version = rec.version_id;
    let badge = match &rec.source {
        RecommendationSource::Blessed { blessed_by, report_id } => view! {
            <p class="source blessed">
                "★ Blessed by "
                {blessed_by.clone().unwrap_or_else(|| "staff".into())}
                " · "
                <a href=format!("#report-{report_id}")>"report #"{*report_id}</a>
            </p>
        }
        .into_any(),
        RecommendationSource::Consensus { reports } => view! {
            <p class="source">{format!("Community consensus of {reports} report{}, {scope}", if *reports == 1 { "" } else { "s" })}</p>
        }
        .into_any(),
        RecommendationSource::None => view! { <p class="source">"No settings reported yet."</p> }.into_any(),
    };
    let has_settings = !rec.settings.is_empty();
    // Reports that say the game runs without any.
    let defaults = !has_settings && !matches!(rec.source, RecommendationSource::None);
    // Without settings too, it can have the game's [launch].
    let ini = (has_settings || defaults).then(|| rec.ini.clone()).filter(|ini| !ini.is_empty());
    view! {
        <Window title="Recommended settings" class="config">
            {badge}
            {defaults.then(|| view! { <p class="muted">"No settings needed: Rust-DOS's defaults."</p> })}
            {has_settings.then(|| view! { <RecommendedTable settings=rec.settings.clone() /> })}
            {ini
                .map(|ini| {
                    view! {
                        <h3 class="sub">"rust-dos.conf"</h3>
                        <pre class="code ini">{ini}</pre>
                        <p class="muted small">
                            <a href=api.clone()>{api.clone()}</a>
                        </p>
                    }
                })}
            {rec.speed_range
                .map(|range| {
                    view! {
                        <h3 class="sub">"Speed range"</h3>
                        <p class="muted small">"The lowest speed worth playing at, and the one the game runs as it should at. A Rust-DOS that has speed ranges offers it with the settings."</p>
                        <pre class="code">{format!("[emulator]\ncycles=auto {range}")}</pre>
                    }
                })}
            {rec.touch
                .as_ref()
                .map(|touch| {
                    view! {
                        <h3 class="sub">"Touchscreen"</h3>
                        <p class="muted small">{format!("{}. Rust-DOS offers it on a device with a touchscreen.", touch.describe())}</p>
                        <pre class="code">{format!("[touch]\n{touch}")}</pre>
                    }
                })}
            {rec.gamepad
                .clone()
                .map(|lines| {
                    view! {
                        <h3 class="sub">"Gamepad mapping"</h3>
                        <p class="muted small">"The [gamepad] section of the game's profile. Rust-DOS offers it with the settings."</p>
                        <pre class="code gamepad">{lines.join("\n")}</pre>
                    }
                })}
            {move || {
                let slug = slug.clone();
                (blessed && session.is_staff())
                    .then(move || {
                        view! {
                            <ActionForm action=actions.unbless attr:class="inline">
                                <input type="hidden" name="slug" value=slug.clone() />
                                {version.map(|v| view! { <input type="hidden" name="version" value=v.to_string() /> })}
                                <ConfirmButton
                                    label="Remove blessing"
                                    question="Remove the blessing? The recommended settings go back to what the reports agree on.".to_string()
                                />
                            </ActionForm>
                            <ActionError action=actions.unbless />
                        }
                    })
            }}
        </Window>
    }
    .into_any()
}

#[component]
fn Reports(slug: String, reports: Result<Vec<ReportInfo>, ServerFnError>, report_href: String) -> impl IntoView {
    let body = match reports {
        Ok(rs) if rs.is_empty() => view! {
            <p class="empty">
                "Nobody has reported on this yet. "
                <A href=report_href>"Be the first."</A>
            </p>
        }
        .into_any(),
        Ok(rs) => view! { <ol class="reports">{rs.into_iter().map(|r| view! { <ReportCard slug=slug.clone() report=r /> }).collect_view()}</ol> }
            .into_any(),
        Err(e) => view! { <ErrorLine message=error_text(&e) /> }.into_any(),
    };
    view! {
        <Window title="Reports" class="reports-win">
            {body}
        </Window>
    }
}

#[component]
fn ReportCard(slug: String, report: ReportInfo) -> impl IntoView {
    let session = use_session();
    let actions = expect_context::<PageActions>();
    let r = report.clone();
    let anchor = format!("report-{}", report.id);
    view! {
        <li id=anchor class="report" class:is-hidden=report.hidden class:is-blessed=report.blessed>
            <div class="report-head">
                <Light rating=Some(report.rating) label=true />
                {report.blessed.then(|| view! { <span class="badge star" title="Recommended configuration">"★ blessed"</span> })}
                {report.hidden.then(|| view! { <span class="badge">"hidden"</span> })}
            </div>
            <p class="report-meta">
                {date(report.created_at)}
                {(date(report.updated_at) != date(report.created_at) && report.updated_at > report.created_at)
                    .then(|| format!(" (updated {})", date(report.updated_at)))}
                {report.version_label.clone().map(|l| format!(" · {l}"))}
                {report.rust_dos_version.clone().map(|v| format!(" · Rust-DOS {v}"))}
                " · "
                {match &report.author {
                    Some(a) => view! { <span class="staff">{a.clone()}</span> }.into_any(),
                    None => view! { <span>"anonymous"</span> }.into_any(),
                }}
            </p>
            {report.description.clone().map(|d| view! { <p class="description">{d}</p> })}
            {report.notes.clone().map(|n| view! { <p class="notes">{n}</p> })}
            {(!report.game_fixes.is_empty())
                .then(|| {
                    view! {
                        <p class="game-fixes" title="Rust-DOS's fixes for this game's own bugs that applied in the run">
                            "Game fixes: "{report.game_fixes.join(", ")}
                        </p>
                    }
                })}
            <SettingChips settings=report.settings.clone() chosen_only=report.chosen_only />
            <GamepadMapping lines=report.gamepad.clone() />
            {report.touch.as_ref().map(|t| view! { <p class="muted small">{format!("On a touchscreen: {}", t.describe())}</p> })}
            {report.speed_range.map(|range| view! { <p class="muted small">{format!("Played at {range} cycles")}</p> })}
            {move || {
                session
                    .is_staff()
                    .then(|| {
                        let r = r.clone();
                        let edit = format!("/reports/{}/edit?game={}", r.id, slug);
                        let source = r.source.clone().unwrap_or_default();
                        view! {
                            <div class="staff-bar">
                                <ActionForm action=actions.hide_report attr:class="inline">
                                    <input type="hidden" name="id" value=r.id.to_string() />
                                    <input type="hidden" name="hidden" value=(!r.hidden).to_string() />
                                    <ConfirmButton
                                        label=if r.hidden { "Unhide" } else { "Hide" }
                                        question=(!r.hidden).then(|| format!("Hide report #{} from visitors?", r.id))
                                    />
                                </ActionForm>
                                {(!r.blessed && !r.hidden)
                                    .then(|| {
                                        view! {
                                            <ActionForm action=actions.bless attr:class="inline">
                                                <input type="hidden" name="id" value=r.id.to_string() />
                                                <button type="submit" class="btn small is-staff">
                                                    "★ Bless"
                                                </button>
                                            </ActionForm>
                                        }
                                    })}
                                <A href=edit attr:class="btn small is-staff">
                                    "Edit"
                                </A>
                                <A href=format!("/mod?source={source}") attr:class="source-link" attr:title="Everything from this source">
                                    {format!("src {}", source.chars().take(8).collect::<String>())}
                                </A>
                            </div>
                        }
                    })
            }}
        </li>
    }
}
