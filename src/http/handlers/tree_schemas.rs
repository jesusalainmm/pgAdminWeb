use laravel::prelude::*;
use pg_engine::catalog::{self, KindCount, SchemaEntry};

use crate::connections::{Connections, identifier};

pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Json<Vec<SchemaEntry>>> {
    let client = connections.database_client(&session, &database).await?;

    Ok(Json(catalog::schemas(&client).await?))
}

/// What a schema holds, by kind: the tree's folders and their counters.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
) -> laravel::Result<Json<Vec<KindCount>>> {
    let client = connections.database_client(&session, &database).await?;

    laravel::abort_unless(catalog::schema_exists(&client, identifier(&schema)?).await?, 404)?;

    Ok(Json(catalog::counts(&client, &schema).await?))
}
