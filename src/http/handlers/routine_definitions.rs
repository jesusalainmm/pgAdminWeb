use laravel::prelude::*;
use pg_engine::objects::routines;

use super::routines::{DefinitionForm, find};
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::{toast, urls};

/// Saves the definition of a routine. A text that changes its name or its arguments writes another routine and
/// leaves this one as it was, as `CREATE OR REPLACE` does: the answer says so and opens the new one.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, routine)): Params<(String, String)>,
    Valid(form): Valid<DefinitionForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let current = find(&client, &routine).await?;
    let written = routines::save(&mut client, &form.definition)
        .await
        .map_err(|error| refused(error, "definition"))?;

    match written {
        Some(oid) if oid != current.summary.oid => {
            toast::success("Se creó una rutina nueva: la anterior sigue como estaba.")?;

            Ok(Redirect::to(urls::routine(&database, oid)))
        }
        _ => {
            toast::success("Definición guardada.")?;

            Ok(Redirect::to(urls::routine(&database, current.summary.oid)))
        }
    }
}
