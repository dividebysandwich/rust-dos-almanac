//! Migrations that rewrite stored rows, against an in-memory SQLite
//! database.

use migration::{Migrator, MigratorTrait};
use rust_dos_almanac::server::db;
use sea_orm::{ConnectionTrait, DatabaseConnection, Statement};

async fn settings(db: &DatabaseConnection) -> Vec<String> {
    let sql = "SELECT section, key, value FROM report_settings ORDER BY section, key";
    let rows = db.query_all_raw(Statement::from_string(db.get_database_backend(), sql)).await.unwrap();
    rows.iter()
        .map(|r| {
            let get = |c: &str| r.try_get::<String>("", c).unwrap();
            format!("{}.{}={}", get("section"), get("key"), get("value"))
        })
        .collect()
}

/// Reports stored before Rust-DOS 1.11.0 renamed the Windows settings
/// hold them under their old names, and take the new ones; down gives the
/// old ones back.
#[tokio::test]
async fn stored_windows_settings_take_their_new_names() {
    let db = db::connect("sqlite::memory:").await.unwrap();
    // The rows stand alone, without a report: one connection, so this
    // holds for each statement below.
    db.execute_unprepared("PRAGMA foreign_keys = OFF").await.unwrap();
    let before_rename = Migrator::migrations().len() as u32 - 1;
    Migrator::up(&db, Some(before_rename)).await.unwrap();
    db.execute_unprepared(
        "INSERT INTO report_settings (report_id, section, key, value) VALUES \
         (1, 'emulator', 'win32', 'true'), (1, 'emulator', 'win32_version', '98se'), \
         (1, 'emulator', 'win32_depth', '16'), (1, 'emulator', 'win32_desktop', '800x600'), \
         (1, 'emulator', 'win32_locale', 'de-DE'), (1, 'emulator', 'cpu', '486'), \
         (2, 'emulator', 'win32_shims', 'win31'), (2, 'sound', 'sbtype', 'sb16')",
    )
    .await
    .unwrap();
    let old = settings(&db).await;

    Migrator::up(&db, None).await.unwrap();
    assert_eq!(
        settings(&db).await,
        [
            "emulator.builtin_windows=true",
            "emulator.cpu=486",
            "emulator.windows_color_depth=16",
            "emulator.windows_locale=de-DE",
            "emulator.windows_resolution=800x600",
            "emulator.windows_shims=win31",
            "emulator.windows_version=98se",
            "sound.sbtype=sb16",
        ]
    );

    Migrator::down(&db, Some(1)).await.unwrap();
    assert_eq!(settings(&db).await, old);
}
