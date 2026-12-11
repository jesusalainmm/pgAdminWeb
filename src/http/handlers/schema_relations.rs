use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::catalog::Kind;
use pg_engine::relations::{self, MAX_BATCH, Target};

use crate::connections::{Connections, identifier};
use crate::http::postgres::{confirmation, refused};
use crate::http::toast;

#[laravel::input]
pub struct DropObject {
    /// `tables`, `views`, `materialized-views`, `foreign-tables` or `sequences`.
    #[validate(required, max_length(30), label = "tipo")]
    pub kind: String,
    #[validate(required, max_length(255), label = "nombre")]
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct DropForm {
    #[serde(default)]
    pub objects: Vec<DropObject>,
    /// The object's name for one, `eliminar` for several: dropping them can't be undone.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Drop what depends on them too, instead of refusing while anything does.
    #[serde(default)]
    pub cascade: bool,
}

/// Drops tables, views and sequences together, all of them or none.
pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Valid(form): Valid<DropForm>,
) -> laravel::Result<Redirect> {
    identifier(&schema)?;

    if form.objects.is_empty() || form.objects.len() > MAX_BATCH {
        invalid!(confirm => "Elige entre 1 y 500 objetos.");
    }

    let mut targets = Vec::with_capacity(form.objects.len());

    for object in &form.objects {
        match object.kind.parse::<Kind>() {
            Ok(kind) if kind.is_relation() => targets.push(Target {
                kind,
                name: object.name.clone(),
            }),
            _ => invalid!(confirm => "Uno de los objetos no es una tabla, vista o secuencia."),
        }
    }

    let names: Vec<String> = targets.iter().map(|target| target.name.clone()).collect();

    if form.confirm != confirmation(&names, "eliminar") {
        invalid!(confirm => "El texto de confirmación no coincide.");
    }

    let client = connections.database_client(&session, &database).await?;

    relations::remove(&client, &schema, &targets, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&match names.as_slice() {
        [only] => format!("«{only}» eliminado."),
        many => format!("{} objetos eliminados.", many.len()),
    })?;

    Ok(Redirect::back())
}
