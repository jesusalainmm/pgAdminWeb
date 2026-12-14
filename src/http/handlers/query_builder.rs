//! The query builder: a form over the tables of a database, whose script goes to the SQL editor.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::diagram::diagram;
use serde_json::json;

use super::designer::Scope;
use crate::connections::Connections;

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Query(scope): Query<Scope>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let schema = scope.schema();
    let catalog = diagram(&client, schema).await?;

    Ok(inertia::render(
        "QueryBuilder/Index",
        props! {
            nav => json!({ "database": database }),
            schema => schema.map(str::to_owned),
            diagram => catalog,
        },
    ))
}
