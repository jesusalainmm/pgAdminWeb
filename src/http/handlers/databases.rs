use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::schemas;
use pg_engine::server::databases::{self as server_databases, LocaleProvider, NewDatabase};
use pg_engine::server::roles;
use serde_json::json;

use super::home;
use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::toast;
use crate::http::urls;

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let details = server_databases::get(&client, &database)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    Ok(inertia::render(
        "Databases/Show",
        props! {
            nav => json!({ "database": database }),
            details,
            schemas => schemas::list(&client).await?,
            owners => roles::names(&client).await?,
        },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct NewDatabaseForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(max_length(63), label = "propietario")]
    pub owner: Option<String>,
    #[validate(max_length(63), label = "plantilla")]
    pub template: Option<String>,
    #[validate(max_length(63), label = "codificación")]
    pub encoding: Option<String>,
    #[validate(max_length(20), label = "proveedor de locale")]
    pub locale_provider: Option<String>,
    #[validate(max_length(100), label = "collation")]
    pub collation: Option<String>,
    #[validate(max_length(100), label = "ctype")]
    pub ctype: Option<String>,
    #[validate(max_length(100), label = "locale")]
    pub locale: Option<String>,
    #[validate(max_length(63), label = "tablespace")]
    pub tablespace: Option<String>,
    #[validate(min_value(-1), max_value(1000000), label = "límite de conexiones")]
    pub connection_limit: Option<i32>,
}

impl NewDatabaseForm {
    fn spec(&self) -> laravel::Result<NewDatabase> {
        let locale_provider = match filled(&self.locale_provider) {
            None => None,
            Some(name) => match LocaleProvider::parse(&name) {
                Some(provider) => Some(provider),
                None => invalid!(locale_provider => "Elige libc, icu o builtin."),
            },
        };

        Ok(NewDatabase {
            name: self.name.trim().to_owned(),
            owner: filled(&self.owner),
            template: filled(&self.template),
            encoding: filled(&self.encoding),
            locale_provider,
            collation: filled(&self.collation),
            ctype: filled(&self.ctype),
            locale: filled(&self.locale),
            tablespace: filled(&self.tablespace),
            connection_limit: self.connection_limit,
        })
    }
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Valid(form): Valid<NewDatabaseForm>,
) -> laravel::Result<Redirect> {
    let spec = form.spec()?;
    let client = connections.current(&session).await?.client(None).await?;

    server_databases::create(&client, &spec)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Base de datos «{}» creada.", spec.name))?;

    Ok(redirect!(home::show))
}

#[laravel::input]
#[validate(anyone)]
pub struct DatabaseForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    /// Left out, the owner stays as it is.
    #[validate(max_length(63), label = "propietario")]
    pub owner: Option<String>,
    /// Blank removes the comment.
    #[validate(max_length(2000), label = "comentario")]
    pub comment: Option<String>,
}

/// Renames, gives away and comments one database: whatever of the three differs from what it is now.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<DatabaseForm>,
) -> laravel::Result<Redirect> {
    identifier(&database)?;

    let new_name = form.name.trim().to_owned();
    let active = connections.current(&session).await?;

    // All three statements run from the login's own database: a session can't rename the one it is on.
    let client = active.client(None).await?;
    let current = server_databases::get(&client, &database)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let renaming = new_name != database;

    if renaming && database == active.default_database() {
        invalid!(name => "Es la base de datos con la que esta sesión inició: PostgreSQL no puede renombrarla mientras la usas.");
    }

    let comment = filled(&form.comment);

    if comment != current.comment {
        server_databases::set_comment(&client, &database, comment.as_deref())
            .await
            .map_err(|error| refused(error, "form"))?;
    }

    if let Some(owner) = filled(&form.owner).filter(|owner| *owner != current.owner) {
        server_databases::set_owner(&client, &database, &owner)
            .await
            .map_err(|error| refused(error, "owner"))?;
    }

    if renaming {
        // Our own pooled connections would count as sessions in the way.
        active.release_database(&database);

        server_databases::rename(&client, &database, &new_name)
            .await
            .map_err(|error| refused(error, "name"))?;
    }

    toast::success(&format!("Base de datos «{new_name}» actualizada."))?;

    Ok(Redirect::to(urls::database(&new_name)))
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyDatabaseForm {
    /// The database's name, typed again: dropping one can't be undone.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Disconnect the other sessions instead of refusing while there are any.
    #[serde(default)]
    pub force: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<DestroyDatabaseForm>,
) -> laravel::Result<Redirect> {
    identifier(&database)?;

    if form.confirm != database {
        invalid!(confirm => "Escribe el nombre exacto de la base de datos para confirmar.");
    }

    let active = connections.current(&session).await?;

    if database == active.default_database() {
        invalid!(confirm => "Es la base de datos con la que esta sesión inició: PostgreSQL no puede eliminarla mientras la usas.");
    }

    let client = active.client(None).await?;

    // Our own pooled connections would count as sessions in the way.
    active.release_database(&database);

    server_databases::remove(&client, &database, form.force)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Base de datos «{database}» eliminada."))?;

    Ok(redirect!(home::show))
}
