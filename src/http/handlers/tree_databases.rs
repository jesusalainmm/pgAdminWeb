use laravel::prelude::*;
use pg_engine::catalog;

use crate::connections::Connections;

/// The databases of the server, for the first level of the navigation tree.
pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Json<Vec<String>>> {
    let active = connections.current(&session).await?;
    let client = active.client(None).await?;

    Ok(Json(catalog::databases(&client).await?))
}
