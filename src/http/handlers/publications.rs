use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::replication::{self, Members, Operations, TableName};
use serde_json::json;

use super::routines::own_schemas;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

/// Logical replication of a database: what it publishes and what it subscribes to.
pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
) -> laravel::Result<Page> {
    let client = connections.database_client(&session, &database).await?;

    Ok(inertia::render(
        "Replication/Index",
        props! {
            nav => json!({ "database": database }),
            publications => replication::publications(&client).await?,
            subscriptions => replication::subscriptions(&client).await?,
            tables => replication::publishable(&client).await?,
            schemas => own_schemas(&client).await?,
        },
    ))
}

#[laravel::input]
pub struct MemberForm {
    pub schema: Option<String>,
    pub name: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct PublicationForm {
    /// Only read when the publication is created: it can't be renamed here.
    #[validate(max_length(63), label = "nombre")]
    pub name: Option<String>,
    #[serde(default)]
    pub all_tables: bool,
    #[serde(default)]
    pub tables: Vec<MemberForm>,
    #[serde(default)]
    pub schemas: Vec<String>,
    #[serde(default)]
    pub insert: bool,
    #[serde(default)]
    pub update: bool,
    #[serde(default)]
    pub delete: bool,
    #[serde(default)]
    pub truncate: bool,
    #[serde(default)]
    pub via_root: bool,
}

impl PublicationForm {
    fn members(&self) -> Members {
        Members {
            tables: self
                .tables
                .iter()
                .filter_map(|table| {
                    Some(TableName {
                        schema: filled(&table.schema)?,
                        name: filled(&table.name)?,
                    })
                })
                .collect(),
            schemas: self.schemas.clone(),
        }
    }

    fn operations(&self) -> Operations {
        Operations {
            insert: self.insert,
            update: self.update,
            delete: self.delete,
            truncate: self.truncate,
            via_root: self.via_root,
        }
    }
}

pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params(database): Params<String>,
    Valid(form): Valid<PublicationForm>,
) -> laravel::Result<Redirect> {
    let Some(name) = filled(&form.name) else {
        invalid!(name => "Escribe el nombre de la publicación.");
    };
    let mut client = connections.database_client(&session, &database).await?;

    replication::create_publication(&mut client, &name, form.all_tables, &form.members(), form.operations())
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Publicación «{name}» creada."))?;

    Ok(Redirect::back())
}

pub async fn update(
    session: Session,
    connections: Inject<Connections>,
    Params((database, publication)): Params<(String, String)>,
    Valid(form): Valid<PublicationForm>,
) -> laravel::Result<Redirect> {
    let mut client = connections.database_client(&session, &database).await?;

    replication::alter_publication(&mut client, &publication, &form.members(), form.operations())
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("Publicación «{publication}» actualizada."))?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DestroyPublicationForm {
    /// The publication's name, typed again.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
}

pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, publication)): Params<(String, String)>,
    Valid(form): Valid<DestroyPublicationForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != publication {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;

    replication::drop_publication(&mut client, &publication)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("Publicación «{publication}» eliminada."))?;

    Ok(Redirect::back())
}
