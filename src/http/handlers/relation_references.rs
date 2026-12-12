use laravel::prelude::*;
use pg_engine::references::{self, Choices, Lookup};
use serde::Serialize;

use super::relation_rows::describe;
use super::relations::find;
use crate::connections::Connections;
use crate::http::postgres::{filled, message};

#[laravel::query]
pub struct Search {
    /// Text the key or its description contains.
    filter: Option<String>,
    /// A value the target must have: how a typed value is checked.
    exact: Option<String>,
    /// The value the cell holds now.
    current: Option<String>,
}

/// What PostgreSQL refusing to read the target (no permission, say) turns into: the form still works with a plain
/// field, so it is an answer and not an error page.
#[derive(Serialize)]
#[serde(untagged)]
pub enum Reply {
    Choices(Choices),
    Refused { error: String },
}

/// The values a foreign key column can take, from the table it points at. Never the whole of a large one.
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, column)): Params<(String, String, String, String, String)>,
    Query(search): Query<Search>,
) -> laravel::Result<Json<Reply>> {
    let mut client = connections.database_client(&session, &database).await?;

    find(&client, &schema, &kind, &name).await?;

    let table = describe(&client, &schema, &name).await?;
    let (filter, exact, current) = (filled(&search.filter), filled(&search.exact), filled(&search.current));
    let lookup = Lookup {
        filter: filter.as_deref(),
        exact: exact.as_deref(),
        current: current.as_deref(),
    };

    match references::choices(&mut client, &table, &column, &lookup).await {
        Ok(Some(choices)) => Ok(Json(Reply::Choices(choices))),
        Ok(None) => Err(laravel::abort(404)),
        Err(error) => Ok(Json(Reply::Refused { error: message(error)? })),
    }
}
