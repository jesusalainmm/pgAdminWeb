use laravel::prelude::*;
use pg_engine::foreign;

use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct ImportForm {
    /// The schema on the other server.
    #[validate(required, max_length(63), label = "esquema remoto")]
    pub remote: String,
    /// Where the foreign tables are created.
    #[validate(required, max_length(63), label = "esquema de destino")]
    pub local: String,
    /// Only these tables. None means every one.
    #[serde(default)]
    pub only: Vec<String>,
}

/// Creates a foreign table for each table of a schema of the server.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, server)): Params<(String, String)>,
    Valid(form): Valid<ImportForm>,
) -> laravel::Result<Redirect> {
    let only: Vec<String> = form
        .only
        .iter()
        .filter_map(|table| filled(&Some(table.clone())))
        .collect();
    let mut client = connections.database_client(&session, &database).await?;

    foreign::import_schema(&mut client, &server, form.remote.trim(), form.local.trim(), &only)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success("Tablas foráneas importadas.")?;

    Ok(Redirect::back())
}
