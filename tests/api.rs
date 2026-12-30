//! The JSON API end to end, against an in-memory SQLite database.

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use leptos::config::LeptosOptions;
use rust_dos_almanac::model::Role;
use rust_dos_almanac::server::{self, config::Config, service::users};
use serde_json::{Value, json};
use std::net::SocketAddr;
use tokio::sync::RwLock;
use tower::ServiceExt;

/// Held for writing while a test builds its router, and for reading while one
/// is asked. Building one renders the app to list its routes, with resource
/// loading switched off by a flag that is one for the whole process. A page
/// that another test renders then waits forever for resources that never
/// load, and a second router's build would switch the flag back on too early.
static ROUTE_LIST: RwLock<()> = RwLock::const_new(());

struct Client {
    app: Router,
}

impl Client {
    async fn new() -> (Self, rust_dos_almanac::server::state::AppState) {
        let leptos = LeptosOptions::builder().output_name("rust-dos-almanac").build();
        let state = server::build_state(&Config::for_tests(), leptos).await.unwrap();
        let app = {
            let _one_at_a_time = ROUTE_LIST.write().await;
            server::router(state.clone())
        };
        (Client { app }, state)
    }

    async fn call(&self, method: Method, uri: &str, body: Option<Value>, token: Option<&str>, peer: &str, cf_ip: Option<&str>) -> (StatusCode, Value) {
        self.call_as(None, method, uri, body, token, peer, cf_ip).await
    }

    /// `call` from a client whose `User-Agent` is `agent`.
    #[allow(clippy::too_many_arguments)]
    async fn call_as(
        &self,
        agent: Option<&str>,
        method: Method,
        uri: &str,
        body: Option<Value>,
        token: Option<&str>,
        peer: &str,
        cf_ip: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(agent) = agent {
            req = req.header("user-agent", agent);
        }
        if body.is_some() {
            req = req.header("content-type", "application/json");
        }
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        if let Some(ip) = cf_ip {
            req = req.header("cf-connecting-ip", ip);
        }
        let mut req = req.body(body.map_or_else(Body::empty, |b| Body::from(b.to_string()))).unwrap();
        let addr: SocketAddr = format!("{peer}:443").parse().unwrap();
        req.extensions_mut().insert(ConnectInfo(addr));
        let _no_route_list = ROUTE_LIST.read().await;
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()));
        (status, value)
    }

    async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.call(Method::GET, uri, None, None, "198.51.100.1", None).await
    }

    async fn post(&self, uri: &str, body: Value, peer: &str) -> (StatusCode, Value) {
        self.call(Method::POST, uri, Some(body), None, peer, None).await
    }
}

fn setting<'a>(config: &'a Value, key: &str) -> &'a Value {
    config["settings"].as_array().unwrap().iter().find(|s| s["key"] == key).unwrap_or_else(|| panic!("no {key} in {config}"))
}

#[tokio::test]
async fn full_flow() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();

    // Staff log in for a bearer token; a wrong password doesn't.
    let (s, _) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "nope nope nope"}), "198.51.100.9").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, login) = c.post("/api/v1/auth/login", json!({"username": "Admin", "password": "correct horse battery"}), "198.51.100.9").await;
    assert_eq!(s, StatusCode::OK, "{login}");
    let token = login["token"].as_str().unwrap().to_string();

    // Anyone can add a game with a first version.
    let (s, game) = c
        .post(
            "/api/v1/games",
            json!({
                "name": "Commander Keen 4: Secret of the Oracle",
                "year": 1991,
                "publisher": "Apogee",
                "aliases": ["Keen 4"],
                "version": {
                    "label": "1.4 shareware",
                    "files": [{"name": "C:\\KEEN4\\KEEN4E.EXE", "size": 263046, "crc32": "0x1A2B3C4D"}],
                    "ra_md5": "0123456789ABCDEF0123456789abcdef"
                }
            }),
            "203.0.113.1",
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let slug = game["slug"].as_str().unwrap().to_string();
    assert_eq!(slug, "commander-keen-4-secret-of-the-oracle");
    let version = game["versions"][0]["id"].as_i64().unwrap();
    assert_eq!(game["versions"][0]["files"][0]["name"], "keen4e.exe");

    let (s, _) = c.post("/api/v1/games", json!({"name": "Commander Keen 4 - Secret of the Oracle"}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::CONFLICT, "the same slug is the same game");

    // Search by alias.
    let (_, found) = c.get("/api/v1/games?q=keen%204").await;
    assert_eq!(found[0]["slug"], slug);

    // Look the game up by what's on disk.
    let (_, m) = c.post("/api/v1/games/lookup", json!({"files": [{"name": "RENAMED.EXE", "crc32": "1a2b3c4d"}]}), "203.0.113.50").await;
    assert_eq!(m[0]["version_id"], version);
    assert_eq!(m[0]["hash_matches"], 1);
    let (_, m) = c.post("/api/v1/games/lookup", json!({"ra_md5": "0123456789abcdef0123456789abcdef"}), "203.0.113.50").await;
    assert_eq!(m[0]["ra_match"], true);
    let (_, m) = c.post("/api/v1/games/lookup", json!({"files": [{"name": "keen4e.exe", "crc32": "ffffffff"}]}), "203.0.113.50").await;
    assert_eq!(m, json!([]), "a name with a different checksum is a different file");

    // Three players, one of them an outlier; a red report doesn't vote.
    let report = |mem: &str, rating: &str| {
        json!({
            "game": slug, "version_id": version, "rating": rating,
            "settings": {"emulator": {"memsize": mem, "cpu": "486"}, "sound": {"sbtype": "SB16"}},
            "rust_dos_version": "v1.7.5",
            "description": "anonymous text is dropped"
        })
    };
    let mut ids = Vec::new();
    for (i, (mem, rating)) in [("128", "green"), ("128MB", "green"), ("256", "green"), ("512", "red")].iter().enumerate() {
        let (s, r) = c.post("/api/v1/reports", report(mem, rating), &format!("203.0.113.{}", 10 + i)).await;
        assert_eq!(s, StatusCode::OK, "{r}");
        assert_eq!(r["description"], Value::Null);
        ids.push(r["id"].as_i64().unwrap());
    }

    let uri = format!("/api/v1/games/{slug}/config?version={version}");
    let (_, config) = c.get(&uri).await;
    assert_eq!(config["source"]["kind"], "consensus");
    assert_eq!(config["scope"], "version");
    let mem = setting(&config, "memsize");
    assert_eq!((mem["value"].as_str(), mem["agree"].as_u64(), mem["voters"].as_u64()), (Some("128"), Some(2), Some(3)));
    assert_eq!(setting(&config, "sbtype")["value"], "sb16");
    assert_eq!(config["rating"]["overall"], "green");

    let (_, ini) = c.get(&format!("/api/v1/games/{slug}/config?format=ini")).await;
    assert_eq!(ini, Value::String("[emulator]\ncpu=486\nmemsize=128\n\n[sound]\nsbtype=sb16\n".into()));

    // Bad input is refused.
    let mut bad = report("128", "green");
    bad["settings"]["drives"] = json!({"c": "/etc"});
    let (s, _) = c.post("/api/v1/reports", bad, "203.0.113.30").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // Staff only.
    let hide = json!({"hidden": true});
    let (s, _) = c.call(Method::PATCH, &format!("/api/v1/reports/{}", ids[0]), Some(hide.clone()), None, "203.0.113.10", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = c.call(Method::PATCH, &format!("/api/v1/reports/{}", ids[0]), Some(hide), Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = c.get(&format!("/api/v1/reports/{}", ids[0])).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "hidden from the public");
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config")).await;
    assert_eq!(setting(&config, "memsize")["voters"], 2);

    // A blessing overrides the consensus, for its version.
    let (s, _) = c.call(Method::POST, &format!("/api/v1/reports/{}/bless", ids[2]), None, Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    let (_, config) = c.get(&uri).await;
    assert_eq!(config["source"]["kind"], "blessed");
    assert_eq!(config["source"]["blessed_by"], "admin");
    assert_eq!(setting(&config, "memsize")["value"], "256");
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config")).await;
    assert_eq!(config["source"]["kind"], "consensus", "a version's blessing isn't the game-wide one");

    // Staff can write a description.
    let (_, r) = c
        .call(Method::PATCH, &format!("/api/v1/reports/{}", ids[2]), Some(json!({"description": "Needs EMS for music."})), Some(&token), "198.51.100.9", None)
        .await;
    assert_eq!(r["description"], "Needs EMS for music.");

    // Hidden games are gone for the public, not for staff.
    let (s, _) = c.call(Method::PATCH, &format!("/api/v1/games/{slug}"), Some(json!({"hidden": true})), Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(c.get(&format!("/api/v1/games/{slug}")).await.0, StatusCode::NOT_FOUND);
    let (s, _) = c.call(Method::GET, &format!("/api/v1/games/{slug}"), None, Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);

    let (_, log) = c.call(Method::GET, "/api/v1/moderation/log", None, Some(&token), "198.51.100.9", None).await;
    assert!(log.as_array().unwrap().len() >= 4, "{log}");
}

#[tokio::test]
async fn anonymous_writes_are_rate_limited_per_client() {
    let (c, _) = Client::new().await;
    let cf = "162.158.0.10"; // a Cloudflare edge address
    for i in 0..5 {
        let (s, r) = c.call(Method::POST, "/api/v1/games", Some(json!({"name": format!("Game {i}")})), None, cf, Some("203.0.113.77")).await;
        assert_eq!(s, StatusCode::OK, "{r}");
    }
    let (s, _) = c.call(Method::POST, "/api/v1/games", Some(json!({"name": "Game 5"})), None, cf, Some("203.0.113.77")).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);

    // Another visitor behind the same Cloudflare edge isn't affected.
    let (s, _) = c.call(Method::POST, "/api/v1/games", Some(json!({"name": "Game 6"})), None, cf, Some("203.0.113.78")).await;
    assert_eq!(s, StatusCode::OK);

    // Going around Cloudflare with a made-up header doesn't reset the budget.
    let direct = "198.51.100.200";
    for i in 0..5 {
        let fake = format!("192.0.2.{i}");
        c.call(Method::POST, "/api/v1/games", Some(json!({"name": format!("Direct {i}")})), None, direct, Some(&fake)).await;
    }
    let (s, _) = c.call(Method::POST, "/api/v1/games", Some(json!({"name": "Direct 5"})), None, direct, Some("192.0.2.99")).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn windows_flow() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();

    // A Windows 95 game, its version marked as such.
    let (s, game) = c
        .post(
            "/api/v1/games",
            json!({
                "name": "Moto Racer", "year": 1997,
                "version": {"label": "1.0", "platform": "win32", "files": [{"name": "MOTORACE.EXE", "size": 1404928, "crc32": "9f3e0c21"}]}
            }),
            "203.0.113.1",
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let slug = game["slug"].as_str().unwrap().to_string();
    let version = game["versions"][0]["id"].as_i64().unwrap();
    assert_eq!(game["versions"][0]["platform"], "win32");
    assert_eq!(game["platforms"], json!(["win32"]));

    // A DOS game, from an old client that sends no platform, then one that does.
    let (s, keen) = c.post("/api/v1/games", json!({"name": "Keen", "version": {"label": "1.4", "files": [{"name": "KEEN4E.EXE", "crc32": "1a2b3c4d"}]}}), "203.0.113.2").await;
    assert_eq!(s, StatusCode::OK, "{keen}");
    assert_eq!(keen["versions"][0]["platform"], Value::Null);
    assert_eq!(keen["platforms"], json!([]));
    let (s, v) = c.post("/api/v1/games/keen/versions", json!({"label": "1.4 CD", "platform": "dos", "files": [{"name": "KEEN4C.EXE", "crc32": "2a2b3c4d"}]}), "203.0.113.3").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["platform"], "dos");

    // With no reports, a Windows version still gets the built-in Windows.
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config?version={version}")).await;
    assert_eq!(config["source"]["kind"], "none");
    let w = setting(&config, "builtin_windows");
    assert_eq!((w["value"].as_str(), w["implied"].as_bool()), (Some("true"), Some(true)));
    assert_eq!(config["ini"], "[emulator]\nbuiltin_windows=true\n");
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config")).await;
    assert_eq!(setting(&config, "builtin_windows")["value"], "true", "every version is a Windows one");
    let (_, config) = c.get("/api/v1/games/keen/config").await;
    assert_eq!(config["settings"], json!([]), "DOS games get nothing implied");

    // Windows settings in a report.
    let report = |depth: &str| json!({"game": slug, "version_id": version, "rating": "green",
        "settings": {"emulator": {"win32": "on", "win32_version": "98SE", "win32_depth": depth, "cpu": "pentium_ii"}}});
    let (s, r) = c.post("/api/v1/reports", report("15"), "203.0.113.20").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    let (s, r) = c.post("/api/v1/reports", report("16"), "203.0.113.21").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config?version={version}")).await;
    assert_eq!(config["source"]["kind"], "consensus");
    assert_eq!(setting(&config, "builtin_windows")["implied"], Value::Null, "reported, not implied");
    assert_eq!(setting(&config, "windows_color_depth")["value"], "16");
    assert_eq!(config["ini"], "[emulator]\ncpu=pentium_ii\nbuiltin_windows=true\nwindows_version=98se\nwindows_color_depth=16\n");

    // Searching by platform.
    let names = |v: &Value| v.as_array().unwrap().iter().map(|g| g["slug"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let (_, found) = c.get("/api/v1/games?platform=windows").await;
    assert_eq!(names(&found), std::slice::from_ref(&slug));
    assert_eq!(found[0]["platforms"], json!(["win32"]));
    let (_, found) = c.get("/api/v1/games?platform=dos").await;
    assert_eq!(names(&found), ["keen"]);
    let (_, found) = c.get("/api/v1/games").await;
    assert_eq!(found.as_array().unwrap().len(), 2);
    let (s, _) = c.get("/api/v1/games?platform=amiga").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // Lookup tells the platform.
    let (_, m) = c.post("/api/v1/games/lookup", json!({"files": [{"name": "motorace.exe", "crc32": "9f3e0c21"}]}), "203.0.113.50").await;
    assert_eq!(m[0]["platform"], "win32");

    // Staff correct a version's platform, and can clear it.
    let keen_v = keen["versions"][0]["id"].as_i64().unwrap();
    let (s, v) = c.call(Method::PATCH, &format!("/api/v1/versions/{keen_v}"), Some(json!({"platform": "win16"})), Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["platform"], "win16");
    let (_, v) = c.call(Method::PATCH, &format!("/api/v1/versions/{keen_v}"), Some(json!({"label": "1.4"})), Some(&token), "198.51.100.9", None).await;
    assert_eq!(v["platform"], "win16", "a patch without platform leaves it");
    let (_, v) = c.call(Method::PATCH, &format!("/api/v1/versions/{keen_v}"), Some(json!({"platform": null})), Some(&token), "198.51.100.9", None).await;
    assert_eq!(v["platform"], Value::Null, "null clears it");
    let (_, schema) = c.get("/api/v1/schema").await;
    assert_eq!(schema["version"], 14);
    assert!(schema["settings"].as_array().unwrap().iter().any(|s| s["key"] == "windows_color_depth" && s["group"] == "windows"));
}

#[tokio::test]
async fn fps_cap_is_reported_and_recommended_under_its_new_name() {
    let (c, _) = Client::new().await;
    let (s, game) = c.post("/api/v1/games", json!({"name": "Test Drive 4", "version": {"label": "1.0", "platform": "win32", "files": [{"name": "TD4.EXE", "crc32": "4d4d4d4d"}]}}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let slug = game["slug"].as_str().unwrap().to_string();
    let version = game["versions"][0]["id"].as_i64().unwrap();
    let report = |emulator: Value| json!({"game": slug, "version_id": version, "rating": "green", "settings": {"emulator": emulator}});

    // Out of range under either name.
    for bad in [json!({"fps_cap": "300"}), json!({"fps_cap": "5"}), json!({"voodoo_fps_cap": "on"})] {
        let (s, r) = c.post("/api/v1/reports", report(bad.clone()), "203.0.113.10").await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {r}");
    }

    // An old client's report under the old name counts as fps_cap.
    let (s, r) = c.post("/api/v1/reports", report(json!({"voodoo_fps_cap": "60"})), "203.0.113.11").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (s, r) = c.post("/api/v1/reports", report(json!({"fps_cap": "60", "voodoo_fps_cap": "30"})), "203.0.113.12").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config?version={version}")).await;
    let cap = setting(&config, "fps_cap");
    assert_eq!((cap["section"].as_str(), cap["value"].as_str(), cap["agree"].as_i64()), (Some("emulator"), Some("60"), Some(2)));
    assert!(config["settings"].as_array().unwrap().iter().all(|s| s["key"] != "voodoo_fps_cap"));
    assert_eq!(config["ini"], "[emulator]\nbuiltin_windows=true\nfps_cap=60\n");

    // `off` is a value of its own, for programs measured by their frame rate.
    let (s, r) = c.post("/api/v1/reports", report(json!({"fps_cap": "OFF"})), "203.0.113.13").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (_, reports) = c.get(&format!("/api/v1/games/{slug}/reports")).await;
    assert!(reports.to_string().contains("\"off\""), "{reports}");

    let (_, schema) = c.get("/api/v1/schema").await;
    let def = schema["settings"].as_array().unwrap().iter().find(|s| s["key"] == "fps_cap").unwrap().clone();
    assert_eq!((def["section"].as_str(), def["group"].as_str()), (Some("emulator"), Some("machine")));
    assert_eq!(def["options"][0], "auto");
    assert_eq!(def["options"][1], "off");
    assert!(def["options"].as_array().unwrap().contains(&json!("60")));
}

#[tokio::test]
async fn cd_pregap_is_reported_shown_to_moderators_and_handed_back() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let (s, game) = c.post("/api/v1/games", json!({"name": "Pregap Test", "version": {"label": "1.0", "platform": "win32", "files": [{"name": "PREGAP.EXE", "crc32": "6f6f6f6f"}]}}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let slug = game["slug"].as_str().unwrap().to_string();
    let version = game["versions"][0]["id"].as_i64().unwrap();
    let report = |emulator: Value| json!({"game": slug, "version_id": version, "rating": "green", "settings": {"emulator": emulator}});

    for bad in [json!({"cd_pregap": "maybe"}), json!({"cd_pregap": "true"})] {
        let (s, r) = c.post("/api/v1/reports", report(bad.clone()), "203.0.113.10").await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {r}");
    }
    let (s, r) = c.post("/api/v1/reports", report(json!({"win32": "true", "cd_pregap": "Unreadable"})), "203.0.113.11").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let id = r["id"].as_i64().unwrap();

    // Stored as sent, normalised, and shown with the report and in the
    // moderation queue.
    let (_, stored) = c.get(&format!("/api/v1/reports/{id}")).await;
    assert!(stored["settings"].as_array().unwrap().iter().any(|s| s["section"] == "emulator" && s["key"] == "cd_pregap" && s["value"] == "unreadable"), "{stored}");
    let (_, reports) = c.get(&format!("/api/v1/games/{slug}/reports")).await;
    assert!(reports.to_string().contains("\"cd_pregap\""), "{reports}");
    let (s, queue) = c.call(Method::GET, "/api/v1/moderation/reports", None, Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK, "{queue}");
    let queued = queue.as_array().unwrap().iter().find(|q| q.to_string().contains(&format!("\"id\":{id}"))).unwrap_or_else(|| panic!("{queue}"));
    assert!(queued.to_string().contains("\"cd_pregap\""), "{queued}");

    // The download gives it back as the report had it, from the consensus
    // and from a blessing, as an [emulator] line, which Rust-DOS reads.
    let ini = "[emulator]\nbuiltin_windows=true\ncd_pregap=unreadable\n";
    let uri = format!("/api/v1/games/{slug}/config?version={version}");
    let (_, config) = c.get(&uri).await;
    let pregap = setting(&config, "cd_pregap");
    assert_eq!((pregap["section"].as_str(), pregap["value"].as_str()), (Some("emulator"), Some("unreadable")));
    assert_eq!(config["ini"], ini);
    let (s, _) = c.call(Method::POST, &format!("/api/v1/reports/{id}/bless"), None, Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    let (_, config) = c.get(&uri).await;
    assert_eq!(config["source"]["kind"], "blessed");
    assert_eq!(config["ini"], ini);

    let (_, schema) = c.get("/api/v1/schema").await;
    let def = schema["settings"].as_array().unwrap().iter().find(|s| s["key"] == "cd_pregap").unwrap().clone();
    assert_eq!((def["section"].as_str(), def["group"].as_str()), (Some("emulator"), Some("machine")));
    assert_eq!(def["options"], json!(["zeros", "unreadable"]));
}

#[tokio::test]
async fn renderer_is_reported_under_its_name_or_its_old_ones() {
    let (c, _) = Client::new().await;
    let (s, game) = c.post("/api/v1/games", json!({"name": "Toad Racer", "version": {"label": "1.0", "files": [{"name": "TOAD.EXE", "crc32": "5e5e5e5e"}]}}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let slug = game["slug"].as_str().unwrap().to_string();
    let version = game["versions"][0]["id"].as_i64().unwrap();
    let report = |emulator: Value| json!({"game": slug, "version_id": version, "rating": "green", "settings": {"emulator": emulator}});

    for bad in [
        json!({"renderer": "vulkan"}),
        json!({"voodoo_renderer": "auto"}),
        json!({"voodoo_renderer": "opengl", "toadforce_renderer": "software"}),
    ] {
        let (s, r) = c.post("/api/v1/reports", report(bad.clone()), "203.0.113.10").await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {r}");
    }

    // A report under the old names counts as renderer, read as Rust-DOS reads them.
    let (s, r) = c.post("/api/v1/reports", report(json!({"voodoo_renderer": "opengl", "toadforce_renderer": "auto"})), "203.0.113.11").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (s, r) = c.post("/api/v1/reports", report(json!({"renderer": "OpenGL", "voodoo_renderer": "software"})), "203.0.113.12").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config?version={version}")).await;
    let renderer = setting(&config, "renderer");
    assert_eq!((renderer["section"].as_str(), renderer["value"].as_str(), renderer["agree"].as_i64()), (Some("emulator"), Some("opengl"), Some(2)));
    assert!(config["settings"].as_array().unwrap().iter().all(|s| !s["key"].as_str().unwrap().ends_with("_renderer")));
    assert_eq!(config["ini"], "[emulator]\nrenderer=opengl\n");

    let (_, schema) = c.get("/api/v1/schema").await;
    let def = schema["settings"].as_array().unwrap().iter().find(|s| s["key"] == "renderer").unwrap().clone();
    assert_eq!((def["section"].as_str(), def["group"].as_str()), (Some("emulator"), Some("machine")));
    assert_eq!(def["options"], json!(["auto", "opengl", "software"]));
}

#[tokio::test]
async fn a_key_replaces_its_report_and_corrects_its_game() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let key = "0f8fad5b-d9cb-469f-a165-70867728950e";

    // A profile adds its game, with a year that is wrong.
    let (s, game) = c.post("/api/v1/games", json!({"name": "Jazz Jackrabbit", "year": 1995, "key": key}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let (s, _) = c.post("/api/v1/games", json!({"name": "Other", "key": "short"}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "a key is long enough not to be guessed");

    let report = |rating: &str, mem: &str, notes: &str| {
        json!({
            "game": "jazz-jackrabbit", "rating": rating, "key": key, "notes": notes,
            "year": 1994, "publisher": "Epic MegaGames",
            "settings": {"emulator": {"memsize": mem}},
        })
    };
    let (s, first) = c.post("/api/v1/reports", report("yellow", "8", "Music stutters"), "203.0.113.2").await;
    assert_eq!(s, StatusCode::OK, "{first}");
    assert_eq!(first["replaced"], false);
    assert_eq!(first["notes"], "Music stutters");
    let (_, g) = c.get("/api/v1/games/jazz-jackrabbit").await;
    assert_eq!((g["year"].clone(), g["publisher"].clone()), (json!(1994), json!("Epic MegaGames")), "the adder corrects its game");

    // The same key again, from elsewhere: the same report, changed.
    let (s, second) = c.post("/api/v1/reports", report("green", "16", "Fine with sbtype=sb16"), "203.0.113.3").await;
    assert_eq!(s, StatusCode::OK, "{second}");
    assert_eq!(second["replaced"], true);
    assert_eq!(second["id"], first["id"]);
    assert_eq!(second["rating"], "green");
    assert_eq!(second["notes"], "Fine with sbtype=sb16");
    let (_, reports) = c.get("/api/v1/games/jazz-jackrabbit/reports").await;
    assert_eq!(reports.as_array().unwrap().len(), 1);
    assert_eq!(reports[0]["settings"][0]["value"], "16");
    assert!(reports[0].get("owner_key").is_none() && !reports.to_string().contains(key), "the key is never shown");

    // Another key fills in only what the game lacks.
    let (s, other) = c
        .post(
            "/api/v1/reports",
            json!({"game": "jazz-jackrabbit", "rating": "green", "key": "11111111-2222-3333-4444-555555555555", "year": 1990}),
            "203.0.113.4",
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{other}");
    assert_eq!(other["replaced"], false);
    let (_, g) = c.get("/api/v1/games/jazz-jackrabbit").await;
    assert_eq!(g["year"], 1994);

    // Once staff edit the game, its adder's reports no longer change it.
    let (s, _) = c.call(Method::PATCH, "/api/v1/games/jazz-jackrabbit", Some(json!({"year": 1994})), Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    c.post("/api/v1/reports", json!({"game": "jazz-jackrabbit", "rating": "green", "key": key, "year": 1999}), "203.0.113.5").await;
    let (_, g) = c.get("/api/v1/games/jazz-jackrabbit").await;
    assert_eq!(g["year"], 1994);

    // A blessed report stays as blessed: the key starts a new one.
    let id = first["id"].as_i64().unwrap();
    let (s, _) = c.call(Method::POST, &format!("/api/v1/reports/{id}/bless"), None, Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    let (_, third) = c.post("/api/v1/reports", report("red", "4", "Crashes now"), "203.0.113.6").await;
    assert_eq!(third["replaced"], false);
    assert_ne!(third["id"], first["id"]);
    let (_, blessed) = c.get(&format!("/api/v1/reports/{id}")).await;
    assert_eq!(blessed["rating"], "green");
    let (_, fourth) = c.post("/api/v1/reports", report("green", "4", "Fixed"), "203.0.113.7").await;
    assert_eq!((fourth["replaced"].clone(), fourth["id"].clone()), (json!(true), third["id"].clone()), "the key went with the new report");

    // One profile running another game keeps a report on each.
    c.post("/api/v1/games", json!({"name": "Jill of the Jungle"}), "203.0.113.8").await;
    let (_, jill) = c.post("/api/v1/reports", json!({"game": "jill-of-the-jungle", "rating": "green", "key": key}), "203.0.113.8").await;
    assert_eq!(jill["replaced"], false, "{jill}");
    let (_, again) = c.post("/api/v1/reports", report("yellow", "8", "Back to Jazz"), "203.0.113.9").await;
    assert_eq!((again["replaced"].clone(), again["id"].clone()), (json!(true), third["id"].clone()));
    let (_, jill_reports) = c.get("/api/v1/games/jill-of-the-jungle/reports").await;
    assert_eq!(jill_reports[0]["id"], jill["id"]);
}

#[tokio::test]
async fn the_adders_key_corrects_the_game_and_its_versions() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let key = "0f8fad5b-d9cb-469f-a165-70867728950e";
    let other = "11111111-2222-3333-4444-555555555555";
    let patch = |uri: String, body: Value, token: Option<&'static str>| {
        let c = &c;
        async move { c.call(Method::PATCH, &uri, Some(body), token, "203.0.113.20", None).await }
    };

    // Rust-DOS adds the game with only its 16-bit installer, so it reads as Windows 3.1.
    let (s, game) = c
        .post(
            "/api/v1/games",
            json!({
                "name": "Andretti Racing", "key": key,
                "version": {"label": "SETUP.EXE", "platform": "win16", "files": [{"name": "SETUP.EXE", "crc32": "12345678"}]}
            }),
            "203.0.113.1",
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let v = game["versions"][0]["id"].as_i64().unwrap();
    let vuri = format!("/api/v1/versions/{v}");

    // Without the key, or with another, nothing changes.
    let (s, e) = patch(vuri.clone(), json!({"platform": "win32"}), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    let (s, _) = patch(vuri.clone(), json!({"platform": "win32", "key": other}), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // With it, the platform, label and files; not hiding.
    let (s, fixed) = patch(
        vuri.clone(),
        json!({"key": key, "platform": "win32", "label": "CD-ROM", "files": [{"name": "ANDRETTI.EXE", "md5": "0123456789abcdef0123456789abcdef"}]}),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{fixed}");
    assert_eq!((fixed["platform"].clone(), fixed["label"].clone()), (json!("win32"), json!("CD-ROM")));
    assert_eq!(fixed["files"][0]["name"], "andretti.exe");
    let (s, _) = patch(vuri.clone(), json!({"key": key, "files": [{"name": "NOHASH.EXE"}]}), None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "players' files need a hash");
    let (s, _) = patch(vuri.clone(), json!({"key": key, "hidden": true}), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "hiding is for staff");

    // The game's details too.
    let (s, g) = patch("/api/v1/games/andretti-racing".into(), json!({"key": key, "year": 1996, "publisher": "Electronic Arts"}), None).await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert_eq!(g["year"], 1996);
    let (s, _) = patch("/api/v1/games/andretti-racing".into(), json!({"key": other, "year": 1990}), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // A version added with no files at all (it runs from the disc) gets its own key.
    let (s, nv) = c.post("/api/v1/games/andretti-racing/versions", json!({"label": "Disc", "key": other}), "203.0.113.2").await;
    assert_eq!(s, StatusCode::OK, "{nv}");
    let nuri = format!("/api/v1/versions/{}", nv["id"]);
    let (s, _) = patch(nuri.clone(), json!({"key": key, "platform": "win32"}), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "the game's adder doesn't own others' versions");
    let (s, nv) = patch(nuri.clone(), json!({"key": other, "platform": "win32"}), None).await;
    assert_eq!((s, nv["platform"].clone()), (StatusCode::OK, json!("win32")));

    // Staff edits stay: the key no longer corrects the version.
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token: &'static str = Box::leak(login["token"].as_str().unwrap().to_string().into_boxed_str());
    let (s, _) = patch(vuri.clone(), json!({"label": "CD-ROM 1.0"}), Some(token)).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = patch(vuri.clone(), json!({"key": key, "label": "mine again"}), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Staff see who changed what.
    let (_, log) = c.call(Method::GET, "/api/v1/moderation/log", None, Some(token), "198.51.100.9", None).await;
    assert!(log.as_array().unwrap().iter().any(|e| e["action"] == "owner-edit" && e["user"] == "(adder's key)"), "{log}");
}

#[tokio::test]
async fn an_existing_game_is_named_and_notes_come_with_the_settings() {
    let (c, _) = Client::new().await;
    c.post("/api/v1/games", json!({"name": "Backyard Baseball"}), "203.0.113.1").await;
    let (s, e) = c.post("/api/v1/games", json!({"name": "Backyard  Baseball"}), "203.0.113.1").await;
    assert_eq!((s, e["game"].clone()), (StatusCode::CONFLICT, json!("backyard-baseball")), "{e}");

    let report = |rating: &str, notes: &str| {
        json!({"game": "backyard-baseball", "rating": rating, "notes": notes, "settings": {"emulator": {"cpu": "486"}}})
    };
    c.post("/api/v1/reports", report("green", "Voodoo 2: fine"), "203.0.113.2").await;
    c.post("/api/v1/reports", report("red", "Voodoo 3: crashes in the menu"), "203.0.113.3").await;
    c.post("/api/v1/reports", json!({"game": "backyard-baseball", "rating": "green"}), "203.0.113.4").await;
    let (_, config) = c.get("/api/v1/games/backyard-baseball/config").await;
    let notes: Vec<&str> = config["notes"].as_array().unwrap().iter().map(|n| n["notes"].as_str().unwrap()).collect();
    assert_eq!(notes.len(), 2, "{config}");
    assert!(notes.contains(&"Voodoo 3: crashes in the menu"), "a red report's notes count too");
}

#[tokio::test]
async fn a_version_keeps_how_rust_dos_starts_it() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c
        .post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9")
        .await;
    let token = login["token"].as_str().unwrap().to_string();
    let key = "0f8fad5b-d9cb-469f-a165-70867728950e";
    let patch = |id: i64, body: Value, token: Option<String>| {
        let c = &c;
        async move {
            c.call(Method::PATCH, &format!("/api/v1/versions/{id}"), Some(body), token.as_deref(), "203.0.113.20", None)
                .await
        }
    };

    // A version added with its launch: paths read as Rust-DOS reads them.
    let (s, game) = c
        .post(
            "/api/v1/games",
            json!({
                "name": "Monster Truck Madness", "key": key,
                "version": {
                    "label": "CD", "platform": "win32",
                    "files": [{"name": "MONSTER.EXE", "crc32": "11223344"}],
                    "launch": {
                        "game": "c:/progra~1/micros~1/monste~1/monster.exe",
                        "installer": "D:\\SETUP.EXE",
                        "kind": "structured"
                    }
                }
            }),
            "203.0.113.1",
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let slug = game["slug"].as_str().unwrap().to_string();
    let v1 = game["versions"][0]["id"].as_i64().unwrap();
    assert_eq!(
        game["versions"][0]["launch"],
        json!({
            "game": "C:\\PROGRA~1\\MICROS~1\\MONSTE~1\\MONSTER.EXE",
            "installer": "D:\\SETUP.EXE",
            "kind": "structured",
            "notes": null
        })
    );

    // Bad launches are refused, with the reason.
    for (launch, part) in [
        (json!({"game": "MONSTER.EXE", "kind": "structured"}), "full DOS path"),
        (json!({"game": "C:\\Program Files\\Monster\\MONSTER.EXE"}), "space"),
        (json!({"game": "C:\\GAMES\\"}), "folder"),
        (json!({"game": "C:\\GAME>NUL.EXE"}), "can't hold"),
        (json!({"game": "C:\\GAME\\GAME", "installer": "D:\\SETUP.EXE"}), "extension"),
        (json!({"installer": "D:\\SETUP.EXE", "kind": "structured"}), "program"),
        (json!({"kind": "custom"}), "notes"),
    ] {
        let (s, e) = c
            .post(&format!("/api/v1/games/{slug}/versions"), json!({"label": "Bad", "launch": launch.clone()}), "203.0.113.2")
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{launch}: {e}");
        assert!(e.to_string().contains(part), "{launch}: {e}");
    }
    let (s, e) = patch(v1, json!({"key": key, "launch": {"game": "MONSTER.EXE"}}), None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");

    // The adder's key changes it; a patch without launch leaves it; null clears it.
    let (s, v) = patch(v1, json!({"key": key, "launch": {"game": "C:\\MTM\\MONSTER.EXE", "kind": "structured"}}), None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["launch"]["game"], "C:\\MTM\\MONSTER.EXE");
    assert_eq!(v["launch"]["installer"], Value::Null, "a patch replaces the whole launch");
    let (_, v) = patch(v1, json!({"key": key, "label": "CD-ROM"}), None).await;
    assert_eq!(v["launch"]["game"], "C:\\MTM\\MONSTER.EXE");
    let (_, v) = patch(v1, json!({"key": key, "launch": null}), None).await;
    assert_eq!(v["launch"], Value::Null);
    let (_, v) = patch(v1, json!({"key": key, "launch": {"game": " ", "notes": ""}}), None).await;
    assert_eq!(v["launch"], Value::Null, "a launch with no field set is none");

    // A report fills in an empty version's launch...
    let report = |version: i64, game: &str, installer: &str, from: &str| {
        let body = json!({
            "game": slug, "version_id": version, "rating": "green",
            "launch": {"game": game, "installer": installer, "kind": "structured"}
        });
        let c = &c;
        let from = from.to_string();
        async move { c.post("/api/v1/reports", body, &from).await }
    };
    let (s, r) = report(v1, "C:\\PROGRA~1\\MTM\\MONSTER.EXE", "D:\\SETUP.EXE", "203.0.113.30").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert!(r.get("launch").is_none(), "a report's launch is for staff: {r}");
    let (_, g) = c.get(&format!("/api/v1/games/{slug}")).await;
    assert_eq!(g["versions"][0]["launch"]["game"], "C:\\PROGRA~1\\MTM\\MONSTER.EXE");
    assert_eq!(g["versions"][0]["launch"]["kind"], "structured");

    // ...and leaves a version's launch alone once it has one.
    let (s, r2) = report(v1, "C:\\OTHER\\MONSTER.EXE", "", "203.0.113.31").await;
    assert_eq!(s, StatusCode::OK, "{r2}");
    let (_, g) = c.get(&format!("/api/v1/games/{slug}")).await;
    assert_eq!(g["versions"][0]["launch"]["game"], "C:\\PROGRA~1\\MTM\\MONSTER.EXE");
    let (s, e) = report(v1, "MONSTER.EXE", "", "203.0.113.32").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "a report's launch is checked too: {e}");
    // A report's launch is its profile's [launch]: no custom kind, no notes.
    for (launch, from) in [
        (json!({"kind": "custom", "notes": "Run D:\\MENU.EXE"}), "203.0.113.33"),
        (json!({"game": "C:\\A\\A.EXE", "notes": "x"}), "203.0.113.34"),
    ] {
        let body = json!({"game": slug, "version_id": v1, "rating": "green", "launch": launch.clone()});
        let (s, e) = c.post("/api/v1/reports", body, from).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{launch}: {e}");
    }

    // Staff see each report's launch, and in the queue, its version's beside it.
    let (_, staff_view) = c
        .call(Method::GET, &format!("/api/v1/reports/{}", r2["id"]), None, Some(&token), "198.51.100.9", None)
        .await;
    assert_eq!(staff_view["launch"]["game"], "C:\\OTHER\\MONSTER.EXE");
    let (_, queue) = c.call(Method::GET, "/api/v1/moderation/reports", None, Some(&token), "198.51.100.9", None).await;
    let row = queue.as_array().unwrap().iter().find(|m| m["report"]["id"] == r2["id"]).unwrap();
    assert_eq!(row["version_launch"]["game"], "C:\\PROGRA~1\\MTM\\MONSTER.EXE");

    // The recommendation carries the version's launch, and the ini its [launch].
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config?version={v1}")).await;
    assert_eq!(config["launch"]["game"], "C:\\PROGRA~1\\MTM\\MONSTER.EXE");
    assert_eq!(config["launch_version_id"], v1);
    let (_, ini) = c.get(&format!("/api/v1/games/{slug}/config?version={v1}&format=ini")).await;
    assert_eq!(
        ini,
        Value::String(
            "[emulator]\nbuiltin_windows=true\n\n[launch]\ngame=C:\\PROGRA~1\\MTM\\MONSTER.EXE\ninstaller=D:\\SETUP.EXE\n".into()
        )
    );
    assert_eq!(config["ini"], ini, "the JSON's ini is the same fragment");

    // Without ?version=: the launch the versions agree on, from no version.
    let (_, v2) = c
        .post(
            &format!("/api/v1/games/{slug}/versions"),
            json!({"label": "Demo", "files": [{"name": "MTMDEMO.EXE", "crc32": "55667788"}]}),
            "203.0.113.3",
        )
        .await;
    let v2 = v2["id"].as_i64().unwrap();
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config")).await;
    assert_eq!(config["launch"]["game"], "C:\\PROGRA~1\\MTM\\MONSTER.EXE", "a version without a launch doesn't disagree");
    assert_eq!(config["launch_version_id"], Value::Null);
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config?version={v2}")).await;
    assert_eq!((config["launch"].clone(), config["launch_version_id"].clone()), (Value::Null, Value::Null));

    // Versions that disagree give none; Rust-DOS then asks which version it is.
    let (s, v) = patch(
        v2,
        json!({"launch": {"kind": "custom", "notes": "Start it from the CD's menu:\nD:\\AUTOPLAY.EXE"}}),
        Some(token.clone()),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, config) = c.get(&format!("/api/v1/games/{slug}/config")).await;
    assert_eq!((config["launch"].clone(), config["launch_version_id"].clone()), (Value::Null, Value::Null));
    assert!(!config["ini"].as_str().unwrap().contains("launch"), "{config}");

    // A custom launch gives its notes as comments, and no [launch].
    let (_, ini) = c.get(&format!("/api/v1/games/{slug}/config?version={v2}&format=ini")).await;
    assert_eq!(
        ini,
        Value::String(
            "[emulator]\nbuiltin_windows=true\n\n# [launch]: this game needs its own [autoexec]:\n# Start it from the CD's menu:\n# D:\\AUTOPLAY.EXE\n"
                .into()
        )
    );
}

#[tokio::test]
async fn windows_settings_go_by_their_new_names_and_older_rust_dos_gets_the_old_ones() {
    let (c, _) = Client::new().await;
    let (s, game) = c.post("/api/v1/games", json!({"name": "Rename Test", "version": {"label": "1.0", "platform": "win32", "files": [{"name": "RENAME.EXE", "crc32": "7e7e7e7e"}]}}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let slug = game["slug"].as_str().unwrap().to_string();
    let version = game["versions"][0]["id"].as_i64().unwrap();
    let report = |emulator: Value| json!({"game": slug, "version_id": version, "rating": "green", "settings": {"emulator": emulator}});
    let old = "rust-dos/1.10.2";

    // A Rust-DOS before 1.11.0 reports the old names, and one from 1.11.0
    // the new ones, windows_shims included; both are stored under the new.
    let sent_old = report(json!({"win32": "true", "win32_version": "98se", "win32_desktop": "800x600", "win32_shims": "win31"}));
    let (s, r) = c.call_as(Some(old), Method::POST, "/api/v1/reports", Some(sent_old), None, "203.0.113.11", None).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert!(r["settings"].as_array().unwrap().iter().any(|s| s["key"] == "win32_desktop"), "answered in its names: {r}");
    let id = r["id"].as_i64().unwrap();
    let sent_new = report(json!({"builtin_windows": "true", "windows_version": "98se", "windows_resolution": "800x600", "windows_shims": "WIN31"}));
    let (s, r) = c.call_as(Some("rust-dos/1.11.0"), Method::POST, "/api/v1/reports", Some(sent_new), None, "203.0.113.12", None).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert!(r["settings"].as_array().unwrap().iter().any(|s| s["key"] == "windows_resolution"), "{r}");
    let (s, r) = c.post("/api/v1/reports", report(json!({"windows_shims": "win95"})), "203.0.113.13").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");

    let (_, stored) = c.get(&format!("/api/v1/reports/{id}")).await;
    let keys: Vec<&str> = stored["settings"].as_array().unwrap().iter().map(|s| s["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["builtin_windows", "windows_version", "windows_resolution", "windows_shims"], "{stored}");

    // The recommendation: new names for a browser and Rust-DOS 1.11.0, the
    // old ones, in the same order, for Rust-DOS 1.10.
    let uri = format!("/api/v1/games/{slug}/config?version={version}");
    let new_ini = "[emulator]\nbuiltin_windows=true\nwindows_version=98se\nwindows_resolution=800x600\nwindows_shims=win31\n";
    let old_ini = "[emulator]\nwin32=true\nwin32_version=98se\nwin32_desktop=800x600\nwin32_shims=win31\n";
    for agent in [None, Some("rust-dos/1.11.0"), Some("Mozilla/5.0")] {
        let (_, config) = c.call_as(agent, Method::GET, &uri, None, None, "198.51.100.1", None).await;
        assert_eq!(config["ini"], new_ini, "{agent:?}");
        assert_eq!(setting(&config, "windows_resolution")["agree"], 2, "{agent:?}");
    }
    let (_, config) = c.call_as(Some(old), Method::GET, &uri, None, None, "198.51.100.1", None).await;
    assert_eq!(config["ini"], old_ini);
    assert_eq!(setting(&config, "win32_desktop")["value"], "800x600");
    assert!(config["settings"].as_array().unwrap().iter().all(|s| !s["key"].as_str().unwrap().starts_with("windows")), "{config}");
    let (_, ini) = c.call_as(Some(old), Method::GET, &format!("{uri}&format=ini"), None, None, "198.51.100.1", None).await;
    assert_eq!(ini, Value::String(old_ini.into()));
    let (_, reports) = c.call_as(Some(old), Method::GET, &format!("/api/v1/games/{slug}/reports"), None, None, "198.51.100.1", None).await;
    assert!(!reports.to_string().contains("windows_"), "{reports}");

    // With no Windows setting reported, the implied one takes the client's name too.
    let (_, keen) = c.post("/api/v1/games", json!({"name": "Implied Test", "version": {"label": "1.0", "platform": "win32", "files": [{"name": "IMPLIED.EXE", "crc32": "7f7f7f7f"}]}}), "203.0.113.2").await;
    let uri = format!("/api/v1/games/{}/config", keen["slug"].as_str().unwrap());
    let (_, config) = c.call_as(Some(old), Method::GET, &uri, None, None, "198.51.100.1", None).await;
    assert_eq!(config["ini"], "[emulator]\nwin32=true\n");
    let (_, config) = c.get(&uri).await;
    assert_eq!(config["ini"], "[emulator]\nbuiltin_windows=true\n");
}

#[tokio::test]
async fn reports_name_their_game_fixes() {
    let (c, state) = Client::new().await;
    let (s, game) = c.post("/api/v1/games", json!({"name": "NFL Football"}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let report = |fixes: Value| {
        json!({
            "game": "nfl-football", "rating": "green", "game_fixes": fixes,
            "settings": {"emulator": {"memsize": "16"}},
        })
    };
    let fixes = json!(["nfl-football-win31-ticks", "nfl-football-coin-toss-flag", "nfl-football-win31-ticks"]);
    let (s, r) = c.post("/api/v1/reports", report(fixes), "203.0.113.2").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["game_fixes"], json!(["nfl-football-coin-toss-flag", "nfl-football-win31-ticks"]), "sorted, once each");
    let (_, reports) = c.get("/api/v1/games/nfl-football/reports").await;
    assert_eq!(reports[0]["game_fixes"], r["game_fixes"]);

    let (s, r) = c.post("/api/v1/reports", report(json!([])), "203.0.113.3").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["game_fixes"], json!([]), "a report without fixes names none");
    for bad in [json!(["NFL"]), json!([""]), json!(["a b"]), json!(["x".repeat(65)])] {
        let (s, r) = c.post("/api/v1/reports", report(bad.clone()), "203.0.113.4").await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad} -> {r}");
    }
    let many: Vec<String> = (0..33).map(|n| format!("fix-{n}")).collect();
    let (s, _) = c.post("/api/v1/reports", report(json!(many)), "203.0.113.5").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "at most 32 fixes");

    // A report its key replaces takes the new list, an empty one too.
    let key = "0f3e5a1c-7b2d-4e8f-9a6b-1c2d3e4f5a6b";
    let keyed = |fixes: Value| {
        json!({"game": "nfl-football", "rating": "green", "key": key, "game_fixes": fixes})
    };
    let (_, first) = c.post("/api/v1/reports", keyed(json!(["nfl-football-win31-ticks"])), "203.0.113.6").await;
    assert_eq!(first["replaced"], false, "{first}");
    let (_, second) = c.post("/api/v1/reports", keyed(json!(["nfl-football-coin-toss-flag"])), "203.0.113.7").await;
    assert_eq!((second["replaced"].clone(), second["id"].clone()), (json!(true), first["id"].clone()));
    assert_eq!(second["game_fixes"], json!(["nfl-football-coin-toss-flag"]));
    let (_, third) = c.post("/api/v1/reports", keyed(json!([])), "203.0.113.8").await;
    assert_eq!((third["replaced"].clone(), third["game_fixes"].clone()), (json!(true), json!([])));

    // Staff replace a report's list, or clear it; an edit without it keeps it.
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let uri = format!("/api/v1/reports/{}", first["id"]);
    let patch = |body: Value| c.call(Method::PATCH, &uri, Some(body), Some(&token), "198.51.100.9", None);
    let (s, r) = patch(json!({"game_fixes": ["b-fix", "a-fix"]})).await;
    assert_eq!((s, r["game_fixes"].clone()), (StatusCode::OK, json!(["a-fix", "b-fix"])), "{r}");
    let (_, r) = patch(json!({"notes": "Runs well."})).await;
    assert_eq!(r["game_fixes"], json!(["a-fix", "b-fix"]), "kept");
    let (s, _) = patch(json!({"game_fixes": ["Not A Fix"]})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, r) = patch(json!({"game_fixes": []})).await;
    assert_eq!(r["game_fixes"], json!([]), "cleared");
}

/// The speeds players tried go from their reports to the game's answer.
#[tokio::test]
async fn reports_hold_the_speeds_a_game_was_played_at() {
    let (c, state) = Client::new().await;
    let (s, game) = c.post("/api/v1/games", json!({"name": "Doom"}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let config = async || c.get("/api/v1/games/doom/config").await.1;
    let range = |minimum: i64, ideal: i64| json!({"minimum": minimum, "ideal": ideal});
    let report = |rating: &str, range: &Value| {
        json!({"game": "doom", "rating": rating, "chosen_only": true, "settings": {"emulator": {"cycles": "auto"}}, "speed_range": range})
    };
    assert_eq!(config().await["speed_range"], Value::Null);

    for bad in [range(60_000, 10_000), range(99, 10_000), range(100, 2_000_001), range(-1, 10_000), json!("10000-60000"), json!({"ideal": 10_000})] {
        let (s, r) = c.post("/api/v1/reports", report("green", &bad), "203.0.113.4").await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad} -> {r}");
    }
    let mut fixed = report("green", &range(10_000, 60_000));
    fixed["settings"]["emulator"]["cycles"] = json!("20000");
    let (s, r) = c.post("/api/v1/reports", fixed.clone(), "203.0.113.4").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");

    // Yellow reports' ranges count until a green one has a range. A red
    // one's never does.
    for (ip, rating, r, answer) in [
        (40, "red", range(700, 800), Value::Null),
        (41, "yellow", range(30_000, 30_000), range(30_000, 30_000)),
        (42, "green", Value::Null, range(30_000, 30_000)),
    ] {
        let (s, saved) = c.post("/api/v1/reports", report(rating, &r), &format!("203.0.113.{ip}")).await;
        assert_eq!(s, StatusCode::OK, "{saved}");
        assert_eq!(config().await["speed_range"], answer, "after a {rating} report");
    }

    let mut last = Value::Null;
    for (n, (rating, r)) in [
        ("green", range(10_000, 60_000)),
        ("green", range(20_000, 40_000)),
        ("green", range(100, 2_000_000)),
        ("yellow", range(30_000, 30_000)),
        ("red", range(30_000, 30_000)),
    ]
    .iter()
    .enumerate()
    {
        let (s, saved) = c.post("/api/v1/reports", report(rating, r), &format!("203.0.113.{}", 10 + n)).await;
        assert_eq!((s, &saved["speed_range"]), (StatusCode::OK, r), "{saved}");
        last = saved;
    }
    let answer = config().await;
    assert_eq!(answer["speed_range"], range(10_000, 60_000));
    // An older Rust-DOS reads the settings, which have nothing new.
    assert!(!answer["ini"].as_str().unwrap().contains("60000"), "{answer}");

    // The blessed report's own first; staff change and clear it, and an
    // edit without the field keeps it.
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let uri = format!("/api/v1/reports/{}", last["id"]);
    let (s, _) = c.call(Method::POST, &format!("{uri}/bless"), None, Some(token.as_str()), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(config().await["speed_range"], range(30_000, 30_000));
    let patch = async |body: Value| c.call(Method::PATCH, &uri, Some(body), Some(token.as_str()), "198.51.100.9", None).await;
    let (_, r) = patch(json!({"rating": "green"})).await;
    assert_eq!(r["speed_range"], range(30_000, 30_000));
    let (_, r) = patch(json!({"speed_range": range(5000, 6000)})).await;
    assert_eq!(r["speed_range"], range(5000, 6000));
    // The range and the report's cycles go together after an edit too.
    let fixed = json!({"emulator": {"cycles": "20000"}});
    let (s, r) = patch(json!({"settings": fixed})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    let (s, r) = patch(json!({"settings": fixed, "speed_range": range(5000, 6000)})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    let (s, r) = patch(json!({"speed_range": null})).await;
    assert_eq!((s, &r["speed_range"]), (StatusCode::OK, &Value::Null), "{r}");
    assert_eq!(config().await["speed_range"], range(10_000, 60_000));

    // A fixed speed that is recommended leaves no range.
    let (s, r) = patch(json!({"settings": {"emulator": {"cycles": "20000"}}})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(config().await["speed_range"], Value::Null);
}

/// How players use a touchscreen goes from their reports to the game's
/// answer, and what a newer Rust-DOS adds costs a report nothing.
#[tokio::test]
async fn reports_say_how_a_game_is_played_with_a_finger() {
    let (c, state) = Client::new().await;
    let (s, game) = c.post("/api/v1/games", json!({"name": "Age"}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let config = async || c.get("/api/v1/games/age/config").await.1;
    assert_eq!(config().await["touch"], Value::Null);
    let report = |rating: &str, touch: Value| json!({"game": "age", "rating": rating, "touch": touch});
    let both = json!({"direct_touch": "on", "touch_hold": "right"});
    // Yellow reports count until a green one says something, even where
    // more of them say something else. A red one never does.
    let hidden = json!({"direct_touch": "hidden"});
    for (ip, rating, touch, answer) in [
        (40, "red", json!({"direct_touch": "off"}), Value::Null),
        (41, "yellow", hidden.clone(), hidden.clone()),
        (42, "yellow", hidden.clone(), hidden.clone()),
        (43, "yellow", hidden.clone(), hidden.clone()),
        (44, "green", Value::Null, hidden.clone()),
    ] {
        let (s, saved) = c.post("/api/v1/reports", report(rating, touch), &format!("203.0.113.{ip}")).await;
        assert_eq!(s, StatusCode::OK, "{saved}");
        assert_eq!(config().await["touch"], answer, "after a {rating} report");
    }
    let mut last = Value::Null;
    for (n, (rating, touch, kept)) in [
        ("green", json!({"direct_touch": "off", "touch_hold": "right"}), json!({"direct_touch": "off"})),
        ("green", both.clone(), both.clone()),
        ("green", json!({"direct_touch": "on", "touch_hold": "right", "touch_scroll": "keys"}), both.clone()),
        ("green", json!({"direct_touch": "later"}), Value::Null),
        ("green", Value::Null, Value::Null),
        ("red", json!({"direct_touch": "hidden"}), json!({"direct_touch": "hidden"})),
    ]
    .into_iter()
    .enumerate()
    {
        let (s, saved) = c.post("/api/v1/reports", report(rating, touch), &format!("203.0.113.{}", 10 + n)).await;
        assert_eq!((s, &saved["touch"]), (StatusCode::OK, &kept), "{saved}");
        last = saved;
    }
    // A report without the field, as older versions send it.
    let (s, r) = c.post("/api/v1/reports", json!({"game": "age", "rating": "green"}), "203.0.113.30").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let answer = config().await;
    assert_eq!(answer["touch"], both);
    assert!(!answer["ini"].as_str().unwrap().contains("touch"), "{answer}");

    // The blessed report's own first; staff change and clear it, and an
    // edit without the field keeps it.
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let uri = format!("/api/v1/reports/{}", last["id"]);
    let (s, _) = c.call(Method::POST, &format!("{uri}/bless"), None, Some(token.as_str()), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(config().await["touch"], json!({"direct_touch": "hidden"}));
    let patch = async |body: Value| c.call(Method::PATCH, &uri, Some(body), Some(token.as_str()), "198.51.100.9", None).await;
    let (_, r) = patch(json!({"notes": "with a finger"})).await;
    assert_eq!(r["touch"], json!({"direct_touch": "hidden"}));
    // An edit that says nothing the almanac knows is a mistake.
    for touch in [json!({"touch_hold": "left"}), json!({"direct_touch": "onn"}), json!("on")] {
        let (s, r) = patch(json!({"touch": touch})).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    }
    assert_eq!(config().await["touch"], json!({"direct_touch": "hidden"}));
    let (s, r) = patch(json!({"touch": null})).await;
    assert_eq!((s, &r["touch"]), (StatusCode::OK, &Value::Null), "{r}");
    assert_eq!(config().await["touch"], both, "the blessed report says nothing");
}

/// A gamepad mapping goes from a report to the game's answer, in one form.
#[tokio::test]
async fn reports_hold_the_player_s_gamepad_mapping() {
    let (c, state) = Client::new().await;
    let (s, game) = c.post("/api/v1/games", json!({"name": "Doom"}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let config = async || c.get("/api/v1/games/doom/config").await.1;
    let report = |rating: &str, gamepad: Value| json!({"game": "doom", "rating": rating, "gamepad": gamepad});
    assert_eq!(config().await["gamepad"], Value::Null);

    // What a report of an older Rust-DOS looks like.
    let (s, r) = c.post("/api/v1/reports", json!({"game": "doom", "rating": "green"}), "203.0.113.2").await;
    assert_eq!((s, &r["gamepad"]), (StatusCode::OK, &Value::Null), "{r}");
    assert_eq!(config().await["gamepad"], Value::Null);

    let (s, r) = c.post("/api/v1/reports", report("green", json!(["start = Esc Menu", "b=ctrl  Fire"])), "203.0.113.3").await;
    let kept = json!(["b=leftctrl Fire", "start=escape Menu"]);
    assert_eq!((s, &r["gamepad"]), (StatusCode::OK, &kept), "{r}");
    let answer = config().await;
    assert_eq!(answer["gamepad"], kept);
    assert!(!answer["ini"].as_str().unwrap().contains("Fire"), "{answer}");

    // One wrong line refuses the report: a path, a host's hotkey, too much.
    let long = "b=space ".to_string() + &"w".repeat(5000);
    for bad in [json!(["b=space", "x=C:\\GAME.EXE"]), json!(["b=screenshot"]), json!(["b=space Fi\nre"]), json!([long])] {
        let (s, r) = c.post("/api/v1/reports", report("green", bad.clone()), "203.0.113.4").await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{bad} -> {r}");
    }

    // The mapping most green reports press the same with wins, whole and
    // with its newest words; yellow and red ones don't count.
    for (n, (rating, gamepad)) in [
        ("green", json!(["b=space Shoot"])),
        ("green", json!(["b=enter Shoot"])),
        ("yellow", json!(["b=enter Shoot"])),
        ("red", json!(["b=enter Shoot"])),
        ("green", json!(["b=space Shoot the gun"])),
        ("green", json!(["b=enter+space Shoot"])),
    ]
    .into_iter()
    .enumerate()
    {
        let (s, r) = c.post("/api/v1/reports", report(rating, gamepad), &format!("203.0.113.{}", 10 + n)).await;
        assert_eq!(s, StatusCode::OK, "{r}");
    }
    assert_eq!(config().await["gamepad"], json!(["b=space Shoot the gun"]));

    // A blessed one goes first; staff clear one, and an edit without the
    // field keeps it.
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let uri = format!("/api/v1/reports/{}", r["id"]);
    let (s, _) = c.call(Method::POST, &format!("{uri}/bless"), None, Some(&token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(config().await["gamepad"], kept);
    let patch = |body: Value| c.call(Method::PATCH, &uri, Some(body), Some(&token), "198.51.100.9", None);
    let (_, r) = patch(json!({"notes": "Runs well."})).await;
    assert_eq!(r["gamepad"], kept);
    let (s, r) = patch(json!({"gamepad": []})).await;
    assert_eq!((s, &r["gamepad"]), (StatusCode::OK, &Value::Null), "{r}");
    assert_eq!(config().await["gamepad"], json!(["b=space Shoot the gun"]), "the blessed report has none");
}

/// Staff edit a blessed report in a form that names its version too: it stays
/// blessed, and its new mapping is the game's, unless the version changes.
#[tokio::test]
async fn a_blessed_report_s_mapping_can_be_edited() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let staff = |method: Method, uri: String, body: Option<Value>| {
        let (c, token) = (&c, &token);
        async move { c.call(method, &uri, body, Some(token), "198.51.100.9", None).await }
    };
    let (_, game) = c.post("/api/v1/games", json!({"name": "Doom", "version": {"label": "1.0"}}), "203.0.113.1").await;
    let version = &game["versions"][0]["id"];
    let report = json!({"game": "doom", "version_id": version, "rating": "green", "gamepad": ["b=space"]});
    let (s, r) = c.post("/api/v1/reports", report, "203.0.113.2").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let uri = format!("/api/v1/reports/{}", r["id"]);
    let (s, _) = staff(Method::POST, format!("{uri}/bless"), None).await;
    assert_eq!(s, StatusCode::OK);

    let edit = json!({"version_id": version, "gamepad": ["b=ctrl Fire"]});
    let (s, r) = staff(Method::PATCH, uri.clone(), Some(edit)).await;
    assert_eq!((s, &r["blessed"]), (StatusCode::OK, &json!(true)), "{r}");
    let (_, config) = c.get("/api/v1/games/doom/config").await;
    assert_eq!(config["gamepad"], json!(["b=leftctrl Fire"]));

    let (_, other) = c.post("/api/v1/games/doom/versions", json!({"label": "1.9"}), "203.0.113.1").await;
    let (s, r) = staff(Method::PATCH, uri, Some(json!({"version_id": other["id"]}))).await;
    assert_eq!((s, &r["blessed"]), (StatusCode::OK, &json!(false)), "{r}");
}

/// Staff's edits of an old report don't make its mapping the newest one.
#[tokio::test]
async fn an_edit_doesn_t_change_which_mapping_wins_a_tie() {
    use sea_orm::ConnectionTrait;
    let (c, state) = Client::new().await;
    c.post("/api/v1/games", json!({"name": "Doom"}), "203.0.113.1").await;
    let mut ids = Vec::new();
    for key in ["space", "enter"] {
        let report = json!({"game": "doom", "rating": "green", "gamepad": [format!("b={key}")]});
        let (s, r) = c.post("/api/v1/reports", report, "203.0.113.2").await;
        assert_eq!(s, StatusCode::OK, "{r}");
        ids.push(r["id"].clone());
    }
    // As an edit an hour later leaves it.
    let edited = format!("UPDATE reports SET updated_at = updated_at + 3600 WHERE id = {}", ids[0]);
    state.db.execute_unprepared(&edited).await.unwrap();
    assert_eq!(c.get("/api/v1/games/doom/config").await.1["gamepad"], json!(["b=enter"]));
}

/// A report that replaces the one its key sent takes its mapping, or none.
#[tokio::test]
async fn a_replaced_report_s_mapping_goes_with_it() {
    let (c, _) = Client::new().await;
    c.post("/api/v1/games", json!({"name": "Doom"}), "203.0.113.1").await;
    let key = "0f3e5a1c-7b2d-4e8f-9a6b-1c2d3e4f5a6b";
    for (gamepad, kept) in [(json!(["b=space"]), json!(["b=space"])), (json!([]), Value::Null)] {
        let body = json!({"game": "doom", "rating": "green", "key": key, "gamepad": gamepad});
        let (s, r) = c.post("/api/v1/reports", body, "203.0.113.2").await;
        assert_eq!(s, StatusCode::OK, "{r}");
        assert_eq!(c.get("/api/v1/games/doom/config").await.1["gamepad"], kept);
    }
}

/// The words of a mapping are a player's, and stay words on the page.
#[tokio::test]
async fn markup_in_a_mapping_s_words_is_shown_as_text() {
    let (c, _) = Client::new().await;
    c.post("/api/v1/games", json!({"name": "Doom"}), "203.0.113.1").await;
    let words = "b=space </pre><script>alert(1)</script>";
    let (s, r) = c.post("/api/v1/reports", json!({"game": "doom", "rating": "green", "gamepad": [words]}), "203.0.113.2").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let (s, page) = c.get("/games/doom").await;
    let page = page.as_str().unwrap();
    assert_eq!(s, StatusCode::OK);
    assert!(page.contains("&lt;script&gt;alert(1)"), "the mapping is on the page");
    assert!(!page.contains("<script>alert(1)"), "as text only");
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(width, height, |x, y| image::Rgb([x as u8, y as u8, 0]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Send `body` as it is, for uploads; the answer with its headers.
async fn raw(c: &Client, method: Method, uri: &str, kind: &str, body: Vec<u8>, token: Option<&str>, peer: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::builder().method(method).uri(uri).header("content-type", kind);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let mut req = req.body(Body::from(body)).unwrap();
    let addr: SocketAddr = format!("{peer}:443").parse().unwrap();
    req.extensions_mut().insert(ConnectInfo(addr));
    let _no_route_list = ROUTE_LIST.read().await;
    let res = c.app.clone().oneshot(req).await.unwrap();
    let (parts, body) = res.into_parts();
    (parts.status, parts.headers, body.collect().await.unwrap().to_bytes().to_vec())
}

/// Anybody's picture shows once staff approved it, staff's at once.
#[tokio::test]
async fn pictures_wait_for_staff_and_then_show() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap();
    c.post("/api/v1/games", json!({"name": "Doom"}), "203.0.113.1").await;
    let game = async || c.get("/api/v1/games/doom").await.1;
    let send = async |kind: &str, file: Vec<u8>, token: Option<&str>, peer: &str| {
        let uri = format!("/api/v1/games/doom/images?kind={kind}");
        let (s, _, body) = raw(&c, Method::POST, &uri, "application/octet-stream", file, token, peer).await;
        (s, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let staff = async |method: Method, uri: &str, body: Option<Value>| c.call(method, uri, body, Some(token), "198.51.100.9", None).await;
    let status = async |uri: &str, token: Option<&str>| raw(&c, Method::GET, uri, "text/plain", Vec::new(), token, "203.0.113.9").await.0;

    let dir = state.shared.images.dir().to_path_buf();
    let files = || {
        let mut names: Vec<String> = std::fs::read_dir(dir.join("0")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };

    // An anonymous one waits, and only staff can fetch it.
    let (s, shot) = send("screenshot", png(640, 400), None, "203.0.113.2").await;
    assert_eq!((s, &shot["approved"], &shot["source"]), (StatusCode::OK, &json!(false), &Value::Null), "{shot}");
    let (url, thumb) = (shot["url"].as_str().unwrap(), shot["thumb_url"].as_str().unwrap());
    assert_eq!(game().await["screenshots"], json!([]));
    assert_eq!((status(url, None).await, status(thumb, None).await), (StatusCode::NOT_FOUND, StatusCode::NOT_FOUND));
    assert_eq!(status(url, Some(token)).await, StatusCode::OK);
    let (_, waiting) = staff(Method::GET, "/api/v1/moderation/images", None).await;
    assert_eq!((&waiting[0]["game_slug"], &waiting[0]["image"]["id"]), (&json!("doom"), &shot["id"]));

    // Nobody else decides on it.
    let one = format!("/api/v1/images/{}", shot["id"]);
    let show = json!({"approved": true});
    for (method, body) in [(Method::PATCH, Some(show.clone())), (Method::DELETE, None)] {
        assert_eq!(c.call(method, &one, body, None, "203.0.113.2", None).await.0, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(c.get("/api/v1/moderation/images").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(staff(Method::PATCH, &one, Some(show.clone())).await.0, StatusCode::OK);
    assert_eq!(game().await["screenshots"][0]["id"], shot["id"]);
    let (s, headers, file) = raw(&c, Method::GET, thumb, "text/plain", Vec::new(), None, "203.0.113.9").await;
    assert_eq!((s, &headers["content-type"], &headers["x-content-type-options"]), (StatusCode::OK, &"image/png".parse().unwrap(), &"nosniff".parse().unwrap()));
    assert_eq!(image::load_from_memory(&file).unwrap().width(), 320);
    let (_, page) = c.get("/games/doom").await;
    assert!(page.as_str().unwrap().contains(thumb));

    // A game has one box shot: the next one takes its place, in lists too.
    let (_, first) = send("box", png(300, 400), Some(token), "198.51.100.9").await;
    assert_eq!(first["approved"], true);
    let (_, second) = send("box", png(300, 401), Some(token), "198.51.100.9").await;
    assert_eq!(game().await["box_shot"]["id"], second["id"]);
    assert_eq!(c.get("/api/v1/games").await.1[0]["box_shot"]["id"], second["id"]);
    assert!(c.get("/").await.1.as_str().unwrap().contains(second["thumb_url"].as_str().unwrap()));
    assert_eq!(status(first["url"].as_str().unwrap(), None).await, StatusCode::NOT_FOUND);

    // A hidden game's pictures are hidden with it.
    staff(Method::PATCH, "/api/v1/games/doom", Some(json!({"hidden": true}))).await;
    assert_eq!(status(url, None).await, StatusCode::NOT_FOUND);
    staff(Method::PATCH, "/api/v1/games/doom", Some(json!({"hidden": false}))).await;
    assert_eq!(status(url, None).await, StatusCode::OK);

    // So is everything from a source that staff hide; deleting is for good.
    let source = waiting[0]["image"]["source"].clone();
    let (_, hidden) = staff(Method::POST, "/api/v1/moderation/hide-source", Some(json!({"source": source}))).await;
    assert_eq!(hidden["hidden"], 1);
    assert_eq!(status(url, None).await, StatusCode::NOT_FOUND);
    assert_eq!(files(), ["1-thumb.png", "1.png", "2-thumb.png", "2.png", "3-thumb.png", "3.png"]);
    assert_eq!(staff(Method::DELETE, &one, None).await.0, StatusCode::OK);
    assert_eq!(status(url, Some(token)).await, StatusCode::NOT_FOUND);
    assert_eq!(files(), ["2-thumb.png", "2.png", "3-thumb.png", "3.png"], "from the folder too");
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn uploads_have_limits() {
    let (c, state) = Client::new().await;
    c.post("/api/v1/games", json!({"name": "Doom"}), "203.0.113.1").await;
    let send = async |uri: &str, file: Vec<u8>, peer: &str| raw(&c, Method::POST, uri, "image/png", file, None, peer).await.0;
    let uri = "/api/v1/games/doom/images?kind=screenshot";
    // What is refused costs nothing of the budget.
    for _ in 0..6 {
        assert_eq!(send(uri, b"<svg/>".to_vec(), "203.0.113.2").await, StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert_eq!(send(uri, vec![0; 9 * 1024 * 1024], "203.0.113.2").await, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(send("/api/v1/games/doom/images?kind=manual", png(9, 9), "203.0.113.2").await, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(send("/api/v1/games/quake/images?kind=box", png(9, 9), "203.0.113.2").await, StatusCode::NOT_FOUND);
    for _ in 0..5 {
        assert_eq!(send(uri, png(9, 9), "203.0.113.2").await, StatusCode::OK);
    }
    assert_eq!(send(uri, png(9, 9), "203.0.113.2").await, StatusCode::TOO_MANY_REQUESTS);
    // At most 12 of a game wait, whoever sent them.
    for n in 0..7 {
        assert_eq!(send(uri, png(9, 9), &format!("203.0.113.{}", 10 + n)).await, StatusCode::OK);
    }
    assert_eq!(send(uri, png(9, 9), "203.0.113.30").await, StatusCode::CONFLICT);
    // Nothing of what was refused is in the folder.
    let dir = state.shared.images.dir();
    assert_eq!(std::fs::read_dir(dir.join("0")).unwrap().count(), 24);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The website's form, as a browser posts it.
#[tokio::test]
async fn the_upload_form_takes_a_picture() {
    use leptos::server_fn::ServerFn;
    let (c, state) = Client::new().await;
    c.post("/api/v1/games", json!({"name": "Doom"}), "203.0.113.1").await;
    let form = |file: &[u8]| {
        let mut body = Vec::new();
        for (name, value) in [("slug", "doom"), ("kind", "box")] {
            body.extend_from_slice(format!("--XX\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
        }
        body.extend_from_slice(b"--XX\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.png\"\r\nContent-Type: image/png\r\n\r\n");
        body.extend_from_slice(file);
        body.extend_from_slice(b"\r\n--XX--\r\n");
        body
    };
    let url = rust_dos_almanac::app::fns::UploadImage::url();
    let send = async |file: &[u8]| {
        let (s, _, body) = raw(&c, Method::POST, url, "multipart/form-data; boundary=XX", form(file), None, "203.0.113.2").await;
        (s, String::from_utf8_lossy(&body).into_owned())
    };
    let (s, body) = send(&png(30, 40)).await;
    assert_eq!((s, body.as_str()), (StatusCode::OK, r#"{"slug":"doom","approved":false}"#));
    let (s, body) = send(&vec![0; 9 * 1024 * 1024]).await;
    assert!(s.is_server_error() && body.contains("larger than 8 MB"), "{s} {body}");
    std::fs::remove_dir_all(state.shared.images.dir()).unwrap();
}

/// Saved text is text wherever a page shows it, in the fields of the forms
/// that correct it too: a version's files and launch notes, a report's
/// notes, gamepad mapping and staff's words on it, and the game's name.
#[tokio::test]
async fn saved_text_stays_text_on_every_page() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap();
    let words = |n: u8| format!("</textarea></title><b>saved {n}</b>");
    let shown = |n: u8| format!("&lt;/textarea&gt;&lt;/title&gt;&lt;b&gt;saved {n}");
    let version = json!({"label": "1.0", "files": [{"name": "<b>saved 1", "crc32": "1a2b3c4d"}], "launch": {"kind": "custom", "notes": words(2)}});
    let (s, game) = c.post("/api/v1/games", json!({"name": format!("Doom {}", words(3)), "version": version}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let slug = game["slug"].as_str().unwrap();
    let report = json!({"game": slug, "rating": "green", "notes": words(4), "gamepad": [format!("b=space {}", words(6))]});
    let (s, r) = c.post("/api/v1/reports", report, "203.0.113.2").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let edit = Some(json!({"description": words(5)}));
    let (s, r) = c.call(Method::PATCH, &format!("/api/v1/reports/{}", r["id"]), edit, Some(token), "198.51.100.9", None).await;
    assert_eq!(s, StatusCode::OK, "{r}");

    let game_page = format!("/games/{slug}?v={}", game["versions"][0]["id"]);
    let edit_page = format!("/reports/{}/edit?game={slug}", r["id"]);
    for (uri, written) in [(game_page, vec![1, 2, 3]), (format!("/games/{slug}"), vec![3, 4, 5, 6]), (edit_page, vec![4, 5, 6])] {
        let (s, page) = c.call(Method::GET, &uri, None, Some(token), "198.51.100.9", None).await;
        let page = page.as_str().unwrap();
        assert_eq!(s, StatusCode::OK, "{uri}");
        for n in written {
            let shown = if n == 1 { "&lt;b&gt;saved 1 1a2b3c4d".to_string() } else { shown(n) };
            assert!(page.contains(&shown), "{n} is on {uri}");
        }
        assert!(!page.contains("<b>saved"), "as text only on {uri}");
    }
}

#[tokio::test]
async fn reports_hold_what_was_chosen_and_vote_for_leaving_the_rest_out() {
    let (c, _) = Client::new().await;
    let (s, game) = c.post("/api/v1/games", json!({"name": "Mayday"}), "203.0.113.1").await;
    assert_eq!(s, StatusCode::OK, "{game}");
    let config = async || c.get("/api/v1/games/mayday/config").await.1;
    let post = async |body: Value, peer: &str| {
        let (s, r) = c.post("/api/v1/reports", body, peer).await;
        assert_eq!(s, StatusCode::OK, "{r}");
        r
    };

    // A report of 1.11.0 names every setting, under any spelling.
    let mut all = serde_json::Map::new();
    for (section, key, value) in migration::unchosen::all_defaults("1.11.0").unwrap() {
        let value = if key == "ems" { "on".to_string() } else { value };
        all.entry(section).or_insert_with(|| json!({}))[key] = json!(value);
    }
    let mut old = json!({"game": "mayday", "rating": "green", "rust_dos_version": "1.11.0", "settings": all});
    old["settings"]["emulator"]["cycles"] = json!("20000");
    let key = "0f3e5a1c-7b2d-4e8f-9a6b-1c2d3e4f5a6b";
    old["key"] = json!(key);
    let r = post(old.clone(), "203.0.113.2").await;
    assert_eq!(r["chosen_only"], true);
    assert_eq!(r["settings"], json!([{"section": "emulator", "key": "cycles", "value": "20000"}]));
    assert_eq!(config().await["ini"], "[emulator]\ncycles=20000\n");

    // With one setting missing it doesn't say what was chosen, and its key
    // replaces the one before.
    old["settings"]["emulator"].as_object_mut().unwrap().remove("core");
    let r = post(old, "203.0.113.2").await;
    assert_eq!((r["replaced"].clone(), r["chosen_only"].clone()), (json!(true), Value::Null));
    assert_eq!(r["settings"].as_array().unwrap().len(), 45);
    let settings = json!({"emulator": {"cycles": "20000", "core": "default", "cpu": ""}});
    let r = post(json!({"game": "mayday", "rating": "green", "key": key, "settings": settings}), "203.0.113.2").await;
    assert_eq!(r["settings"].as_array().unwrap().len(), 1, "{r}");

    // Reports from the website have no vote on what they leave out.
    for n in 10..13 {
        let settings = json!({"sound": {"sbtype": "sb16"}});
        post(json!({"game": "mayday", "rating": "green", "settings": settings}), &format!("203.0.113.{n}")).await;
    }
    assert_eq!(config().await["ini"], "[emulator]\ncycles=20000\n\n[sound]\nsbtype=sb16\n");

    // Ten that ran at the default outvote the one with `cycles`, and a value
    // that equals a default is as good as any other.
    for n in 20..30 {
        let settings = json!({"sound": {"sbtype": "sb16"}});
        let body = json!({"game": "mayday", "rating": "green", "rust_dos_version": "1.11.1", "chosen_only": true, "settings": settings});
        let r = post(body, &format!("203.0.113.{n}")).await;
        assert_eq!((r["chosen_only"].clone(), r["settings"].as_array().unwrap().len()), (json!(true), 1));
    }
    let answer = config().await;
    assert_eq!(answer["ini"], "[sound]\nsbtype=sb16\n");
    assert_eq!(setting(&answer, "sbtype")["agree"], 13);

    // A game that needs nothing still has a consensus.
    c.post("/api/v1/games", json!({"name": "Plain"}), "203.0.113.1").await;
    post(json!({"game": "plain", "rating": "green", "chosen_only": true}), "203.0.113.40").await;
    let (_, plain) = c.get("/api/v1/games/plain/config").await;
    assert_eq!((plain["source"]["kind"].clone(), plain["settings"].clone()), (json!("consensus"), json!([])));
}

/// A Rust-DOS up to 1.11.0 is told the card, the processor and the memory
/// that reports had at the default. It would take them from the player's
/// configuration.
#[tokio::test]
async fn released_rust_dos_versions_get_the_default_hardware_named() {
    let (c, state) = Client::new().await;
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let report = async |game: &str, emulator: Value, version: &str| {
        // Each game and its report from an address of its own, for the
        // rate limit.
        let peer = format!("198.51.100.{}", 20 + game.len() + usize::from(game.as_bytes()[0] - b'a') * 4);
        c.post("/api/v1/games", json!({"name": game}), &peer).await;
        let body = json!({"game": game, "rating": "green", "rust_dos_version": version, "chosen_only": true, "settings": {"emulator": emulator}});
        let (s, r) = c.post("/api/v1/reports", body, &peer).await;
        assert_eq!(s, StatusCode::OK, "{r}");
        r["id"].as_i64().unwrap()
    };
    let get = async |agent: Option<&str>, uri: String| {
        let (s, answer) = c.call_as(agent, Method::GET, &uri, None, None, "203.0.113.3", None).await;
        assert_eq!(s, StatusCode::OK, "{answer}");
        answer
    };
    // The `ini` of the JSON answer, which its settings and `format=ini` say
    // too.
    let ini = async |agent: Option<&str>, game: &str| {
        let answer = get(agent, format!("/api/v1/games/{game}/config")).await;
        let ini = answer["ini"].as_str().unwrap().to_string();
        let lines: Vec<String> = answer["settings"].as_array().unwrap().iter()
            .map(|s| format!("{}={}", s["key"].as_str().unwrap(), s["value"].as_str().unwrap())).collect();
        assert_eq!(ini.lines().filter(|l| l.contains('=')).collect::<Vec<_>>(), lines);
        assert_eq!(get(agent, format!("/api/v1/games/{game}/config?format=ini")).await, json!(ini));
        assert!(answer.get("hardware").is_none());
        ini
    };
    let old = Some("rust-dos/1.11.0");

    report("plain", json!({}), "1.11.1").await;
    assert_eq!(ini(old, "plain").await, "[emulator]\nmachine=svga\ncpu=486\nmemsize=16\n");
    for agent in [Some("rust-dos/1.11.1"), Some("Mozilla/5.0"), None] {
        assert_eq!(ini(agent, "plain").await, "", "{agent:?}");
    }

    // The processor and the memory follow the card, the memory the
    // processor: 1.8 always had 16 MB.
    report("toad", json!({"machine": "svga_toadforce"}), "1.11.1").await;
    assert_eq!(ini(old, "toad").await, "[emulator]\nmachine=svga_toadforce\ncpu=pentium_iii\nmemsize=128\n");
    report("fast", json!({"cpu": "pentium_ii"}), "1.11.1").await;
    assert_eq!(ini(Some("rust-dos/1.8.3"), "fast").await, "[emulator]\nmachine=svga\ncpu=pentium_ii\nmemsize=64\n");
    assert_eq!(ini(Some("rust-dos/1.11.1"), "fast").await, "[emulator]\ncpu=pentium_ii\n");

    // The built-in Windows has 64 MB or more, also where only the game's
    // platform calls for it.
    report("win", json!({"cpu": "pentium", "builtin_windows": "true"}), "1.11.1").await;
    assert_eq!(ini(old, "win").await, "[emulator]\nmachine=svga\ncpu=pentium\nmemsize=64\nbuiltin_windows=true\n");
    c.post("/api/v1/games", json!({"name": "implied", "version": {"label": "1.0", "platform": "win32"}}), "203.0.113.51").await;
    report("implied", json!({}), "1.11.1").await;
    assert_eq!(ini(old, "implied").await, "[emulator]\nmachine=svga\ncpu=486\nmemsize=64\nbuiltin_windows=true\n");

    // The website shows what was chosen.
    let agent = Some("rust-dos/1.11.0");
    let (_, page) = c.call_as(agent, Method::GET, "/games/fast", None, None, "203.0.113.3", None).await;
    let page = page.as_str().unwrap();
    assert!(page.contains("pentium_ii") && !page.contains("memsize=64"), "{page}");

    // Nobody says what these ran with.
    c.post("/api/v1/games", json!({"name": "unknown"}), "203.0.113.52").await;
    assert_eq!(ini(old, "unknown").await, "");
    c.post("/api/v1/games", json!({"name": "site"}), "203.0.113.53").await;
    let body = json!({"game": "site", "rating": "green", "settings": {"emulator": {"cycles": "20000"}}});
    assert_eq!(c.post("/api/v1/reports", body, "203.0.113.4").await.0, StatusCode::OK);
    assert_eq!(ini(old, "site").await, "[emulator]\ncycles=20000\n");

    // A blessed report too, over what others chose.
    let blessed = report("blessed", json!({"cpu": "pentium_pro"}), "1.11.1").await;
    for n in 10..13 {
        let body = json!({"game": "blessed", "rating": "green", "settings": {"emulator": {"machine": "tandy"}}});
        assert_eq!(c.post("/api/v1/reports", body, &format!("203.0.113.{n}")).await.0, StatusCode::OK);
    }
    let uri = format!("/api/v1/reports/{blessed}/bless");
    assert_eq!(c.call(Method::POST, &uri, None, Some(&token), "198.51.100.9", None).await.0, StatusCode::OK);
    assert_eq!(ini(old, "blessed").await, "[emulator]\nmachine=svga\ncpu=pentium_pro\nmemsize=32\n");

    // No cache hands one client's answer to another.
    let req = Request::builder().uri("/api/v1/games/fast/config").header("user-agent", "rust-dos/1.11.0");
    let mut req = req.body(Body::empty()).unwrap();
    req.extensions_mut().insert(ConnectInfo("203.0.113.3:443".parse::<SocketAddr>().unwrap()));
    let headers = c.app.clone().oneshot(req).await.unwrap().headers().clone();
    assert_eq!(headers["cache-control"], "no-store");
    assert!(headers.get_all("vary").iter().any(|v| v.to_str().unwrap().to_lowercase().contains("user-agent")));
}

/// Staff edit a report of a Rust-DOS that named every setting: what they
/// leave out keeps the default it was sent with, for the migration's
/// `down`, and a whole list is split as in a new report.
#[tokio::test]
async fn an_edit_keeps_the_defaults_a_report_was_sent_with() {
    use rust_dos_almanac::server::entities::report_default;
    use sea_orm::EntityTrait;

    let (c, state) = Client::new().await;
    c.post("/api/v1/games", json!({"name": "Mayday"}), "203.0.113.1").await;
    let mut all = serde_json::Map::new();
    for (section, key, value) in migration::unchosen::all_defaults("1.11.0").unwrap() {
        all.entry(section).or_insert_with(|| json!({}))[key] = json!(value);
    }
    all["emulator"]["cycles"] = json!("20000");
    let report = json!({"game": "mayday", "rating": "green", "rust_dos_version": "1.11.0", "settings": all.clone()});
    let (s, sent) = c.post("/api/v1/reports", report, "203.0.113.2").await;
    assert_eq!(s, StatusCode::OK, "{sent}");
    let defaults = async || {
        let rows = report_default::Entity::find().all(&state.db).await.unwrap();
        rows.into_iter().map(|d| d.key).collect::<Vec<_>>()
    };
    assert_eq!(defaults().await.len(), 45);

    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let uri = format!("/api/v1/reports/{}", sent["id"]);
    let patch = async |settings: Value| {
        let body = json!({"settings": settings});
        let (s, r) = c.call(Method::PATCH, &uri, Some(body), Some(&token), "198.51.100.9", None).await;
        assert_eq!(s, StatusCode::OK, "{r}");
        r
    };
    let r = patch(json!({"emulator": {"cycles": "30000", "cpu": "386"}})).await;
    assert_eq!((r["settings"].as_array().unwrap().len(), r["chosen_only"].clone()), (2, json!(true)));
    let kept = defaults().await;
    assert!(kept.len() == 44 && !kept.contains(&"cpu".to_string()), "{kept:?}");

    let r = patch(Value::Object(all)).await;
    assert_eq!(r["settings"], json!([{"section": "emulator", "key": "cycles", "value": "20000"}]));
    assert_eq!((r["chosen_only"].clone(), defaults().await.len()), (json!(true), 45));
}

/// The statistics count each game once, by what is recommended for it, and
/// nothing hidden.
#[tokio::test]
async fn statistics() {
    use rust_dos_almanac::model::{ERAS, GameTally, Platform, StatValue, ValueCount};
    use rust_dos_almanac::server::service::stats::{MAX_AGE, stats};
    let (c, state) = Client::new().await;
    assert_eq!(stats(&state.db).await.unwrap().games, GameTally::default());
    users::create_direct(&state.db, "admin", "correct horse battery", Role::Admin).await.unwrap();
    let (_, login) = c.post("/api/v1/auth/login", json!({"username": "admin", "password": "correct horse battery"}), "198.51.100.9").await;
    let token = login["token"].as_str().unwrap().to_string();
    let staff = |method, uri: String, body| {
        let (c, token) = (&c, &token);
        async move { c.call(method, &uri, body, Some(token), "198.51.100.9", None).await }
    };
    for (name, platform, year) in [
        ("Keen", "dos", Some(1991)),
        ("Doom", "dos", Some(1993)),
        ("Chips", "win16", None),
        ("Unplayed", "dos", Some(1984)),
        ("Spam", "dos", Some(1999)),
    ] {
        let game = json!({"name": name, "year": year, "version": {"label": "1.0", "platform": platform}});
        let (s, g) = staff(Method::POST, "/api/v1/games".into(), Some(game)).await;
        assert_eq!(s, StatusCode::OK, "{g}");
    }
    let mut ids = Vec::new();
    for (game, rating, cpu) in [
        ("keen", "green", "486"),
        ("keen", "green", "486"),
        ("keen", "yellow", "pentium"),
        ("doom", "red", "386"),
        ("chips", "yellow", "pentium"),
        ("spam", "green", "386"),
        ("doom", "green", "386"),
    ] {
        let report = json!({"game": game, "rating": rating, "settings": {"emulator": {"cpu": cpu}}, "chosen_only": true});
        let (s, r) = staff(Method::POST, "/api/v1/reports".into(), Some(report)).await;
        assert_eq!(s, StatusCode::OK, "{r}");
        ids.push(r["id"].as_i64().unwrap());
    }
    for uri in ["/api/v1/games/spam".to_string(), format!("/api/v1/reports/{}", ids[6])] {
        assert_eq!(staff(Method::PATCH, uri, Some(json!({"hidden": true}))).await.0, StatusCode::OK);
    }

    let st = stats(&state.db).await.unwrap();
    assert_eq!(st.games, GameTally { green: 1, yellow: 1, red: 1, unrated: 1 });
    assert_eq!(st.reports, 5);
    let platforms: Vec<_> = st.platforms.iter().map(|p| (p.platform, p.games.total())).collect();
    assert_eq!(platforms, [(Some(Platform::Dos), 3), (Some(Platform::Win16), 1)]);
    let eras: Vec<_> = st.eras.iter().map(|e| (e.era.map(|i| ERAS[i].1), e.games)).collect();
    assert_eq!(
        eras,
        [
            (Some("Before 1985"), GameTally { unrated: 1, ..Default::default() }),
            (Some("1990 to 1994"), GameTally { green: 1, red: 1, ..Default::default() }),
            (None, GameTally { yellow: 1, ..Default::default() }),
        ]
    );
    // Doom's only visible report is red, so nothing is recommended for it.
    assert_eq!(st.games_with_settings, 2);
    let most: Vec<_> = st.most_set.iter().map(|s| (s.key.as_str(), s.games)).collect();
    assert_eq!(most, [("cpu", 2), ("builtin_windows", 1)]);
    let value = |st: &rust_dos_almanac::model::Stats, key: &str| st.values.iter().find(|v| v.key == key).unwrap().values.clone();
    let set = |v: &str, games| ValueCount { value: StatValue::Set(v.into()), games };
    assert_eq!(value(&st, "cpu"), [set("486", 1), set("pentium", 1)]);
    assert_eq!(value(&st, "memsize"), [ValueCount { value: StatValue::Default, games: 2 }]);

    // A blessed report is what counts for its game.
    assert_eq!(staff(Method::POST, format!("/api/v1/reports/{}/bless", ids[2]), None).await.0, StatusCode::OK);
    assert_eq!(value(&stats(&state.db).await.unwrap(), "cpu"), [set("pentium", 2)]);

    let (s, page) = c.get("/stats").await;
    let page = page.as_str().unwrap();
    assert_eq!(s, StatusCode::OK);
    assert!(page.contains("Game compatibility") && page.contains("1990 to 1994") && page.contains("Most common values"), "{page}");

    // They are counted once, until something changes.
    let cached = || async { state.shared.stats.get(&state.db, MAX_AGE).await.unwrap() };
    let mut before = cached().await;
    assert!(std::sync::Arc::ptr_eq(&before, &cached().await));
    let version = staff(Method::GET, "/api/v1/games/keen".into(), None).await.1["versions"][0]["id"].as_i64().unwrap();
    let late = json!({"game": "keen", "rating": "red", "settings": {}});
    for (method, uri, body) in [
        (Method::POST, "/api/v1/games".to_string(), Some(json!({"name": "Late"}))),
        (Method::PATCH, "/api/v1/games/late".into(), Some(json!({"year": 2001}))),
        (Method::PATCH, "/api/v1/games/late".into(), Some(json!({"hidden": true}))),
        (Method::POST, "/api/v1/games/keen/versions".into(), Some(json!({"label": "2.0", "platform": "win32"}))),
        (Method::PATCH, format!("/api/v1/versions/{version}"), Some(json!({"platform": "win16"}))),
        (Method::POST, "/api/v1/reports".into(), Some(late)),
        (Method::PATCH, format!("/api/v1/reports/{}", ids[0]), Some(json!({"rating": "red"}))),
        (Method::DELETE, "/api/v1/games/keen/blessing".into(), None),
        (Method::POST, format!("/api/v1/reports/{}/bless", ids[2]), None),
        (Method::POST, "/api/v1/moderation/hide-source".into(), Some(json!({"source": "nobody"}))),
    ] {
        let (s, answer) = staff(method, uri.clone(), body).await;
        assert!(s.is_success(), "{uri}: {s} {answer}");
        let after = cached().await;
        assert!(!std::sync::Arc::ptr_eq(&before, &after), "{uri} left the old statistics");
        assert_eq!(*after, stats(&state.db).await.unwrap(), "{uri}");
        before = after;
    }
}

/// The front page links the pages of its list, and a page past the end is
/// the last one.
#[tokio::test]
async fn the_game_list_has_numbered_pages() {
    use rust_dos_almanac::server::entities::game;
    use sea_orm::{EntityTrait, Set};
    let (c, state) = Client::new().await;
    let games = (1..=120).map(|n| game::ActiveModel {
        slug: Set(format!("game-{n}")),
        name: Set(format!("Game {n}")),
        aliases: Set(String::new()),
        search_text: Set(format!("game {n}")),
        hidden: Set(false),
        created_at: Set(1),
        updated_at: Set(1),
        ..Default::default()
    });
    game::Entity::insert_many(games).exec(&state.db).await.unwrap();

    // All changed at the same time, yet each is on one page only.
    let mut seen = std::collections::HashSet::new();
    for (page, len) in [(0, 50), (1, 50), (2, 20), (3, 0)] {
        let (_, list) = c.get(&format!("/api/v1/games?page={page}")).await;
        let list = list.as_array().unwrap();
        assert_eq!(list.len(), len);
        seen.extend(list.iter().map(|g| g["slug"].as_str().unwrap().to_string()));
    }
    assert_eq!(seen.len(), 120);

    for (uri, status) in [
        ("/", "120 games, page 1 of 3"),
        ("/?page=2", "120 games, page 2 of 3"),
        ("/?page=99", "120 games, page 3 of 3"),
        ("/?q=game&page=3", "120 games, page 3 of 3"),
    ] {
        let (s, page) = c.get(uri).await;
        let page = page.as_str().unwrap();
        assert_eq!(s, StatusCode::OK);
        assert!(page.contains(status), "{status} on {uri}");
        assert!(page.contains("aria-label=\"Page 2\""), "{uri}");
        // One pager above the list and one below it.
        assert_eq!(page.matches("btn small is-current").count(), 2, "{uri}");
        let at = |text: &str| page.find(text).unwrap_or_else(|| panic!("no {text} on {uri}"));
        assert!(at("id=\"page-top\"") < at("<table") && at("<table") < at("id=\"page-bottom\""), "{uri}");
    }
    let (_, page) = c.get("/?q=game+120").await;
    assert!(!page.as_str().unwrap().contains("Go to page"), "one page needs no pager");
}
