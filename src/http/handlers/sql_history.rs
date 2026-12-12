use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::connections::Connections;
use crate::models::QueryHistory;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    id: i64,
    connection: String,
    database: String,
    sql: String,
    succeeded: bool,
    duration_ms: i32,
    at: String,
}

/// What this login ran in the editor, the latest first.
pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Json<Vec<Entry>>> {
    let entries = QueryHistory::of(&connections.owner(&session)?)
        .await?
        .into_iter()
        .map(|entry| Entry {
            id: entry.id,
            connection: entry.connection,
            database: entry.database_name,
            sql: entry.script.to_string(),
            succeeded: entry.succeeded,
            duration_ms: entry.duration_ms,
            at: entry.created_at.to_string(),
        })
        .collect();

    Ok(Json(entries))
}

pub async fn destroy(session: Session, connections: Inject<Connections>) -> laravel::Result<Json<Value>> {
    QueryHistory::forget(&connections.owner(&session)?).await?;

    Ok(Json(json!({})))
}
