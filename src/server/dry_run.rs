//! `migrate --dry-run`: what the migration to chosen settings would do to
//! the stored reports, before it runs.

use migration::m20261225_000008_chosen_settings::plan;
use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, Statement};
use std::collections::BTreeMap;
use std::fmt::Write;

fn lines(settings: &[(String, String, String)]) -> String {
    let settings: Vec<String> = settings.iter().map(|(s, k, v)| format!("{s}.{k}={v}")).collect();
    if settings.is_empty() { "nothing".to_string() } else { settings.join(" ") }
}

/// A list of the reports it changes, with what each keeps and what is taken
/// out, and the counts. Sends only SELECT statements.
pub async fn chosen_settings(db: &DatabaseConnection) -> Result<String, DbErr> {
    let select = |sql: &str| Statement::from_string(db.get_database_backend(), sql);
    if db.query_all_raw(select("SELECT chosen_only FROM reports LIMIT 1")).await.is_ok() {
        return Ok("The database has this migration already: nothing would change.\n".to_string());
    }
    let sql = "SELECT reports.id AS id, games.slug AS slug, reports.rating AS rating \
               FROM reports JOIN games ON games.id = reports.game_id";
    let mut games: BTreeMap<i32, (String, String)> = BTreeMap::new();
    for row in db.query_all_raw(select(sql)).await? {
        games.insert(row.try_get("", "id")?, (row.try_get("", "slug")?, row.try_get("", "rating")?));
    }
    let changes = plan(db).await?;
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
