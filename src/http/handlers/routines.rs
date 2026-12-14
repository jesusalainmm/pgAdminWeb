use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::objects::Changes;
use pg_engine::objects::routines::{self, Routine};
use pg_engine::server::roles;
use pg_engine::{Client, catalog};
use serde_json::json;

use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::{toast, urls};

const PAGE_SIZE: i64 = 50;

#[laravel::query]
pub struct Browsing {
    /// Only the routines of this schema.
    schema: Option<String>,
    /// Only those whose name contains this text.
    filter: Option<String>,
    #[default = 1]
    page: i64,
}

/// The schemas a person can put something in: the system's own are left out.
pub(super) async fn own_schemas(client: &Client) -> laravel::Result<Vec<String>> {
    Ok(catalog::schemas(client)
        .await?
        .into_iter()
        .filter(|schema| !schema.system)
        .map(|schema| schema.name)
        .collect())
}

/// The number an object is named by in the address.
pub(super) fn oid(value: &str) -> laravel::Result<u32> {
    value.parse().map_err(|_| laravel::abort(404))
}

pub(super) async fn find(client: &Client, value: &str) -> laravel::Result<Routine> {
    routines::get(client, oid(value)?)
        .await?
        .ok_or_else(|| laravel::abort(404))
}

/// The functions and procedures of a database.
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Query(browsing): Query<Browsing>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let schema = filled(&browsing.schema);
    let filter = filled(&browsing.filter);
    let page = browsing.page.max(1);
    let routines = routines::list(
        &client,
        schema.as_deref(),
        filter.as_deref(),
        (page - 1).saturating_mul(PAGE_SIZE),
        PAGE_SIZE,
    )
    .await?;

    Ok(inertia::render(
        "Routines/Index",
        props! {
            nav => json!({ "database": database }),
            routines,
            query => json!({ "schema": schema, "filter": filter, "page": page, "pageSize": PAGE_SIZE }),
            schemas => own_schemas(&client).await?,
        },
    ))
}

#[laravel::query]
pub struct Starting {
    schema: Option<String>,
    /// `function` or `procedure`.
    kind: Option<String>,
}

/// The page to write a new one, starting from a definition that already works.
pub async fn create(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Query(starting): Query<Starting>,
) -> laravel::Result<Page> {
    connections.on_database(&session, &database).await?;

    let schema = filled(&starting.schema).unwrap_or_else(|| "public".to_owned());
    let name = pg_engine::quote_qualified(identifier(&schema)?, "nueva_rutina")?;
    let template = if starting.kind.as_deref() == Some("procedure") {
        format!(
            "CREATE PROCEDURE {name}(valor integer)\nLANGUAGE plpgsql\nAS $$\nBEGIN\n    \
             RAISE NOTICE 'valor: %', valor;\nEND;\n$$"
        )
    } else {
        format!(
            "CREATE FUNCTION {name}(valor integer)\nRETURNS integer\nLANGUAGE plpgsql\nSTABLE\nAS $$\nBEGIN\n    \
             RETURN valor;\nEND;\n$$"
        )
    };

    Ok(inertia::render(
        "Routines/Show",
        props! {
            nav => json!({ "database": database }),
            routine => None::<Routine>,
            template => Some(template),
            schemas => Vec::<String>::new(),
            roles => Vec::<String>::new(),
        },
    ))
}

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, routine)): Params<(String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let routine = find(&client, &routine).await?;

    Ok(inertia::render(
        "Routines/Show",
        props! {
            nav => json!({ "database": database }),
            routine => Some(routine),
            template => None::<String>,
            schemas => own_schemas(&client).await?,
            roles => roles::names(&client).await?,
        },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct DefinitionForm {
    /// A `CREATE FUNCTION` or `CREATE PROCEDURE`.
    #[validate(required, label = "definición")]
    pub definition: String,
}

/// Creates a routine from its definition and opens it.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<DefinitionForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let written = routines::save(&mut client, &form.definition)
        .await
        .map_err(|error| refused(error, "definition"))?;

    toast::success("Rutina creada.")?;

    Ok(Redirect::to(match written {
        Some(oid) => urls::routine(&database, oid),
        None => urls::routines(&database),
    }))
}

#[laravel::input]
#[validate(anyone)]
pub struct RoutineForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(max_length(63), label = "esquema")]
    pub schema: Option<String>,
    #[validate(max_length(63), label = "propietario")]
    pub owner: Option<String>,
    /// Blank removes the comment.
    #[validate(max_length(2000), label = "comentario")]
    pub comment: Option<String>,
}

/// Renames, moves, gives away and comments a routine.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, routine)): Params<(String, String)>,
    Valid(form): Valid<RoutineForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let current = find(&client, &routine).await?;
    let name = form.name.trim().to_owned();
    let comment = filled(&form.comment);
    let changes = Changes {
        comment: (comment != current.comment).then_some(comment),
        owner: filled(&form.owner).filter(|owner| *owner != current.summary.owner),
        name: (name != current.summary.name).then(|| name.clone()),
        schema: filled(&form.schema).filter(|schema| *schema != current.summary.schema),
    };

    routines::alter(&mut client, current.summary.oid, &changes)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("«{name}» actualizada."))?;

    Ok(Redirect::to(urls::routine(&database, current.summary.oid)))
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyRoutineForm {
    /// The routine's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, routine)): Params<(String, String)>,
    Valid(form): Valid<DestroyRoutineForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let current = find(&client, &routine).await?;

    if form.confirm != current.summary.name {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    if matches!(current.summary.schema.as_str(), "pg_catalog" | "information_schema") {
        invalid!(confirm => "Un objeto de un esquema del sistema no se puede eliminar.");
    }

    routines::remove(&mut client, current.summary.oid, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("«{}» eliminada.", current.summary.name))?;

    Ok(Redirect::to(urls::routines(&database)))
}
