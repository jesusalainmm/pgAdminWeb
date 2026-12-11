use laravel::prelude::*;
use pg_engine::catalog::{self, Kind, ObjectPage};

use crate::connections::{Connections, identifier};

#[laravel::query]
pub struct Paging {
    /// Only the objects whose name contains this text.
    filter: Option<String>,
    #[default]
    offset: i64,
    #[default = 100]
    limit: i64,
}

/// One page of the objects of a kind in a schema.
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind)): Params<(String, String, String)>,
    Query(paging): Query<Paging>,
) -> laravel::Result<Json<ObjectPage>> {
    let kind: Kind = kind.parse().map_err(|()| laravel::abort(404))?;
    let client = connections.database_client(&session, &database).await?;

    laravel::abort_unless(catalog::schema_exists(&client, identifier(&schema)?).await?, 404)?;

    let page = catalog::objects(
        &client,
        &schema,
        kind,
        paging.filter.as_deref(),
        paging.offset,
        paging.limit,
    )
    .await?;

    Ok(Json(page))
}
