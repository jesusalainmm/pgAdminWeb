use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::schemas;
use pg_engine::server::roles;
use serde_json::json;

use crate::connections::{Connections, identifier};

/// Rename, give away, comment and drop one schema.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let details = schemas::get(&client, identifier(&schema)?)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok(inertia::render(
        "Schemas/Operations",
        props! {
            nav => json!({ "database": database, "schema": schema }),
            details,
            owners => roles::names(&client).await?,
        },
    ))
}
