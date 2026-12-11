use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::catalog;
use serde_json::json;

use crate::connections::{Connections, identifier};

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;

    laravel::abort_unless(catalog::schema_exists(&client, identifier(&schema)?).await?, 404)?;

    let counts = catalog::counts(&client, &schema).await?;

    Ok(inertia::render(
        "Schemas/Show",
        props! { nav => json!({ "database": database, "schema": schema }), counts },
    ))
}
