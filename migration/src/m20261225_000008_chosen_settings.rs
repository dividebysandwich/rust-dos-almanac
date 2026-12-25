use crate::unchosen::unchosen;
use sea_orm_migration::sea_orm::{ConnectionTrait, TransactionTrait};
use sea_orm_migration::{prelude::*, schema::*};
use std::collections::BTreeMap;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum Reports {
    Table,
    Id,
    RustDosVersion,
    ChosenOnly,
}

#[derive(DeriveIden)]
enum ReportSettings {
    Table,
    ReportId,
    Section,
    Key,
    Value,
}

#[derive(DeriveIden)]
enum ReportDefaults {
    Table,
    ReportId,
    Section,
    Key,
    Value,
}

/// `reports.chosen_only`: the report's settings are those that somebody
/// chose, and what it leaves out was at Rust-DOS's default.
///
/// A stored report that names every setting its version knows
/// (`unchosen`) becomes one: what stood at that version's default moves
/// from `report_settings` to `report_defaults`, which nothing reads but
/// `down`, and this report's next change.
///
/// SQLite and MySQL keep the new column and the new table whatever comes
/// after them, so `up` makes only what isn't there: one that failed on the
/// reports, or was stopped, can run again. The same goes for `down`, which
/// gives the settings back in one transaction before it drops anything.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if !manager.has_column("reports", "chosen_only").await? {
            let column = boolean(Reports::ChosenOnly).default(false).to_owned();
            manager.alter_table(Table::alter().table(Reports::Table).add_column(column).to_owned()).await?;
        }
        manager
            .create_table(
                Table::create()
                    .table(ReportDefaults::Table)
                    .if_not_exists()
                    .col(integer(ReportDefaults::ReportId))
                    .col(string(ReportDefaults::Section))
                    .col(string(ReportDefaults::Key))
                    .col(string(ReportDefaults::Value))
                    .primary_key(
                        Index::create()
                            .col(ReportDefaults::ReportId)
                            .col(ReportDefaults::Section)
                            .col(ReportDefaults::Key),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(ReportDefaults::Table, ReportDefaults::ReportId)
                            .to(Reports::Table, Reports::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        // All of the reports, or none if one fails.
        let txn = manager.get_connection().begin().await?;
        move_defaults(&txn).await?;
        txn.commit().await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if manager.has_table("report_defaults").await? {
            let txn = manager.get_connection().begin().await?;
            give_back(&txn).await?;
            txn.commit().await?;
            manager.drop_table(Table::drop().table(ReportDefaults::Table).to_owned()).await?;
        }
        if manager.has_column("reports", "chosen_only").await? {
            manager.alter_table(Table::alter().table(Reports::Table).drop_column(Reports::ChosenOnly).to_owned()).await?;
        }
        Ok(())
    }
}

/// Moves every row of `report_defaults` back to `report_settings`.
async fn give_back(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    let kept = [ReportDefaults::ReportId, ReportDefaults::Section, ReportDefaults::Key, ReportDefaults::Value];
    let back = Query::insert()
        .into_table(ReportSettings::Table)
        .columns([ReportSettings::ReportId, ReportSettings::Section, ReportSettings::Key, ReportSettings::Value])
        .select_from(Query::select().columns(kept).from(ReportDefaults::Table).to_owned())
        .map_err(|e| DbErr::Custom(e.to_string()))?
        .to_owned();
    db.execute(&back).await?;
    db.execute(&Query::delete().from_table(ReportDefaults::Table).to_owned()).await?;
    Ok(())
}

/// What the migration does to a stored report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub report: i32,
    /// The Rust-DOS version that sent it.
    pub version: String,
    /// (section, key, value): what stays, and what was at the default.
    pub chosen: Vec<(String, String, String)>,
    pub defaults: Vec<(String, String, String)>,
}

/// The reports that the migration changes, in the order of their ids. Reads
/// only.
pub async fn plan(db: &impl ConnectionTrait) -> Result<Vec<Change>, DbErr> {
    let mut settings: BTreeMap<i32, Vec<(String, String, String)>> = BTreeMap::new();
    let stored = Query::select()
        .columns([ReportSettings::ReportId, ReportSettings::Section, ReportSettings::Key, ReportSettings::Value])
        .from(ReportSettings::Table)
        .to_owned();
    for row in db.query_all(&stored).await? {
        let text = |column: &str| row.try_get::<String>("", column);
        let setting = (text("section")?, text("key")?, text("value")?);
        settings.entry(row.try_get("", "report_id")?).or_default().push(setting);
    }
    let reports = Query::select()
        .columns([Reports::Id, Reports::RustDosVersion])
        .from(Reports::Table)
        .order_by(Reports::Id, Order::Asc)
        .to_owned();
    let mut changes = Vec::new();
    for row in db.query_all(&reports).await? {
        let report: i32 = row.try_get("", "id")?;
        let version: Option<String> = row.try_get("", "rust_dos_version")?;
        let settings = settings.remove(&report).unwrap_or_default();
        let Some(defaults) = unchosen(version.as_deref(), &settings) else { continue };
        let is_default = |(section, key, _): &(String, String, String)| defaults.iter().any(|(s, k)| s == section && k == key);
        let (defaults, chosen) = settings.into_iter().partition(is_default);
        changes.push(Change { report, version: version.unwrap_or_default(), chosen, defaults });
    }
    Ok(changes)
}

async fn move_defaults(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    for Change { report, defaults, .. } in plan(db).await? {
        // One statement a report for each table, not one a setting.
        let mut these = Cond::any();
        let mut keep = Query::insert()
            .into_table(ReportDefaults::Table)
            .columns([ReportDefaults::ReportId, ReportDefaults::Section, ReportDefaults::Key, ReportDefaults::Value])
            .to_owned();
        let some = !defaults.is_empty();
        for (section, key, value) in defaults {
            let setting = Cond::all()
                .add(Expr::col(ReportSettings::Section).eq(section.as_str()))
                .add(Expr::col(ReportSettings::Key).eq(key.as_str()));
            these = these.add(setting);
            keep.values_panic([report.into(), section.into(), key.into(), value.into()]);
        }
        // An empty `Cond::any` would match all of the report's settings.
        if some {
            let taken = Query::delete()
                .from_table(ReportSettings::Table)
                .and_where(Expr::col(ReportSettings::ReportId).eq(report))
                .cond_where(these)
                .to_owned();
            db.execute(&taken).await?;
            db.execute(&keep).await?;
        }
        let flag = Query::update()
            .table(Reports::Table)
            .value(Reports::ChosenOnly, true)
            .and_where(Expr::col(Reports::Id).eq(report))
            .to_owned();
        db.execute(&flag).await?;
    }
    Ok(())
}
