use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use super::relation_rows::describe;
use super::relations::find;
use crate::connections::Connections;

/// Buscar: a form with a condition per column, whose answer is the rows page filtered by what was filled in.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let relation = find(&client, &schema, &kind, &name).await?;
    let table = describe(&client, &schema, &name).await?;

    Ok(inertia::render(
        "Relations/Search",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
            table,
        },
    ))
}
