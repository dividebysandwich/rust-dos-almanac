use super::games::{self, find_version, find_visible};
use super::{id32, key_hash, log_action};
use crate::model::*;
use crate::server::auth::{Actor, now};
use crate::server::entities::{blessing, game, game_version, report, report_default, report_setting, user};
use crate::server::error::{Error, Result};
use crate::server::recommend;
use crate::server::state::AppState;
use crate::settings_schema;
use crate::speed_range::SpeedRange;
use crate::touch::Touch;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, IntoActiveModel, QueryFilter, QueryOrder, QuerySelect,
    Set, TransactionTrait,
};
use std::collections::{HashMap, HashSet};

const MAX_DESCRIPTION: usize = 4000;
const MAX_NOTES: usize = 2000;
/// At most this many game fixes in a report, each a name of at most
/// `MAX_FIX_NAME` characters.
const MAX_FIXES: usize = 32;
const MAX_FIX_NAME: usize = 64;

/// The game fixes a report names: Rust-DOS's fix names, lower-case
/// letters, digits and dashes, sorted with duplicates dropped, joined
/// with commas for the column; None for none.
fn game_fixes(names: &[String]) -> Result<Option<String>> {
    let mut out: Vec<&str> = Vec::new();
    for name in names {
        let name = name.trim();
        let plain = name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if name.is_empty() || name.len() > MAX_FIX_NAME || !plain {
            return Err(Error::invalid(format!(
                "a game fix's name is 1 to {MAX_FIX_NAME} lower-case letters, digits and dashes"
            )));
        }
        out.push(name);
    }
    out.sort_unstable();
    out.dedup();
    if out.len() > MAX_FIXES {
        return Err(Error::invalid(format!("a report names at most {MAX_FIXES} game fixes")));
    }
    Ok((!out.is_empty()).then(|| out.join(",")))
}

/// The game fixes stored as `game_fixes` writes them.
fn fix_names(column: Option<&str>) -> Vec<String> {
    column.map(|c| c.split(',').map(str::to_string).collect()).unwrap_or_default()
}

/// A gamepad mapping's lines for the column; None for none.
fn gamepad(lines: &[String]) -> Result<Option<String>> {
    let lines = crate::gamepad::normalize(lines).map_err(Error::invalid)?;
    Ok((!lines.is_empty()).then(|| lines.join("\n")))
}

/// A report's speeds for the column, with the `cycles` of its `settings`:
/// they are the bounds of `auto`, so another speed beside them is an error.
fn speed_range(range: Option<SpeedRange>, settings: &Settings) -> Result<Option<String>> {
    let Some(range) = range else { return Ok(None) };
    if settings.iter().any(|(s, k, v)| s == "emulator" && k == "cycles" && v != "auto") {
        return Err(Error::invalid("a speed range goes with cycles=auto"));
    }
    Ok(Some(range.checked().map_err(Error::invalid)?.to_string()))
}

/// A report's touch settings for the column; None for none.
fn touch(touch: Option<Touch>) -> Option<String> {
    touch.and_then(Touch::checked).map(|t| t.to_string())
}

/// A player's notes: plain text, lines kept.
fn notes(n: Option<&str>) -> Result<Option<String>> {
    let Some(n) = n.map(str::trim).filter(|n| !n.is_empty()) else { return Ok(None) };
    if n.chars().count() > MAX_NOTES {
        return Err(Error::invalid(format!("the notes are longer than {MAX_NOTES} characters")));
    }
    if n.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
        return Err(Error::invalid("the notes contain control characters"));
    }
    Ok(Some(n.replace("\r\n", "\n")))
}

fn description(d: Option<&str>) -> Result<Option<String>> {
    let Some(d) = d.map(str::trim).filter(|d| !d.is_empty()) else { return Ok(None) };
    if d.chars().count() > MAX_DESCRIPTION {
        return Err(Error::invalid(format!("the description is longer than {MAX_DESCRIPTION} characters")));
    }
    Ok(Some(d.to_string()))
}

fn rust_dos_version(v: Option<&str>) -> Result<Option<String>> {
    let Some(v) = v.map(str::trim).filter(|v| !v.is_empty()) else { return Ok(None) };
    let v = v.strip_prefix('v').unwrap_or(v);
    if v.len() > 32 || !v.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c)) {
        return Err(Error::invalid("the Rust-DOS version looks like 1.7.5"));
    }
    Ok(Some(v.to_string()))
}

fn settings(map: &SettingsMap) -> Result<Vec<(String, String, String)>> {
    settings_schema::normalize_all(map).map_err(Error::Invalid)
}

/// A report's launch, checked: the `[launch]` of the profile it comes
/// from, so a structured launch with the game's program (a missing `kind`
/// reads as `structured`) and no notes, as `[launch]` has neither a kind
/// nor notes. Anything else would let any player fill in an empty
/// version's launch with notes or a custom kind, which the configuration
/// fragment then serves to everyone, and keep the first real `[launch]`
/// from filling it. None for none, or one with no field set.
fn report_launch(launch: Option<&LaunchInfo>) -> Result<Option<LaunchInfo>> {
    let Some(l) = launch else { return Ok(None) };
    let set = |v: &Option<String>| v.as_deref().is_some_and(|v| !v.trim().is_empty());
    if l.kind == Some(LaunchKind::Custom) {
        return Err(Error::invalid("a report's launch is its profile's [launch]: kind structured"));
    }
    if set(&l.notes) {
        return Err(Error::invalid("a report's launch takes no notes: write them in the report's notes"));
    }
    if l.kind.is_none() && !set(&l.game) && !set(&l.installer) {
        return Ok(None);
    }
    let l = LaunchInfo { kind: Some(LaunchKind::Structured), notes: None, ..l.clone() };
    games::checked_launch(Some(&l))
}

fn set_launch(m: &mut report::ActiveModel, launch: Option<&LaunchInfo>) {
    let l = launch.cloned().unwrap_or_default();
    m.launch_game = Set(l.game);
    m.launch_installer = Set(l.installer);
    m.launch_kind = Set(l.kind.map(|k| k.as_str().to_string()));
    m.launch_notes = Set(l.notes);
}

type Settings = Vec<(String, String, String)>;

/// The settings of a report of a Rust-DOS up to 1.11.0, which names every
/// setting: those somebody chose, and those at that version's default. None
/// for any other report, whose settings are all it says.
fn split_chosen(version: Option<&str>, settings: &Settings) -> Option<(Settings, Settings)> {
    let defaults = migration::unchosen::unchosen(version, settings)?;
    let is_default = |(section, key, _): &(String, String, String)| defaults.iter().any(|(s, k)| s == section && k == key);
    let (defaults, chosen) = settings.iter().cloned().partition(is_default);
    Some((chosen, defaults))
}

/// The report's `settings`, and the `defaults` it named (`split_chosen`),
/// in place of those it had.
async fn write_settings(db: &impl ConnectionTrait, report_id: i32, settings: Settings, defaults: Settings) -> Result<()> {
    report_setting::Entity::delete_many().filter(report_setting::Column::ReportId.eq(report_id)).exec(db).await?;
    report_default::Entity::delete_many().filter(report_default::Column::ReportId.eq(report_id)).exec(db).await?;
    for (section, key, value) in defaults {
        report_default::ActiveModel { report_id: Set(report_id), section: Set(section), key: Set(key), value: Set(value) }.insert(db).await?;
    }
    for (section, key, value) in settings {
        report_setting::ActiveModel { report_id: Set(report_id), section: Set(section), key: Set(key), value: Set(value) }.insert(db).await?;
    }
    Ok(())
}

/// Reports as the actor may see them, with settings, labels and authors.
pub async fn infos(db: &DatabaseConnection, actor: &Actor, reports: Vec<report::Model>) -> Result<Vec<ReportInfo>> {
    let ids: Vec<i32> = reports.iter().map(|r| r.id).collect();
    let mut settings: HashMap<i32, Vec<Setting>> = HashMap::new();
    let mut labels: HashMap<i32, String> = HashMap::new();
    let mut authors: HashMap<i32, String> = HashMap::new();
    let mut blessed: HashSet<i32> = HashSet::new();
    if !ids.is_empty() {
        for s in report_setting::Entity::find().filter(report_setting::Column::ReportId.is_in(ids.clone())).all(db).await? {
            settings.entry(s.report_id).or_default().push(Setting { section: s.section, key: s.key, value: s.value });
        }
        let vids: Vec<i32> = reports.iter().filter_map(|r| r.version_id).collect();
        if !vids.is_empty() {
            for v in game_version::Entity::find().filter(game_version::Column::Id.is_in(vids)).all(db).await? {
                labels.insert(v.id, v.label);
            }
        }
        let uids: Vec<i32> = reports.iter().filter_map(|r| r.user_id).collect();
        if !uids.is_empty() {
            for u in user::Entity::find().filter(user::Column::Id.is_in(uids)).all(db).await? {
                authors.insert(u.id, u.username);
            }
        }
        for b in blessing::Entity::find().filter(blessing::Column::ReportId.is_in(ids)).all(db).await? {
            blessed.insert(b.report_id);
        }
    }
    Ok(reports
        .into_iter()
        .filter_map(|r| {
            let mut s = settings.remove(&r.id).unwrap_or_default();
            s.sort_by_key(|x| settings_schema::order(&x.section, &x.key));
            Some(ReportInfo {
                launch: if actor.is_staff() { r.launch() } else { None },
                game_fixes: fix_names(r.game_fixes.as_deref()),
                chosen_only: r.chosen_only,
                gamepad: r.gamepad(),
                speed_range: r.speed_range(),
                touch: r.touch(),
                id: r.id.into(),
                game_id: r.game_id.into(),
                version_id: r.version_id.map(i64::from),
                version_label: r.version_id.and_then(|v| labels.get(&v).cloned()),
                rating: Rating::parse(&r.rating)?,
                description: r.description,
                notes: r.notes,
                rust_dos_version: r.rust_dos_version,
                settings: s,
                hidden: r.hidden,
                blessed: blessed.contains(&r.id),
                author: r.user_id.and_then(|u| authors.get(&u).cloned()),
                source: actor.is_staff().then_some(r.source_hash),
                created_at: r.created_at,
                updated_at: r.updated_at,
            })
        })
        .collect())
}

pub async fn for_game(db: &DatabaseConnection, actor: &Actor, slug: &str) -> Result<Vec<ReportInfo>> {
    let g = find_visible(db, actor, slug).await?;
    let mut q = report::Entity::find().filter(report::Column::GameId.eq(g.id));
    if !actor.is_staff() {
        q = q.filter(report::Column::Hidden.eq(false));
    }
    let rows = q.order_by_desc(report::Column::CreatedAt).limit(500).all(db).await?;
    infos(db, actor, rows).await
}

async fn visible_report(db: &DatabaseConnection, actor: &Actor, id: i64) -> Result<report::Model> {
    let r = report::Entity::find_by_id(id32(id)?).one(db).await?.ok_or(Error::NotFound)?;
    if r.hidden && !actor.is_staff() {
        return Err(Error::NotFound);
    }
    let g = game::Entity::find_by_id(r.game_id).one(db).await?.ok_or(Error::NotFound)?;
    if g.hidden && !actor.is_staff() {
        return Err(Error::NotFound);
    }
    Ok(r)
}

pub async fn get(db: &DatabaseConnection, actor: &Actor, id: i64) -> Result<ReportInfo> {
    let r = visible_report(db, actor, id).await?;
    infos(db, actor, vec![r]).await?.pop().ok_or(Error::NotFound)
}

/// Add a report, or replace the one sent before with the same key on the
/// same game: a key has a report on each game it reported, as one profile
/// can run several games. A report staff blessed stays as they blessed
/// it: the key moves to a new report instead. A hidden one stays hidden.
/// The report's launch fills in its version's when that has none.
pub async fn create(state: &AppState, actor: &Actor, input: NewReport) -> Result<ReportSaved> {
    let db = &state.db;
    let g = find_visible(db, actor, input.game.trim()).await?;
    let version_id = match input.version_id {
        Some(v) => Some(find_version(db, actor, g.id, v).await?.id),
        None => None,
    };
    let settings = settings(&input.settings)?;
    // Only staff write experience descriptions; players write notes.
    let description = if actor.is_staff() { description(input.description.as_deref())? } else { None };
    let notes = notes(input.notes.as_deref())?;
    let rdv = rust_dos_version(input.rust_dos_version.as_deref())?;
    let (settings, defaults, chosen_only) = match split_chosen(rdv.as_deref(), &settings) {
        Some((chosen, defaults)) if !input.chosen_only => (chosen, defaults, true),
        _ => (settings, Vec::new(), input.chosen_only),
    };
    let owner_key = key_hash(input.key.as_deref())?;
    let year = games::year(input.year)?;
    let publisher = games::opt_text("publisher", input.publisher.as_deref(), 200)?;
    let launch = report_launch(input.launch.as_ref())?;
    let fixes = game_fixes(&input.game_fixes)?;
    let gamepad = gamepad(&input.gamepad)?;
    let speed_range = speed_range(input.speed_range, &settings)?;
    let touch = touch(input.touch);
    let before = match &owner_key {
        Some(k) => {
            report::Entity::find()
                .filter(report::Column::OwnerKey.eq(k.as_str()))
                .filter(report::Column::GameId.eq(g.id))
                .one(db)
                .await?
        }
        None => None,
    };
    let blessed = match &before {
        Some(r) => blessing::Entity::find().filter(blessing::Column::ReportId.eq(r.id)).one(db).await?.is_some(),
        None => false,
    };
    actor.spend_write(state)?;

    let txn = db.begin().await?;
    let t = now();
    let (r, replaced) = match before {
        Some(old) if !blessed => {
            let mut m = old.into_active_model();
            m.version_id = Set(version_id);
            m.rating = Set(input.rating.as_str().into());
            if actor.is_staff() {
                m.description = Set(description);
            }
            m.notes = Set(notes);
            m.rust_dos_version = Set(rdv);
            m.game_fixes = Set(fixes);
            m.chosen_only = Set(chosen_only);
            m.gamepad = Set(gamepad);
            m.speed_range = Set(speed_range);
            m.touch = Set(touch);
            m.source_hash = Set(actor.source.clone());
            m.updated_at = Set(t);
            set_launch(&mut m, launch.as_ref());
            (m.update(&txn).await?, true)
        }
        before => {
            if let Some(old) = before {
                let mut m = old.into_active_model();
                m.owner_key = Set(None);
                m.update(&txn).await?;
            }
            let mut r = report::ActiveModel {
                game_id: Set(g.id),
                version_id: Set(version_id),
                rating: Set(input.rating.as_str().into()),
                description: Set(description),
                notes: Set(notes),
                rust_dos_version: Set(rdv),
                game_fixes: Set(fixes),
                chosen_only: Set(chosen_only),
                gamepad: Set(gamepad),
                speed_range: Set(speed_range),
                touch: Set(touch),
                user_id: Set(actor.user_id()),
                source_hash: Set(actor.source.clone()),
                owner_key: Set(owner_key.clone()),
                hidden: Set(false),
                created_at: Set(t),
                updated_at: Set(t),
                ..Default::default()
            };
            set_launch(&mut r, launch.as_ref());
            (r.insert(&txn).await?, false)
        }
    };
    write_settings(&txn, r.id, settings, defaults).await?;
    games::fill_in(&txn, &g, owner_key.as_deref(), year, publisher.as_deref()).await?;
    // A hidden report (one staff hid, replaced by its key) teaches nothing.
    if let (Some(vid), Some(l)) = (version_id, &launch)
        && !r.hidden
    {
        games::fill_launch(&txn, vid, l).await?;
    }
    games::touch(&txn, g.id).await?;
    txn.commit().await?;
    state.shared.stats.clear().await;
    let report = infos(db, actor, vec![r]).await?.pop().ok_or(Error::NotFound)?;
    Ok(ReportSaved { report, replaced })
}

pub async fn update(state: &AppState, actor: &Actor, id: i64, patch: ReportPatch) -> Result<ReportInfo> {
    let staff = actor.staff()?.clone();
    let db = &state.db;
    let r = report::Entity::find_by_id(id32(id)?).one(db).await?.ok_or(Error::NotFound)?;
    let mut changes = Vec::new();
    let mut m = r.clone().into_active_model();
    if let Some(rating) = patch.rating {
        m.rating = Set(rating.as_str().into());
        changes.push("rating");
    }
    if let Some(v) = patch.version_id {
        let v = match v {
            Some(v) => Some(find_version(db, actor, r.game_id, v).await?.id),
            None => None,
        };
        m.version_id = Set(v);
        changes.push("version");
    }
    if let Some(d) = &patch.description {
        m.description = Set(description(d.as_deref())?);
        changes.push("description");
    }
    if let Some(n) = &patch.notes {
        m.notes = Set(notes(n.as_deref())?);
        changes.push("notes");
    }
    if let Some(v) = &patch.rust_dos_version {
        m.rust_dos_version = Set(rust_dos_version(v.as_deref())?);
        changes.push("rust-dos version");
    }
    if let Some(f) = &patch.game_fixes {
        m.game_fixes = Set(game_fixes(f)?);
        changes.push("game fixes");
    }
    if let Some(g) = &patch.gamepad {
        m.gamepad = Set(gamepad(g)?);
        changes.push("gamepad mapping");
    }
    if let Some(t) = patch.touch.clone() {
        let kept = touch(t.clone());
        // What a player sends is taken as far as it is known. An edit that
        // would clear the field without saying so is a mistake.
        if t.is_some() && kept.is_none() {
            return Err(Error::invalid("touch needs a direct_touch of off, on or hidden (null clears it)"));
        }
        m.touch = Set(kept);
        changes.push("touch settings");
    }
    // The range the report has after the edit, for its `cycles`.
    let mut range_after = r.speed_range();
    if let Some(range) = patch.speed_range {
        m.speed_range = Set(speed_range(range, &Vec::new())?);
        range_after = range;
        changes.push("speed range");
    }
    if let Some(h) = patch.hidden {
        m.hidden = Set(h);
        changes.push(if h { "hidden" } else { "shown" });
    }
    let new_settings = match patch.settings.as_ref().map(settings).transpose()? {
        // One that names every setting says no more than in a new report.
        Some(all) => match split_chosen(m.rust_dos_version.as_ref().as_deref(), &all) {
            Some((chosen, defaults)) => {
                m.chosen_only = Set(true);
                Some((chosen, defaults))
            }
            None => {
                // What it was sent with and the edit doesn't name stays, for
                // the migration's `down`.
                let had = report_default::Entity::find().filter(report_default::Column::ReportId.eq(r.id)).all(db).await?;
                let named = |d: &report_default::Model| all.iter().any(|(s, k, _)| *s == d.section && *k == d.key);
                let defaults = had.into_iter().filter(|d| !named(d)).map(|d| (d.section, d.key, d.value)).collect();
                Some((all, defaults))
            }
        },
        None => None,
    };
    // The two go together after the edit too, whichever of them it names.
    if range_after.is_some() && (new_settings.is_some() || patch.speed_range.is_some()) {
        let settings = match &new_settings {
            Some((chosen, _)) => chosen.clone(),
            None => {
                let stored = report_setting::Entity::find().filter(report_setting::Column::ReportId.eq(r.id)).all(db).await?;
                stored.into_iter().map(|s| (s.section, s.key, s.value)).collect()
            }
        };
        speed_range(range_after, &settings)?;
    }
    m.updated_at = Set(now());

    let version_before = r.version_id;
    let txn = db.begin().await?;
    let r = m.update(&txn).await?;
    if let Some((chosen, defaults)) = new_settings {
        write_settings(&txn, r.id, chosen, defaults).await?;
        changes.push("settings");
    }
    // Moving a blessed report to another version would leave the blessing pointing elsewhere.
    // The edit form always sends the version, mostly the one that the report has.
    if r.version_id != version_before {
        blessing::Entity::delete_many().filter(blessing::Column::ReportId.eq(r.id)).exec(&txn).await?;
    }
    txn.commit().await?;
    state.shared.stats.clear().await;
    let action = match patch.hidden {
        Some(true) => "hide",
        Some(false) => "unhide",
        None => "edit",
    };
    log_action(db, id32(staff.id)?, action, "report", r.id, Some(changes.join(", "))).await?;
    infos(db, actor, vec![r]).await?.pop().ok_or(Error::NotFound)
}

/// Make a report's settings the recommended ones for its game and version.
pub async fn bless(state: &AppState, actor: &Actor, id: i64) -> Result<ReportInfo> {
    let staff = actor.staff()?.clone();
    let db = &state.db;
    let r = report::Entity::find_by_id(id32(id)?).one(db).await?.ok_or(Error::NotFound)?;
    if r.hidden {
        return Err(Error::invalid("a hidden report can't be blessed"));
    }
    let version_key = r.version_id.unwrap_or(0);
    let txn = db.begin().await?;
    blessing::Entity::delete_many()
        .filter(blessing::Column::GameId.eq(r.game_id))
        .filter(blessing::Column::VersionKey.eq(version_key))
        .exec(&txn)
        .await?;
    blessing::ActiveModel {
        game_id: Set(r.game_id),
        version_key: Set(version_key),
        report_id: Set(r.id),
        user_id: Set(Some(id32(staff.id)?)),
        blessed_at: Set(now()),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    txn.commit().await?;
    state.shared.stats.clear().await;
    log_action(db, id32(staff.id)?, "bless", "report", r.id, None).await?;
    infos(db, actor, vec![r]).await?.pop().ok_or(Error::NotFound)
}

/// Drop the blessing for a game and version (None: the game-wide one).
pub async fn unbless(state: &AppState, actor: &Actor, slug: &str, version_id: Option<i64>) -> Result<()> {
    let staff = actor.staff()?.clone();
    let db = &state.db;
    let g = find_visible(db, actor, slug).await?;
    let key = match version_id {
        Some(v) => id32(v)?,
        None => 0,
    };
    let removed = blessing::Entity::delete_many()
        .filter(blessing::Column::GameId.eq(g.id))
        .filter(blessing::Column::VersionKey.eq(key))
        .exec(db)
        .await?;
    if removed.rows_affected == 0 {
        return Err(Error::NotFound);
    }
    state.shared.stats.clear().await;
    log_action(db, id32(staff.id)?, "unbless", "game", g.id, version_id.map(|v| format!("version {v}"))).await?;
    Ok(())
}

pub async fn recommendation(db: &DatabaseConnection, actor: &Actor, slug: &str, version_id: Option<i64>) -> Result<Recommendation> {
    let g = find_visible(db, actor, slug).await?;
    let version = match version_id {
        Some(v) => Some(find_version(db, actor, g.id, v).await?.id),
        None => None,
    };
    recommend::recommend(db, &g, version).await
}
