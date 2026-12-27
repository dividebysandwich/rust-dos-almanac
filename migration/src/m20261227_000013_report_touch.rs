use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum Reports {
    Table,
    Touch,
}

/// How the player of a report plays the game with a finger, the lines of a
/// `[touch]` section; null for none, as for every report sent before.
/// Each way does only what isn't done yet, as the one for gamepad mappings.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if manager.has_column("reports", "touch").await? {
            return Ok(());
        }
        manager
            .alter_table(Table::alter().table(Reports::Table).add_column(string_null(Reports::Touch)).to_owned())
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if !manager.has_column("reports", "touch").await? {
            return Ok(());
        }
        manager
            .alter_table(Table::alter().table(Reports::Table).drop_column(Reports::Touch).to_owned())
            .await
    }
}
