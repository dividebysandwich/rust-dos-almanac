use sea_orm_migration::sea_orm::DatabaseBackend;
use sea_orm_migration::{prelude::*, schema::*};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum GameImages {
    Table,
    Id,
    GameId,
    Kind,
    Approved,
    Mime,
    Width,
    Height,
    Data,
    ThumbMime,
    Thumb,
    UserId,
    SourceHash,
    CreatedAt,
}

#[derive(DeriveIden)]
enum Games {
    Table,
    Id,
}

const GAME_INDEX: &str = "idx_game_images_game";

/// Box shots and screenshots, each with its thumbnail. An anonymous one
/// isn't `approved` until staff have seen it.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // MySQL's plain BLOB ends at 64 KB.
        let blob = |name: GameImages| {
            let mut col = ColumnDef::new(name);
            match manager.get_database_backend() {
                DatabaseBackend::MySql => col.custom("mediumblob"),
                _ => col.blob(),
            };
            col.not_null().to_owned()
        };
        manager
            .create_table(
                Table::create()
                    .table(GameImages::Table)
                    .if_not_exists()
                    .col(pk_auto(GameImages::Id))
                    .col(integer(GameImages::GameId))
                    .col(string_len(GameImages::Kind, 16))
                    .col(boolean(GameImages::Approved).default(false))
                    .col(string_len(GameImages::Mime, 32))
                    .col(integer(GameImages::Width))
                    .col(integer(GameImages::Height))
                    .col(blob(GameImages::Data))
                    .col(string_len(GameImages::ThumbMime, 32))
                    .col(blob(GameImages::Thumb))
                    .col(integer_null(GameImages::UserId))
                    .col(string_len(GameImages::SourceHash, 64))
                    .col(big_integer(GameImages::CreatedAt))
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_game_images_game")
                            .from(GameImages::Table, GameImages::GameId)
                            .to(Games::Table, Games::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        if !manager.has_index("game_images", GAME_INDEX).await? {
            manager
                .create_index(Index::create().name(GAME_INDEX).table(GameImages::Table).col(GameImages::GameId).to_owned())
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.drop_table(Table::drop().table(GameImages::Table).if_exists().to_owned()).await
    }
}
