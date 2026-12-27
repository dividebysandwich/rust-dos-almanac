pub use sea_orm_migration::prelude::*;

mod m20261025_000001_initial;
mod m20261109_000002_platform;
mod m20261111_000003_report_keys;
mod m20261116_000004_version_keys;
mod m20261206_000005_launch;
mod m20261220_000006_report_game_fixes;
mod m20261220_000007_windows_setting_names;
pub mod m20261225_000008_chosen_settings;
mod m20261227_000009_report_gamepad;
mod m20261227_000010_report_speed_range;
mod m20261227_000011_game_images;
mod m20261227_000012_image_files;
mod m20261227_000013_report_touch;
pub mod unchosen;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261025_000001_initial::Migration),
            Box::new(m20261109_000002_platform::Migration),
            Box::new(m20261111_000003_report_keys::Migration),
            Box::new(m20261116_000004_version_keys::Migration),
            Box::new(m20261206_000005_launch::Migration),
            Box::new(m20261220_000006_report_game_fixes::Migration),
            Box::new(m20261220_000007_windows_setting_names::Migration),
            Box::new(m20261225_000008_chosen_settings::Migration),
            Box::new(m20261227_000009_report_gamepad::Migration),
            Box::new(m20261227_000010_report_speed_range::Migration),
            Box::new(m20261227_000011_game_images::Migration),
            Box::new(m20261227_000012_image_files::Migration),
            Box::new(m20261227_000013_report_touch::Migration),
        ]
    }
}
