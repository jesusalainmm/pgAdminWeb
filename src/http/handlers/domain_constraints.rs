use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::objects::types;

use super::routines::oid;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct NewCheckForm {
    #[validate(max_length(63), label = "nombre")]
    pub name: Option<String>,
    /// The condition, which calls the value `VALUE`.
    #[validate(required, max_length(2000), label = "condición")]
    pub check: String,
    /// Leaves the values already stored unchecked.
    #[serde(default)]
    pub not_valid: bool,
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<NewCheckForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    types::add_check(
        &mut client,
        oid(&data_type)?,
        filled(&form.name).as_deref(),
        &form.check,
        form.not_valid,
    )
    .await
    .map_err(|error| refused(error, "form"))?;

    toast::success("Restricción añadida.")?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct ValidateCheckForm {
    #[validate(required, label = "restricción")]
    pub name: String,
}

/// Checks the stored values against a constraint added `NOT VALID`.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<ValidateCheckForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    types::validate_check(&mut client, oid(&data_type)?, &form.name)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Restricción «{}» validada.", form.name))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyCheckForm {
    #[validate(required, label = "restricción")]
    pub name: String,
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<DestroyCheckForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != form.name {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    types::drop_check(&mut client, oid(&data_type)?, &form.name, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Restricción «{}» eliminada.", form.name))?;

    Ok(Redirect::back())
}
