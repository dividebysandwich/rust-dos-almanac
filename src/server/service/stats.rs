//! The almanac in numbers. Only what the public sees counts, for staff too.

use crate::model::*;
use crate::server::entities::{blessing, game, game_version, report, report_setting};
use crate::server::error::Result;
use crate::server::recommend::{GameSettings, Vote, wants_windows};
use crate::settings_schema;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// The settings whose values are shown, all of them hardware that a game
/// may need one way.
const SHOWN: &[(&str, &str)] =
    &[("emulator", "machine"), ("emulator", "cpu"), ("emulator", "cycles"), ("emulator", "memsize"), ("sound", "sbtype"), ("sound", "midisynth")];

/// At most this many values of a setting are listed; the rest are counted together.
const MAX_VALUES: usize = 6;

/// At most this many settings are listed by how many games need them.
const MAX_SETTINGS: usize = 12;

/// `value` as it is counted: speeds in cycles are nearly all different, so
/// they count by range.
fn grouped(key: &str, value: &str) -> String {
    if key != "cycles" {
        return value.to_string();
    }
    match value.parse::<u32>() {
        Ok(n) if n < 10_000 => "below 10000".into(),
        Ok(n) if n < 50_000 => "10000 to 49999".into(),
        Ok(_) => "50000 or more".into(),
        Err(_) if value.starts_with("auto ") => "auto with a number".into(),
        Err(_) => value.to_string(),
    }
}

fn values_of(section: &str, key: &str, games: &[GameSettings]) -> SettingValues {
    let mut counts: BTreeMap<StatValue, u32> = BTreeMap::new();
    for value in games.iter().filter_map(|g| g.value(section, key)) {
        *counts.entry(value.map_or(StatValue::Default, |v| StatValue::Set(grouped(key, v)))).or_default() += 1;
    }
    let mut values: Vec<ValueCount> = counts.into_iter().map(|(value, games)| ValueCount { value, games }).collect();
    values.sort_by_key(|v| Reverse(v.games));
    if values.len() > MAX_VALUES {
        let rest = values.split_off(MAX_VALUES - 1);
        values.push(ValueCount { value: StatValue::Other, games: rest.iter().map(|v| v.games).sum() });
    }
    SettingValues { section: section.into(), key: key.into(), games: values.iter().map(|v| v.games).sum(), values }
}

fn most_set(games: &[GameSettings]) -> Vec<SettingCount> {
    let mut counts: BTreeMap<(usize, &str, &str), u32> = BTreeMap::new();
    for s in games.iter().flat_map(|g| &g.settings) {
        *counts.entry((settings_schema::order(&s.section, &s.key), &s.section, &s.key)).or_default() += 1;
    }
    let mut out: Vec<SettingCount> =
        counts.into_iter().map(|((_, section, key), games)| SettingCount { section: section.into(), key: key.into(), games }).collect();
    out.sort_by_key(|s| Reverse(s.games));
    out.truncate(MAX_SETTINGS);
    out
}

/// How long the statistics are kept at most. The services clear them when
/// they change something, so this is for changes from outside the server.
pub const MAX_AGE: Duration = Duration::from_secs(10 * 60);

/// The statistics as last counted, for every visitor: they take whole tables
/// to count, and a page may be asked for at any rate.
#[derive(Default)]
pub struct StatsCache(Mutex<Option<(Instant, Arc<Stats>)>>);

impl StatsCache {
    /// The statistics, counted no longer than `max_age` ago. The lock is held
    /// while they are counted, so that requests that come together count once.
    pub async fn get(&self, db: &DatabaseConnection, max_age: Duration) -> Result<Arc<Stats>> {
        let mut kept = self.0.lock().await;
        if let Some((at, stats)) = &*kept
            && at.elapsed() < max_age
        {
            return Ok(stats.clone());
        }
        let stats = Arc::new(stats(db).await?);
        *kept = Some((Instant::now(), stats.clone()));
        Ok(stats)
    }

    /// Have them counted again when next asked for: every service that
    /// changes a game, version, report or blessing does so once the change
    /// is committed. Waits for a count under way, which may have missed it.
    pub async fn clear(&self) {
        *self.0.lock().await = None;
    }
}

/// A report's columns that count here; not its texts, which may be long.
type ReportRow = (i32, i32, String, bool, i64);

/// Counts them anew; the page takes them from [`StatsCache`].
pub async fn stats(db: &DatabaseConnection) -> Result<Stats> {
    let games: Vec<(i32, Option<i32>)> = game::Entity::find()
        .select_only()
        .columns([game::Column::Id, game::Column::Year])
        .filter(game::Column::Hidden.eq(false))
        .into_tuple()
        .all(db)
        .await?;
    let versions: Vec<(i32, Option<String>)> = game_version::Entity::find()
        .select_only()
        .columns([game_version::Column::GameId, game_version::Column::Platform])
        .filter(game_version::Column::Hidden.eq(false))
        .into_tuple()
        .all(db)
        .await?;
    let rows: Vec<ReportRow> = report::Entity::find()
        .select_only()
        .columns([report::Column::Id, report::Column::GameId, report::Column::Rating, report::Column::ChosenOnly, report::Column::CreatedAt])
        .filter(report::Column::Hidden.eq(false))
        .into_tuple()
        .all(db)
        .await?;
    let mut settings: HashMap<i32, Vec<(String, String, String)>> = HashMap::new();
    for s in report_setting::Entity::find().all(db).await? {
        settings.entry(s.report_id).or_default().push((s.section, s.key, s.value));
    }
    // The blessings for all versions of a game.
    let blessings = blessing::Entity::find().filter(blessing::Column::VersionKey.eq(0)).all(db).await?;
    let blessed: HashMap<i32, i32> = blessings.into_iter().map(|b| (b.game_id, b.report_id)).collect();

    let mut platforms: HashMap<i32, Vec<Option<Platform>>> = HashMap::new();
    for (game_id, platform) in versions {
        platforms.entry(game_id).or_default().push(platform.as_deref().and_then(Platform::parse));
    }
    let mut votes: HashMap<i32, Vec<(i32, Vote)>> = HashMap::new();
    for (id, game_id, rating, chosen_only, created_at) in rows {
        let Some(rating) = Rating::parse(&rating) else { continue };
        let settings = settings.remove(&id).unwrap_or_default();
        votes.entry(game_id).or_default().push((id, Vote { rating, created_at, settings, chosen_only }));
    }

    let mut out = Stats::default();
    let mut by_platform: BTreeMap<Platform, GameTally> = BTreeMap::new();
    let mut unknown = GameTally::default();
    let mut by_era = [GameTally::default(); ERAS.len()];
    let mut undated = GameTally::default();
    let mut with_settings = Vec::new();
    for (id, year) in games {
        let votes = votes.remove(&id).unwrap_or_default();
        let platforms = platforms.remove(&id).unwrap_or_default();
        let overall = RatingSummary::from_ratings(votes.iter().map(|(_, v)| v.rating)).overall;
        out.reports += votes.len() as u32;
        out.games.add(overall);
        year.map_or(&mut undated, |y| &mut by_era[era_of(y)]).add(overall);
        let mut known: Vec<Platform> = platforms.iter().flatten().copied().collect();
        known.sort();
        known.dedup();
        if known.is_empty() {
            unknown.add(overall);
        }
        for p in known {
            by_platform.entry(p).or_default().add(overall);
        }
        let blessed = blessed.get(&id).and_then(|b| votes.iter().find(|(id, _)| id == b)).map(|(_, v)| v.clone());
        let votes = votes.into_iter().map(|(_, v)| v).collect();
        with_settings.extend(GameSettings::of(blessed, votes, wants_windows(None, &platforms)));
    }
    out.platforms = by_platform.into_iter().map(|(p, games)| PlatformStats { platform: Some(p), games }).collect();
    if unknown.total() > 0 {
        out.platforms.push(PlatformStats { platform: None, games: unknown });
    }
    let eras = by_era.into_iter().enumerate().map(|(i, games)| EraStats { era: Some(i), games });
    out.eras = eras.chain([EraStats { era: None, games: undated }]).filter(|e| e.games.total() > 0).collect();
    out.games_with_settings = with_settings.len() as u32;
    out.most_set = most_set(&with_settings);
    out.values = SHOWN.iter().map(|(section, key)| values_of(section, key, &with_settings)).filter(|v| v.games > 0).collect();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(settings: &[(&str, &str)], chosen_only: bool) -> GameSettings {
        let settings = settings.iter().map(|(k, v)| ("emulator".to_string(), k.to_string(), v.to_string())).collect();
        GameSettings::of(None, vec![Vote { rating: Rating::Green, created_at: 1, settings, chosen_only }], false).unwrap()
    }

    #[test]
    fn a_setting_left_out_counts_as_the_default_only_where_a_report_says_so() {
        let games = [game(&[("cpu", "486")], true), game(&[("memsize", "16")], true), game(&[("memsize", "16")], false)];
        let cpu = values_of("emulator", "cpu", &games);
        assert_eq!(cpu.games, 2);
        assert!(cpu.values.contains(&ValueCount { value: StatValue::Default, games: 1 }));
        assert_eq!(most_set(&games)[0], SettingCount { section: "emulator".into(), key: "memsize".into(), games: 2 });
    }

    #[test]
    fn eras_start_with_their_first_year() {
        let names: Vec<&str> = [1970, 1984, 1985, 1994, 1995, 1999, 2000, 2035].map(|y| ERAS[era_of(y)].1).into();
        assert_eq!(
            names,
            ["Before 1985", "Before 1985", "1985 to 1989", "1990 to 1994", "1995 to 1999", "1995 to 1999", "2000 and later", "2000 and later"]
        );
    }

    #[test]
    fn speeds_count_by_range_and_rare_values_together() {
        let speeds = ["3000", "9999", "10000", "50000", "max", "auto", "auto 20000"];
        let games: Vec<GameSettings> = speeds.iter().map(|v| game(&[("cycles", v)], true)).collect();
        let cycles = values_of("emulator", "cycles", &games);
        assert_eq!(cycles.values[0], ValueCount { value: StatValue::Set("below 10000".into()), games: 2 });
        assert_eq!(cycles.values.len(), 6);

        let games: Vec<GameSettings> = (2..10).map(|n| game(&[("memsize", &n.to_string())], true)).collect();
        let memory = values_of("emulator", "memsize", &games);
        assert_eq!((memory.games, memory.values.len()), (8, MAX_VALUES));
        assert_eq!(memory.values.last(), Some(&ValueCount { value: StatValue::Other, games: 3 }));
    }
}
