use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::catalog;
use pg_engine::server::extensions::{self, NewExtension};

use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::toast;

/// Extensions belong to a database, so every request says which one it means. It defaults to the login's own.
#[laravel::query]
pub struct Scope {
    database: Option<String>,
}

impl Scope {
    fn database(&self, default: &str) -> String {
        filled(&self.database).unwrap_or_else(|| default.to_owned())
    }
}

pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Query(scope): Query<Scope>,
) -> laravel::Result<Page> {
    let active = connections.current(&session).await?;
    let database = scope.database(active.default_database());
    let client = connections.database_client(&session, &database).await?;
    let schemas: Vec<String> = catalog::schemas(&client)
        .await?
        .into_iter()
        .filter(|schema| !schema.system)
        .map(|schema| schema.name)
        .collect();

    Ok(inertia::render(
        "Extensions/Index",
        props! {
            database,
            databases => catalog::databases(&client).await?,
            schemas,
            extensions => extensions::list(&client).await?,
        },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct NewExtensionForm {
    #[validate(required, max_length(63), label = "extensión")]
    pub name: String,
    #[validate(max_length(63), label = "esquema")]
    pub schema: Option<String>,
    #[validate(max_length(63), label = "versión")]
    pub version: Option<String>,
    #[serde(default)]
    pub cascade: bool,
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Query(scope): Query<Scope>,
    Valid(form): Valid<NewExtensionForm>,
) -> laravel::Result<Redirect> {
    let active = connections.current(&session).await?;
    let client = connections
        .database_client(&session, &scope.database(active.default_database()))
        .await?;
    let name = form.name.trim().to_owned();

    extensions::create(
        &client,
        &NewExtension {
            name: name.clone(),
            schema: filled(&form.schema),
            version: filled(&form.version),
            cascade: form.cascade,
        },
    )
    .await
    .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Extensión «{name}» instalada."))?;

    Ok(Redirect::back())
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params(name): Params<String>,
    Query(scope): Query<Scope>,
) -> laravel::Result<Redirect> {
    identifier(&name)?;

    let active = connections.current(&session).await?;
    let client = connections
        .database_client(&session, &scope.database(active.default_database()))
        .await?;

    extensions::update(&client, &name)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Extensión «{name}» actualizada."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyExtensionForm {
    /// The extension's name, typed again: removing it drops what it created.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params(name): Params<String>,
    Query(scope): Query<Scope>,
    Valid(form): Valid<DestroyExtensionForm>,
) -> laravel::Result<Redirect> {
    identifier(&name)?;

    if form.confirm != name {
        invalid!(confirm => "Escribe el nombre exacto de la extensión para confirmar.");
    }

    let active = connections.current(&session).await?;
    let client = connections
        .database_client(&session, &scope.database(active.default_database()))
        .await?;

    extensions::remove(&client, &name)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Extensión «{name}» eliminada."))?;

    Ok(Redirect::back())
}
