use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::foreign;
use pg_engine::server::roles;
use serde::Deserialize;
use serde_json::json;

use super::routines::own_schemas;
use crate::connections::Connections;
use crate::http::postgres::refused;
use crate::http::toast;

/// Data that lives elsewhere: the wrappers installed, the servers and who connects to them.
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let overview = foreign::overview(&client).await?;

    Ok(inertia::render(
        "Foreign/Index",
        props! {
            nav => json!({ "database": database }),
            wrappers => overview.wrappers,
            servers => overview.servers,
            roles => roles::names(&client).await?,
            schemas => own_schemas(&client).await?,
        },
    ))
}

#[derive(Deserialize)]
struct OptionInput {
    name: String,
    #[serde(default)]
    value: String,
}

/// The options of a server or a mapping, from the JSON field they travel in so that their values stay exact
/// (a password may begin with a space).
pub(super) fn options(text: &Option<String>) -> laravel::Result<Vec<(String, String)>> {
    let Some(text) = text.as_deref().filter(|text| !text.is_empty()) else {
        return Ok(Vec::new());
    };
    let input: Vec<OptionInput> = serde_json::from_str(text).map_err(|_| laravel::abort(400))?;

    Ok(input
        .into_iter()
        .map(|option| (option.name.trim().to_owned(), option.value))
        .filter(|(name, _)| !name.is_empty())
        .collect())
}

#[laravel::input]
#[validate(anyone)]
pub struct NewServerForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(required, max_length(63), label = "envoltorio")]
    pub wrapper: String,
    /// A JSON array of `{name, value}`.
    #[validate(max_length(100000), label = "opciones")]
    pub payload: Option<String>,
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<NewServerForm>,
) -> laravel::Result<Redirect> {
    let options = options(&form.payload)?;
    let name = form.name.trim();
    let mut client = connections.database_client(&session, &database).await?;

    foreign::create_server(&mut client, name, &form.wrapper, &options)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Servidor «{name}» creado."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyServerForm {
    /// The server's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Drops its mappings and foreign tables too.
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, server)): Params<(String, String)>,
    Valid(form): Valid<DestroyServerForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != server {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    foreign::drop_server(&mut client, &server, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Servidor «{server}» eliminado."))?;

    Ok(Redirect::back())
}
