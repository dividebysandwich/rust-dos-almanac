use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum GameImages {
    Table,
}

/// Pictures are files in the image folder, named by their id, and no longer
/// in the table. Nobody had uploaded any before, so none are moved.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for column in ["data", "thumb"] {
            if manager.has_column("game_images", column).await? {
                manager.alter_table(Table::alter().table(GameImages::Table).drop_column(Alias::new(column)).to_owned()).await?;
            }
        }
        Ok(())
    }

    /// The table as it was, empty: its rows are nothing without the files.
    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(GameImages::Table).if_exists().to_owned()).await?;
        super::m20261227_000011_game_images::Migration.up(manager).await
    }
}
