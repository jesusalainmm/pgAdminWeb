use laravel::prelude::*;
use pg_engine::sql::{Completion, completion};

use crate::connections::Connections;

/// The names of a database for the editor to complete.
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Json<Completion>> {
    let client = connections.database_client(&session, &database).await?;

    Ok(Json(completion(&client).await?))
}
