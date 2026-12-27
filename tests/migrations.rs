//! Migrations that rewrite stored rows, against an in-memory SQLite
//! database.

use migration::{Migrator, MigratorTrait};
use rust_dos_almanac::server::{db, dry_run};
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
    Migrator::up(&db, Some(6)).await.unwrap();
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

    Migrator::up(&db, Some(1)).await.unwrap();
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

/// Reports of a Rust-DOS that names every setting keep what was chosen;
/// down gives back what they had.
#[tokio::test]
async fn stored_reports_keep_what_was_chosen() {
    let db = db::connect("sqlite::memory:").await.unwrap();
    db.execute_unprepared("PRAGMA foreign_keys = OFF").await.unwrap();
    Migrator::up(&db, Some(7)).await.unwrap();

    let mut chosen = migration::unchosen::all_defaults("1.11.0").unwrap();
    chosen.iter_mut().find(|s| s.1 == "cycles").unwrap().2 = "10000".into();
    let by_hand = vec![("emulator".to_string(), "cycles".to_string(), "auto".to_string())];
    let reports = [
        (1, "'1.11.0'", chosen),
        (2, "'1.9.2'", migration::unchosen::all_defaults("1.9.2").unwrap()),
        // Of no version, of one that nobody released, and by hand.
        (3, "NULL", migration::unchosen::all_defaults("1.11.0").unwrap()),
        (4, "'1.12.0'", migration::unchosen::all_defaults("1.11.0").unwrap()),
        (5, "'1.11.0'", by_hand),
    ];
    for (id, version, settings) in &reports {
        let report = format!(
            "INSERT INTO reports (id, game_id, rating, rust_dos_version, source_hash, hidden, created_at, updated_at) \
             VALUES ({id}, 1, 'green', {version}, '', 0, 1, 1)"
        );
        db.execute_unprepared(&report).await.unwrap();
        for (section, key, value) in settings {
            let row = format!("INSERT INTO report_settings VALUES ({id}, '{section}', '{key}', '{value}')");
            db.execute_unprepared(&row).await.unwrap();
        }
    }
    let count = async |table: &str, of: i32| {
        let sql = format!("SELECT COUNT(*) AS n FROM {table} WHERE report_id = {of}");
        let row = db.query_one_raw(Statement::from_string(db.get_database_backend(), sql)).await.unwrap();
        row.unwrap().try_get::<i64>("", "n").unwrap()
    };
    let flags = async || {
        let sql = "SELECT chosen_only FROM reports ORDER BY id";
        let rows = db.query_all_raw(Statement::from_string(db.get_database_backend(), sql)).await.unwrap();
        rows.iter().map(|r| r.try_get::<bool>("", "chosen_only").unwrap()).collect::<Vec<_>>()
    };
    // Each report's own rows, in one order whatever the database's is.
    let settings = async || {
        let sql = "SELECT report_id, section, key, value FROM report_settings ORDER BY report_id, section, key";
        let rows = db.query_all_raw(Statement::from_string(db.get_database_backend(), sql)).await.unwrap();
        let text = |row: &sea_orm::QueryResult, column: &str| row.try_get::<String>("", column).unwrap();
        let line = |r: &sea_orm::QueryResult| {
            let id: i32 = r.try_get("", "report_id").unwrap();
            format!("{id} {}.{}={}", text(r, "section"), text(r, "key"), text(r, "value"))
        };
        rows.iter().map(line).collect::<Vec<_>>()
    };
    let before = settings().await;

    // The dry run lists it and leaves the rows alone.
    let game = "INSERT INTO games (id, slug, name, search_text, created_at, updated_at) VALUES (1, 'mayday', 'Mayday', 'mayday', 1, 1)";
    db.execute_unprepared(game).await.unwrap();
    let listed = dry_run::chosen_settings(&db).await.unwrap();
    assert!(listed.contains("report 1 of mayday (green, Rust-DOS 1.11.0)\n  keeps emulator.cycles=10000\n  takes out "), "{listed}");
    assert!(listed.contains("report 2 of mayday (green, Rust-DOS 1.9.2)\n  keeps nothing\n"), "{listed}");
    assert!(listed.contains("  sound.opl=opl3 1\n") && !listed.contains("report 3"), "{listed}");
    assert!(listed.ends_with("\n2 of 5 reports would change, 3 stay as they are. Nothing was written.\n"), "{listed}");
    assert_eq!(settings().await, before);

    Migrator::up(&db, Some(1)).await.unwrap();
    assert!(dry_run::chosen_settings(&db).await.unwrap().contains("already"));
    assert_eq!(flags().await, [true, true, false, false, false]);
    assert_eq!((count("report_settings", 1).await, count("report_defaults", 1).await), (1, 45));
    assert_eq!((count("report_settings", 2).await, count("report_defaults", 2).await), (0, 42));
    for (id, _, stored) in &reports[2..] {
        assert_eq!(count("report_settings", *id).await, stored.len() as i64);
        assert_eq!(count("report_defaults", *id).await, 0);
    }
    assert!(settings().await.contains(&"1 emulator.cycles=10000".to_string()));

    assert!(dry_run::undo_chosen_settings(&db).await.unwrap().contains("taken back"));
    assert_eq!(settings().await, before);
    // And again, as after a deployment that was taken back.
    Migrator::up(&db, Some(1)).await.unwrap();
    assert_eq!(flags().await, [true, true, false, false, false]);

    // Once more on what it did already, as after one that was stopped
    // before it was recorded: nothing moves twice.
    let after = settings().await;
    db.execute_unprepared("DELETE FROM seaql_migrations WHERE version LIKE '%_000008_%'").await.unwrap();
    Migrator::up(&db, Some(1)).await.unwrap();
    assert_eq!(settings().await, after);
    assert_eq!(flags().await, [true, true, false, false, false]);

    // A `down` that stopped after it dropped the table goes on.
    let give_back = "INSERT INTO report_settings SELECT report_id, section, key, value FROM report_defaults";
    db.execute_unprepared(give_back).await.unwrap();
    db.execute_unprepared("DROP TABLE report_defaults").await.unwrap();
    Migrator::down(&db, Some(1)).await.unwrap();
    assert_eq!(settings().await, before);
}

/// One that stopped before it was recorded runs again, and until then the
/// dry run doesn't take it for done.
#[tokio::test]
async fn a_migration_that_stopped_runs_again() {
    let db = db::connect("sqlite::memory:").await.unwrap();
    Migrator::up(&db, Some(8)).await.unwrap();
    db.execute_unprepared("DELETE FROM seaql_migrations WHERE version LIKE '%_000008_%'").await.unwrap();
    let listed = dry_run::chosen_settings(&db).await.unwrap();
    assert!(listed.ends_with("\n0 of 0 reports would change, 0 stay as they are. Nothing was written.\n"), "{listed}");
    Migrator::up(&db, Some(1)).await.unwrap();
    assert!(dry_run::chosen_settings(&db).await.unwrap().contains("already"));
}

/// Before the Windows settings have their new names, no report would seem
/// to name every setting.
#[tokio::test]
async fn the_dry_run_needs_the_earlier_migrations() {
    let db = db::connect("sqlite::memory:").await.unwrap();
    Migrator::up(&db, Some(6)).await.unwrap();
    let error = dry_run::chosen_settings(&db).await.unwrap_err().to_string();
    assert!(error.contains("m20261220_000007_windows_setting_names") && !error.contains("000008"), "{error}");
}

/// Undoing the migration to chosen settings takes back those after it, and
/// starting the almanac makes all of them again.
#[tokio::test]
async fn undo_goes_back_past_later_migrations() {
    let db = db::connect("sqlite::memory:").await.unwrap();
    Migrator::up(&db, None).await.unwrap();
    let columns = async || {
        let sql = "SELECT name FROM pragma_table_info('reports')";
        let rows = db.query_all_raw(Statement::from_string(db.get_database_backend(), sql)).await.unwrap();
        rows.iter().map(|r| r.try_get::<String>("", "name").unwrap()).collect::<Vec<_>>()
    };
    let has = |columns: &[String]| ["chosen_only", "gamepad", "speed_range", "touch"].map(|c| columns.iter().any(|x| x == c));
    assert_eq!(has(&columns().await), [true; 4]);
    let done = dry_run::undo_chosen_settings(&db).await.unwrap();
    assert!(done.contains("m20261227_000009_report_gamepad") && done.contains("m20261227_000010_report_speed_range"), "{done}");
    assert_eq!(has(&columns().await), [false; 4]);
    assert!(dry_run::undo_chosen_settings(&db).await.unwrap().contains("nothing was changed"));
    Migrator::up(&db, None).await.unwrap();
    assert_eq!(has(&columns().await), [true; 4]);
}

/// The ones for the reports' own fields go on after a stop before
/// they were recorded, both ways: else the almanac wouldn't start, or `--undo` would
/// stop before it reached the migration it is for.
#[tokio::test]
async fn the_report_field_migrations_go_on_after_a_stop() {
    let db = db::connect("sqlite::memory:").await.unwrap();
    Migrator::up(&db, None).await.unwrap();
    db.execute_unprepared("DELETE FROM seaql_migrations WHERE version LIKE '%_000009_%' OR version LIKE '%_000010_%' OR version LIKE '%_000013_%'").await.unwrap();
    Migrator::up(&db, None).await.unwrap();

    db.execute_unprepared("ALTER TABLE reports DROP COLUMN gamepad").await.unwrap();
    db.execute_unprepared("ALTER TABLE reports DROP COLUMN speed_range").await.unwrap();
    db.execute_unprepared("ALTER TABLE reports DROP COLUMN touch").await.unwrap();
    dry_run::undo_chosen_settings(&db).await.unwrap();
    assert!(dry_run::undo_chosen_settings(&db).await.unwrap().contains("nothing was changed"));
}
