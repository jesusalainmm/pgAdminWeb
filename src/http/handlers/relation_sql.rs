use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::quote_qualified;
use serde_json::json;

use super::relations::find;
use crate::connections::Connections;

/// The SQL editor reached from a relation, starting with a query on it.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;

    find(&client, &schema, &kind, &name).await?;

    let initial = format!("SELECT * FROM {} LIMIT 100;", quote_qualified(&schema, &name)?);

    Ok(inertia::render(
        "Sql/Editor",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            initial => Some(initial),
        },
    ))
}
