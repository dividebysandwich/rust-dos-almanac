use crate::app::components::{Counts, ErrorLine, Light, PlatformBadge, StopLight, Window, date, error_text};
use crate::app::fns::search_games;
use crate::model::{GamePage, GameSummary, PlatformFilter};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use std::time::Duration;

/// How long typing has to pause before the results follow.
const SEARCH_DELAY: Duration = Duration::from_millis(250);

#[component]
pub fn HomePage() -> impl IntoView {
    let query = use_query_map();
    let q = move || query.read().get("q").unwrap_or_default();
    let page = move || query.read().get("page").and_then(|p| p.parse::<u64>().ok()).unwrap_or(1).max(1);
    let platform = move || query.read().get("platform").and_then(|p| PlatformFilter::parse(&p)).unwrap_or_default();
    let results = Resource::new(move || (q(), platform(), page()), |(q, f, p)| search_games(q, f, p));
    let pending = RwSignal::new(false);

    // Search as you type: the query lives in the URL, so results stay
    // linkable and the back button works. Typing replaces the history entry
    // rather than adding one per keystroke.
    let navigate = use_navigate();
    let input = NodeRef::<leptos::html::Input>::new();
    let filter = NodeRef::<leptos::html::Select>::new();
    let timer = StoredValue::new(None::<TimeoutHandle>);
    let sent = StoredValue::new(None::<String>);
    let search = move |text: String| {
        let text = text.trim().to_string();
        sent.set_value(Some(text.clone()));
        let f = filter.get_untracked().and_then(|el| PlatformFilter::parse(&el.value())).unwrap_or_default();
        navigate(&search_href(&text, f, 1), NavigateOptions { replace: true, scroll: false, ..Default::default() });
    };
    let cancel = move || {
        if let Some(t) = timer.get_value() {
            t.clear();
        }
    };
    let on_input = {
        let search = search.clone();
        move |ev: leptos::ev::Event| {
            cancel();
            let text = event_target_value(&ev);
            let search = search.clone();
            timer.set_value(set_timeout_with_handle(move || search(text), SEARCH_DELAY).ok());
        }
    };
    let on_filter = {
        let search = search.clone();
        move |_| {
            cancel();
            if let Some(el) = input.get() {
                search(el.value());
            }
        }
    };
    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        cancel();
        if let Some(el) = input.get() {
            search(el.value());
        }
    };
    // When the URL changes some other way (back, forward, a link), show its
    // query in the box; never overwrite what is being typed.
    Effect::new(move |_| {
        let q = q();
        if sent.get_value().as_deref() != Some(q.as_str())
            && let Some(el) = input.get()
        {
            el.set_value(&q);
        }
    });

    view! {
        <Title text="" />
        <div class="row-top">
            <Window title="RUST-DOS ALMANAC" class="hero">
                <div class="hero-body">
                    <h1 class="logo">"Rust-DOS Almanac"</h1>
                    <p class="tagline">
                        "How DOS and Windows games run, and the settings that make them run well"
                        <span class="cursor" aria-hidden="true">
                            "_"
                        </span>
                    </p>
                    <form method="get" action="/" class="search" role="search" on:submit=on_submit>
                        <label for="q">
                            <span class="hk">"S"</span>
                            "earch"
                        </label>
                        <input
                            id="q"
                            name="q"
                            class="input"
                            type="search"
                            value=q
                            accesskey="s"
                            placeholder="Game name"
                            autocomplete="off"
                            aria-controls="results"
                            node_ref=input
                            on:input=on_input
                        />
                        <span class="select platform-filter">
                            <select name="platform" class="input" aria-label="Platform" node_ref=filter on:change=on_filter>
                                {[(PlatformFilter::All, "All"), (PlatformFilter::Dos, "DOS"), (PlatformFilter::Windows, "Windows")]
                                    .map(|(f, text)| view! { <option value=f.as_str() selected=move || platform() == f>{text}</option> })
                                    .collect_view()}
                            </select>
                        </span>
                        <button class="btn is-default" type="submit">
                            "Search"
                        </button>
                    </form>
                    <p class="buttons">
                        <A href="/new" attr:class="btn">
                            <span class="hk">"N"</span>
                            "ew game"
                        </A>
                        <A href="/about" attr:class="btn">
                            <span class="hk">"A"</span>
                            "bout"
                        </A>
                    </p>
                </div>
            </Window>
            <Window title="Stoplight" class="legend-win">
                <StopLight />
                <p class="muted">"Settings are what most players found best. A ★ means a moderator picked them."</p>
            </Window>
        </div>
        // Only before a search, so it doesn't push what was searched for down.
        <Show when=move || q().is_empty() && page() == 1 && platform() == PlatformFilter::All>
            <ShareWindow />
        </Show>
        <Window
            title=Signal::derive(move || {
                let mut title = if q().is_empty() { "Recently updated".to_string() } else { format!("Search: {}", q()) };
                match platform() {
                    PlatformFilter::All => {}
                    PlatformFilter::Dos => title.push_str(" (DOS)"),
                    PlatformFilter::Windows => title.push_str(" (Windows)"),
                }
                if pending.get() { format!("{title} …") } else { title }
            })
            class="results"
        >
            <div id="results" class="results-body" class:is-pending=move || pending.get()>
            <Transition fallback=|| view! { <p class="muted">"Loading…"</p> } set_pending=pending>
                {move || Suspend::new(async move {
                    match results.await {
                        Ok(found) if found.games.is_empty() => {
                            view! {
                                <p class="sr-only" role="status">"No games found"</p>
                                <p class="empty">
                                    "No games found. "
                                    <A href="/new">"Add one?"</A>
                                </p>
                            }
                                .into_any()
                        }
                        Ok(GamePage { games, total, page, pages }) => {
                            let mut count = format!("{total} game{}", if total == 1 { "" } else { "s" });
                            if pages > 1 {
                                count.push_str(&format!(", page {page} of {pages}"));
                            }
                            view! {
                                <p class="sr-only" role="status">{count}</p>
                                <Pager id="page-top" label="Pages, above the list" q=q() platform=platform() page pages />
                                <GameList games />
                                <Pager id="page-bottom" label="Pages, below the list" q=q() platform=platform() page pages />
                            }
                                .into_any()
                        }
                        Err(e) => view! { <ErrorLine message=error_text(&e) /> }.into_any(),
                    }
                })}
            </Transition>
            </div>
        </Window>
    }
}

/// The three ways to send a game's settings to the almanac.
#[component]
fn ShareWindow() -> impl IntoView {
    view! {
        <Window title="Share your settings" class="prose">
            <p>"Does a game run well for you? Send your settings, with no copying line by line:"</p>
            <ul class="share" role="list">
                <li>
                    <b>"In Rust-DOS: "</b>
                    "start the game, press Ctrl+F12 and choose Report settings to Almanac on the Emulator page."
                </li>
                <li>
                    <b>"Here: "</b>
                    "find the game above, choose Report how it runs and give it your .conf file. For a game that isn't here yet, start with "
                    <A href="/new">"New game"</A>
                    "."
                </li>
                <li>
                    <b>"From a command line: "</b>
                    <code>"rust-dos --game NAME report PROGRAM"</code>
                    " sends a game profile's settings."
                </li>
            </ul>
            <p class="muted">"Reports carry the machine's settings, the game's details, your rating and your notes, and, if you have them for the game, your gamepad mapping, the speeds you played it at and how you play it on a touchscreen. Rust-DOS adds its version and the program's file name, size and checksums. Your drives, paths and commands are never sent."</p>
        </Window>
    }
}

/// How many pages are linked on each side of the current one.
const PAGES_AROUND: u64 = 2;

/// The page numbers to show: the first, the last and those around `page`.
/// `None` stands for the pages left out between two of them.
fn page_numbers(page: u64, pages: u64) -> Vec<Option<u64>> {
    let mut out = Vec::new();
    let mut last = 0;
    for p in (1..=pages).filter(|p| *p == 1 || *p == pages || p.abs_diff(page) <= PAGES_AROUND) {
        match p - last {
            1 => {}
            // The dots would take the place of a single page.
            2 => out.push(Some(p - 1)),
            _ => out.push(None),
        }
        out.push(Some(p));
        last = p;
    }
    out
}

/// Links to the other pages of a search, and a box to type a page's number
/// in. Nothing when there is only one page. It is above the list and below
/// it: `id` is the box's and `label` names the pager, each its own.
#[component]
fn Pager(id: &'static str, label: &'static str, q: String, platform: PlatformFilter, page: u64, pages: u64) -> impl IntoView {
    if pages <= 1 {
        return ().into_any();
    }
    // Not the router's `A`, which looks at the path only and so would mark
    // every page as the current one.
    let step = |text: &'static str, to: Option<u64>| match to {
        Some(p) => view! { <a href=search_href(&q, platform, p) class="btn">{text}</a> }.into_any(),
        None => view! { <span class="btn is-off" aria-hidden="true">{text}</span> }.into_any(),
    };
    let prev = step("◄ Previous", (page > 1).then(|| page - 1));
    let next = step("Next ►", (page < pages).then(|| page + 1));
    let numbers = page_numbers(page, pages)
        .into_iter()
        .map(|n| match n {
            None => view! { <li class="page-gap">"..."</li> }.into_any(),
            Some(p) => {
                let current = (p == page).then_some("page");
                view! {
                    <li>
                        <a
                            href=search_href(&q, platform, p)
                            class=if p == page { "btn small is-current" } else { "btn small" }
                            aria-label=format!("Page {p}")
                            aria-current=current
                        >
                            {p}
                        </a>
                    </li>
                }
                    .into_any()
            }
        })
        .collect_view();
    // The form works without scripts too; with them, it doesn't reload.
    let navigate = use_navigate();
    let input = NodeRef::<leptos::html::Input>::new();
    let on_submit = {
        let q = q.clone();
        move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            if let Some(el) = input.get()
                && let Ok(p) = el.value().trim().parse::<u64>()
            {
                // The box outlives the page change; don't leave an old number.
                el.set_value("");
                navigate(&search_href(&q, platform, p.clamp(1, pages)), NavigateOptions::default());
            }
        }
    };
    view! {
        <nav class="pager" aria-label=label>
            {prev}
            <ol class="pages" role="list">{numbers}</ol>
            {next}
            <form method="get" action="/" class="page-jump" on:submit=on_submit>
                {(!q.is_empty()).then(|| view! { <input type="hidden" name="q" value=q.clone() /> })}
                {(platform != PlatformFilter::All).then(|| view! { <input type="hidden" name="platform" value=platform.as_str() /> })}
                <label for=id>"Go to page"</label>
                <input
                    id=id
                    name="page"
                    class="input"
                    type="number"
                    min="1"
                    max=pages
                    required
                    autocomplete="off"
                    node_ref=input
                />
                <span>{format!("of {pages}")}</span>
                <button class="btn small" type="submit">
                    "Go"
                </button>
            </form>
        </nav>
    }
        .into_any()
}

/// The front page's address for a search; pages count from 1.
fn search_href(q: &str, platform: PlatformFilter, page: u64) -> String {
    let mut parts = Vec::new();
    if !q.is_empty() {
        parts.push(format!("q={}", urlencode(q)));
    }
    if platform != PlatformFilter::All {
        parts.push(format!("platform={}", platform.as_str()));
    }
    if page > 1 {
        parts.push(format!("page={page}"));
    }
    if parts.is_empty() { "/".into() } else { format!("/?{}", parts.join("&")) }
}

pub fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[component]
pub fn GameList(games: Vec<GameSummary>) -> impl IntoView {
    view! {
        <table class="list games">
            <thead>
                <tr>
                    <th scope="col" class="lamp-col">
                        <span class="sr-only">"Rating"</span>
                    </th>
                    <th scope="col" class="box-col">
                        <span class="sr-only">"Box"</span>
                    </th>
                    <th scope="col">"Game"</th>
                    <th scope="col">"Platform"</th>
                    <th scope="col">"Year"</th>
                    <th scope="col">"Publisher"</th>
                    <th scope="col">"Reports"</th>
                    <th scope="col">"Updated"</th>
                </tr>
            </thead>
            <tbody>
                {games
                    .into_iter()
                    .map(|g| {
                        let href = format!("/games/{}", g.slug);
                        view! {
                            <tr class:is-hidden=g.hidden>
                                <td class="lamp-col">
                                    <Light rating=g.rating.overall />
                                </td>
                                <td class="box-col">
                                    {g.box_shot.map(|b| view! { <img src=b.thumb_url alt="" loading="lazy" /> })}
                                </td>
                                <td class="name">
                                    <A href=href>{g.name}</A>
                                    {g.hidden.then(|| view! { <span class="badge">"hidden"</span> })}
                                </td>
                                <td data-label="Platform" class="platforms">
                                    {g.platforms.iter().map(|p| view! { <PlatformBadge platform=*p /> }).collect_view()}
                                </td>
                                <td data-label="Year">{g.year.map(|y| y.to_string()).unwrap_or_default()}</td>
                                <td data-label="Publisher">{g.publisher.unwrap_or_default()}</td>
                                <td data-label="Reports">
                                    <Counts summary=g.rating />
                                </td>
                                <td data-label="Updated">{date(g.updated_at)}</td>
                            </tr>
                        }
                    })
                    .collect_view()}
            </tbody>
        </table>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(page: u64, pages: u64) -> String {
        page_numbers(page, pages).iter().map(|n| n.map_or("...".into(), |p| p.to_string())).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn page_numbers_leave_out_far_pages() {
        assert_eq!(shown(1, 1), "1");
        assert_eq!(shown(2, 3), "1 2 3");
        assert_eq!(shown(1, 20), "1 2 3 ... 20");
        assert_eq!(shown(10, 20), "1 ... 8 9 10 11 12 ... 20");
        assert_eq!(shown(20, 20), "1 ... 18 19 20");
        // Never dots for a single page.
        assert_eq!(shown(5, 9), "1 2 3 4 5 6 7 8 9");
        assert_eq!(shown(6, 11), "1 ... 4 5 6 7 8 ... 11");
    }

    #[test]
    fn the_first_page_has_no_number_in_its_address() {
        assert_eq!(search_href("", PlatformFilter::All, 1), "/");
        assert_eq!(search_href("a b", PlatformFilter::Dos, 3), "/?q=a+b&platform=dos&page=3");
    }
}
