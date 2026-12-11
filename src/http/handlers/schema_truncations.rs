use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::relations::{self, MAX_BATCH, TruncateOptions};

use crate::connections::{Connections, identifier};
use crate::http::postgres::{confirmation, refused};
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct TruncateForm {
    #[serde(default)]
    pub tables: Vec<String>,
    /// The table's name for one, `vaciar` for several: emptying them can't be undone.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Sequences owned by the tables start over.
    #[serde(default)]
    pub restart_identity: bool,
    /// Also empties the tables that reference these, instead of refusing.
    #[serde(default)]
    pub cascade: bool,
}

/// Empties tables, all of them or none.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Valid(form): Valid<TruncateForm>,
) -> laravel::Result<Redirect> {
    identifier(&schema)?;

    if form.tables.is_empty() || form.tables.len() > MAX_BATCH {
        invalid!(confirm => "Elige entre 1 y 500 tablas.");
    }

    if form.confirm != confirmation(&form.tables, "vaciar") {
        invalid!(confirm => "El texto de confirmación no coincide.");
    }

    let client = connections.database_client(&session, &database).await?;
    let options = TruncateOptions {
        restart_identity: form.restart_identity,
        cascade: form.cascade,
    };

    relations::truncate(&client, &schema, &form.tables, options)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&match form.tables.as_slice() {
        [only] => format!("Tabla «{only}» vaciada."),
        many => format!("{} tablas vaciadas.", many.len()),
    })?;

    Ok(Redirect::back())
}
