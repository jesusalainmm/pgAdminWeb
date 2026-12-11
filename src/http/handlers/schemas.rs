use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::catalog::{self, Kind};
use pg_engine::{relations, schemas};
use serde_json::json;

use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::{toast, urls};

/// How many tables, views and sequences one page of the structure lists.
const PAGE_SIZE: i64 = 50;

#[laravel::query]
pub struct Listing {
    /// Only this kind of object (`tables`, `views`…); anything else lists them all.
    kind: Option<String>,
    /// Only the objects whose name contains this text.
    filter: Option<String>,
    #[default = 1]
    page: i64,
}

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Query(listing): Query<Listing>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let details = schemas::get(&client, identifier(&schema)?)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let kind = filled(&listing.kind)
        .and_then(|kind| kind.parse::<Kind>().ok())
        .filter(|kind| kind.is_relation());
    let filter = filled(&listing.filter);
    let mut page = listing.page.max(1);
    let mut objects = relations::list(
        &client,
        &schema,
        kind,
        filter.as_deref(),
        (page - 1).saturating_mul(PAGE_SIZE),
        PAGE_SIZE,
    )
    .await?;

    // A page past the end, after a filter or a drop shortened the list, falls back to the last one.
    if objects.items.is_empty() && objects.total > 0 {
        page = (objects.total - 1) / PAGE_SIZE + 1;
        objects = relations::list(
            &client,
            &schema,
            kind,
            filter.as_deref(),
            (page - 1) * PAGE_SIZE,
            PAGE_SIZE,
        )
        .await?;
    }

    let counts = catalog::counts(&client, &schema).await?;

    Ok(inertia::render(
        "Schemas/Show",
        props! {
            nav => json!({ "database": database, "schema": schema }),
            details,
            counts,
            objects,
            query => json!({
                "kind": kind.map(Kind::as_str),
                "filter": filter,
                "page": page,
                "pageSize": PAGE_SIZE,
            }),
        },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct NewSchemaForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(max_length(63), label = "propietario")]
    pub owner: Option<String>,
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<NewSchemaForm>,
) -> laravel::Result<Redirect> {
    let client = connections.database_client(&session, &database).await?;
    let name = form.name.trim();

    schemas::create(&client, name, filled(&form.owner).as_deref())
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Esquema «{name}» creado."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct SchemaForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    /// Left out, the owner stays as it is.
    #[validate(max_length(63), label = "propietario")]
    pub owner: Option<String>,
    /// Blank removes the comment.
    #[validate(max_length(2000), label = "comentario")]
    pub comment: Option<String>,
}

/// Renames, gives away and comments one schema: whatever of the three differs from what it is now.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Valid(form): Valid<SchemaForm>,
) -> laravel::Result<Redirect> {
    let client = connections.database_client(&session, &database).await?;
    let current = schemas::get(&client, identifier(&schema)?)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let new_name = form.name.trim().to_owned();

    if current.system && new_name != schema {
        invalid!(name => "Un esquema del sistema no se puede renombrar.");
    }

    let comment = filled(&form.comment);

    if comment != current.comment {
        schemas::set_comment(&client, &schema, comment.as_deref())
            .await
            .map_err(|error| refused(error, "form"))?;
    }

    if let Some(owner) = filled(&form.owner).filter(|owner| *owner != current.owner) {
        schemas::set_owner(&client, &schema, &owner)
            .await
            .map_err(|error| refused(error, "owner"))?;
    }

    if new_name != schema {
        schemas::rename(&client, &schema, &new_name)
            .await
            .map_err(|error| refused(error, "name"))?;
    }

    toast::success(&format!("Esquema «{new_name}» actualizado."))?;

    Ok(Redirect::to(urls::schema(&database, &new_name)))
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroySchemaForm {
    /// The schema's name, typed again: dropping one can't be undone.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Drop what the schema holds too, instead of refusing while it holds anything.
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema)): Params<(String, String)>,
    Valid(form): Valid<DestroySchemaForm>,
) -> laravel::Result<Redirect> {
    let client = connections.database_client(&session, &database).await?;
    let current = schemas::get(&client, identifier(&schema)?)
        .await?
        .ok_or_else(|| laravel::abort(404))?;

    if form.confirm != schema {
        invalid!(confirm => "Escribe el nombre exacto del esquema para confirmar.");
    }

    if current.system {
        invalid!(confirm => "Un esquema del sistema no se puede eliminar.");
    }

    schemas::remove(&client, &schema, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Esquema «{schema}» eliminado."))?;

    Ok(Redirect::to(urls::database(&database)))
}
