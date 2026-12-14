//! Creating a table.

use super::columns::{NewColumn, comment_sql, definition};
use super::{resolve_type, run};
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::objects::partitions::Strategy;
use crate::quoting::{quote_ident, quote_literal, quote_qualified};

/// What PostgreSQL itself allows: asking for more is refused before anything is sent.
const MAX_COLUMNS: usize = 1600;

#[derive(Debug, Clone, Default)]
pub struct NewTable {
    pub name: String,
    pub columns: Vec<NewColumn>,
    /// Names of the columns of the primary key, in the order of the key. A column in it can't hold `NULL`.
    pub primary_key: Vec<String>,
    pub comment: Option<String>,
    /// Makes it a partitioned table: how, and by which of its columns.
    pub partition_by: Option<(Strategy, Vec<String>)>,
}

/// `CREATE TABLE`, with the comments of the table and of its columns, in one transaction: a refusal creates nothing.
pub async fn create(client: &mut Client, schema: &str, new: &NewTable) -> Result<()> {
    if new.columns.is_empty() {
        return Err(Error::Invalid("a table needs at least one column".to_owned()));
    }

    if new.columns.len() > MAX_COLUMNS {
        return Err(Error::Invalid(format!(
            "a table can't have more than {MAX_COLUMNS} columns"
        )));
    }

    if let Some(missing) = new
        .primary_key
        .iter()
        .find(|key| !new.columns.iter().any(|column| &column.name == *key))
    {
        return Err(Error::Invalid(format!(
            "the primary key names `{missing}`, which is not a column"
        )));
    }

    let mut items = Vec::with_capacity(new.columns.len() + 1);

    for column in &new.columns {
        let data_type = resolve_type(client, &column.data_type).await?;

        items.push(definition(column, &data_type)?);
    }

    if !new.primary_key.is_empty() {
        let key: Result<Vec<_>> = new.primary_key.iter().map(|name| quote_ident(name)).collect();

        items.push(format!("PRIMARY KEY ({})", key?.join(", ")));
    }

    let partition = match &new.partition_by {
        Some((strategy, columns)) => {
            if columns.is_empty() {
                return Err(Error::Invalid("say which columns partition the table".to_owned()));
            }

            let columns: Result<Vec<_>> = columns.iter().map(|name| quote_ident(name)).collect();

            format!(" PARTITION BY {} ({})", strategy.sql(), columns?.join(", "))
        }
        None => String::new(),
    };
    let mut statements = vec![format!(
        "CREATE TABLE {} ({}){partition}",
        quote_qualified(schema, &new.name)?,
        items.join(", ")
    )];

    if let Some(comment) = &new.comment {
        statements.push(format!(
            "COMMENT ON TABLE {} IS {}",
            quote_qualified(schema, &new.name)?,
            quote_literal(comment)?
        ));
    }

    for column in &new.columns {
        if let Some(comment) = &column.comment {
            statements.push(comment_sql(schema, &new.name, &column.name, Some(comment))?);
        }
    }

    run(client, &statements).await
}
