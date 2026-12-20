use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum ReportSettings {
    Table,
    Section,
    Key,
}

/// The settings of `[emulator]` that Rust-DOS 1.11.0 renamed, as (old
/// key, current key): `settings_schema::WINDOWS_OLD_NAMES` as it stood
/// when this migration was written.
const RENAMED: [(&str, &str); 6] = [
    ("win32", "builtin_windows"),
    ("win32_version", "windows_version"),
    ("win32_depth", "windows_color_depth"),
    ("win32_desktop", "windows_resolution"),
    ("win32_locale", "windows_locale"),
    ("win32_shims", "windows_shims"),
];

/// Stored report settings take the current names of the Windows settings
/// Rust-DOS 1.11.0 renamed. No report holds both names of one setting:
/// a report's settings were stored under the old names alone, which were
/// then the only ones.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for (old, new) in RENAMED {
            rename(manager, old, new).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for (old, new) in RENAMED {
            rename(manager, new, old).await?;
        }
        Ok(())
    }
}

/// Every stored `[emulator]` setting `from` becomes `to`.
async fn rename(manager: &SchemaManager<'_>, from: &str, to: &str) -> Result<(), DbErr> {
    let update = Query::update()
        .table(ReportSettings::Table)
        .value(ReportSettings::Key, to)
        .and_where(Expr::col(ReportSettings::Section).eq("emulator"))
        .and_where(Expr::col(ReportSettings::Key).eq(from))
        .to_owned();
    manager.exec_stmt(update).await
}
