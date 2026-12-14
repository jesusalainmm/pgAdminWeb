use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::catalog::{self, RelationInfo};
use pg_engine::design::indexes;
use pg_engine::objects::{partitions, policies, triggers, views};
use pg_engine::operations::{self, Changes};
use pg_engine::relations::{self, Target};
use pg_engine::server::roles;
use pg_engine::structure;
use pg_engine::{Client, schemas};
use serde_json::json;

use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::{toast, urls};

/// The relation the address names. `kind` is in the URL so links read `/tables/users`, and a name that is not
/// of that kind is a 404, as is one that doesn't exist.
pub async fn find(client: &Client, schema: &str, kind: &str, name: &str) -> laravel::Result<RelationInfo> {
    catalog::relation(client, identifier(schema)?, identifier(name)?)
        .await?
        .filter(|relation| relation.kind.as_str() == kind)
        .ok_or_else(|| laravel::abort(404))
}

/// A table, for what only a table has: its structure is changed from its page, not a view's or a sequence's.
pub async fn find_table(client: &Client, schema: &str, kind: &str, name: &str) -> laravel::Result<RelationInfo> {
    laravel::abort_unless(kind == "tables", 404)?;

    find(client, schema, kind, name).await
}

/// Columns, indexes, constraints and triggers of a table, view, materialized view, foreign table or sequence, with
/// the query of a view and the row security and partitions of a table.
pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let relation = find(&client, &schema, &kind, &name).await?;
    let structure = structure::get(&client, &schema, &name)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let table = kind == "tables";
    // What the "new index" dialog offers; only tables can be altered from here.
    let index_methods = if table {
        indexes::methods(&client).await?
    } else {
        Vec::new()
    };
    let view = if matches!(kind.as_str(), "views" | "materialized-views") {
        views::get(&client, &schema, &name).await?
    } else {
        None
    };
    let security = if table {
        policies::get(&client, &schema, &name).await?
    } else {
        None
    };
    let partitioning = if table {
        partitions::get(&client, &schema, &name).await?
    } else {
        None
    };
    // Who a policy can name.
    let roles = if table {
        roles::names(&client).await?
    } else {
        Vec::new()
    };
    let trigger_functions = if matches!(kind.as_str(), "tables" | "views" | "foreign-tables") {
        triggers::functions(&client).await?
    } else {
        Vec::new()
    };

    Ok(inertia::render(
        "Relations/Show",
        props! {
            nav => json!({ "database": database, "schema": schema, "kind": kind, "object": name }),
            relation,
            structure,
            index_methods,
            view,
            security,
            partitioning,
            roles,
            trigger_functions,
        },
    ))
}

#[laravel::input]
#[validate(anyone)]
pub struct RelationForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    /// The schema to move it to. Left out, it stays where it is.
    #[validate(max_length(63), label = "esquema")]
    pub schema: Option<String>,
    /// Left out, the owner stays as it is.
    #[validate(max_length(63), label = "propietario")]
    pub owner: Option<String>,
    /// Blank removes the comment.
    #[validate(max_length(2000), label = "comentario")]
    pub comment: Option<String>,
}

/// Renames, moves, gives away and comments one relation: whatever of the four differs from what it is now, all
/// in one transaction.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<RelationForm>,
) -> laravel::Result<Redirect> {
    let client = connections.database_client(&session, &database).await?;
    let current = find(&client, &schema, &kind, &name).await?;
    let new_name = form.name.trim().to_owned();
    let new_schema = filled(&form.schema).unwrap_or_else(|| schema.clone());
    let comment = filled(&form.comment);
    let changes = Changes {
        comment: (comment != current.comment).then_some(comment),
        owner: filled(&form.owner).filter(|owner| *owner != current.owner),
        name: (new_name != name).then(|| new_name.clone()),
        schema: (new_schema != schema).then(|| new_schema.clone()),
    };

    operations::alter(&client, current.kind, &schema, &name, &changes)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("«{new_name}» actualizado."))?;

    Ok(Redirect::to(format!(
        "{}/operations",
        urls::relation(&database, &new_schema, &kind, &new_name)
    )))
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyRelationForm {
    /// The relation's name, typed again: dropping it can't be undone.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Drop what depends on it too, instead of refusing while anything does.
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<DestroyRelationForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != name {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let client = connections.database_client(&session, &database).await?;
    let current = find(&client, &schema, &kind, &name).await?;

    // Dropping a schema's system objects isn't a thing the page offers, but the address could ask.
    if schemas::get(&client, identifier(&schema)?)
        .await?
        .is_some_and(|details| details.system)
    {
        invalid!(confirm => "Un objeto de un esquema del sistema no se puede eliminar.");
    }

    relations::remove(
        &client,
        &schema,
        &[Target {
            kind: current.kind,
            name: name.clone(),
        }],
        form.cascade,
    )
    .await
    .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("«{name}» eliminado."))?;

    Ok(Redirect::to(urls::schema(&database, &schema)))
}
