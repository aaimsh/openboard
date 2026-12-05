//! Writing events. Every mutating transaction collects its events and ends with `commit`, which
//! raises the workspace's counter as the transaction's last write (lock order: project, lanes, then
//! the counter, with nothing after it but COMMIT). The counter's row lock is held until commit, so
//! seq numbers are gapless and in commit order.
use ob_shared::wire::EventKind;
use serde::Serialize;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::error::ApiResult;
use crate::state::AppState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    All,
    Staff,
    Admins,
    Project(Uuid),
    /// Whoever can see the channel when the event is delivered.
    Channel(Uuid),
    User(Uuid),
}

impl Scope {
    fn parts(self) -> (&'static str, Option<Uuid>) {
        match self {
            Scope::All => ("all", None),
            Scope::Staff => ("staff", None),
            Scope::Admins => ("admins", None),
            Scope::Project(id) => ("project", Some(id)),
            Scope::Channel(id) => ("channel", Some(id)),
            Scope::User(id) => ("user", Some(id)),
        }
    }
}

pub struct Events {
    pub ws: Uuid,
    pub actor: Option<Uuid>,
    items: Vec<(Scope, EventKind, serde_json::Value)>,
}

impl Events {
    pub fn new(ws: Uuid, actor: Option<Uuid>) -> Self {
        Self { ws, actor, items: Vec::new() }
    }

    pub fn push(&mut self, scope: Scope, kind: EventKind, data: impl Serialize) {
        let data = serde_json::to_value(data).expect("event data serializes");
        self.items.push((scope, kind, data));
    }

    /// Puts `first`'s events before this transaction's other events.
    pub fn prepend(&mut self, first: Events) {
        let rest = std::mem::take(&mut self.items);
        self.items = first.items;
        self.items.extend(rest);
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Writes the events and commits. Returns the new head, if there were events.
    pub async fn commit(self, mut tx: Transaction<'static, Postgres>, state: &AppState) -> ApiResult<Option<i64>> {
        let written = self.write(&mut tx).await?;
        tx.commit().await?;
        written.notify(state);
        Ok(written.head)
    }

    /// Writes the events without committing, for a transaction that changes more than one
    /// workspace. Call [`Written::notify`] once it is committed.
    pub async fn write(self, tx: &mut Transaction<'static, Postgres>) -> ApiResult<Written> {
        if self.items.is_empty() {
            return Ok(Written { ws: self.ws, head: None });
        }
        let n = self.items.len() as i64;
        let head: i64 =
            sqlx::query_scalar("UPDATE workspace SET event_seq = event_seq + $2 WHERE id = $1 RETURNING event_seq")
                .bind(self.ws)
                .bind(n)
                .fetch_one(&mut **tx)
                .await?;
        let first = head - n + 1;
        let mut seqs = Vec::with_capacity(self.items.len());
        let mut scopes = Vec::new();
        let mut scope_ids = Vec::new();
        let mut kinds = Vec::new();
        let mut datas = Vec::new();
        for (i, (scope, kind, data)) in self.items.into_iter().enumerate() {
            let (scope, scope_id) = scope.parts();
            seqs.push(first + i as i64);
            scopes.push(scope.to_string());
            scope_ids.push(scope_id);
            kinds.push(kind.as_str().to_string());
            datas.push(data);
        }
        sqlx::query(
            "INSERT INTO event (workspace_id, seq, actor_id, scope, scope_id, kind, data)
             SELECT $1, s, $2, sc, sid, k, d FROM unnest($3::bigint[], $4::text[], $5::uuid[], $6::text[], $7::jsonb[])
                 AS t(s, sc, sid, k, d)",
        )
        .bind(self.ws)
        .bind(self.actor)
        .bind(&seqs)
        .bind(&scopes)
        .bind(&scope_ids)
        .bind(&kinds)
        .bind(&datas)
        .execute(&mut **tx)
        .await?;
        Ok(Written { ws: self.ws, head: Some(head) })
    }
}

/// Events written in a transaction that is not committed yet.
#[must_use = "notify once the transaction is committed"]
pub struct Written {
    ws: Uuid,
    pub head: Option<i64>,
}

impl Written {
    /// Wakes the live connections; call after the commit.
    pub fn notify(&self, state: &AppState) {
        if let Some(head) = self.head {
            state.hub.committed(self.ws, head);
            note_committed(head);
        }
    }
}

tokio::task_local! {
    /// The last event seq the current request committed; the HTTP layer sends it as `x-ob-seq`.
    pub static COMMITTED: std::cell::Cell<Option<i64>>;
}

fn note_committed(seq: i64) {
    let _ = COMMITTED.try_with(|c| c.set(Some(c.get().map_or(seq, |x| x.max(seq)))));
}
