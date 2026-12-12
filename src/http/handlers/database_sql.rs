use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::connections::Connections;
use crate::http::urls;

/// The server's "SQL" tab: PostgreSQL runs statements in a database, so it opens on the login's own.
pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Redirect> {
    let active = connections.current(&session).await?;

    Ok(Redirect::to(format!(
        "{}/sql",
        urls::database(active.default_database())
    )))
}

/// The SQL editor on a database.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Page> {
    connections.on_database(&session, &database).await?;

    Ok(inertia::render(
        "Sql/Editor",
        props! {
            nav => json!({ "database": database }),
            initial => None::<String>,
        },
    ))
}
