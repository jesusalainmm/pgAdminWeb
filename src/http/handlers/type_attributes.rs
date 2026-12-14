use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::objects::types;

use super::routines::oid;
use super::types::AttributeForm;
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

/// Adds an attribute to a composite type.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<NewAttributeForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let attribute = AttributeForm {
        name: Some(form.name),
        data_type: Some(form.data_type),
    }
    .attribute();

    types::add_attribute(&mut client, oid(&data_type)?, &attribute)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success("Atributo añadido.")?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct NewAttributeForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(required, max_length(200), label = "tipo")]
    pub data_type: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyAttributeForm {
    #[validate(required, label = "atributo")]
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
    Valid(form): Valid<DestroyAttributeForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != form.name {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    types::drop_attribute(&mut client, oid(&data_type)?, &form.name, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Atributo «{}» eliminado.", form.name))?;

    Ok(Redirect::back())
}
