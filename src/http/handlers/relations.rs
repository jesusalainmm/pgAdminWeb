use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::catalog;
use serde_json::json;

use crate::connections::{Connections, identifier};

/// A table, view, materialized view, foreign table or sequence. `kind` is in the URL so links read
/// `/tables/users`, and a name that is not of that kind is a 404.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let relation = catalog::relation(&client, identifier(&schema)?, identifier(&name)?)
        .await?
        .filter(|relation| relation.kind.as_str() == kind)
        .ok_or_else(|| laravel::abort(404))?;

    Ok(inertia::render(
        "Relations/Show",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
        },
    ))
}
