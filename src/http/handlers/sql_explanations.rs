//! The plan of a statement typed in the SQL editor.

use std::sync::Arc;

use laravel::prelude::*;
use pg_engine::sql::Explanation;
use serde::{Deserialize, Serialize};

use super::sql_runs::{RunForm, reason, time_limit};
use crate::connections::{Connections, tab_id};

#[derive(Deserialize)]
struct Request {
    tab: String,
    sql: String,
    /// Run the statement to measure it (`EXPLAIN ANALYZE`). What it writes is rolled back.
    #[serde(default)]
    analyze: bool,
    #[serde(default)]
    timeout: Option<u64>,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Reply {
    Busy,
    Plan {
        #[serde(flatten)]
        explanation: Explanation,
        #[serde(rename = "lostTransaction")]
        lost_transaction: bool,
    },
    Refused {
        error: String,
    },
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<RunForm>,
) -> laravel::Result<Json<Reply>> {
    let request: Request = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(422))?;
    let tab = tab_id(&request.tab)?;
    let active = connections.on_database(&session, &database).await?;
    let editor = match active.editor(tab, &database).await {
        Ok(editor) => editor,
        Err(error) => return Ok(Json(Reply::Refused { error: reason(error)? })),
    };
    let runner = Arc::clone(&editor.session);
    let timeout = time_limit(request.timeout);
    // As a run does: dropping the request must not leave the wrapping transaction open.
    let explained = tokio::spawn(async move { runner.explain(&request.sql, request.analyze, timeout).await }).await?;

    Ok(Json(match explained {
        Ok(Some(explanation)) => Reply::Plan {
            explanation,
            lost_transaction: editor.lost_transaction,
        },
        Ok(None) => Reply::Busy,
        Err(error) => Reply::Refused { error: reason(error)? },
    }))
}
