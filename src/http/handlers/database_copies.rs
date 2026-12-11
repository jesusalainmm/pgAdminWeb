use laravel::prelude::*;
use pg_engine::server::databases::{self as server_databases, NewDatabase};

use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::{toast, urls};

#[laravel::input]
#[validate(anyone)]
pub struct CopyForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(max_length(63), label = "propietario")]
    pub owner: Option<String>,
}

/// A new database that starts as a copy of this one, through `CREATE DATABASE ... TEMPLATE`.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<CopyForm>,
) -> laravel::Result<Redirect> {
    identifier(&database)?;

    let active = connections.current(&session).await?;
    let client = active.client(None).await?;
    let spec = NewDatabase {
        name: form.name.trim().to_owned(),
        owner: filled(&form.owner),
        template: Some(database.clone()),
        ..NewDatabase::default()
    };

    // PostgreSQL copies only a database nobody is connected to, and our pool of it counts as somebody.
    active.release_database(&database);

    server_databases::create(&client, &spec)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!(
        "Base de datos «{}» creada como copia de «{database}».",
        spec.name
    ))?;

    Ok(Redirect::to(urls::database(&spec.name)))
}
