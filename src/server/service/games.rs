use super::{Editor, editor, id32, images, key_hash, log_action, log_owner_edit, ratings_by};
use crate::model::*;
use crate::server::auth::{Actor, now};
use crate::server::entities::{game, game_version, report, version_archive, version_file};
use crate::server::error::{Error, Result};
use crate::server::state::AppState;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, DatabaseConnection, EntityTrait, IntoActiveModel, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, Select, Set, TransactionTrait,
};
use std::collections::HashMap;

pub const PAGE_SIZE: u64 = 50;
const MAX_FILES: usize = 500;

fn text(field: &str, value: &str, max: usize) -> Result<String> {
    let v = value.trim();
    if v.is_empty() {
        return Err(Error::invalid(format!("{field} is required")));
    }
    if v.chars().count() > max {
        return Err(Error::invalid(format!("{field} is longer than {max} characters")));
    }
    if v.chars().any(|c| c.is_control()) {
        return Err(Error::invalid(format!("{field} contains control characters")));
    }
    Ok(v.to_string())
}

pub(super) fn opt_text(field: &str, value: Option<&str>, max: usize) -> Result<Option<String>> {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => text(field, v, max).map(Some),
        None => Ok(None),
    }
}

pub(super) fn year(y: Option<i32>) -> Result<Option<i32>> {
    match y {
        Some(y) if !(1970..=2035).contains(&y) => Err(Error::invalid("year must be between 1970 and 2035")),
        y => Ok(y),
    }
}

fn aliases(list: &[String]) -> Result<Vec<String>> {
    let out: Vec<String> = list
        .iter()
        .filter(|a| !a.trim().is_empty())
        .map(|a| text("alias", &a.replace(';', ","), 200))
        .collect::<Result<_>>()?;
    if out.len() > 20 {
        return Err(Error::invalid("at most 20 aliases"));
    }
    Ok(out)
}

fn search_text(name: &str, slug: &str, aliases: &[String]) -> String {
    search_key(&format!("{name} {} {}", slug.replace('-', " "), aliases.join(" ")))
}

fn hex_field(field: &str, value: Option<&str>, len: usize, pad: bool) -> Result<Option<String>> {
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else { return Ok(None) };
    let v = v.to_ascii_lowercase();
    let v = v.strip_prefix("0x").unwrap_or(&v);
    if !v.bytes().all(|b| b.is_ascii_hexdigit()) || v.len() > len || (!pad && v.len() != len) {
        return Err(Error::invalid(format!("{field} must be {len} hex digits")));
    }
    Ok(Some(format!("{v:0>len$}")))
}

/// A file as stored: lowercase name without a directory, checked hashes.
pub fn normalize_file(f: &FileInfo) -> Result<FileInfo> {
    let base = f.name.trim().rsplit(['/', '\\']).next().unwrap_or("");
    let name = text("file name", base, 255)?.to_lowercase();
    if f.size.is_some_and(|s| s < 0) {
        return Err(Error::invalid("file size can't be negative"));
    }
    Ok(FileInfo {
        name,
        size: f.size,
        crc32: hex_field("crc32", f.crc32.as_deref(), 8, true)?,
        md5: hex_field("md5", f.md5.as_deref(), 32, false)?,
        sha1: hex_field("sha1", f.sha1.as_deref(), 40, false)?,
    })
}

pub fn normalize_ra(v: &str) -> Result<String> {
    hex_field("archive hash", Some(v), 32, false)?.ok_or_else(|| Error::invalid("archive hash is empty"))
}

/// A launch as stored (`LaunchInfo::checked`); None for none, or one with
/// no field set.
pub(super) fn checked_launch(launch: Option<&LaunchInfo>) -> Result<Option<LaunchInfo>> {
    Ok(launch.map(LaunchInfo::checked).transpose().map_err(Error::Invalid)?.flatten())
}

fn set_launch(m: &mut game_version::ActiveModel, launch: Option<LaunchInfo>) {
    let l = launch.unwrap_or_default();
    m.launch_game = Set(l.game);
    m.launch_installer = Set(l.installer);
    m.launch_kind = Set(l.kind.map(|k| k.as_str().to_string()));
    m.launch_notes = Set(l.notes);
}

/// A report's launch, already checked, for the version `version_id`: it
/// fills in the version's when that has none, so the first player to
/// start the game teaches the almanac its paths. Once the version has a
/// launch, only staff and the version's adder change it. One conditional
/// update, so that of two reports sent at once, the later can't find the
/// launch still empty and overwrite the earlier's.
pub(super) async fn fill_launch(
    db: &impl sea_orm::ConnectionTrait,
    version_id: i32,
    launch: &LaunchInfo,
) -> Result<()> {
    use game_version::Column;
    use sea_orm::sea_query::Expr;
    let l = launch.clone();
    game_version::Entity::update_many()
        .col_expr(Column::LaunchGame, Expr::value(l.game))
        .col_expr(Column::LaunchInstaller, Expr::value(l.installer))
        .col_expr(Column::LaunchKind, Expr::value(l.kind.map(|k| k.as_str().to_string())))
        .col_expr(Column::LaunchNotes, Expr::value(l.notes))
        .filter(Column::Id.eq(version_id))
        // `Model::launch` is None exactly when all four are null, as a
        // stored launch never holds an empty string (`LaunchInfo::checked`).
        .filter(Column::LaunchGame.is_null())
        .filter(Column::LaunchInstaller.is_null())
        .filter(Column::LaunchKind.is_null())
        .filter(Column::LaunchNotes.is_null())
        .exec(db)
        .await?;
    Ok(())
}

fn platform_of(v: &game_version::Model) -> Option<Platform> {
    v.platform.as_deref().and_then(Platform::parse)
}

/// Per game, the distinct platforms of its visible versions.
async fn platforms_by(db: &DatabaseConnection, game_ids: Vec<i32>) -> Result<HashMap<i32, Vec<Platform>>> {
    let mut out: HashMap<i32, Vec<Platform>> = HashMap::new();
    if game_ids.is_empty() {
        return Ok(out);
    }
    let rows = game_version::Entity::find()
        .filter(game_version::Column::GameId.is_in(game_ids))
        .filter(game_version::Column::Hidden.eq(false))
        .filter(game_version::Column::Platform.is_not_null())
        .all(db)
        .await?;
    for v in &rows {
        if let Some(p) = platform_of(v) {
            let list = out.entry(v.game_id).or_default();
            if !list.contains(&p) {
                list.push(p);
            }
        }
    }
    for list in out.values_mut() {
        list.sort();
    }
    Ok(out)
}

fn summary(g: &game::Model, rating: RatingSummary, platforms: Vec<Platform>, box_shot: Option<ImageInfo>) -> GameSummary {
    GameSummary {
        id: g.id.into(),
        slug: g.slug.clone(),
        name: g.name.clone(),
        year: g.year,
        publisher: g.publisher.clone(),
        hidden: g.hidden,
        rating,
        platforms,
        box_shot,
        updated_at: g.updated_at,
    }
}

async fn summaries(db: &DatabaseConnection, actor: &Actor, games: Vec<game::Model>) -> Result<Vec<GameSummary>> {
    let ids: Vec<i32> = games.iter().map(|g| g.id).collect();
    let mut ratings = ratings_by(db, report::Column::GameId.is_in(ids.clone()), |r| Some(r.game_id)).await?;
    let mut boxes = images::box_shots(db, actor, ids.clone()).await?;
    let mut platforms = platforms_by(db, ids).await?;
    Ok(games
        .iter()
        .map(|g| summary(g, ratings.remove(&g.id).unwrap_or_default(), platforms.remove(&g.id).unwrap_or_default(), boxes.remove(&g.id)))
        .collect())
}

/// Games whose name, slug or aliases contain every word of `q`; the most
/// recently changed ones when `q` is empty. With a platform filter, only
/// games with a visible version of those platforms.
fn matching(actor: &Actor, q: &str, platform: PlatformFilter) -> Select<game::Entity> {
    let key = search_key(q);
    let mut query = game::Entity::find();
    if !actor.is_staff() {
        query = query.filter(game::Column::Hidden.eq(false));
    }
    if let Some(platforms) = platform.platforms() {
        let mut versions = sea_orm::sea_query::Query::select();
        versions
            .column(game_version::Column::GameId)
            .from(game_version::Entity)
            .and_where(game_version::Column::Hidden.eq(false))
            .and_where(game_version::Column::Platform.is_in(platforms.iter().copied()));
        query = query.filter(game::Column::Id.in_subquery(versions.to_owned()));
    }
    for word in key.split(' ').filter(|w| !w.is_empty()).take(8) {
        query = query.filter(game::Column::SearchText.contains(word));
    }
    query = if key.is_empty() { query.order_by_desc(game::Column::UpdatedAt) } else { query.order_by_asc(game::Column::Name) };
    // Ties in a fixed order, so no game is on two pages or on none.
    query.order_by_asc(game::Column::Id)
}

/// A page of the `matching` games, counted from 0; empty past the last one.
pub async fn search(db: &DatabaseConnection, actor: &Actor, q: &str, platform: PlatformFilter, page: u64) -> Result<Vec<GameSummary>> {
    let games = matching(actor, q, platform).limit(PAGE_SIZE).offset(page.min(10_000) * PAGE_SIZE).all(db).await?;
    summaries(db, actor, games).await
}

/// `search` for the web UI: pages count from 1, and one past the end gives
/// the last.
pub async fn search_page(db: &DatabaseConnection, actor: &Actor, q: &str, platform: PlatformFilter, page: u64) -> Result<GamePage> {
    let total = matching(actor, q, platform).count(db).await?;
    let pages = total.div_ceil(PAGE_SIZE).max(1);
    let page = page.clamp(1, pages);
    let games = matching(actor, q, platform).limit(PAGE_SIZE).offset((page - 1) * PAGE_SIZE).all(db).await?;
    Ok(GamePage { games: summaries(db, actor, games).await?, total, page, pages })
}

pub async fn hidden_games(db: &DatabaseConnection, actor: &Actor) -> Result<Vec<GameSummary>> {
    actor.staff()?;
    let games = game::Entity::find().filter(game::Column::Hidden.eq(true)).order_by_desc(game::Column::UpdatedAt).all(db).await?;
    summaries(db, actor, games).await
}

/// A game by slug, if the actor may see it.
pub async fn find_visible(db: &DatabaseConnection, actor: &Actor, slug: &str) -> Result<game::Model> {
    let g = game::Entity::find().filter(game::Column::Slug.eq(slug)).one(db).await?.ok_or(Error::NotFound)?;
    if g.hidden && !actor.is_staff() {
        return Err(Error::NotFound);
    }
    Ok(g)
}

pub async fn find_version(db: &DatabaseConnection, actor: &Actor, game_id: i32, version_id: i64) -> Result<game_version::Model> {
    let v = game_version::Entity::find_by_id(id32(version_id)?).one(db).await?.ok_or(Error::NotFound)?;
    if v.game_id != game_id || (v.hidden && !actor.is_staff()) {
        return Err(Error::NotFound);
    }
    Ok(v)
}

pub async fn detail(db: &DatabaseConnection, actor: &Actor, g: game::Model) -> Result<GameDetail> {
    let mut vq = game_version::Entity::find().filter(game_version::Column::GameId.eq(g.id));
    if !actor.is_staff() {
        vq = vq.filter(game_version::Column::Hidden.eq(false));
    }
    let versions = vq.order_by_asc(game_version::Column::Id).all(db).await?;
    let vids: Vec<i32> = versions.iter().map(|v| v.id).collect();
    let mut files: HashMap<i32, Vec<FileInfo>> = HashMap::new();
    let mut archives: HashMap<i32, Vec<String>> = HashMap::new();
    if !vids.is_empty() {
        let rows = version_file::Entity::find()
            .filter(version_file::Column::VersionId.is_in(vids.clone()))
            .order_by_asc(version_file::Column::Filename)
            .all(db)
            .await?;
        for f in rows {
            files.entry(f.version_id).or_default().push(FileInfo { name: f.filename, size: f.size, crc32: f.crc32, md5: f.md5, sha1: f.sha1 });
        }
        for a in version_archive::Entity::find().filter(version_archive::Column::VersionId.is_in(vids)).all(db).await? {
            archives.entry(a.version_id).or_default().push(a.ra_md5);
        }
    }
    let mut platforms: Vec<Platform> = versions.iter().filter(|v| !v.hidden).filter_map(platform_of).collect();
    platforms.sort();
    platforms.dedup();
    let game_rating = ratings_by(db, report::Column::GameId.eq(g.id), |_| Some(g.id)).await?.remove(&g.id).unwrap_or_default();
    let mut by_version = ratings_by(db, report::Column::GameId.eq(g.id), |r| r.version_id).await?;
    let (box_shot, screenshots) = images::of_game(db, actor, g.id).await?;
    Ok(GameDetail {
        id: g.id.into(),
        slug: g.slug,
        name: g.name,
        aliases: g.aliases.split(';').filter(|a| !a.is_empty()).map(String::from).collect(),
        year: g.year,
        publisher: g.publisher,
        hidden: g.hidden,
        versions: versions
            .into_iter()
            .map(|v| VersionInfo {
                id: v.id.into(),
                launch: v.launch(),
                rating: by_version.remove(&v.id).unwrap_or_default(),
                platform: platform_of(&v),
                files: files.remove(&v.id).unwrap_or_default(),
                ra_md5: archives.remove(&v.id).unwrap_or_default(),
                label: v.label,
                hidden: v.hidden,
            })
            .collect(),
        rating: game_rating,
        platforms,
        box_shot,
        screenshots,
        created_at: g.created_at,
        updated_at: g.updated_at,
    })
}

pub async fn get(db: &DatabaseConnection, actor: &Actor, slug: &str) -> Result<GameDetail> {
    let g = find_visible(db, actor, slug).await?;
    detail(db, actor, g).await
}

/// A version's files, checked: each with a hash, as players send them.
fn checked_files(files: &[FileInfo]) -> Result<Vec<FileInfo>> {
    if files.len() > MAX_FILES {
        return Err(Error::invalid(format!("at most {MAX_FILES} files per version")));
    }
    let files: Vec<FileInfo> = files.iter().map(normalize_file).collect::<Result<_>>()?;
    if files.iter().any(|f| f.crc32.is_none() && f.md5.is_none() && f.sha1.is_none()) {
        return Err(Error::invalid("every file needs a crc32, md5 or sha1"));
    }
    Ok(files)
}

/// `owner_key` is the adder's key, hashed.
async fn insert_version<C: sea_orm::ConnectionTrait>(
    db: &C,
    actor: &Actor,
    game_id: i32,
    v: &NewVersion,
    owner_key: Option<String>,
) -> Result<game_version::Model> {
    let label = text("version label", &v.label, 100)?;
    let files = checked_files(&v.files)?;
    let ra = v.ra_md5.as_deref().filter(|s| !s.trim().is_empty()).map(normalize_ra).transpose()?;
    let launch = checked_launch(v.launch.as_ref())?;
    if let Some(ra) = &ra
        && version_archive::Entity::find().filter(version_archive::Column::RaMd5.eq(ra.as_str())).one(db).await?.is_some()
    {
        return Err(Error::Conflict("that archive hash already belongs to a version".into()));
    }
    let mut version = game_version::ActiveModel {
        game_id: Set(game_id),
        label: Set(label),
        hidden: Set(false),
        platform: Set(v.platform.map(|p| p.as_str().to_string())),
        owner_key: Set(owner_key),
        source_hash: Set((!actor.is_staff()).then(|| actor.source.clone())),
        created_at: Set(now()),
        ..Default::default()
    };
    set_launch(&mut version, launch);
    let version = version.insert(db).await?;
    for f in files {
        version_file::ActiveModel {
            version_id: Set(version.id),
            filename: Set(f.name),
            size: Set(f.size),
            crc32: Set(f.crc32),
            md5: Set(f.md5),
            sha1: Set(f.sha1),
            ..Default::default()
        }
        .insert(db)
        .await?;
    }
    if let Some(ra) = ra {
        version_archive::ActiveModel { version_id: Set(version.id), ra_md5: Set(ra), ..Default::default() }.insert(db).await?;
    }
    Ok(version)
}

pub async fn create(state: &AppState, actor: &Actor, input: NewGame) -> Result<GameDetail> {
    let name = text("name", &input.name, 200)?;
    let slug = slugify(&name);
    if slug.is_empty() {
        return Err(Error::invalid("the name needs at least one letter or digit"));
    }
    let publisher = opt_text("publisher", input.publisher.as_deref(), 200)?;
    let year = year(input.year)?;
    let aliases = aliases(&input.aliases)?;
    let owner_key = key_hash(input.key.as_deref())?;
    let version_key = match input.version.as_ref().and_then(|v| v.key.as_deref()) {
        Some(k) => key_hash(Some(k))?,
        None => owner_key.clone(),
    };
    let db = &state.db;
    if game::Entity::find().filter(game::Column::Slug.eq(slug.as_str())).one(db).await?.is_some() {
        return Err(Error::GameExists(slug));
    }
    actor.spend_write(state)?;

    let txn = db.begin().await?;
    let t = now();
    let g = game::ActiveModel {
        search_text: Set(search_text(&name, &slug, &aliases)),
        name: Set(name),
        slug: Set(slug),
        aliases: Set(aliases.join(";")),
        year: Set(year),
        publisher: Set(publisher),
        hidden: Set(false),
        source_hash: Set((!actor.is_staff()).then(|| actor.source.clone())),
        owner_key: Set(owner_key),
        created_at: Set(t),
        updated_at: Set(t),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    if let Some(v) = &input.version {
        insert_version(&txn, actor, g.id, v, version_key).await?;
    }
    txn.commit().await?;
    state.shared.stats.clear().await;
    if let Some(uid) = actor.user_id() {
        log_action(db, uid, "create", "game", g.id, None).await?;
    }
    detail(db, actor, g).await
}

/// A report's year and publisher for the game `g`, already checked: they
/// fill in what it lacks, and replace what is there when `owner_key`
/// (the report's key, hashed) added the game. Whether anything changed.
pub(super) async fn fill_in(
    db: &impl sea_orm::ConnectionTrait,
    g: &game::Model,
    owner_key: Option<&str>,
    year: Option<i32>,
    publisher: Option<&str>,
) -> Result<bool> {
    let owner = owner_key.is_some() && g.owner_key.as_deref() == owner_key;
    let mut m = g.clone().into_active_model();
    let mut changed = false;
    if let Some(y) = year
        && (g.year.is_none() || owner)
        && g.year != Some(y)
    {
        m.year = Set(Some(y));
        changed = true;
    }
    if let Some(p) = publisher
        && (g.publisher.is_none() || owner)
        && g.publisher.as_deref() != Some(p)
    {
        m.publisher = Set(Some(p.to_string()));
        changed = true;
    }
    if changed {
        m.update(db).await?;
    }
    Ok(changed)
}

pub(super) async fn touch(db: &impl sea_orm::ConnectionTrait, game_id: i32) -> Result<()> {
    game::Entity::update_many()
        .col_expr(game::Column::UpdatedAt, sea_orm::sea_query::Expr::value(now()))
        .filter(game::Column::Id.eq(game_id))
        .exec(db)
        .await?;
    Ok(())
}

pub async fn add_version(state: &AppState, actor: &Actor, slug: &str, input: NewVersion) -> Result<VersionInfo> {
    let db = &state.db;
    let g = find_visible(db, actor, slug).await?;
    // Validate before spending the budget, so typos don't cost a write.
    text("version label", &input.label, 100)?;
    checked_files(&input.files)?;
    checked_launch(input.launch.as_ref())?;
    let owner_key = key_hash(input.key.as_deref())?;
    actor.spend_write(state)?;
    let txn = db.begin().await?;
    let v = insert_version(&txn, actor, g.id, &input, owner_key).await?;
    touch(&txn, g.id).await?;
    txn.commit().await?;
    state.shared.stats.clear().await;
    if let Some(uid) = actor.user_id() {
        log_action(db, uid, "create", "version", v.id, None).await?;
    }
    let detail = detail(db, actor, g).await?;
    detail.versions.into_iter().find(|x| x.id == i64::from(v.id)).ok_or(Error::NotFound)
}

/// Staff may change anything; whoever added the game, with its key, may
/// change its name, year, publisher and aliases until staff edit it.
pub async fn update(state: &AppState, actor: &Actor, slug: &str, patch: GamePatch) -> Result<GameDetail> {
    let db = &state.db;
    let g = find_visible(db, actor, slug).await?;
    let who = editor(actor, patch.key.as_deref(), g.owner_key.as_deref())?;
    if matches!(who, Editor::Owner) && patch.hidden.is_some() {
        return Err(Error::Forbidden);
    }
    let mut changes = Vec::new();
    let mut m = g.clone().into_active_model();
    let mut name = g.name.clone();
    let mut alias_list: Vec<String> = g.aliases.split(';').filter(|a| !a.is_empty()).map(String::from).collect();
    if let Some(n) = &patch.name {
        name = text("name", n, 200)?;
        m.name = Set(name.clone());
        changes.push("name");
    }
    if let Some(y) = patch.year {
        m.year = Set(year(y)?);
        changes.push("year");
    }
    if let Some(p) = &patch.publisher {
        m.publisher = Set(opt_text("publisher", p.as_deref(), 200)?);
        changes.push("publisher");
    }
    if let Some(a) = &patch.aliases {
        alias_list = aliases(a)?;
        m.aliases = Set(alias_list.join(";"));
        changes.push("aliases");
    }
    if let Some(h) = patch.hidden {
        m.hidden = Set(h);
        changes.push(if h { "hidden" } else { "shown" });
    }
    m.search_text = Set(search_text(&name, &g.slug, &alias_list));
    m.updated_at = Set(now());
    match who {
        Editor::Staff(uid) => {
            // What staff wrote stays: the adder no longer corrects it.
            m.owner_key = Set(None);
            let g = m.update(db).await?;
            state.shared.stats.clear().await;
            let action = match patch.hidden {
                Some(true) => "hide",
                Some(false) => "unhide",
                None => "edit",
            };
            log_action(db, uid, action, "game", g.id, Some(changes.join(", "))).await?;
            detail(db, actor, g).await
        }
        Editor::Owner => {
            actor.spend_write(state)?;
            let g = m.update(db).await?;
            state.shared.stats.clear().await;
            log_owner_edit(db, actor, "game", g.id, &changes).await?;
            detail(db, actor, g).await
        }
    }
}

/// Staff may change anything; whoever added the version, with its key,
/// may change its label, platform, files, archive hashes and launch until
/// staff edit it.
pub async fn update_version(state: &AppState, actor: &Actor, version_id: i64, patch: VersionPatch) -> Result<VersionInfo> {
    let db = &state.db;
    let v = game_version::Entity::find_by_id(id32(version_id)?).one(db).await?.ok_or(Error::NotFound)?;
    let g = game::Entity::find_by_id(v.game_id).one(db).await?.ok_or(Error::NotFound)?;
    if (g.hidden || v.hidden) && !actor.is_staff() {
        return Err(Error::NotFound);
    }
    let who = editor(actor, patch.key.as_deref(), v.owner_key.as_deref())?;
    let owner = matches!(who, Editor::Owner);
    if owner && patch.hidden.is_some() {
        return Err(Error::Forbidden);
    }
    // Players' files need hashes, as when they add a version; staff may list names alone.
    let files = match &patch.files {
        Some(f) if owner => Some(checked_files(f)?),
        Some(f) => Some(f.iter().map(normalize_file).collect::<Result<Vec<_>>>()?),
        None => None,
    };
    let launch = match &patch.launch {
        Some(l) => Some(checked_launch(l.as_ref())?),
        None => None,
    };
    if owner {
        actor.spend_write(state)?;
    }
    let txn = db.begin().await?;
    let mut m = v.clone().into_active_model();
    if !owner {
        m.owner_key = Set(None);
    }
    let mut changes = Vec::new();
    if let Some(l) = &patch.label {
        m.label = Set(text("version label", l, 100)?);
        changes.push("label");
    }
    if let Some(h) = patch.hidden {
        m.hidden = Set(h);
        changes.push(if h { "hidden" } else { "shown" });
    }
    if let Some(p) = patch.platform {
        m.platform = Set(p.map(|p| p.as_str().to_string()));
        changes.push("platform");
    }
    if let Some(l) = launch {
        set_launch(&mut m, l);
        changes.push("launch");
    }
    m.update(&txn).await?;
    if let Some(files) = files {
        version_file::Entity::delete_many().filter(version_file::Column::VersionId.eq(v.id)).exec(&txn).await?;
        for f in files {
            version_file::ActiveModel {
                version_id: Set(v.id),
                filename: Set(f.name),
                size: Set(f.size),
                crc32: Set(f.crc32),
                md5: Set(f.md5),
                sha1: Set(f.sha1),
                ..Default::default()
            }
            .insert(&txn)
            .await?;
        }
        changes.push("files");
    }
    if let Some(list) = &patch.ra_md5 {
        let list: Vec<String> = list.iter().filter(|s| !s.trim().is_empty()).map(|s| normalize_ra(s)).collect::<Result<_>>()?;
        version_archive::Entity::delete_many().filter(version_archive::Column::VersionId.eq(v.id)).exec(&txn).await?;
        for ra in list {
            if version_archive::Entity::find().filter(version_archive::Column::RaMd5.eq(ra.as_str())).one(&txn).await?.is_some() {
                return Err(Error::Conflict(format!("archive hash {ra} already belongs to another version")));
            }
            version_archive::ActiveModel { version_id: Set(v.id), ra_md5: Set(ra), ..Default::default() }.insert(&txn).await?;
        }
        changes.push("archive hashes");
    }
    touch(&txn, g.id).await?;
    txn.commit().await?;
    state.shared.stats.clear().await;
    match who {
        Editor::Staff(uid) => {
            let action = match patch.hidden {
                Some(true) => "hide",
                Some(false) => "unhide",
                None => "edit",
            };
            log_action(db, uid, action, "version", v.id, Some(changes.join(", "))).await?;
        }
        Editor::Owner => log_owner_edit(db, actor, "version", v.id, &changes).await?,
    }
    let detail = detail(db, actor, g).await?;
    detail.versions.into_iter().find(|x| x.id == version_id).ok_or(Error::NotFound)
}

/// Versions whose files or archive hash match what a client has on disk,
/// best first.
pub async fn lookup(db: &DatabaseConnection, actor: &Actor, req: LookupRequest) -> Result<Vec<LookupMatch>> {
    if req.files.len() > 2000 {
        return Err(Error::invalid("at most 2000 files per lookup"));
    }
    let files: Vec<FileInfo> = req.files.iter().map(normalize_file).collect::<Result<_>>()?;
    let ra = req.ra_md5.as_deref().filter(|s| !s.trim().is_empty()).map(normalize_ra).transpose()?;

    let mut cond = Condition::any();
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    let list = |pick: fn(&FileInfo) -> Option<&String>| files.iter().filter_map(pick).cloned().collect::<Vec<_>>();
    let (md5s, sha1s, crcs) = (list(|f| f.md5.as_ref()), list(|f| f.sha1.as_ref()), list(|f| f.crc32.as_ref()));
    let any_files = !names.is_empty();
    if any_files {
        cond = cond.add(version_file::Column::Filename.is_in(names));
    }
    if !md5s.is_empty() {
        cond = cond.add(version_file::Column::Md5.is_in(md5s));
    }
    if !sha1s.is_empty() {
        cond = cond.add(version_file::Column::Sha1.is_in(sha1s));
    }
    if !crcs.is_empty() {
        cond = cond.add(version_file::Column::Crc32.is_in(crcs));
    }
    let rows = if any_files { version_file::Entity::find().filter(cond).limit(20_000).all(db).await? } else { Vec::new() };

    #[derive(Default)]
    struct Score {
        hash: u32,
        name: u32,
        ra: bool,
    }
    let mut by_version: HashMap<i32, Vec<&version_file::Model>> = HashMap::new();
    for r in &rows {
        by_version.entry(r.version_id).or_default().push(r);
    }
    let mut scores: HashMap<i32, Score> = HashMap::new();
    for (vid, stored) in &by_version {
        let s = scores.entry(*vid).or_default();
        for f in &files {
            let mut best = 0; // 2 = hash match, 1 = name match without contradiction
            for st in stored {
                let pairs = [(&f.md5, &st.md5), (&f.sha1, &st.sha1), (&f.crc32, &st.crc32)];
                let equal = pairs.iter().any(|(a, b)| a.is_some() && a == b);
                let conflict = pairs.iter().any(|(a, b)| a.is_some() && b.is_some() && a != b);
                let size_conflict = f.size.is_some() && st.size.is_some() && f.size != st.size;
                if equal && !conflict {
                    best = 2;
                    break;
                }
                if f.name == st.filename && !conflict && !size_conflict {
                    best = best.max(1);
                }
            }
            match best {
                2 => s.hash += 1,
                1 => s.name += 1,
                _ => {}
            }
        }
    }
    if let Some(ra) = &ra {
        for a in version_archive::Entity::find().filter(version_archive::Column::RaMd5.eq(ra.as_str())).all(db).await? {
            scores.entry(a.version_id).or_default().ra = true;
        }
    }
    scores.retain(|_, s| s.ra || s.hash > 0 || s.name > 0);
    if scores.is_empty() {
        return Ok(Vec::new());
    }

    let versions = game_version::Entity::find().filter(game_version::Column::Id.is_in(scores.keys().copied().collect::<Vec<_>>())).all(db).await?;
    let game_ids: Vec<i32> = versions.iter().map(|v| v.game_id).collect();
    let games: HashMap<i32, game::Model> =
        game::Entity::find().filter(game::Column::Id.is_in(game_ids)).all(db).await?.into_iter().map(|g| (g.id, g)).collect();
    let mut out: Vec<LookupMatch> = versions
        .into_iter()
        .filter_map(|v| {
            let g = games.get(&v.game_id)?;
            if (g.hidden || v.hidden) && !actor.is_staff() {
                return None;
            }
            let s = &scores[&v.id];
            Some(LookupMatch {
                game: g.slug.clone(),
                name: g.name.clone(),
                version_id: v.id.into(),
                platform: platform_of(&v),
                version_label: v.label,
                score: if s.ra { 100 } else { 0 } + s.hash * 3 + s.name,
                ra_match: s.ra,
                hash_matches: s.hash,
                name_matches: s.name,
            })
        })
        .collect();
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.version_id.cmp(&b.version_id)));
    out.truncate(10);
    Ok(out)
}
