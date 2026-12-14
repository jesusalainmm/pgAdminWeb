//! A cell changed where the SQL editor shows it.

use std::sync::Arc;

use laravel::http::{IntoResponse, Response};
use laravel::prelude::*;
use pg_engine::sql::{CellChange, Changed};
use serde::{Deserialize, Serialize};

use super::sql_runs::{RunForm, reason};
use crate::connections::{Connections, tab_id};
use crate::http::middleware;

#[derive(Deserialize)]
struct Request {
    tab: String,
    schema: String,
    table: String,
    /// The values of the table's key columns, as the result shows them.
    key: Vec<String>,
    column: String,
    /// `null` stores NULL.
    value: Option<String>,
    /// The columns of the table the result shows, whose values are sent back.
    returning: Vec<String>,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Reply {
    Busy,
    Saved {
        #[serde(flatten)]
        changed: Changed,
    },
    Refused {
        error: String,
    },
}

fn refused(error: impl Into<String>) -> Response {
    middleware::refused(Json(Reply::Refused { error: error.into() }))
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<RunForm>,
) -> laravel::Result<Response> {
    let request: Request = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(422))?;
    let tab = tab_id(&request.tab)?;
    let active = connections.on_database(&session, &database).await?;
    // Only on the connection that showed the row: a new one may read its values differently.
    let Some(editor) = active.open_editor(tab, &database).filter(|editor| !editor.is_closed()) else {
        return Ok(refused(
            "La conexión de esta pestaña se cerró: vuelve a ejecutar la consulta antes de editar.",
        ));
    };
    let runner = Arc::clone(&editor);
    let change = CellChange {
        schema: request.schema,
        table: request.table,
        key: request.key,
        column: request.column,
        value: request.value,
        returning: request.returning,
    };
    // As a run does: dropping the request must not leave the wrapping transaction open.
    let changed = tokio::spawn(async move { runner.change(change).await }).await?;

    Ok(match changed {
        Ok(Some(changed)) => Json(Reply::Saved { changed }).into_response(),
        Ok(None) => middleware::refused(Json(Reply::Busy)),
        Err(error) => refused(reason(error)?),
    })
}
