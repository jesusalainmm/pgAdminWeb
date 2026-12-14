use laravel::prelude::*;
use pg_engine::objects::types;

use super::routines::oid;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct NewValueForm {
    #[validate(required, max_length(63), label = "valor")]
    pub value: String,
    /// The label it goes before. Left out, it goes at the end.
    #[validate(max_length(63), label = "anterior a")]
    pub before: Option<String>,
}

/// Adds a label to an enum. PostgreSQL has no way of removing one.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<NewValueForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    types::add_value(
        &mut client,
        oid(&data_type)?,
        form.value.trim(),
        filled(&form.before).as_deref(),
    )
    .await
    .map_err(|error| refused(error, "value"))?;

    toast::success("Valor añadido.")?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct RenameValueForm {
    #[validate(required, label = "valor")]
    pub from: String,
    #[validate(required, max_length(63), label = "nombre nuevo")]
    pub to: String,
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<RenameValueForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    types::rename_value(&mut client, oid(&data_type)?, &form.from, form.to.trim())
        .await
        .map_err(|error| refused(error, "to"))?;

    toast::success("Valor renombrado.")?;

    Ok(Redirect::back())
}
