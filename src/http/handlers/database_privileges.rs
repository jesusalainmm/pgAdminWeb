use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use pg_engine::privileges::{self, Target};
use pg_engine::server::roles;
use serde_json::json;

use crate::connections::Connections;
use crate::http::grants::{self, GrantsForm};
use crate::http::toast;

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let privileges = privileges::list(&client, Target::Database(&database))
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok(inertia::render(
        "Databases/Privileges",
        props! {
            nav => json!({ "database": database }),
            privileges,
            roles => roles::names(&client).await?,
        },
    ))
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<GrantsForm>,
) -> laravel::Result<Redirect> {
    let client = connections.database_client(&session, &database).await?;

    grants::apply(&client, Target::Database(&database), &form).await?;

    toast::success(&format!("Privilegios de «{}» actualizados.", form.grantee.trim()))?;

    Ok(Redirect::back())
}
