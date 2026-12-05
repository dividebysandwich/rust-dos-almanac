use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum GameVersions {
    Table,
}

#[derive(DeriveIden)]
enum Reports {
    Table,
}

/// The columns, named as both tables have them.
#[allow(clippy::enum_variant_names)]
#[derive(DeriveIden, Clone, Copy)]
enum Launch {
    LaunchGame,
    LaunchInstaller,
    LaunchKind,
    LaunchNotes,
}

const COLUMNS: [Launch; 4] = [
    Launch::LaunchGame,
    Launch::LaunchInstaller,
    Launch::LaunchKind,
    Launch::LaunchNotes,
];

fn column(c: Launch) -> ColumnDef {
    match c {
        Launch::LaunchGame | Launch::LaunchInstaller => string_len_null(c, 260),
        Launch::LaunchKind => string_len_null(c, 16),
        Launch::LaunchNotes => text_null(c),
    }
}

/// How Rust-DOS starts a version: the DOS paths of its program and its
/// installer for `[launch]`, whether those two start it (`structured`) or
/// it needs its own `[autoexec]` (`custom`), and notes; all null when
/// nobody said. Reports keep the `[launch]` of the profile they came from,
/// which fills in an empty version's, for staff to compare. One column per
/// statement, as SQLite alters a table one column at a time.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for c in COLUMNS {
            manager
                .alter_table(
                    Table::alter()
                        .table(GameVersions::Table)
                        .add_column(column(c))
                        .to_owned(),
                )
                .await?;
            manager
                .alter_table(Table::alter().table(Reports::Table).add_column(column(c)).to_owned())
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for c in COLUMNS {
            manager
                .alter_table(Table::alter().table(GameVersions::Table).drop_column(c).to_owned())
                .await?;
            manager
                .alter_table(Table::alter().table(Reports::Table).drop_column(c).to_owned())
                .await?;
        }
        Ok(())
    }
}
