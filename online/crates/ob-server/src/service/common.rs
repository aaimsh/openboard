//! Pieces the project, lane, label, module and task services share.
use ob_shared::position::place;
use serde::{Deserialize, Deserializer};
use uuid::Uuid;

use crate::error::ApiResult;

/// "Put it after this one / before that one", as the client saw the list.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Anchors {
    #[serde(default)]
    pub after: Option<Uuid>,
    #[serde(default)]
    pub before: Option<Uuid>,
}

/// A position in the ordered rows `sql` returns (`id, position`, bound to `$1`), leaving out `skip`.
pub async fn position_in(
    conn: &mut sqlx::PgConnection,
    sql: &str,
    scope: Uuid,
    skip: Option<Uuid>,
    anchors: Anchors,
    top: bool,
) -> ApiResult<String> {
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as(sqlx::AssertSqlSafe(sql.to_string())).bind(scope).fetch_all(conn).await?;
    let list: Vec<(Uuid, &str)> =
        rows.iter().filter(|(id, _)| Some(*id) != skip).map(|(id, p)| (*id, p.as_str())).collect();
    Ok(place(&list, anchors.after, anchors.before, top)?)
}

/// For PATCH bodies: a missing field is `None`, an explicit `null` is `Some(None)`.
pub fn nullable<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}
