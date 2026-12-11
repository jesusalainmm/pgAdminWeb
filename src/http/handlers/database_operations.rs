use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::server::databases as server_databases;
use pg_engine::server::roles;
use serde_json::json;

use crate::connections::Connections;

/// Rename, give away, comment, copy and drop one database.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Page> {
    let active = connections.current(&session).await?;
    let client = connections.database_client(&session, &database).await?;
    let details = server_databases::get(&client, &database)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok(inertia::render(
        "Databases/Operations",
        props! {
            nav => json!({ "database": database }),
            details,
            owners => roles::names(&client).await?,
            // The session's own database can't be renamed or dropped while the session uses it.
            current => (database == active.default_database()),
        },
    ))
}
