use sea_orm::entity::prelude::*;

/// A box shot or screenshot. Its files are in the image folder, named by
/// its id (`image_store`).
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "game_images")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub game_id: i32,
    /// `ImageKind::as_str`.
    pub kind: String,
    /// Shown to everybody; else only staff see it.
    pub approved: bool,
    pub mime: String,
    pub width: i32,
    pub height: i32,
    pub thumb_mime: String,
    pub user_id: Option<i32>,
    pub source_hash: String,
    pub created_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
