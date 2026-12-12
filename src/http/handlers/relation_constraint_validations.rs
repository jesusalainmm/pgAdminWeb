use laravel::prelude::*;
use pg_engine::design::constraints;

use super::relation_constraints::owned;
use super::relations::find_table;
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

/// Checks the rows against a constraint that was added `NOT VALID`.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name, constraint)): Params<(String, String, String, String, String)>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    find_table(&client, &schema, &kind, &name).await?;
    owned(&client, &schema, &name, &constraint).await?;

    constraints::validate(&mut client, &schema, &name, &constraint)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("La restricción «{constraint}» se cumple en todas las filas."))?;

    Ok(Redirect::back())
}
