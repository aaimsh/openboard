//! Chat: public and private channels, one channel per project, direct messages, messages with
//! edits and deletes, and read marks.
//!
//! Who sees a channel is `ob_visible_channels`, the SQL twin of
//! `ob_shared::access::channel_visible`. Hidden answers 404; visible but not allowed answers 403.
//!
//! Lock order: the channel row, then the event counter. Posting raises `channel.message_seq`, and
//! an edit or delete locks the channel row, so a read mark (which holds the row in share mode while
//! it counts) never misses a message whose event comes before its own.
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use ob_shared::access::{Level, can_create_channel, can_post};
use ob_shared::chat::{Mention, channel_name, dm_key, mentioned_people, message_body, plain_text, scan, topic};
use ob_shared::fold::fold;
use ob_shared::model::{ChannelKind, WorkspaceRole};
use ob_shared::records::{
    ChannelAccess, ChannelBundle, ChannelChange, ChannelMemberRecord, ChannelRecord, MessageRecord, ReadState,
};
use ob_shared::wire::EventKind;
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::access::{Owner, people_changed, people_views, require};
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::repo;
use crate::state::AppState;

/// The most messages one page returns.
pub const MAX_PAGE: i64 = 200;
const DEFAULT_PAGE: i64 = 50;

// --- Access ---

/// The ids of the channels a person can see.
pub async fn visible_channel_ids(conn: &mut PgConnection, ws: Uuid, user: Uuid) -> ApiResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar("SELECT channel_id FROM ob_visible_channels($1, $2)")
        .bind(ws)
        .bind(user)
        .fetch_all(conn)
        .await?)
}

pub async fn can_see(conn: &mut PgConnection, ws: Uuid, user: Uuid, channel: Uuid) -> ApiResult<bool> {
    Ok(sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ob_visible_channels($1, $2) WHERE channel_id = $3)")
        .bind(ws)
        .bind(user)
        .bind(channel)
        .fetch_one(conn)
        .await?)
}

/// The channel, if this person can see it. Hidden or missing is 404.
async fn visible(conn: &mut PgConnection, me: &Member, channel: Uuid) -> ApiResult<ChannelRecord> {
    if !can_see(conn, me.ws, me.user_id, channel).await? {
        return Err(ApiError::not_found());
    }
    repo::channel(conn, channel).await
}

/// The member acting on a channel, through the channel's workspace.
async fn member_for_channel(state: &AppState, session: Session, channel: Uuid) -> ApiResult<Member> {
    let ws: Option<Uuid> = sqlx::query_scalar("SELECT workspace_id FROM channel WHERE id = $1")
        .bind(channel)
        .fetch_optional(&state.pool)
        .await?;
    Member::load(state, session, ws.ok_or_else(ApiError::not_found)?).await
}

/// The member acting on a message, and the message's channel.
async fn member_for_message(state: &AppState, session: Session, message: Uuid) -> ApiResult<(Member, Uuid)> {
    let row: Option<(Uuid, Uuid)> = sqlx::query_as("SELECT workspace_id, channel_id FROM message WHERE id = $1")
        .bind(message)
        .fetch_optional(&state.pool)
        .await?;
    let (ws, channel) = row.ok_or_else(ApiError::not_found)?;
    Ok((Member::load(state, session, ws).await?, channel))
}

/// Posting, editing and deleting: a project's channel is read-only while the project is archived.
pub(crate) async fn check_can_post(conn: &mut PgConnection, me: &Member, channel: &ChannelRecord) -> ApiResult<()> {
    me.write()?;
    let archived = match channel.project_id {
        Some(project) => {
            sqlx::query_scalar("SELECT archived_at IS NOT NULL FROM project WHERE id = $1")
                .bind(project)
                .fetch_one(&mut *conn)
                .await?
        }
        None => false,
    };
    if !can_post(true, channel.kind, archived) {
        return Err(ApiError::forbidden("This project is archived, so its channel is read-only."));
    }
    Ok(())
}

/// Someone `me` can see, active in the workspace. Hidden or missing is 404; deactivated is 422.
async fn check_person(conn: &mut PgConnection, me: &Member, person: Uuid, field: &'static str) -> ApiResult<()> {
    let row: Option<(bool, bool)> = sqlx::query_as(
        "SELECT m.deactivated_at IS NOT NULL, m.user_id IN (SELECT ob_visible_people($1, $2))
         FROM workspace_member m WHERE m.workspace_id = $1 AND m.user_id = $3",
    )
    .bind(me.ws)
    .bind(me.user_id)
    .bind(person)
    .fetch_optional(conn)
    .await?;
    match row {
        Some((_, false)) | None => Err(ApiError::not_found()),
        Some((true, true)) => Err(ApiError::invalid_field(field, "This person is deactivated.")),
        Some((false, true)) => Ok(()),
    }
}

/// Messages from before someone could see a channel don't count as unread for them: when they
/// gain access, their read mark moves up to the channel's newest message.
pub async fn read_history(conn: &mut PgConnection, ws: Uuid, user: Uuid, channels: &[Uuid]) -> ApiResult<()> {
    if channels.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO channel_read (workspace_id, channel_id, user_id, last_read_seq)
         SELECT workspace_id, id, $2, message_seq FROM channel WHERE workspace_id = $1 AND id = ANY($3)
         ON CONFLICT (channel_id, user_id)
         DO UPDATE SET last_read_seq = greatest(channel_read.last_read_seq, EXCLUDED.last_read_seq)",
    )
    .bind(ws)
    .bind(user)
    .bind(channels)
    .execute(conn)
    .await?;
    Ok(())
}

/// [`read_history`] for every channel the person can see now that isn't in `before`.
pub async fn read_history_of_new_channels(
    conn: &mut PgConnection,
    ws: Uuid,
    user: Uuid,
    before: &[Uuid],
) -> ApiResult<()> {
    let now = visible_channel_ids(conn, ws, user).await?;
    let new: Vec<Uuid> = now.into_iter().filter(|c| !before.contains(c)).collect();
    read_history(conn, ws, user, &new).await
}

/// A channel's creation as an event, with its people.
async fn created_event(conn: &mut PgConnection, events: &mut Events, channel: ChannelRecord) -> ApiResult<()> {
    let members = repo::channel_members(conn, &[channel.id]).await?.into_iter().map(|m| m.user_id).collect();
    events.push(Scope::Channel(channel.id), EventKind::ChannelCreated, ChannelChange { channel, members });
    Ok(())
}

/// The project's channel, made by the database with the project: its creation event.
pub async fn project_channel_created(conn: &mut PgConnection, events: &mut Events, project: Uuid) -> ApiResult<()> {
    let channel = repo::project_channel(conn, project).await?;
    created_event(conn, events, channel).await
}

/// The project's channel follows its key and name: its change event.
pub async fn project_channel_updated(conn: &mut PgConnection, events: &mut Events, project: Uuid) -> ApiResult<()> {
    let channel = repo::project_channel(conn, project).await?;
    events.push(Scope::Channel(channel.id), EventKind::ChannelUpdated, &channel);
    Ok(())
}

// --- Channels ---

#[derive(Deserialize)]
pub struct NewChannel {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub kind: ChannelKind,
    pub name: String,
    #[serde(default)]
    pub topic: String,
    /// For a private channel: who else is in it (the maker always is).
    #[serde(default)]
    pub members: Vec<Uuid>,
}

pub async fn create(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<NewChannel>,
) -> ApiResult<(StatusCode, Json<ChannelRecord>)> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?;
    if !can_create_channel(me.role) {
        return Err(ApiError::forbidden("Guests can't create channels."));
    }
    match body.kind {
        ChannelKind::Public | ChannelKind::Private => {}
        ChannelKind::Project => {
            return Err(ApiError::invalid_field("kind", "Each project has its own channel already."));
        }
        ChannelKind::Dm => {
            return Err(ApiError::invalid_field("kind", "Start a direct message with a person instead."));
        }
    }
    let name = channel_name(&body.name)?;
    let topic = topic(&body.topic)?;
    if body.kind == ChannelKind::Public && !body.members.is_empty() {
        return Err(ApiError::invalid_field("members", "Public channels are open to every member; they have no list."));
    }
    let mut tx = state.pool.begin().await?;
    if let Some(id) = body.id {
        let existing: Option<(Uuid, Option<Uuid>)> =
            sqlx::query_as("SELECT workspace_id, created_by FROM channel WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        match existing {
            Some((w, by)) if w == ws && by == Some(me.user_id) => {
                return Ok((StatusCode::OK, Json(repo::channel(&mut tx, id).await?)));
            }
            Some(_) => return Err(ApiError::conflict("id_taken", "That id is already used.")),
            None => {}
        }
    }
    let mut members = vec![me.user_id];
    for person in &body.members {
        if !members.contains(person) {
            check_person(&mut tx, &me, *person, "members").await?;
            members.push(*person);
        }
    }
    let private = body.kind == ChannelKind::Private;
    let people_before = if private { people_views(&mut tx, ws, &[]).await? } else { Default::default() };
    let id = body.id.unwrap_or_else(Uuid::new_v4);
    sqlx::query(
        "INSERT INTO channel (id, workspace_id, kind, name, topic, created_by) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(ws)
    .bind(body.kind.as_str())
    .bind(&name)
    .bind(&topic)
    .bind(me.user_id)
    .execute(&mut *tx)
    .await?;
    if private {
        sqlx::query("INSERT INTO channel_member (workspace_id, channel_id, user_id) SELECT $1, $2, unnest($3::uuid[])")
            .bind(ws)
            .bind(id)
            .bind(&members)
            .execute(&mut *tx)
            .await?;
    }
    let mut events = Events::new(ws, Some(me.user_id));
    let channel = repo::channel(&mut tx, id).await?;
    created_event(&mut tx, &mut events, channel.clone()).await?;
    if private {
        people_changed(&mut events, &people_before, &people_views(&mut tx, ws, &[]).await?);
    }
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(channel)))
}

/// The channels this person can see, in the order they were made.
pub async fn list(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
) -> ApiResult<Json<Vec<ChannelRecord>>> {
    let me = Member::load(&state, session, ws).await?;
    let mut conn = state.pool.acquire().await?;
    let ids = visible_channel_ids(&mut conn, ws, me.user_id).await?;
    Ok(Json(repo::channels(&mut conn, &ids).await?))
}

#[derive(Deserialize)]
pub struct DmBody {
    pub user_id: Uuid,
    /// The id for the conversation if it has to be made (the client shows it at once).
    #[serde(default)]
    pub id: Option<Uuid>,
}

/// The direct message between this person and another, made the first time.
pub async fn open_dm(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<DmBody>,
) -> ApiResult<(StatusCode, Json<ChannelRecord>)> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?;
    let other = body.user_id;
    let mut tx = state.pool.begin().await?;
    if other == me.user_id {
        // Someone who isn't in the workspace is not found, not "yourself".
        return Err(ApiError::invalid_field("user_id", "Choose someone else to message."));
    }
    let key = dm_key(me.user_id, other);
    let existing: Option<Uuid> = sqlx::query_scalar("SELECT id FROM channel WHERE workspace_id = $1 AND dm_key = $2")
        .bind(ws)
        .bind(&key)
        .fetch_optional(&mut *tx)
        .await?;
    if let Some(id) = existing {
        return Ok((StatusCode::OK, Json(visible(&mut tx, &me, id).await?)));
    }
    check_person(&mut tx, &me, other, "user_id").await?;
    if let Some(id) = body.id {
        let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM channel WHERE id = $1)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if taken {
            return Err(ApiError::conflict("id_taken", "That id is already used."));
        }
    }
    let people_before = people_views(&mut tx, ws, &[]).await?;
    let id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO channel (id, workspace_id, kind, dm_key, created_by) VALUES ($1, $2, 'dm', $3, $4)
         ON CONFLICT (workspace_id, dm_key) WHERE dm_key IS NOT NULL DO NOTHING RETURNING id",
    )
    .bind(body.id.unwrap_or_else(Uuid::new_v4))
    .bind(ws)
    .bind(&key)
    .bind(me.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(id) = id else {
        // Made at the same moment by the other person.
        drop(tx);
        let mut conn = state.pool.acquire().await?;
        let id: Uuid = sqlx::query_scalar("SELECT id FROM channel WHERE workspace_id = $1 AND dm_key = $2")
            .bind(ws)
            .bind(&key)
            .fetch_one(&mut *conn)
            .await?;
        return Ok((StatusCode::OK, Json(visible(&mut conn, &me, id).await?)));
    };
    sqlx::query("INSERT INTO channel_member (workspace_id, channel_id, user_id) VALUES ($1, $2, $3), ($1, $2, $4)")
        .bind(ws)
        .bind(id)
        .bind(me.user_id)
        .bind(other)
        .execute(&mut *tx)
        .await?;
    let mut events = Events::new(ws, Some(me.user_id));
    let channel = repo::channel(&mut tx, id).await?;
    created_event(&mut tx, &mut events, channel.clone()).await?;
    people_changed(&mut events, &people_before, &people_views(&mut tx, ws, &[]).await?);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(channel)))
}

/// One channel's share of a snapshot, for someone just let in.
pub async fn get(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ChannelBundle>> {
    let me = member_for_channel(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    let channel = visible(&mut tx, &me, id).await?;
    let head: i64 =
        sqlx::query_scalar("SELECT event_seq FROM workspace WHERE id = $1").bind(me.ws).fetch_one(&mut *tx).await?;
    let bundle = ChannelBundle {
        head_seq: head,
        members: repo::channel_members(&mut tx, &[id]).await?,
        read: repo::read_state(&mut tx, me.user_id, id).await?,
        channel,
    };
    tx.commit().await?;
    Ok(Json(bundle))
}

#[derive(Deserialize)]
pub struct ChannelPatch {
    pub name: Option<String>,
    pub topic: Option<String>,
}

/// The maker, the owner and admins rename a public or private channel and set its topic.
pub async fn update(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<ChannelPatch>,
) -> ApiResult<Json<ChannelRecord>> {
    let me = member_for_channel(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    let current = visible(&mut tx, &me, id).await?;
    match current.kind {
        ChannelKind::Public | ChannelKind::Private => {}
        ChannelKind::Project => {
            return Err(ApiError::invalid("A project's channel follows the project's key and name."));
        }
        ChannelKind::Dm => return Err(ApiError::invalid("A direct message has no name or topic.")),
    }
    if current.created_by != Some(me.user_id) && !me.role.is_staff() {
        return Err(ApiError::forbidden("Only the person who made this channel, the owner and admins can change it."));
    }
    me.write()?;
    let name = match &body.name {
        Some(n) => channel_name(n)?,
        None => current.name.clone(),
    };
    let topic = match &body.topic {
        Some(t) => topic(t)?,
        None => current.topic.clone(),
    };
    if name == current.name && topic == current.topic {
        return Ok(Json(current));
    }
    sqlx::query("UPDATE channel SET name = $2, topic = $3 WHERE id = $1")
        .bind(id)
        .bind(&name)
        .bind(&topic)
        .execute(&mut *tx)
        .await?;
    let channel = repo::channel(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Channel(id), EventKind::ChannelUpdated, &channel);
    events.commit(tx, &state).await?;
    Ok(Json(channel))
}

pub async fn members(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<ChannelMemberRecord>>> {
    let me = member_for_channel(&state, session, id).await?;
    let mut conn = state.pool.acquire().await?;
    visible(&mut conn, &me, id).await?;
    Ok(Json(repo::channel_members(&mut conn, &[id]).await?))
}

/// Only private channels have people to add: public ones are open to every member, a project's
/// follows the project, and a direct message is between its two people.
fn check_has_members(channel: &ChannelRecord) -> ApiResult<()> {
    match channel.kind {
        ChannelKind::Private => Ok(()),
        ChannelKind::Public => Err(ApiError::invalid("Public channels are open to every member; nobody is added.")),
        ChannelKind::Project => Err(ApiError::invalid("A project's channel follows who can see the project.")),
        ChannelKind::Dm => Err(ApiError::invalid("A direct message stays between its two people.")),
    }
}

/// Someone in a private channel lets another person in. Guests can't.
pub async fn add_member(
    State(state): State<AppState>,
    session: Session,
    Path((id, user)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ChannelMemberRecord>> {
    let me = member_for_channel(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    let channel = visible(&mut tx, &me, id).await?;
    check_has_members(&channel)?;
    if me.role == WorkspaceRole::Guest {
        return Err(ApiError::forbidden("Guests can't add people to channels."));
    }
    me.write()?;
    check_person(&mut tx, &me, user, "user_id").await?;
    let record = ChannelMemberRecord { channel_id: id, user_id: user };
    let people_before = people_views(&mut tx, me.ws, &[]).await?;
    let added = sqlx::query(
        "INSERT INTO channel_member (workspace_id, channel_id, user_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(me.ws)
    .bind(id)
    .bind(user)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if added == 0 {
        return Ok(Json(record));
    }
    read_history(&mut tx, me.ws, user, &[id]).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Channel(id), EventKind::ChannelMemberAdded, &record);
    events.push(Scope::User(user), EventKind::AccessChannelGranted, ChannelAccess { user_id: user, channel_id: id });
    people_changed(&mut events, &people_before, &people_views(&mut tx, me.ws, &[]).await?);
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

/// Anyone leaves a private channel; the person who made it, the owner and admins take others out.
pub async fn remove_member(
    State(state): State<AppState>,
    session: Session,
    Path((id, user)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let me = member_for_channel(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    let channel = visible(&mut tx, &me, id).await?;
    check_has_members(&channel)?;
    if user != me.user_id && channel.created_by != Some(me.user_id) && !me.role.is_staff() {
        return Err(ApiError::forbidden(
            "Only the person who made this channel, the owner and admins can take others out.",
        ));
    }
    me.write()?;
    let people_before = people_views(&mut tx, me.ws, &[]).await?;
    let removed = sqlx::query("DELETE FROM channel_member WHERE channel_id = $1 AND user_id = $2")
        .bind(id)
        .bind(user)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if removed == 0 {
        return Err(ApiError::not_found());
    }
    let mut events = Events::new(me.ws, Some(me.user_id));
    let record = ChannelMemberRecord { channel_id: id, user_id: user };
    events.push(Scope::Channel(id), EventKind::ChannelMemberRemoved, &record);
    events.push(Scope::User(user), EventKind::AccessChannelRevoked, ChannelAccess { user_id: user, channel_id: id });
    people_changed(&mut events, &people_before, &people_views(&mut tx, me.ws, &[]).await?);
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Messages ---

#[derive(Deserialize)]
pub struct Page {
    pub before: Option<i64>,
    pub limit: Option<i64>,
}

/// A page of a channel's messages, oldest first: the newest ones, or those before `before`.
pub async fn messages(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Query(page): Query<Page>,
) -> ApiResult<Json<Vec<MessageRecord>>> {
    let me = member_for_channel(&state, session, id).await?;
    let mut conn = state.pool.acquire().await?;
    visible(&mut conn, &me, id).await?;
    let limit = page.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    Ok(Json(repo::messages(&mut conn, id, page.before, limit).await?))
}

#[derive(Deserialize)]
pub struct NewMessage {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub body: String,
}

/// The people a message mentions who are in the workspace, stored for the @ badge.
async fn store_mentions(conn: &mut PgConnection, ws: Uuid, channel: Uuid, message: Uuid, body: &str) -> ApiResult<()> {
    sqlx::query("DELETE FROM message_mention WHERE message_id = $1").bind(message).execute(&mut *conn).await?;
    let people = mentioned_people(body);
    if people.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO message_mention (channel_id, message_id, user_id)
         SELECT $2, $3, user_id FROM workspace_member WHERE workspace_id = $1 AND user_id = ANY($4)",
    )
    .bind(ws)
    .bind(channel)
    .bind(message)
    .bind(&people)
    .execute(conn)
    .await?;
    Ok(())
}

/// How many messages a work item's "Mentioned in" list shows at most.
pub const MENTIONS_SHOWN: usize = 50;

/// The messages that mention a work item (`@WEB-14`), newest first: in channels the person can
/// see, not deleted. A work item the person can't see is not found.
pub async fn task_mentions(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<MessageRecord>>> {
    let (me, project) = crate::service::structure::edit_owner(&state, session, Owner::Task, id).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, project, Level::View).await?;
    let (key, number): (String, i64) =
        sqlx::query_as("SELECT p.key, t.number FROM task t JOIN project p ON p.id = t.project_id WHERE t.id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
    // The stored text keeps `@KEY-N` as written; the exact check below drops `@KEY-N0`, code and
    // addresses, so read more than are shown.
    let pattern = crate::service::search::contains_pattern(&fold(&format!("@{key}-{number}")));
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT m.id FROM message m
         WHERE m.workspace_id = $1 AND m.channel_id IN (SELECT channel_id FROM ob_visible_channels($1, $2))
           AND m.deleted_at IS NULL AND m.body_norm LIKE $3
         ORDER BY m.created_at DESC, m.seq DESC
         LIMIT $4",
    )
    .bind(me.ws)
    .bind(me.user_id)
    .bind(pattern)
    .bind((MENTIONS_SHOWN * 4) as i64)
    .fetch_all(&mut *conn)
    .await?;
    let mut found: std::collections::HashMap<Uuid, MessageRecord> =
        repo::messages_by_id(&mut conn, &ids).await?.into_iter().map(|m| (m.id, m)).collect();
    let mentions = |m: &MessageRecord| {
        scan(&m.body)
            .iter()
            .any(|f| matches!(&f.mention, Mention::Task { key: k, number: n } if *k == key && *n == number))
    };
    Ok(Json(ids.iter().filter_map(|id| found.remove(id)).filter(mentions).take(MENTIONS_SHOWN).collect()))
}

fn search_text(body: &str) -> String {
    fold(&plain_text(body))
}

pub async fn post(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<NewMessage>,
) -> ApiResult<(StatusCode, Json<MessageRecord>)> {
    let me = member_for_channel(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    let channel = visible(&mut tx, &me, id).await?;
    check_can_post(&mut tx, &me, &channel).await?;
    let text = message_body(&body.body)?;
    if let Some(message) = body.id {
        let existing: Option<(Uuid, Uuid)> = sqlx::query_as("SELECT channel_id, author_id FROM message WHERE id = $1")
            .bind(message)
            .fetch_optional(&mut *tx)
            .await?;
        match existing {
            Some((c, by)) if c == id && by == me.user_id => {
                return Ok((StatusCode::OK, Json(repo::message(&mut tx, message).await?)));
            }
            Some(_) => return Err(ApiError::conflict("id_taken", "That id is already used.")),
            None => {}
        }
    }
    // The channel's row lock is held from here until the commit.
    let seq: i64 =
        sqlx::query_scalar("UPDATE channel SET message_seq = message_seq + 1 WHERE id = $1 RETURNING message_seq")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    let message = body.id.unwrap_or_else(Uuid::new_v4);
    sqlx::query(
        "INSERT INTO message (id, workspace_id, channel_id, seq, author_id, body, body_norm)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(message)
    .bind(me.ws)
    .bind(id)
    .bind(seq)
    .bind(me.user_id)
    .bind(&text)
    .bind(search_text(&text))
    .execute(&mut *tx)
    .await?;
    store_mentions(&mut tx, me.ws, id, message, &text).await?;
    // Posting reads the channel up to one's own message.
    sqlx::query(
        "INSERT INTO channel_read (workspace_id, channel_id, user_id, last_read_seq) VALUES ($1, $2, $3, $4)
         ON CONFLICT (channel_id, user_id) DO UPDATE SET last_read_seq = EXCLUDED.last_read_seq",
    )
    .bind(me.ws)
    .bind(id)
    .bind(me.user_id)
    .bind(seq)
    .execute(&mut *tx)
    .await?;
    let record = repo::message(&mut tx, message).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Channel(id), EventKind::MessageCreated, &record);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(record)))
}

/// The message, for its author, in a channel they can still see and post in. Locks the channel
/// row until the commit.
async fn own_message(conn: &mut PgConnection, me: &Member, channel: Uuid, message: Uuid) -> ApiResult<MessageRecord> {
    let channel = visible(conn, me, channel).await?;
    let record = repo::message(conn, message).await?;
    if record.author_id != me.user_id {
        return Err(ApiError::forbidden("Only its author can change a message."));
    }
    check_can_post(conn, me, &channel).await?;
    sqlx::query("SELECT 1 FROM channel WHERE id = $1 FOR NO KEY UPDATE").bind(channel.id).execute(&mut *conn).await?;
    // Read again under the lock.
    repo::message(conn, message).await
}

#[derive(Deserialize)]
pub struct MessagePatch {
    pub body: String,
}

pub async fn edit(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<MessagePatch>,
) -> ApiResult<Json<MessageRecord>> {
    let (me, channel) = member_for_message(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    let current = own_message(&mut tx, &me, channel, id).await?;
    if current.deleted_at.is_some() {
        return Err(ApiError::conflict("deleted", "This message was deleted."));
    }
    let text = message_body(&body.body)?;
    if text == current.body {
        return Ok(Json(current));
    }
    sqlx::query("UPDATE message SET body = $2, body_norm = $3, edited_at = now() WHERE id = $1")
        .bind(id)
        .bind(&text)
        .bind(search_text(&text))
        .execute(&mut *tx)
        .await?;
    store_mentions(&mut tx, me.ws, channel, id, &text).await?;
    let record = repo::message(&mut tx, id).await?;
    rewrite_message_events(&mut tx, me.ws, channel, &record).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Channel(channel), EventKind::MessageUpdated, &record);
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

/// The earlier events about a message carry it as it is now, so its old text doesn't outlive an
/// edit or a deletion in the event log, which clients catch up from for a week. A client that
/// replays them sees the message as it is now, then the edit or deletion (no change).
async fn rewrite_message_events(
    conn: &mut PgConnection,
    ws: Uuid,
    channel: Uuid,
    record: &MessageRecord,
) -> ApiResult<()> {
    sqlx::query(
        "UPDATE event SET data = $4
         WHERE workspace_id = $1 AND scope = 'channel' AND scope_id = $2 AND data->>'id' = $3
           AND kind IN ('message.created', 'message.updated')",
    )
    .bind(ws)
    .bind(channel)
    .bind(record.id.to_string())
    .bind(sqlx::types::Json(record))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The message keeps its place, author and time, and loses its text and mentions.
pub async fn delete(State(state): State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let (me, channel) = member_for_message(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    let current = own_message(&mut tx, &me, channel, id).await?;
    if current.deleted_at.is_some() {
        return Ok(StatusCode::NO_CONTENT);
    }
    sqlx::query("UPDATE message SET body = '', body_norm = '', deleted_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM message_mention WHERE message_id = $1").bind(id).execute(&mut *tx).await?;
    let record = repo::message(&mut tx, id).await?;
    rewrite_message_events(&mut tx, me.ws, channel, &record).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Channel(channel), EventKind::MessageDeleted, &record);
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct ReadBody {
    pub seq: i64,
}

/// Moves this person's read mark up to `seq` (never back, never past the newest message) and
/// answers their read state. Their other devices get it as an event.
pub async fn read(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<ReadBody>,
) -> ApiResult<Json<ReadState>> {
    let me = member_for_channel(&state, session, id).await?;
    me.write()?;
    let mut tx = state.pool.begin().await?;
    visible(&mut tx, &me, id).await?;
    // Share mode: other people's marks move together, a new message or an edit waits.
    let newest: i64 = sqlx::query_scalar("SELECT message_seq FROM channel WHERE id = $1 FOR SHARE")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let mark = body.seq.clamp(0, newest);
    let current: i64 = sqlx::query_scalar(
        "SELECT coalesce((SELECT last_read_seq FROM channel_read WHERE channel_id = $1 AND user_id = $2), 0)",
    )
    .bind(id)
    .bind(me.user_id)
    .fetch_one(&mut *tx)
    .await?;
    if mark <= current {
        return Ok(Json(repo::read_state(&mut tx, me.user_id, id).await?));
    }
    sqlx::query(
        "INSERT INTO channel_read (workspace_id, channel_id, user_id, last_read_seq) VALUES ($1, $2, $3, $4)
         ON CONFLICT (channel_id, user_id)
         DO UPDATE SET last_read_seq = greatest(channel_read.last_read_seq, EXCLUDED.last_read_seq)",
    )
    .bind(me.ws)
    .bind(id)
    .bind(me.user_id)
    .bind(mark)
    .execute(&mut *tx)
    .await?;
    let state_now = repo::read_state(&mut tx, me.user_id, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::User(me.user_id), EventKind::ChannelRead, &state_now);
    events.commit(tx, &state).await?;
    Ok(Json(state_now))
}
