use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::server::roles;
use pg_engine::{schemas, structure};
use serde_json::json;

use super::relations::find;
use crate::connections::Connections;

/// Rename, move, give away, comment, maintain, empty and drop one relation.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let relation = find(&client, &schema, &kind, &name).await?;
    let targets = schemas::list(&client)
        .await?
        .into_iter()
        .filter(|details| details.name == schema || (!details.system && details.can_create))
        .map(|details| details.name)
        .collect::<Vec<_>>();

    Ok(inertia::render(
        "Relations/Operations",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
            owners => roles::names(&client).await?,
            schemas => targets,
            indexes => structure::clusterable_indexes(&client, &schema, &name).await?,
        },
    ))
}
