//! Which settings to recommend for a game.
//!
//! A staff-blessed report wins. Without one, every setting takes the value
//! most reports chose: Rust-DOS offers a fixed set of values, so an average
//! of 128 and 256 MB would be meaningless, and one odd report shouldn't move
//! the advice. Green reports count fully, yellow half; red reports describe
//! what didn't work, so they don't vote.
//!
//! A report that holds chosen settings only (`chosen_only`) votes for
//! nothing on each setting it leaves out: the game ran at Rust-DOS's
//! default. Where nothing wins, the setting isn't recommended.
//!
//! A gamepad mapping is one report's as a whole (`gamepad_for`). A speed
//! range is the medians of several (`speed_range_for`). Yellow reports'
//! ranges and touch settings count where no green one has any
//! (`green_else_yellow`).

use super::entities::{blessing, game, game_version, report, report_setting, user};
use super::error::Result;
use crate::model::{
    LaunchInfo, Platform, Rating, RatingSummary, Recommendation, RecommendationSource, RecommendedSetting, ReportInfo, ReportNote,
    Scope,
};
use crate::settings_schema;
use crate::speed_range::{MIN_VERSION_RANGES, SpeedRange};
use crate::touch::Touch;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use std::collections::{BTreeMap, HashMap};

/// Below this many voting reports for a version, reports for every version count.
pub const MIN_VERSION_REPORTS: usize = 3;

#[derive(Clone, Debug)]
pub struct Vote {
    pub rating: Rating,
    pub created_at: i64,
    /// (section, key, value), normalised.
    pub settings: Vec<(String, String, String)>,
    /// What `settings` leaves out was at the default.
    pub chosen_only: bool,
}

fn weight(r: Rating) -> f64 {
    match r {
        Rating::Green => 1.0,
        Rating::Yellow => 0.5,
        Rating::Red => 0.0,
    }
}

/// Per (order, section, key): how many reports say something of it, and the
/// tally of each value, None being nothing.
type Tallies = BTreeMap<(usize, String, String), (u32, HashMap<Option<String>, Tally>)>;

#[derive(Default)]
struct Tally {
    score: f64,
    count: u32,
    latest_green: Option<i64>,
}

impl Tally {
    fn add(&mut self, v: &Vote) {
        self.score += weight(v.rating);
        self.count += 1;
        if v.rating == Rating::Green {
            self.latest_green = self.latest_green.max(Some(v.created_at));
        }
    }
}

pub fn consensus(votes: &[Vote]) -> Vec<RecommendedSetting> {
    let mut by_key: Tallies = BTreeMap::new();
    for v in votes.iter().filter(|v| weight(v.rating) > 0.0) {
        for (section, key, value) in &v.settings {
            let entry = by_key
                .entry((settings_schema::order(section, key), section.clone(), key.clone()))
                .or_insert_with(|| (0, HashMap::new()));
            entry.0 += 1;
            entry.1.entry(Some(value.clone())).or_default().add(v);
        }
    }
    for v in votes.iter().filter(|v| v.chosen_only && weight(v.rating) > 0.0) {
        for ((_, section, key), entry) in &mut by_key {
            if !v.settings.iter().any(|(s, k, _)| s == section && k == key) {
                entry.0 += 1;
                entry.1.entry(None).or_default().add(v);
            }
        }
    }

    let mut out = Vec::new();
    for ((_, section, key), (voters, tallies)) in by_key {
        let def = settings_schema::find(&section, &key);
        let top = tallies.values().map(|t| t.score).fold(f64::MIN, f64::max);
        let mut tied: Vec<(&Option<String>, &Tally)> = tallies.iter().filter(|(_, t)| (t.score - top).abs() < 1e-9).collect();
        if tied.len() > 1 {
            // The value of the most recent green report among the tied ones.
            let newest = tied.iter().filter_map(|(_, t)| t.latest_green).max();
            if newest.is_some() {
                tied.retain(|(_, t)| t.latest_green == newest);
            }
        }
        // As many say that it needs nothing.
        if tied.iter().any(|(value, _)| value.is_none()) {
            continue;
        }
        if tied.len() > 1
            && let Some(def) = def
        {
            // Numeric settings: the value nearest the median of everyone's choices.
            let mut all: Vec<f64> = tallies
                .iter()
                .filter_map(|(v, t)| def.numeric_value(v.as_deref()?).map(|n| std::iter::repeat_n(n, t.count as usize)))
                .flatten()
                .collect();
            if !all.is_empty() {
                all.sort_by(f64::total_cmp);
                let median = all[all.len() / 2];
                let far = |v: &Option<String>| {
                    let number = v.as_deref().and_then(|v| def.numeric_value(v));
                    number.map_or(f64::MAX, |n| (n - median).abs())
                };
                tied.sort_by(|(a, _), (b, _)| far(a).total_cmp(&far(b)).then_with(|| a.cmp(b)));
                tied.truncate(1);
            }
        }
        tied.sort_by_key(|(v, _)| *v);
        let (Some(value), tally) = (tied[0].0.clone(), tied[0].1) else { continue };
        out.push(RecommendedSetting { section, key, value, agree: Some(tally.count), voters: Some(voters), implied: false });
    }
    out
}

/// The settings of a blessed report, as recommended.
fn blessed_settings(vote: &Vote) -> Vec<RecommendedSetting> {
    let settings = vote.settings.iter().cloned();
    settings.map(|(section, key, value)| RecommendedSetting { section, key, value, agree: None, voters: None, implied: false }).collect()
}

/// What is recommended for a game as a whole, for the statistics.
pub struct GameSettings {
    pub settings: Vec<RecommendedSetting>,
    /// The votes it came from.
    votes: Vec<Vote>,
}

impl GameSettings {
    /// As [`recommend`] without a version: from the `blessed` report, or
    /// else from `votes`. None when no report says anything of settings.
    pub fn of(blessed: Option<Vote>, votes: Vec<Vote>, windows: bool) -> Option<Self> {
        let (mut settings, mut votes) = match blessed {
            Some(vote) => (blessed_settings(&vote), vec![vote]),
            None => {
                let votes: Vec<Vote> = votes.into_iter().filter(|v| weight(v.rating) > 0.0).collect();
                (consensus(&votes), votes)
            }
        };
        votes.retain(|v| v.chosen_only || !v.settings.is_empty());
        if votes.is_empty() {
            return None;
        }
        imply_platform(&mut settings, windows);
        Some(GameSettings { settings, votes })
    }

    /// The value recommended; `Some(None)` where the game is known to run
    /// at the default, and None where no report says.
    pub fn value(&self, section: &str, key: &str) -> Option<Option<&str>> {
        if let Some(s) = self.settings.iter().find(|s| s.section == section && s.key == key) {
            return Some(Some(&s.value));
        }
        let lacks = |v: &Vote| !v.settings.iter().any(|(s, k, _)| s == section && k == key);
        self.votes.iter().any(|v| v.chosen_only && lacks(v)).then_some(None)
    }
}

async fn votes_for(db: &DatabaseConnection, reports: &[report::Model]) -> Result<Vec<Vote>> {
    let ids: Vec<i32> = reports.iter().map(|r| r.id).collect();
    let mut settings: HashMap<i32, Vec<(String, String, String)>> = HashMap::new();
    if !ids.is_empty() {
        for s in report_setting::Entity::find().filter(report_setting::Column::ReportId.is_in(ids)).all(db).await? {
            settings.entry(s.report_id).or_default().push((s.section, s.key, s.value));
        }
    }
    Ok(reports
        .iter()
        .filter_map(|r| {
            Some(Vote {
                rating: Rating::parse(&r.rating)?,
                created_at: r.created_at,
                settings: settings.remove(&r.id).unwrap_or_default(),
                chosen_only: r.chosen_only,
            })
        })
        .collect())
}

/// The settings as a config fragment, then the launch's section or notes
/// (`LaunchInfo::to_ini`) after a blank line.
fn ini_of(settings: &[RecommendedSetting], launch: Option<&LaunchInfo>) -> String {
    ini_for(settings, launch, false)
}

/// [`ini_of`], with the old names of `settings_schema::WINDOWS_OLD_NAMES`
/// when `old_names`.
fn ini_for(settings: &[RecommendedSetting], launch: Option<&LaunchInfo>, old_names: bool) -> String {
    let settings = settings.iter().map(|s| (s.section.as_str(), s.key.as_str(), s.value.as_str()));
    let mut ini = settings_schema::to_ini_for(settings, old_names);
    let launch = launch.map(LaunchInfo::to_ini).unwrap_or_default();
    if !launch.is_empty() {
        if !ini.is_empty() && !ini.ends_with("\n\n") {
            ini.push('\n');
        }
        ini.push_str(&launch);
    }
    ini
}

/// The settings of `Recommendation::hardware`. A setting that no report says
/// anything of isn't one of them: nobody knows what the game ran with.
fn hardware(settings: &[RecommendedSetting], votes: &[Vote]) -> Vec<(String, String)> {
    let named = |key: &str| settings.iter().find(|s| s.section == "emulator" && s.key == key).map(|s| s.value.as_str());
    let at_default = |key: &str| {
        let lacks = |v: &Vote| !v.settings.iter().any(|(s, k, _)| s == "emulator" && k == key);
        votes.iter().any(|v| v.chosen_only && lacks(v))
    };
    let defaults = migration::unchosen::hardware(named("machine"), named("cpu"), named("builtin_windows") == Some("true"));
    let wanted = defaults.into_iter().filter(|(key, _)| named(key).is_none() && at_default(key));
    wanted.filter_map(|(key, value)| Some((key.to_string(), value?.to_string()))).collect()
}

/// `rec` with the hardware that nobody chose named at its default, for a
/// Rust-DOS that would take it from the player's configuration
/// (`settings_schema::wants_hardware`).
pub fn name_hardware(rec: &mut Recommendation) {
    for (key, value) in std::mem::take(&mut rec.hardware) {
        let section = "emulator".to_string();
        rec.settings.push(RecommendedSetting { section, key, value, agree: None, voters: None, implied: false });
    }
    rec.settings.sort_by_key(|s| settings_schema::order(&s.section, &s.key));
    rec.ini = ini_of(&rec.settings, rec.launch.as_ref());
}

/// `rec` as a Rust-DOS before 1.11.0 reads it
/// (`settings_schema::wants_old_names`): its settings and its `ini` under
/// the old names of `settings_schema::WINDOWS_OLD_NAMES`, in the same order.
pub fn for_old_client(rec: &mut Recommendation) {
    rec.ini = ini_for(&rec.settings, rec.launch.as_ref(), true);
    for s in &mut rec.settings {
        s.key = settings_schema::for_client(&s.section, &s.key, true).to_string();
    }
}

/// `report`'s settings under the names a Rust-DOS before 1.11.0 reads.
pub fn report_for_old_client(report: &mut ReportInfo) {
    for s in &mut report.settings {
        s.key = settings_schema::for_client(&s.section, &s.key, true).to_string();
    }
}

/// How Rust-DOS starts the game, and the version that says so: the
/// requested version's launch; without one, the launch every visible
/// version that has one agrees on, from no version in particular. None
/// when they differ: Rust-DOS then has the player pick the version.
pub fn launch_for(
    versions: &[(i32, bool, Option<LaunchInfo>)],
    version_id: Option<i32>,
) -> (Option<LaunchInfo>, Option<i64>) {
    if let Some(id) = version_id {
        let launch = versions.iter().find(|(v, _, _)| *v == id).and_then(|(_, _, l)| l.clone());
        let from = launch.as_ref().map(|_| i64::from(id));
        return (launch, from);
    }
    let mut known = versions.iter().filter(|(_, hidden, _)| !hidden).filter_map(|(_, _, l)| l.as_ref());
    let Some(first) = known.next() else { return (None, None) };
    if known.all(|l| l == first) {
        (Some(first.clone()), None)
    } else {
        (None, None)
    }
}

/// A Windows program needs Rust-DOS's built-in Windows: without
/// `builtin_windows=true` its DOS stub runs and says it needs Windows. When
/// `windows` and nothing chose `builtin_windows` either way, it is added,
/// marked implied.
pub fn imply_platform(settings: &mut Vec<RecommendedSetting>, windows: bool) {
    if !windows || settings.iter().any(|s| s.section == "emulator" && s.key == "builtin_windows") {
        return;
    }
    settings.push(RecommendedSetting {
        section: "emulator".into(),
        key: "builtin_windows".into(),
        value: "true".into(),
        agree: None,
        voters: None,
        implied: true,
    });
    settings.sort_by_key(|s| settings_schema::order(&s.section, &s.key));
}

/// Whether the programs asked about are Windows ones: the version's
/// platform when it has one; otherwise, whether every visible version of
/// the game with a platform is a Windows one (and there is one).
pub fn wants_windows(version: Option<Option<Platform>>, game_platforms: &[Option<Platform>]) -> bool {
    if let Some(Some(p)) = version {
        return p.is_windows();
    }
    let known: Vec<Platform> = game_platforms.iter().flatten().copied().collect();
    !known.is_empty() && known.iter().all(|p| p.is_windows())
}

fn platform_windows(versions: &[game_version::Model], version_id: Option<i32>) -> bool {
    let platform = |v: &game_version::Model| v.platform.as_deref().and_then(Platform::parse);
    let version = version_id.map(|id| versions.iter().find(|v| v.id == id).and_then(platform));
    let all: Vec<Option<Platform>> = versions.iter().filter(|v| !v.hidden).map(platform).collect();
    wants_windows(version, &all)
}

/// At most this many reports' notes come with a consensus.
pub const MAX_NOTES: usize = 10;

/// The notes of `reports` that have any, newest first. Red reports' count
/// too: what didn't work is worth knowing.
fn notes_of<'a>(reports: impl IntoIterator<Item = &'a report::Model>) -> Vec<ReportNote> {
    let mut out: Vec<ReportNote> = reports
        .into_iter()
        .filter(|r| r.notes.is_some() || r.description.is_some())
        .filter_map(|r| {
            Some(ReportNote {
                report_id: r.id.into(),
                version_id: r.version_id.map(i64::from),
                rating: Rating::parse(&r.rating)?,
                notes: r.notes.clone(),
                description: r.description.clone(),
                rust_dos_version: r.rust_dos_version.clone(),
                updated_at: r.updated_at,
            })
        })
        .collect();
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.report_id.cmp(&a.report_id)));
    out.truncate(MAX_NOTES);
    out
}

/// The blessings in the order in which one for all versions is taken from
/// them: the one for `version_id`, the one for the game, then the newest.
fn blessed_first(blessings: &[blessing::Model], version_id: Option<i32>) -> Vec<&blessing::Model> {
    let mut blessed: Vec<&blessing::Model> = blessings.iter().collect();
    blessed.sort_by_key(|b| {
        let place = match b.version_key {
            key if Some(key) == version_id => 0,
            0 => 1,
            _ => 2,
        };
        (place, std::cmp::Reverse(b.blessed_at))
    });
    blessed
}

/// The green reports for which `of` finds something, with what it finds, or
/// else the yellow ones: a game that runs with problems was still played
/// at the speeds and with the finger its reports name.
fn green_else_yellow<T>(reports: &[report::Model], of: impl Fn(&report::Model) -> Option<T>) -> Vec<(&report::Model, T)> {
    let rated = |rating: Rating| -> Vec<(&report::Model, T)> {
        reports.iter().filter(|r| r.rating == rating.as_str()).filter_map(|r| Some((r, of(r)?))).collect()
    };
    let green = rated(Rating::Green);
    if green.is_empty() { rated(Rating::Yellow) } else { green }
}

/// How to play the game with a finger, for all its versions, from the
/// visible `reports`: a blessed one's (`blessed_first`), or else what most
/// of the green ones say (`Touch::most`), or of the yellow ones where no
/// green one says anything.
fn touch_for(reports: &[report::Model], blessings: &[blessing::Model], version_id: Option<i32>) -> Option<Touch> {
    let of = |b: &blessing::Model| reports.iter().find(|r| r.id == b.report_id)?.touch();
    if let Some(touch) = blessed_first(blessings, version_id).into_iter().find_map(of) {
        return Some(touch);
    }
    let mut said = green_else_yellow(reports, report::Model::touch);
    said.sort_by_key(|(r, _)| std::cmp::Reverse((r.created_at, r.id)));
    Touch::most(&said.into_iter().map(|(_, touch)| touch).collect::<Vec<_>>())
}

/// The game's gamepad mapping, one for all its versions, from the visible
/// `reports`: a blessed one's, the one blessed for `version_id` or for the
/// game first, then the newest blessing's. Without any, of the green
/// reports' mappings the one that presses the same in most, as its newest
/// report has it, and the newest of those that tie: by when they were first
/// sent, as for the settings, since staff's edits change `updated_at`.
/// Lines of two reports are never mixed: each says what a whole gamepad
/// does.
fn gamepad_for(reports: &[report::Model], blessings: &[blessing::Model], version_id: Option<i32>) -> Option<Vec<String>> {
    let blessed = blessed_first(blessings, version_id);
    let of = |b: &blessing::Model| reports.iter().find(|r| r.id == b.report_id && r.gamepad.is_some());
    if let Some(r) = blessed.into_iter().find_map(of) {
        return Some(r.gamepad());
    }
    let mut green: Vec<&report::Model> = reports.iter().filter(|r| r.gamepad.is_some() && r.rating == Rating::Green.as_str()).collect();
    green.sort_by_key(|r| std::cmp::Reverse((r.created_at, r.id)));
    let mappings: Vec<Vec<String>> = green.iter().map(|r| r.gamepad()).collect();
    let mut votes: HashMap<Vec<&str>, usize> = HashMap::new();
    for m in &mappings {
        *votes.entry(crate::gamepad::presses(m)).or_default() += 1;
    }
    let most = votes.values().copied().max()?;
    mappings.iter().find(|m| votes[&crate::gamepad::presses(m)] == most).cloned()
}

/// The speeds to run the game between, from the visible `reports`: those of
/// the report blessed for `version_id`, or else for the game. Without any,
/// the medians of the green reports' for the version, or for all of them
/// where the version has few (`MIN_VERSION_RANGES`). The yellow reports'
/// in the same way where no green one of the game has a range.
fn speed_range_for(reports: &[report::Model], blessings: &[blessing::Model], version_id: Option<i32>) -> Option<SpeedRange> {
    let blessed = |key: i32| {
        let b = blessings.iter().find(|b| b.version_key == key)?;
        reports.iter().find(|r| r.id == b.report_id)?.speed_range()
    };
    if let Some(range) = version_id.and_then(blessed).or_else(|| blessed(0)) {
        return Some(range);
    }
    let ranges = green_else_yellow(reports, report::Model::speed_range);
    let of_version = ranges.iter().filter(|(r, _)| version_id.is_some() && r.version_id == version_id);
    let of_version: Vec<SpeedRange> = of_version.map(|&(_, range)| range).collect();
    if of_version.len() >= MIN_VERSION_RANGES {
        return SpeedRange::median(&of_version);
    }
    SpeedRange::median(&ranges.into_iter().map(|(_, range)| range).collect::<Vec<_>>())
}

/// `range`, unless the `settings` recommended run the game at another speed
/// than `auto`.
fn with_auto(range: Option<SpeedRange>, settings: &[RecommendedSetting]) -> Option<SpeedRange> {
    range.filter(|_| !settings.iter().any(|s| s.section == "emulator" && s.key == "cycles" && s.value != "auto"))
}

/// The recommendation for `game`, for one version or for any.
pub async fn recommend(db: &DatabaseConnection, game: &game::Model, version_id: Option<i32>) -> Result<Recommendation> {
    let versions = game_version::Entity::find().filter(game_version::Column::GameId.eq(game.id)).all(db).await?;
    let windows = platform_windows(&versions, version_id);
    let launches: Vec<(i32, bool, Option<LaunchInfo>)> = versions.iter().map(|v| (v.id, v.hidden, v.launch())).collect();
    let (launch, launch_version_id) = launch_for(&launches, version_id);
    let reports = report::Entity::find()
        .filter(report::Column::GameId.eq(game.id))
        .filter(report::Column::Hidden.eq(false))
        .all(db)
        .await?;
    let for_version: Vec<report::Model> = match version_id {
        Some(v) => reports.iter().filter(|r| r.version_id == Some(v)).cloned().collect(),
        None => reports.clone(),
    };
    let rating = RatingSummary::from_ratings(for_version.iter().filter_map(|r| Rating::parse(&r.rating)));

    // A blessing for this version, then one for the whole game.
    let blessings = blessing::Entity::find().filter(blessing::Column::GameId.eq(game.id)).all(db).await?;
    let gamepad = gamepad_for(&reports, &blessings, version_id);
    let speed_range = speed_range_for(&reports, &blessings, version_id);
    let touch = touch_for(&reports, &blessings, version_id);
    let mut keys = vec![0];
    if let Some(v) = version_id {
        keys.insert(0, v);
    }
    for key in keys {
        let Some(b) = blessings.iter().find(|b| b.version_key == key) else { continue };
        // A hidden report's blessing is suspended, not followed.
        let Some(r) = reports.iter().find(|r| r.id == b.report_id) else { continue };
        let votes = votes_for(db, std::slice::from_ref(r)).await?;
        let mut settings: Vec<RecommendedSetting> = votes.iter().flat_map(blessed_settings).collect();
        imply_platform(&mut settings, windows);
        let blessed_by = match b.user_id {
            Some(uid) => user::Entity::find_by_id(uid).one(db).await?.map(|u| u.username),
            None => None,
        };
        return Ok(Recommendation {
            game: game.slug.clone(),
            version_id: version_id.map(i64::from),
            scope: if key == 0 { Scope::Game } else { Scope::Version },
            source: RecommendationSource::Blessed { report_id: r.id.into(), blessed_by },
            rating,
            ini: ini_of(&settings, launch.as_ref()),
            hardware: hardware(&settings, &votes),
            speed_range: with_auto(speed_range, &settings),
            settings,
            notes: notes_of([r]),
            launch,
            launch_version_id,
            gamepad,
            touch,
        });
    }

    let voting = |rs: &[report::Model]| rs.iter().filter(|r| Rating::parse(&r.rating).is_some_and(|x| weight(x) > 0.0)).count();
    let (pool, scope) = match version_id {
        Some(_) if voting(&for_version) >= MIN_VERSION_REPORTS => (for_version, Scope::Version),
        _ => (reports, Scope::Game),
    };
    let mut votes = votes_for(db, &pool).await?;
    votes.retain(|v| weight(v.rating) > 0.0);
    let notes = notes_of(&pool);
    let mut settings = consensus(&votes);
    let voters = votes.iter().filter(|v| v.chosen_only || !v.settings.is_empty()).count() as u32;
    imply_platform(&mut settings, windows);
    Ok(Recommendation {
        game: game.slug.clone(),
        version_id: version_id.map(i64::from),
        scope,
        source: if voters == 0 { RecommendationSource::None } else { RecommendationSource::Consensus { reports: voters } },
        rating,
        ini: ini_of(&settings, launch.as_ref()),
        hardware: hardware(&settings, &votes),
        speed_range: with_auto(speed_range, &settings),
        settings,
        notes,
        launch,
        launch_version_id,
        gamepad,
        touch,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vote(rating: Rating, at: i64, settings: &[(&str, &str, &str)]) -> Vote {
        Vote { rating, created_at: at, settings: settings.iter().map(|(s, k, v)| (s.to_string(), k.to_string(), v.to_string())).collect(), chosen_only: false }
    }

    /// A report that holds chosen settings only.
    fn chosen(rating: Rating, at: i64, settings: &[(&str, &str, &str)]) -> Vote {
        Vote { chosen_only: true, ..vote(rating, at, settings) }
    }

    fn ini(votes: &[Vote]) -> String {
        let settings = consensus(votes);
        settings_schema::to_ini(settings.iter().map(|s| (s.section.as_str(), s.key.as_str(), s.value.as_str())))
    }

    #[test]
    fn a_setting_most_reports_left_at_the_default_isnt_recommended() {
        let slow = [("emulator", "cycles", "10000")];
        let mut votes: Vec<Vote> = (0..10).map(|at| chosen(Rating::Green, at, &[("emulator", "cpu", "pentium")])).collect();
        votes.push(chosen(Rating::Green, 99, &slow));
        assert_eq!(ini(&votes), "[emulator]\ncpu=pentium\n");
        let cpu = &consensus(&votes)[0];
        assert_eq!((cpu.agree, cpu.voters), (Some(10), Some(11)));

        // Reports that don't say so don't count for what they leave out.
        let silent: Vec<Vote> = (0..10).map(|at| vote(Rating::Green, at, &[("emulator", "cpu", "pentium")])).collect();
        assert_eq!(ini(&[silent, vec![votes.pop().unwrap()]].concat()), "[emulator]\ncpu=pentium\ncycles=10000\n");
    }

    #[test]
    fn nothing_ties_like_a_value() {
        let slow = [("emulator", "cycles", "10000")];
        // The newest green report decides, and without one nothing does.
        assert_eq!(ini(&[chosen(Rating::Green, 1, &[]), chosen(Rating::Green, 2, &slow)]), "[emulator]\ncycles=10000\n");
        assert_eq!(ini(&[chosen(Rating::Green, 2, &[]), chosen(Rating::Green, 1, &slow)]), "");
        assert_eq!(ini(&[chosen(Rating::Yellow, 1, &[]), chosen(Rating::Yellow, 2, &slow)]), "");
        // Red reports don't vote, for nothing either.
        assert_eq!(ini(&[chosen(Rating::Red, 3, &[]), chosen(Rating::Red, 4, &[]), chosen(Rating::Yellow, 2, &slow)]), "[emulator]\ncycles=10000\n");
    }

    fn value_of<'a>(r: &'a [RecommendedSetting], key: &str) -> &'a RecommendedSetting {
        r.iter().find(|s| s.key == key).unwrap()
    }

    #[test]
    fn most_common_value_wins_over_outlier() {
        use Rating::*;
        let votes = vec![
            vote(Green, 1, &[("emulator", "memsize", "128")]),
            vote(Green, 2, &[("emulator", "memsize", "128")]),
            vote(Green, 3, &[("emulator", "memsize", "256")]),
        ];
        let r = consensus(&votes);
        let m = value_of(&r, "memsize");
        assert_eq!((m.value.as_str(), m.agree, m.voters), ("128", Some(2), Some(3)));
    }

    #[test]
    fn red_reports_do_not_vote_and_yellow_counts_half() {
        use Rating::*;
        let votes = vec![
            vote(Red, 1, &[("sound", "sbtype", "awe32")]),
            vote(Red, 2, &[("sound", "sbtype", "awe32")]),
            vote(Yellow, 3, &[("sound", "sbtype", "sbpro2")]),
            vote(Yellow, 4, &[("sound", "sbtype", "sbpro2")]),
            vote(Green, 5, &[("sound", "sbtype", "sb16")]),
            vote(Green, 6, &[("sound", "sbtype", "sb16")]),
        ];
        let r = consensus(&votes);
        assert_eq!(value_of(&r, "sbtype").value, "sb16");
        assert_eq!(value_of(&r, "sbtype").voters, Some(4));
    }

    #[test]
    fn tie_goes_to_most_recent_green() {
        use Rating::*;
        let votes = vec![vote(Green, 10, &[("emulator", "cpu", "486")]), vote(Green, 20, &[("emulator", "cpu", "pentium")])];
        assert_eq!(value_of(&consensus(&votes), "cpu").value, "pentium");
    }

    #[test]
    fn yellow_only_tie_uses_median_for_numbers() {
        use Rating::*;
        let votes = vec![
            vote(Yellow, 1, &[("emulator", "memsize", "8")]),
            vote(Yellow, 2, &[("emulator", "memsize", "16")]),
            vote(Yellow, 3, &[("emulator", "memsize", "64")]),
        ];
        assert_eq!(value_of(&consensus(&votes), "memsize").value, "16");
    }

    #[test]
    fn keys_are_independent_and_in_schema_order() {
        use Rating::*;
        let votes = vec![
            vote(Green, 1, &[("sound", "sbtype", "sb16"), ("emulator", "cpu", "486")]),
            vote(Green, 2, &[("emulator", "cpu", "486")]),
        ];
        let r = consensus(&votes);
        assert_eq!(r.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(), ["cpu", "sbtype"]);
        assert_eq!(value_of(&r, "sbtype").voters, Some(1));
    }

    #[test]
    fn windows_versions_get_builtin_windows_implied() {
        let mut r = consensus(&[vote(Rating::Green, 1, &[("emulator", "cpu", "pentium_ii"), ("sound", "sbtype", "sb16")])]);
        imply_platform(&mut r, true);
        assert_eq!(r.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(), ["cpu", "builtin_windows", "sbtype"]);
        let w = value_of(&r, "builtin_windows");
        assert_eq!((w.value.as_str(), w.implied, w.agree), ("true", true, None));

        let mut none = Vec::new();
        imply_platform(&mut none, false);
        assert!(none.is_empty());
    }

    #[test]
    fn reported_builtin_windows_wins_over_the_platform() {
        let mut r = consensus(&[vote(Rating::Green, 1, &[("emulator", "builtin_windows", "false")])]);
        imply_platform(&mut r, true);
        assert_eq!(r.len(), 1);
        assert_eq!((value_of(&r, "builtin_windows").value.as_str(), value_of(&r, "builtin_windows").implied), ("false", false));
    }

    #[test]
    fn the_launch_comes_from_the_version_or_what_the_versions_agree_on() {
        let l = |game: &str| Some(LaunchInfo { game: Some(game.into()), ..Default::default() });
        let (a, b) = (l(r"C:\A\A.EXE"), l(r"C:\B\B.EXE"));
        let versions = [(1, false, a.clone()), (2, false, None), (3, false, a.clone())];
        assert_eq!(launch_for(&versions, Some(1)), (a.clone(), Some(1)));
        assert_eq!(launch_for(&versions, Some(2)), (None, None));
        assert_eq!(launch_for(&versions, None), (a.clone(), None), "versions without one don't count");
        let versions = [(1, false, a.clone()), (2, false, b.clone())];
        assert_eq!(launch_for(&versions, None), (None, None));
        assert_eq!(launch_for(&versions, Some(2)), (b, Some(2)));
        let versions = [(1, false, a.clone()), (2, true, l(r"C:\SPAM.EXE"))];
        assert_eq!(launch_for(&versions, None), (a, None), "hidden versions don't count");
        assert_eq!(launch_for(&[], None), (None, None));
    }

    #[test]
    fn which_versions_want_windows() {
        use Platform::*;
        assert!(wants_windows(Some(Some(Win32)), &[Some(Dos)]));
        assert!(!wants_windows(Some(Some(Dos)), &[Some(Win32)]));
        // An unknown version goes by the game's others.
        assert!(wants_windows(Some(None), &[None, Some(Win16)]));
        assert!(!wants_windows(None, &[Some(Win32), Some(Dos)]));
        assert!(!wants_windows(None, &[None]));
        assert!(wants_windows(None, &[Some(Win16), Some(Win32)]));
    }
}
