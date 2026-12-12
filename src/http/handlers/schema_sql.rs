use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::schemas;
use serde_json::json;

use crate::connections::{Connections, identifier};

/// The SQL editor reached from a schema.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;

    schemas::get(&client, identifier(&schema)?)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok(inertia::render(
        "Sql/Editor",
        props! {
            nav => json!({ "database": database, "schema": schema }),
            initial => None::<String>,
        },
    ))
}
