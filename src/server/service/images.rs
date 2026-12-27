//! Box shots and screenshots. Anybody may send one; an anonymous one waits
//! until staff have seen it.

use super::games::{find_visible, touch};
use super::{id32, log_action};
use crate::model::{ImageInfo, ImageKind, MAX_IMAGE_BYTES, ModImage};
use crate::server::auth::{Actor, now};
use crate::server::entities::{game, game_image};
use crate::server::error::{Error, Result};
use crate::server::picture;
use crate::server::state::AppState;
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, FromQueryResult, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    Select, Set, TransactionTrait,
};
use std::collections::HashMap;
use tokio::sync::Semaphore;

/// The most screenshots a game shows.
pub const MAX_SCREENSHOTS: u64 = 24;
/// The most pictures that wait for staff, of one game and of all: more
/// are refused, so that nobody fills the database.
const MAX_WAITING_GAME: u64 = 12;
const MAX_WAITING: u64 = 300;

/// Decoding takes much memory for its time: only so many at once.
static DECODERS: Semaphore = Semaphore::const_new(2);

/// A picture without its bytes.
#[derive(Clone, Debug, FromQueryResult)]
pub struct Row {
    id: i32,
    game_id: i32,
    kind: String,
    approved: bool,
    width: i32,
    height: i32,
    source_hash: String,
    created_at: i64,
}

fn rows(query: Select<game_image::Entity>) -> sea_orm::Selector<sea_orm::SelectModel<Row>> {
    use game_image::Column::*;
    query.select_only().columns([Id, GameId, Kind, Approved, Width, Height, SourceHash, CreatedAt]).into_model::<Row>()
}

impl Row {
    fn info(self, actor: &Actor) -> ImageInfo {
        ImageInfo {
            id: self.id.into(),
            kind: ImageKind::parse(&self.kind).unwrap_or(ImageKind::Screenshot),
            url: format!("/images/{}", self.id),
            thumb_url: format!("/images/{}/thumb", self.id),
            width: self.width,
            height: self.height,
            approved: self.approved,
            created_at: self.created_at,
            source: actor.is_staff().then_some(self.source_hash),
        }
    }
}

/// The shown box shot of each game that has one.
pub(super) async fn box_shots(db: &DatabaseConnection, actor: &Actor, game_ids: Vec<i32>) -> Result<HashMap<i32, ImageInfo>> {
    let query = game_image::Entity::find()
        .filter(game_image::Column::GameId.is_in(game_ids))
        .filter(game_image::Column::Kind.eq(ImageKind::Box.as_str()))
        .filter(game_image::Column::Approved.eq(true))
        .order_by_asc(game_image::Column::Id);
    Ok(rows(query).all(db).await?.into_iter().map(|r| (r.game_id, r.info(actor))).collect())
}

/// A game's shown pictures: the box shot, and the screenshots, oldest first.
pub(super) async fn of_game(db: &DatabaseConnection, actor: &Actor, game_id: i32) -> Result<(Option<ImageInfo>, Vec<ImageInfo>)> {
    let query = game_image::Entity::find()
        .filter(game_image::Column::GameId.eq(game_id))
        .filter(game_image::Column::Approved.eq(true))
        .order_by_asc(game_image::Column::Id);
    let all = rows(query).all(db).await?.into_iter().map(|r| r.info(actor));
    let (mut boxes, screenshots): (Vec<_>, Vec<_>) = all.partition(|i| i.kind == ImageKind::Box);
    Ok((boxes.pop(), screenshots))
}

async fn count(db: &impl sea_orm::ConnectionTrait, approved: bool, game_id: Option<i32>, kind: Option<ImageKind>) -> Result<u64> {
    let mut q = game_image::Entity::find().filter(game_image::Column::Approved.eq(approved));
    if let Some(g) = game_id {
        q = q.filter(game_image::Column::GameId.eq(g));
    }
    if let Some(k) = kind {
        q = q.filter(game_image::Column::Kind.eq(k.as_str()));
    }
    Ok(q.count(db).await?)
}

/// Before a picture of `kind` is shown: a game has one box shot, so the one
/// it had goes back to those that wait, and its screenshots have a limit.
async fn make_room(db: &impl sea_orm::ConnectionTrait, game_id: i32, kind: ImageKind) -> Result<()> {
    match kind {
        ImageKind::Box => {
            game_image::Entity::update_many()
                .col_expr(game_image::Column::Approved, Expr::value(false))
                .filter(game_image::Column::GameId.eq(game_id))
                .filter(game_image::Column::Kind.eq(kind.as_str()))
                .exec(db)
                .await?;
        }
        ImageKind::Screenshot if count(db, true, Some(game_id), Some(kind)).await? >= MAX_SCREENSHOTS => {
            return Err(Error::Conflict(format!("the game has {MAX_SCREENSHOTS} screenshots already")));
        }
        ImageKind::Screenshot => {}
    }
    Ok(())
}

/// Add the picture in `bytes` to a game. Staff's is shown at once.
pub async fn add(state: &AppState, actor: &Actor, slug: &str, kind: ImageKind, bytes: Vec<u8>) -> Result<ImageInfo> {
    let db = &state.db;
    let g = find_visible(db, actor, slug).await?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(too_large());
    }
    picture::check(&bytes)?;
    let staff = actor.is_staff();
    if !staff && (count(db, false, Some(g.id), None).await? >= MAX_WAITING_GAME || count(db, false, None, None).await? >= MAX_WAITING) {
        return Err(Error::Conflict("too many pictures wait for a moderator already, try again later".into()));
    }
    // Paid for before the work of decoding it.
    actor.spend_write(state)?;
    let p = {
        let _permit = DECODERS.acquire().await.map_err(|e| Error::Internal(e.to_string()))?;
        tokio::task::spawn_blocking(move || picture::process(&bytes)).await.map_err(|e| Error::Internal(e.to_string()))??
    };

    let txn = db.begin().await?;
    if staff {
        make_room(&txn, g.id, kind).await?;
        touch(&txn, g.id).await?;
    }
    let t = now();
    let (width, height) = (p.width as i32, p.height as i32);
    let saved = game_image::ActiveModel {
        game_id: Set(g.id),
        kind: Set(kind.as_str().into()),
        approved: Set(staff),
        mime: Set(p.full.mime.into()),
        width: Set(width),
        height: Set(height),
        data: Set(p.full.data),
        thumb_mime: Set(p.thumb.mime.into()),
        thumb: Set(p.thumb.data),
        user_id: Set(actor.user_id()),
        source_hash: Set(actor.source.clone()),
        created_at: Set(t),
        ..Default::default()
    }
    .insert(&txn)
    .await?;
    txn.commit().await?;
    if let Some(uid) = actor.user_id() {
        log_action(db, uid, "create", "image", saved.id, Some(format!("{} of {}", kind.as_str(), g.slug))).await?;
    }
    let row = Row {
        id: saved.id,
        game_id: g.id,
        kind: saved.kind,
        approved: staff,
        width,
        height,
        source_hash: saved.source_hash,
        created_at: t,
    };
    Ok(row.info(actor))
}

pub fn too_large() -> Error {
    Error::invalid(format!("the picture is larger than {} MB", MAX_IMAGE_BYTES / 1024 / 1024))
}

async fn row(db: &DatabaseConnection, id: i64) -> Result<Row> {
    rows(game_image::Entity::find_by_id(id32(id)?)).one(db).await?.ok_or(Error::NotFound)
}

/// Show a picture to everybody, or take it back.
pub async fn set_approved(state: &AppState, actor: &Actor, id: i64, approved: bool) -> Result<ImageInfo> {
    let uid = id32(actor.staff()?.id)?;
    let db = &state.db;
    let mut r = row(db, id).await?;
    if r.approved != approved {
        let txn = db.begin().await?;
        if approved {
            make_room(&txn, r.game_id, ImageKind::parse(&r.kind).unwrap_or(ImageKind::Screenshot)).await?;
            touch(&txn, r.game_id).await?;
        }
        game_image::Entity::update_many()
            .col_expr(game_image::Column::Approved, Expr::value(approved))
            .filter(game_image::Column::Id.eq(r.id))
            .exec(&txn)
            .await?;
        log_action(&txn, uid, if approved { "approve" } else { "hide" }, "image", r.id, Some(r.kind.clone())).await?;
        txn.commit().await?;
        r.approved = approved;
    }
    Ok(r.info(actor))
}

/// Delete a picture for good: unlike a report, one that may not be shown
/// may not be kept either.
pub async fn delete(state: &AppState, actor: &Actor, id: i64) -> Result<()> {
    let uid = id32(actor.staff()?.id)?;
    let r = row(&state.db, id).await?;
    game_image::Entity::delete_by_id(r.id).exec(&state.db).await?;
    log_action(&state.db, uid, "delete", "image", r.id, Some(format!("{} of game #{}", r.kind, r.game_id))).await
}

/// The pictures that wait for staff, oldest first.
pub async fn waiting(db: &DatabaseConnection, actor: &Actor) -> Result<Vec<ModImage>> {
    actor.staff()?;
    let query = game_image::Entity::find().filter(game_image::Column::Approved.eq(false)).order_by_asc(game_image::Column::Id).limit(50);
    let found = rows(query).all(db).await?;
    let ids: Vec<i32> = found.iter().map(|r| r.game_id).collect();
    let games: HashMap<i32, game::Model> =
        game::Entity::find().filter(game::Column::Id.is_in(ids)).all(db).await?.into_iter().map(|g| (g.id, g)).collect();
    Ok(found
        .into_iter()
        .filter_map(|r| {
            let g = games.get(&r.game_id)?;
            Some(ModImage { game_slug: g.slug.clone(), game_name: g.name.clone(), image: r.info(actor) })
        })
        .collect())
}

pub struct ImageFile {
    pub mime: String,
    pub data: Vec<u8>,
    /// Whether everybody may see it, and a cache keep it.
    pub public: bool,
}

/// A picture's bytes, or its thumbnail's, if the actor may see it.
pub async fn file(db: &DatabaseConnection, actor: &Actor, id: i64, thumb: bool) -> Result<ImageFile> {
    use game_image::Column::{Data, Mime, Thumb, ThumbMime};
    let r = row(db, id).await?;
    let hidden = game::Entity::find_by_id(r.game_id).one(db).await?.is_none_or(|g| g.hidden);
    let public = r.approved && !hidden;
    if !public && !actor.is_staff() {
        return Err(Error::NotFound);
    }
    let columns = if thumb { [ThumbMime, Thumb] } else { [Mime, Data] };
    let (mime, data) = game_image::Entity::find_by_id(r.id)
        .select_only()
        .columns(columns)
        .into_tuple::<(String, Vec<u8>)>()
        .one(db)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(ImageFile { mime, data, public })
}
