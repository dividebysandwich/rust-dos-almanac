use crate::app::components::{ErrorLine, Window, error_text, label_of};
use crate::app::fns::get_stats;
use crate::model::{ERAS, EraStats, GameTally, PlatformStats, Rating, SettingCount, SettingValues, StatValue, Stats};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;

#[component]
pub fn StatsPage() -> impl IntoView {
    let stats = Resource::new(|| (), |_| get_stats());
    view! {
        <Title text="Statistics" />
        <Transition fallback=|| view! { <p class="loading">"Loading…"</p> }>
            {move || Suspend::new(async move {
                match stats.await {
                    Ok(s) => view! { <StatsView stats=s /> }.into_any(),
                    Err(e) => view! { <ErrorLine message=error_text(&e) /> }.into_any(),
                }
            })}
        </Transition>
    }
}

#[component]
fn StatsView(stats: Stats) -> impl IntoView {
    let Stats { games, reports, platforms, eras, games_with_settings, most_set, values } = stats;
    view! {
        <Window title="Game compatibility" class="stats">
            <Compatibility games reports platforms />
        </Window>
        {(!eras.is_empty())
            .then(|| {
                view! {
                    <Window title="Compatibility by era" class="stats">
                        <Eras eras />
                    </Window>
                }
            })}
        {if games_with_settings == 0 {
            view! {
                <Window title="Settings">
                    <p class="empty">"No report says yet which settings a game runs well with."</p>
                </Window>
            }
                .into_any()
        } else {
            view! {
                <Window title="Settings games need most" class="stats">
                    <p>
                        "How many of the " {count(games_with_settings, "game")}
                        " with known settings each setting is recommended for. The others run at Rust-DOS's default, or no report says."
                    </p>
                    <MostSet settings=most_set of=games_with_settings />
                </Window>
                <Window title="Most common values" class="stats">
                    <p>"What is recommended for the settings that matter most, out of the games where it is known. Each game counts once, however many reports it has."</p>
                    <div class="stat-grid">{values.into_iter().map(|v| view! { <Values setting=v /> }).collect_view()}</div>
                </Window>
            }
                .into_any()
        }}
    }
}

#[component]
fn Compatibility(games: GameTally, reports: u32, platforms: Vec<PlatformStats>) -> impl IntoView {
    if games.total() == 0 {
        return view! {
            <p class="empty">
                "No games yet. "
                <A href="/new">"Add one?"</A>
            </p>
        }
        .into_any();
    }
    let rows = std::iter::once(("All games", games)).chain(platforms.into_iter().map(|p| (p.platform.map_or("Unknown platform", |p| p.label()), p.games))).collect();
    view! {
        <p>
            {count(games.total(), "game")} ", " {count(reports, "report")} ". "
            {(games.rated() > 0)
                .then(|| {
                    view! {
                        <span class="stat-lead">
                            {percent(games.green, games.rated())} " of the games with reports run great, "
                            {percent(games.green + games.yellow, games.rated())} " are at least playable."
                        </span>
                    }
                })}
        </p>
        <TallyTable by="Platform" rows />
        <p class="muted">"A game counts by the colour most of its reports give it. One with versions for several platforms counts for each."</p>
    }
    .into_any()
}

/// Which era's games run how well; the games' years say which they are of.
#[component]
fn Eras(eras: Vec<EraStats>) -> impl IntoView {
    let rows = eras.into_iter().map(|e| (e.era.and_then(|i| ERAS.get(i)).map_or("Unknown year", |(_, name)| *name), e.games)).collect();
    view! {
        <TallyTable by="Released" rows />
        <p class="muted">"By the year a game came out."</p>
    }
}

/// Games by rating, a row for each of `rows`; `by` says what the rows are.
#[component]
fn TallyTable(by: &'static str, rows: Vec<(&'static str, GameTally)>) -> impl IntoView {
    view! {
        <table class="stat-table compat">
            <thead>
                <tr>
                    <th scope="col">{by}</th>
                    <th scope="col" class="bar-col">
                        <span class="sr-only">"Share of the games with reports"</span>
                    </th>
                    {Rating::ALL
                        .map(|r| {
                            view! {
                                <th scope="col" class="num">
                                    <span class=format!("lamp light-{}", r.as_str()) aria-hidden="true"></span>
                                    " "
                                    {short(r)}
                                </th>
                            }
                        })
                        .collect_view()}
                    <th scope="col" class="num">"No reports"</th>
                </tr>
            </thead>
            <tbody>
                {rows
                    .into_iter()
                    .map(|(name, t)| {
                        view! {
                            <tr>
                                <th scope="row">{name}</th>
                                <td class="bar-col">
                                    <RatingShare tally=t />
                                </td>
                                {Rating::ALL.map(|r| view! { <td class="num" data-label=short(r)>{of(&t, r)}</td> }).collect_view()}
                                <td class="num" data-label="No reports">{t.unrated}</td>
                            </tr>
                        }
                    })
                    .collect_view()}
            </tbody>
        </table>
    }
}

/// The rated games of `tally` as one bar in the stoplight's colours. The
/// numbers are in the table's cells.
#[component]
fn RatingShare(tally: GameTally) -> impl IntoView {
    view! {
        <span class="bar" aria-hidden="true">
            {Rating::ALL
                .into_iter()
                .filter(|r| of(&tally, *r) > 0)
                .map(|r| {
                    let n = of(&tally, r);
                    let title = format!("{}: {n} of {} ({})", r.label(), tally.rated(), percent(n, tally.rated()));
                    view! { <span class=format!("seg light-{}", r.as_str()) style=format!("flex-grow:{n}") title=title></span> }
                })
                .collect_view()}
        </span>
    }
}

#[component]
fn MostSet(settings: Vec<SettingCount>, of: u32) -> impl IntoView {
    if settings.is_empty() {
        return view! { <p class="empty">"None: every game runs at Rust-DOS's defaults."</p> }.into_any();
    }
    view! {
        <table class="stat-table">
            <thead class="sr-only">
                <tr>
                    <th scope="col">"Setting"</th>
                    <th scope="col">"Share"</th>
                    <th scope="col">"Games"</th>
                </tr>
            </thead>
            <tbody>
                {settings.into_iter().map(|s| view! { <Row name=label_of(&s.section, &s.key) games=s.games of /> }).collect_view()}
            </tbody>
        </table>
    }
    .into_any()
}

#[component]
fn Values(setting: SettingValues) -> impl IntoView {
    let of = setting.games;
    view! {
        <table class="stat-table">
            <caption>
                {label_of(&setting.section, &setting.key)}
                " "
                <span class="muted">{count(of, "game")}</span>
            </caption>
            <thead class="sr-only">
                <tr>
                    <th scope="col">"Value"</th>
                    <th scope="col">"Share"</th>
                    <th scope="col">"Games"</th>
                </tr>
            </thead>
            <tbody>
                {setting
                    .values
                    .into_iter()
                    .map(|v| {
                        let name = match v.value {
                            StatValue::Set(value) => value,
                            StatValue::Default => "(default)".into(),
                            StatValue::Other => "(other values)".into(),
                        };
                        view! { <Row name games=v.games of /> }
                    })
                    .collect_view()}
            </tbody>
        </table>
    }
}

/// A name, a bar for its share of `of` games, and the numbers.
#[component]
fn Row(name: String, games: u32, of: u32) -> impl IntoView {
    let share = f64::from(games) * 100.0 / f64::from(of.max(1));
    view! {
        <tr title=format!("{name}: {games} of {}", count(of, "game"))>
            <th scope="row">{name.clone()}</th>
            <td class="bar-col">
                <span class="bar" aria-hidden="true">
                    <span class="fill" style=format!("width:{share:.1}%")></span>
                </span>
            </td>
            <td class="num">
                {games} " " <span class="pct">{format!("{:>4}", percent(games, of))}</span>
            </td>
        </tr>
    }
}

fn short(r: Rating) -> &'static str {
    match r {
        Rating::Green => "Runs great",
        Rating::Yellow => "Playable",
        Rating::Red => "Not playable",
    }
}

fn of(t: &GameTally, r: Rating) -> u32 {
    match r {
        Rating::Green => t.green,
        Rating::Yellow => t.yellow,
        Rating::Red => t.red,
    }
}

fn count(n: u32, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// `n` of `of` in whole percent; 0% and 100% only for none and all.
fn percent(n: u32, of: u32) -> String {
    let p = f64::from(n) * 100.0 / f64::from(of.max(1));
    match p.round() as u32 {
        0 if n > 0 => "<1%".into(),
        100 if n < of => "99%".into(),
        p => format!("{p}%"),
    }
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn only_none_and_all_round_to_the_ends() {
        assert_eq!([percent(0, 0), percent(0, 5), percent(1, 1000), percent(1, 3), percent(999, 1000), percent(5, 5)], ["0%", "0%", "<1%", "33%", "99%", "100%"]);
    }
}
