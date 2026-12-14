use laravel::prelude::*;
use laravel::validation::invalid;
use pg_engine::Client;
use pg_engine::objects::partitions::{self, Bound, BoundValue};
use serde::Deserialize;

use super::relations::find_table;
use crate::connections::{Connections, identifier};
use crate::http::postgres::refused;
use crate::http::toast;

/// The bound values are exact texts, spaces and empty strings included, so they travel as one JSON field that
/// the framework doesn't trim.
#[laravel::input]
#[validate(anyone)]
pub struct PartitionForm {
    #[validate(required, max_length(100000), label = "partición")]
    pub payload: String,
}

#[derive(Deserialize)]
struct NewPartition {
    /// Attach a table that exists instead of creating one.
    #[serde(default)]
    attach: bool,
    schema: String,
    name: String,
    bound: BoundInput,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum BoundInput {
    Default,
    Range { from: Vec<ValueInput>, to: Vec<ValueInput> },
    List { values: Vec<ValueInput> },
    Hash { modulus: u32, remainder: u32 },
}

#[derive(Deserialize)]
#[serde(tag = "type", content = "text", rename_all = "lowercase")]
enum ValueInput {
    Value(String),
    MinValue,
    MaxValue,
    Null,
}

fn values(input: Vec<ValueInput>) -> Vec<BoundValue> {
    input
        .into_iter()
        .map(|value| match value {
            ValueInput::Value(text) => BoundValue::Value(text),
            ValueInput::MinValue => BoundValue::MinValue,
            ValueInput::MaxValue => BoundValue::MaxValue,
            ValueInput::Null => BoundValue::Null,
        })
        .collect()
}

impl From<BoundInput> for Bound {
    fn from(input: BoundInput) -> Self {
        match input {
            BoundInput::Default => Self::Default,
            BoundInput::Range { from, to } => Self::Range {
                from: values(from),
                to: values(to),
            },
            BoundInput::List { values: list } => Self::List { values: values(list) },
            BoundInput::Hash { modulus, remainder } => Self::Hash { modulus, remainder },
        }
    }
}

/// The table, which has to be partitioned.
async fn parent(client: &Client, schema: &str, kind: &str, name: &str) -> laravel::Result<partitions::Partitioning> {
    find_table(client, schema, kind, name).await?;

    partitions::get(client, schema, name)
        .await?
        .ok_or_else(|| laravel::abort(404))
}

/// Creates a partition, or attaches a table as one.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<PartitionForm>,
) -> laravel::Result<Redirect> {
    let new: NewPartition = serde_json::from_str(&form.payload).map_err(|_| laravel::abort(400))?;
    let mut client = connections.database_client(&session, &database).await?;

    parent(&client, &schema, &kind, &name).await?;

    let partition_schema = identifier(&new.schema)?;
    let partition = new.name.trim().to_owned();
    let bound = Bound::from(new.bound);
    let written = if new.attach {
        partitions::attach(&mut client, &schema, &name, partition_schema, &partition, &bound).await
    } else {
        partitions::create(&mut client, &schema, &name, partition_schema, &partition, &bound).await
    };

    written.map_err(|error| refused(error, "form"))?;

    toast::success(&if new.attach {
        format!("«{partition}» ahora es una partición.")
    } else {
        format!("Partición «{partition}» creada.")
    })?;

    Ok(Redirect::back())
}

#[laravel::input]
#[validate(anyone)]
pub struct DetachForm {
    #[validate(required, label = "esquema")]
    pub schema: String,
    #[validate(required, label = "partición")]
    pub name: String,
    /// The partition's name, typed again: its rows leave the table.
    #[validate(required, label = "confirmación")]
    pub confirm: String,
    #[serde(default)]
    pub concurrently: bool,
}

/// Detaches a partition, which goes on existing as a table of its own with its rows.
pub async fn destroy(
    session: Session,
    connections: Inject<Connections>,
    Params((database, schema, kind, name)): Params<(String, String, String, String)>,
    Valid(form): Valid<DetachForm>,
) -> laravel::Result<Redirect> {
    if form.confirm != form.name {
        invalid!(confirm => "Escribe el nombre exacto para confirmar.");
    }

    let mut client = connections.database_client(&session, &database).await?;
    let partitioning = parent(&client, &schema, &kind, &name).await?;

    laravel::abort_unless(
        partitioning
            .partitions
            .iter()
            .any(|partition| partition.schema == form.schema && partition.name == form.name),
        404,
    )?;

    partitions::detach(&mut client, &schema, &name, &form.schema, &form.name, form.concurrently)
        .await
        .map_err(|error| refused(error, "confirm"))?;

    toast::success(&format!("«{}» ya no es una partición de la tabla.", form.name))?;

    Ok(Redirect::back())
}
