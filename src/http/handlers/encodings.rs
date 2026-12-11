use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::server::encodings;

use crate::connections::Connections;

const PER_PAGE: i64 = 50;

#[laravel::query]
pub struct Paging {
    /// Only the collations whose name contains this text.
    filter: Option<String>,
    #[default = 1]
    page: i64,
}

/// The server's encodings, and its collations a page at a time.
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Query(paging): Query<Paging>,
) -> laravel::Result<Page> {
    let client = connections.current(&session).await?.client(None).await?;
    let page = paging.page.max(1);
    let filter = paging.filter.unwrap_or_default();
    let collations = encodings::collations(&client, Some(filter.trim()), (page - 1) * PER_PAGE, PER_PAGE).await?;

    Ok(inertia::render(
        "Encodings/Index",
        props! {
            encodings => encodings::list(&client).await?,
            collations,
            filter,
            page,
            per_page => PER_PAGE,
        },
    ))
}
