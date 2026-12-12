//! Which results can be edited where they are shown: those whose rows are rows of one table with a key, and that
//! carry that key.

use serde::Serialize;
use tokio_postgres::Statement;

use crate::browse::{self, Column, ForeignKey};
use crate::connect::Client;
use crate::error::Result;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Editable {
    pub schema: String,
    pub table: String,
    /// For each column of the result, the column of the table it shows. `None` for one that is computed.
    pub columns: Vec<Option<Column>>,
    /// Where in a row the columns of the table's key are, in the key's order.
    pub key: Vec<usize>,
    pub foreign_keys: Vec<ForeignKey>,
}

/// The table of an OID, and the names of the columns with the numbers given, in their order (`NULL` for `NULL`).
/// Catalogs are left alone: nothing good comes of editing them by hand.
const ORIGIN: &str = "
    SELECT n.nspname::text,
           c.relname::text,
           ARRAY(SELECT a.attname::text
                   FROM unnest($2::int2[]) WITH ORDINALITY AS o(attnum, position)
                   LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid AND a.attnum = o.attnum
                  ORDER BY o.position)
      FROM pg_catalog.pg_class c
      JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
     WHERE c.oid = $1 AND c.relkind IN ('r', 'p')
       AND n.nspname <> 'information_schema' AND (n.nspname !~ '^pg_' OR n.nspname ~ '^pg_temp_')";

/// What editing `statement`'s result needs, if it can be edited. The caller has made sure that the query reads one
/// table only: the columns' origin alone can't tell two readings of the same table apart.
pub(super) async fn of(client: &Client, statement: &Statement) -> Result<Option<Editable>> {
    let mut table = None;
    let mut numbers = Vec::with_capacity(statement.columns().len());

    for column in statement.columns() {
        let origin = column
            .table_oid()
            .zip(column.column_id())
            .filter(|&(_, number)| number > 0);

        if let Some((oid, _)) = origin
            && table.replace(oid).is_some_and(|other| other != oid)
        {
            return Ok(None);
        }

        numbers.push(origin.map(|(_, number)| number));
    }

    let Some(oid) = table else {
        return Ok(None);
    };
    let Some(row) = client.query_opt(ORIGIN, &[&oid, &numbers]).await? else {
        return Ok(None);
    };
    let (schema, name): (String, String) = (row.get(0), row.get(1));
    let names: Vec<Option<String>> = row.get(2);
    let Some(described) = browse::describe(client, &schema, &name).await? else {
        return Ok(None);
    };

    if !described.writable || !described.editable() {
        return Ok(None);
    }

    let columns: Vec<Option<Column>> = names
        .iter()
        .map(|name| {
            let name = name.as_ref()?;

            described.columns.iter().find(|column| &column.name == name).cloned()
        })
        .collect();
    let key = described
        .key
        .iter()
        .map(|name| {
            columns
                .iter()
                .position(|column| column.as_ref().is_some_and(|column| &column.name == name))
        })
        .collect::<Option<Vec<_>>>();

    Ok(key.map(|key| Editable {
        schema,
        table: name,
        columns,
        key,
        foreign_keys: described.foreign_keys,
    }))
}
