use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::operations::{self, Maintenance};

use super::relations::find;
use crate::connections::Connections;
use crate::http::postgres::{filled, refused};
use crate::http::toast;

#[laravel::input]
#[validate(anyone)]
pub struct MaintenanceForm {
    /// `vacuum`, `analyze`, `reindex` or `cluster`.
    #[validate(required, max_length(20), label = "tarea")]
    pub task: String,
    /// `VACUUM FULL`: rewrites the table and locks it against everything meanwhile.
    #[serde(default)]
    pub full: bool,
    #[serde(default)]
    pub freeze: bool,
    /// `VACUUM ANALYZE`.
    #[serde(default)]
    pub analyze: bool,
    /// `REINDEX … CONCURRENTLY`: doesn't block writes, takes longer.
    #[serde(default)]
    pub concurrently: bool,
    /// The index `CLUSTER` orders the table by.
    #[validate(max_length(63), label = "índice")]
    pub index: Option<String>,
}

/// Runs one maintenance command on the relation.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<MaintenanceForm>,
) -> laravel::Result<Redirect> {
    let (task, label) = match form.task.as_str() {
        "vacuum" => (
            Maintenance::Vacuum {
                full: form.full,
                freeze: form.freeze,
                analyze: form.analyze,
            },
            "VACUUM",
        ),
        "analyze" => (Maintenance::Analyze, "ANALYZE"),
        "reindex" => (
            Maintenance::Reindex {
                concurrently: form.concurrently,
            },
            "REINDEX",
        ),
        "cluster" => match filled(&form.index) {
            Some(index) => (Maintenance::Cluster { index }, "CLUSTER"),
            None => invalid!(index => "Elige el índice por el que ordenar la tabla."),
        },
        _ => invalid!(task => "No conozco esa tarea de mantenimiento."),
    };

    let client = connections.database_client(&session, &database).await?;
    let relation = find(&client, &schema, &kind, &name).await?;

    operations::maintain(&client, relation.kind, &schema, &name, &task)
        .await
        .map_err(|error| refused(error, "form"))?;

    toast::success(&format!("{label} terminado en «{name}»."))?;

    Ok(Redirect::back())
}
