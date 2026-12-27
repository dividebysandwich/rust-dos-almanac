use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum Reports {
    Table,
    Gamepad,
}

/// The gamepad mapping that the player of a report made for the game, a
/// line each input; null for none, as for every report sent before.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(Table::alter().table(Reports::Table).add_column(text_null(Reports::Gamepad)).to_owned())
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(Table::alter().table(Reports::Table).drop_column(Reports::Gamepad).to_owned())
            .await
    }
}
