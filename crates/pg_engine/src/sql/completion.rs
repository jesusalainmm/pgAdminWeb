//! The names the editor offers while typing: the tables and views of a database and their columns.

use serde::Serialize;

use crate::connect::Client;
use crate::error::Result;

/// Columns sent at most. A database past this completes the first schemas and leaves the rest to be typed.
const MAX_COLUMNS: i64 = 20_000;

/// Partitions are left out: they are named through their parent, and there can be thousands.
const NAMES: &str = "
    SELECT n.nspname, c.relname, a.attname
      FROM pg_catalog.pg_class c
      JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
      LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
     WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f')
       AND NOT c.relispartition
       AND n.nspname <> 'information_schema'
       AND n.nspname !~ '^pg_'
       AND pg_catalog.has_schema_privilege(n.oid, 'USAGE')
     ORDER BY n.nspname <> 'public', n.nspname, c.relname, a.attnum
     LIMIT $1";

#[derive(Debug, Serialize)]
pub struct CompletionTable {
    pub schema: String,
    pub name: String,
    pub columns: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Completion {
    /// Where an unqualified name is looked for first.
    pub default_schema: Option<String>,
    pub tables: Vec<CompletionTable>,
    pub truncated: bool,
}

pub async fn completion(client: &Client) -> Result<Completion> {
    let default_schema = client
        .query_one("SELECT pg_catalog.current_schema()::text", &[])
        .await?
        .get(0);
    // One more than is kept, to know whether there was more.
    let mut rows = client.query(NAMES, &[&(MAX_COLUMNS + 1)]).await?;
    let truncated = rows.len() > MAX_COLUMNS as usize;

    rows.truncate(MAX_COLUMNS as usize);

    let mut tables: Vec<CompletionTable> = Vec::new();

    for row in rows {
        let (schema, name): (String, String) = (row.get(0), row.get(1));

        if tables
            .last()
            .is_none_or(|table| table.schema != schema || table.name != name)
        {
            tables.push(CompletionTable {
                schema,
                name,
                columns: Vec::new(),
            });
        }

        if let (Some(table), Some(column)) = (tables.last_mut(), row.get(2)) {
            table.columns.push(column);
        }
    }

    Ok(Completion {
        default_schema,
        tables,
        truncated,
    })
}
