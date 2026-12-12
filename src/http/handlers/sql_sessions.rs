use laravel::prelude::*;
use pg_engine::sql::TransactionState;
use serde::Serialize;

use crate::connections::{Connections, tab_id};

#[derive(Serialize)]
pub struct Status {
    transaction: TransactionState,
    running: bool,
}

/// Where a tab's editor connection stands, for a page that is opened again.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, tab)): Params<(String, String)>,
) -> laravel::Result<Json<Status>> {
    let active = connections.current(&session).await?;
    let editor = active
        .open_editor(tab_id(&tab)?, &database)
        .filter(|editor| !editor.is_closed());

    Ok(Json(match editor {
        Some(editor) => Status {
            transaction: editor.state(),
            running: editor.is_running(),
        },
        None => Status {
            transaction: TransactionState::Idle,
            running: false,
        },
    }))
}
