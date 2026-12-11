use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::server::databases;

use crate::connections::Connections;

/// The server's page: who is connected, and its databases.
pub async fn show(session: Session, connections: Inject<Connections>) -> laravel::Result<Page> {
    let active = connections.current(&session).await?;
    let client = active.client(None).await?;
    let list = databases::list(&client).await?;
    let options = databases::options(&client).await?;

    Ok(inertia::render(
        "Home",
        props! { server => active.info().as_ref(), databases => list, options },
    ))
}
