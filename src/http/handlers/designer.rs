//! The diagram of a database's tables and their foreign keys.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::diagram::diagram;
use serde_json::json;

use crate::connections::{self, Connections};
use crate::models::{DiagramLayout, Drawing};

#[laravel::query]
pub struct Scope {
    /// Only the tables of this schema.
    schema: Option<String>,
}

impl Scope {
    pub fn schema(&self) -> Option<&str> {
        self.schema.as_deref().filter(|schema| !schema.is_empty())
    }
}

/// The server of the session's connection, as the saved drawings tell them apart.
pub fn server(session: &Session) -> String {
    connections::view(session)
        .map(|view| match view.via {
            Some(via) => format!("{}:{} via {via}", view.host, view.port),
            None => format!("{}:{}", view.host, view.port),
        })
        .unwrap_or_default()
}

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Query(scope): Query<Scope>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let schema = scope.schema();
    let drawn = diagram(&client, schema).await?;
    let positions = DiagramLayout::positions_of(&Drawing {
        owner: &connections.owner(&session)?,
        server: &server(&session),
        database: &database,
    })
    .await?;

    Ok(inertia::render(
        "Designer/Index",
        props! {
            nav => json!({ "database": database }),
            schema => schema.map(str::to_owned),
            diagram => drawn,
            positions,
        },
    ))
}
