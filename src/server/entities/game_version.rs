use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "game_versions")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub game_id: i32,
    pub label: String,
    pub hidden: bool,
    pub source_hash: Option<String>,
    /// `dos`, `win16` or `win32`; None when unknown.
    pub platform: Option<String>,
    /// SHA-256 of the key of whoever added it, who may correct it; cleared
    /// once staff edit it.
    pub owner_key: Option<String>,
    /// `[launch]`'s `game=`: a DOS path, upper case.
    pub launch_game: Option<String>,
    /// `[launch]`'s `installer=`: a DOS path, upper case.
    pub launch_installer: Option<String>,
    /// `structured` or `custom` (`model::LaunchKind`).
    pub launch_kind: Option<String>,
    pub launch_notes: Option<String>,
    pub created_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// The launch it keeps; None when no field is set.
    pub fn launch(&self) -> Option<crate::model::LaunchInfo> {
        let l = crate::model::LaunchInfo {
            game: self.launch_game.clone(),
            installer: self.launch_installer.clone(),
            kind: self.launch_kind.as_deref().and_then(crate::model::LaunchKind::parse),
            notes: self.launch_notes.clone(),
        };
        (l != crate::model::LaunchInfo::default()).then_some(l)
    }
}
