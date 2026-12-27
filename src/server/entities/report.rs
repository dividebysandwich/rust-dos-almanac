use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "reports")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub game_id: i32,
    pub version_id: Option<i32>,
    pub rating: String,
    pub description: Option<String>,
    pub rust_dos_version: Option<String>,
    pub user_id: Option<i32>,
    pub source_hash: String,
    pub hidden: bool,
    /// SHA-256 of the key its sender gave, which may replace it: unique
    /// with the game.
    pub owner_key: Option<String>,
    /// The player's own words about how it went.
    pub notes: Option<String>,
    /// `[launch]`'s `game=`: a DOS path, upper case.
    pub launch_game: Option<String>,
    /// `[launch]`'s `installer=`: a DOS path, upper case.
    pub launch_installer: Option<String>,
    /// `structured` or `custom` (`model::LaunchKind`).
    pub launch_kind: Option<String>,
    pub launch_notes: Option<String>,
    /// The Rust-DOS game fixes that applied in the run it reports, by
    /// name, sorted, joined with commas; None for none.
    pub game_fixes: Option<String>,
    /// Its settings are those somebody chose; what it leaves out was at
    /// Rust-DOS's default.
    pub chosen_only: bool,
    /// The player's gamepad mapping, its lines as `gamepad::normalize`
    /// gives them; None for none.
    pub gamepad: Option<String>,
    /// The speeds the player played the game at, as `SpeedRange` writes
    /// them; None for none.
    pub speed_range: Option<String>,
    /// How the player plays the game with a finger, as `Touch` writes it;
    /// None for none.
    pub touch: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// The lines of its gamepad mapping; none without one.
    pub fn gamepad(&self) -> Vec<String> {
        self.gamepad.as_deref().map(crate::gamepad::lines).unwrap_or_default()
    }

    /// How it is played with a finger; None where the report doesn't say.
    pub fn touch(&self) -> Option<crate::touch::Touch> {
        crate::touch::Touch::parse(self.touch.as_deref()?).checked()
    }

    /// The speeds it was played at; None without them.
    pub fn speed_range(&self) -> Option<crate::speed_range::SpeedRange> {
        crate::speed_range::SpeedRange::parse(self.speed_range.as_deref()?).ok().flatten()
    }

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
