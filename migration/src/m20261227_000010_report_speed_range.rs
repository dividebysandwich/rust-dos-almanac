use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum Reports {
    Table,
    SpeedRange,
}

/// The two speeds that the player of a report played the game at
/// (`10000-60000`); null for none, as for every report sent before.
/// Each way does only what isn't done yet, as the one for gamepad mappings.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if manager.has_column("reports", "speed_range").await? {
            return Ok(());
        }
        manager
            .alter_table(Table::alter().table(Reports::Table).add_column(string_null(Reports::SpeedRange)).to_owned())
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if !manager.has_column("reports", "speed_range").await? {
            return Ok(());
        }
        manager
            .alter_table(Table::alter().table(Reports::Table).drop_column(Reports::SpeedRange).to_owned())
            .await
    }
}
