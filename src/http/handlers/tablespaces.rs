use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::server::tablespaces;

use crate::connections::Connections;

pub async fn index(session: Session, connections: Inject<Connections>) -> laravel::Result<Page> {
    let client = connections.current(&session).await?.client(None).await?;

    Ok(inertia::render(
        "Tablespaces/Index",
        props! { tablespaces => tablespaces::list(&client).await? },
    ))
}
