//! `migrate --dry-run`: what the migration to chosen settings would do to
//! the stored reports, before it runs. `migrate --undo` takes it back,
//! with the migrations after it.

use migration::m20261225_000008_chosen_settings::{self as chosen, plan};
use migration::{MigrationName, Migrator, MigratorTrait};
use sea_orm::{AccessMode, ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};
use std::collections::BTreeMap;
use std::fmt::Write;

fn lines(settings: &[(String, String, String)]) -> String {
    let settings: Vec<String> = settings.iter().map(|(s, k, v)| format!("{s}.{k}={v}")).collect();
    if settings.is_empty() { "nothing".to_string() } else { settings.join(" ") }
}

/// A list of the reports it changes, with what each keeps and what is taken
/// out, and the counts. Sends only SELECT statements. An error for a
/// database that lacks an earlier migration: its settings can have old
/// names, and the list would say that nothing changes.
pub async fn chosen_settings(db: &DatabaseConnection) -> Result<String, DbErr> {
    let select = |sql: &str| Statement::from_string(db.get_database_backend(), sql);
    let this = chosen::Migration.name().to_string();
    let pending = Migrator::get_pending_migrations_read_only(db).await?;
    let pending: Vec<String> = pending.iter().map(|m| m.name().to_string()).collect();
    if !pending.contains(&this) {
        return Ok("The database has this migration already: nothing would change.\n".to_string());
    }
    let earlier: Vec<String> = pending.into_iter().take_while(|name| *name != this).collect();
    if !earlier.is_empty() {
        return Err(DbErr::Migration(format!("the database lacks earlier migrations, which this list needs: {}", earlier.join(", "))));
    }
    // One view of the reports while the old server writes. MySQL refuses
    // writes in it; SQLite's connection is read-only (`connect_read_only`).
    let mode = (db.get_database_backend() == DbBackend::MySql).then_some(AccessMode::ReadOnly);
    let txn = db.begin_with_config(None, mode).await?;
    let sql = "SELECT reports.id AS id, games.slug AS slug, reports.rating AS rating \
               FROM reports JOIN games ON games.id = reports.game_id";
    let mut games: BTreeMap<i32, (String, String)> = BTreeMap::new();
    for row in txn.query_all_raw(select(sql)).await? {
        games.insert(row.try_get("", "id")?, (row.try_get("", "slug")?, row.try_get("", "rating")?));
    }
    let changes = plan(&txn).await?;
    let mut out = String::new();
    let mut taken: BTreeMap<String, usize> = BTreeMap::new();
    for change in &changes {
        let (slug, rating) = games.get(&change.report).cloned().unwrap_or_default();
        let _ = writeln!(out, "report {} of {slug} ({rating}, Rust-DOS {})", change.report, change.version);
        let _ = writeln!(out, "  keeps {}", lines(&change.chosen));
        let _ = writeln!(out, "  takes out {}", lines(&change.defaults));
        for (section, key, value) in &change.defaults {
            *taken.entry(format!("{section}.{key}={value}")).or_default() += 1;
        }
    }
    let _ = writeln!(out, "\nTaken out, with the number of reports:");
    for (setting, reports) in &taken {
        let _ = writeln!(out, "  {setting} {reports}");
    }
    let others = games.len().saturating_sub(changes.len());
    let _ = writeln!(out, "\n{} of {} reports would change, {others} stay as they are. Nothing was written.", changes.len(), games.len());
    Ok(out)
}

/// Take the migration back, and those that the database had after it first,
/// with what they stored. Says which ones.
pub async fn undo_chosen_settings(db: &DatabaseConnection) -> Result<String, DbErr> {
    let this = chosen::Migration.name().to_string();
    let applied = Migrator::get_applied_migrations(db).await?;
    let Some(at) = applied.iter().position(|m| m.name() == this) else {
        return Ok("The database doesn't have the migration to chosen settings: nothing was changed.".to_string());
    };
    let later: Vec<&str> = applied[at + 1..].iter().map(|m| m.name()).collect();
    Migrator::down(db, Some(later.len() as u32 + 1)).await?;
    let mut out = "The migration to chosen settings is taken back. Starting this almanac does it again.".to_string();
    if !later.is_empty() {
        let _ = write!(out, " The later ones were taken back first, and what they stored is deleted: {}.", later.join(", "));
    }
    Ok(out)
}
