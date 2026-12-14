use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::Client;
use pg_engine::objects::Changes;
use pg_engine::objects::types::{self, Attribute, NewDomain, TypeDetail};
use pg_engine::server::roles;
use serde_json::json;

use super::routines::{oid, own_schemas};
use crate::connections::{Connections, identifier};
use crate::http::postgres::{filled, refused};
use crate::http::{toast, urls};

const PAGE_SIZE: i64 = 50;

#[laravel::query]
pub struct Browsing {
    schema: Option<String>,
    filter: Option<String>,
    #[default = 1]
    page: i64,
}

pub(super) async fn find(client: &Client, value: &str) -> laravel::Result<TypeDetail> {
    types::get(client, oid(value)?)
        .await?
        .ok_or_else(|| laravel::abort(404))
}

/// The enums, composite types, domains and ranges of a database.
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
    let types = types::list(
        &client,
        schema.as_deref(),
        filter.as_deref(),
        (page - 1).saturating_mul(PAGE_SIZE),
        PAGE_SIZE,
    )
    .await?;

    Ok(inertia::render(
        "Types/Index",
        props! {
            nav => json!({ "database": database }),
            types,
            query => json!({ "schema": schema, "filter": filter, "page": page, "pageSize": PAGE_SIZE }),
            schemas => own_schemas(&client).await?,
        },
    ))
}

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;
    let data_type = find(&client, &data_type).await?;

    Ok(inertia::render(
        "Types/Show",
        props! {
            nav => json!({ "database": database }),
            data_type,
            schemas => own_schemas(&client).await?,
            roles => roles::names(&client).await?,
        },
    ))
}

#[laravel::input]
pub struct AttributeForm {
    pub name: Option<String>,
    pub data_type: Option<String>,
}

impl AttributeForm {
    pub(super) fn attribute(&self) -> Attribute {
        Attribute {
            name: filled(&self.name).unwrap_or_default(),
            data_type: filled(&self.data_type).unwrap_or_default(),
        }
    }
}

#[laravel::input]
#[validate(anyone)]
pub struct NewTypeForm {
    /// `enum`, `composite` or `domain`.
    #[validate(required, max_length(20), label = "clase")]
    pub kind: String,
    #[validate(required, max_length(63), label = "esquema")]
    pub schema: String,
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    /// The labels of an enum, in order.
    #[serde(default)]
    pub labels: Vec<Option<String>>,
    /// The attributes of a composite type.
    #[serde(default)]
    pub attributes: Vec<AttributeForm>,
    /// The type a domain is built on.
    pub base_type: Option<String>,
    #[serde(default)]
    pub not_null: bool,
    pub default: Option<String>,
    /// The condition of a domain, which calls the value `VALUE`.
    pub check: Option<String>,
}

/// Creates a type or a domain and opens it.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<NewTypeForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let schema = identifier(form.schema.trim())?;
    let name = form.name.trim().to_owned();
    let created = match form.kind.as_str() {
        "enum" => {
            let labels: Vec<String> = form.labels.iter().filter_map(filled).collect();

            types::create_enum(&mut client, schema, &name, &labels).await
        }
        "composite" => {
            let attributes: Vec<Attribute> = form.attributes.iter().map(AttributeForm::attribute).collect();

            types::create_composite(&mut client, schema, &name, &attributes).await
        }
        "domain" => {
            let domain = NewDomain {
                base_type: filled(&form.base_type).unwrap_or_default(),
                not_null: form.not_null,
                default: filled(&form.default),
                check: filled(&form.check),
            };

            types::create_domain(&mut client, schema, &name, &domain).await
        }
        _ => return Err(laravel::abort(400)),
    };

    created.map_err(|error| refused(error, "form"))?;
    toast::success(&format!("«{name}» creado."))?;

    let new = types::list(&client, Some(schema), Some(&name), 0, 50)
        .await?
        .items
        .into_iter()
        .find(|item| item.name == name);

    Ok(Redirect::to(match new {
        Some(item) => urls::data_type(&database, item.oid),
        None => urls::types(&database),
    }))
}

#[laravel::input]
#[validate(anyone)]
pub struct TypeForm {
    #[validate(required, max_length(63), label = "nombre")]
    pub name: String,
    #[validate(max_length(63), label = "esquema")]
    pub schema: Option<String>,
    #[validate(max_length(63), label = "propietario")]
    pub owner: Option<String>,
    #[validate(max_length(2000), label = "comentario")]
    pub comment: Option<String>,
}

/// Renames, moves, gives away and comments a type.
pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<TypeForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let current = find(&client, &data_type).await?.summary;
    let name = form.name.trim().to_owned();
    let comment = filled(&form.comment);
    let changes = Changes {
        comment: (comment != current.comment).then_some(comment),
        owner: filled(&form.owner).filter(|owner| *owner != current.owner),
        name: (name != current.name).then(|| name.clone()),
        schema: filled(&form.schema).filter(|schema| *schema != current.schema),
    };

    types::alter(&mut client, current.oid, &changes)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("«{name}» actualizado."))?;

    Ok(Redirect::to(urls::data_type(&database, current.oid)))
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyTypeForm {
    /// The type's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    /// Drops the columns and functions that use it too.
    #[serde(default)]
    pub cascade: bool,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, data_type)): Params<(String, String)>,
    Valid(form): Valid<DestroyTypeForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;
    let current = find(&client, &data_type).await?.summary;

    if form.confirm != current.name {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    if matches!(current.schema.as_str(), "pg_catalog" | "information_schema") {
        invalid!(confirm => "Un objeto de un esquema del sistema no se puede eliminar.");
    }

    types::remove(&mut client, current.oid, form.cascade)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("«{}» eliminado.", current.name))?;

    Ok(Redirect::to(urls::types(&database)))
}
