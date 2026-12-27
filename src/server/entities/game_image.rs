use sea_orm::entity::prelude::*;

/// A box shot or screenshot. `data` and `thumb` are large: lists read
/// `service::images::Row` instead.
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
    #[sea_orm(column_type = "Blob")]
    pub data: Vec<u8>,
    pub thumb_mime: String,
    #[sea_orm(column_type = "Blob")]
    pub thumb: Vec<u8>,
    pub user_id: Option<i32>,
    pub source_hash: String,
    pub created_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
