//! The tables of a database and the foreign keys between them, for the designer and the query builder.

use std::collections::HashMap;

use serde::Serialize;

use crate::connect::Client;
use crate::error::Result;

/// More tables than this can't be told apart on a drawing; choosing one schema narrows them down.
pub const TABLE_LIMIT: usize = 300;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagram {
    /// Every schema of the database that isn't the system's, whatever was asked for.
    pub schemas: Vec<String>,
    pub tables: Vec<Table>,
    /// Including the ones that point at a table outside `tables`.
    pub foreign_keys: Vec<ForeignKey>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub schema: String,
    pub name: String,
    /// `tables` or `foreign-tables`, as the addresses of their pages have it.
    pub kind: &'static str,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
    pub not_null: bool,
    pub primary_key: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKey {
    pub name: String,
    pub schema: String,
    pub table: String,
    /// In the order that matches `target_columns`.
    pub columns: Vec<String>,
    pub target_schema: String,
    pub target_table: String,
    pub target_columns: Vec<String>,
    /// `NO ACTION`, `RESTRICT`, `CASCADE`, `SET NULL` or `SET DEFAULT`.
    pub on_delete: String,
    pub on_update: String,
}

const SCHEMAS_SQL: &str = "
    SELECT nspname
      FROM pg_catalog.pg_namespace
     WHERE nspname <> 'information_schema' AND nspname !~ '^pg_'
     ORDER BY nspname";

/// Partitions are left out: their parent stands for them.
const TABLES_SQL: &str = "
    SELECT c.oid, n.nspname, c.relname, c.relkind = 'f'
      FROM pg_catalog.pg_class c
      JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
     WHERE c.relkind IN ('r', 'p', 'f')
       AND NOT c.relispartition
       AND n.nspname <> 'information_schema' AND n.nspname !~ '^pg_'
       AND ($1::text IS NULL OR n.nspname = $1)
     ORDER BY n.nspname, c.relname
     LIMIT $2";

const COLUMNS_SQL: &str = "
    SELECT a.attrelid, a.attname, pg_catalog.format_type(a.atttypid, a.atttypmod), a.attnotnull,
           EXISTS (SELECT 1 FROM pg_catalog.pg_constraint p
                    WHERE p.conrelid = a.attrelid AND p.contype = 'p' AND a.attnum = ANY (p.conkey))
      FROM pg_catalog.pg_attribute a
     WHERE a.attrelid = ANY ($1) AND a.attnum > 0 AND NOT a.attisdropped
     ORDER BY a.attrelid, a.attnum";

/// `conparentid` skips the copies PostgreSQL makes of a foreign key for each partition.
const FOREIGN_KEYS_SQL: &str = "
    SELECT k.conname, n.nspname, c.relname,
           ARRAY(SELECT a.attname::text FROM unnest(k.conkey) WITH ORDINALITY AS u(num, place)
                   JOIN pg_catalog.pg_attribute a ON a.attrelid = k.conrelid AND a.attnum = u.num
                  ORDER BY u.place),
           tn.nspname, t.relname,
           ARRAY(SELECT a.attname::text FROM unnest(k.confkey) WITH ORDINALITY AS u(num, place)
                   JOIN pg_catalog.pg_attribute a ON a.attrelid = k.confrelid AND a.attnum = u.num
                  ORDER BY u.place),
           k.confdeltype::text, k.confupdtype::text
      FROM pg_catalog.pg_constraint k
      JOIN pg_catalog.pg_class c ON c.oid = k.conrelid
      JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
      JOIN pg_catalog.pg_class t ON t.oid = k.confrelid
      JOIN pg_catalog.pg_namespace tn ON tn.oid = t.relnamespace
     WHERE k.contype = 'f' AND k.conparentid = 0 AND k.conrelid = ANY ($1)
     ORDER BY n.nspname, c.relname, k.conname";

fn action(code: &str) -> String {
    match code {
        "r" => "RESTRICT",
        "c" => "CASCADE",
        "n" => "SET NULL",
        "d" => "SET DEFAULT",
        _ => "NO ACTION",
    }
    .to_owned()
}

/// The tables of the database the connection is on, or of one of its schemas.
pub async fn diagram(client: &Client, schema: Option<&str>) -> Result<Diagram> {
    let schemas = client
        .query(SCHEMAS_SQL, &[])
        .await?
        .iter()
        .map(|row| row.get(0))
        .collect();
    let limit = i64::try_from(TABLE_LIMIT + 1).unwrap_or(i64::MAX);
    let rows = client.query(TABLES_SQL, &[&schema, &limit]).await?;
    let truncated = rows.len() > TABLE_LIMIT;
    let mut oids: Vec<u32> = Vec::with_capacity(rows.len().min(TABLE_LIMIT));
    let mut places = HashMap::new();
    let mut tables = Vec::with_capacity(oids.capacity());

    for row in rows.iter().take(TABLE_LIMIT) {
        let oid: u32 = row.get(0);

        places.insert(oid, tables.len());
        oids.push(oid);
        tables.push(Table {
            schema: row.get(1),
            name: row.get(2),
            kind: if row.get(3) { "foreign-tables" } else { "tables" },
            columns: Vec::new(),
        });
    }

    for row in client.query(COLUMNS_SQL, &[&oids]).await? {
        if let Some(&place) = places.get(&row.get::<_, u32>(0)) {
            tables[place].columns.push(Column {
                name: row.get(1),
                type_name: row.get(2),
                not_null: row.get(3),
                primary_key: row.get(4),
            });
        }
    }

    let foreign_keys = client
        .query(FOREIGN_KEYS_SQL, &[&oids])
        .await?
        .iter()
        .map(|row| ForeignKey {
            name: row.get(0),
            schema: row.get(1),
            table: row.get(2),
            columns: row.get(3),
            target_schema: row.get(4),
            target_table: row.get(5),
            target_columns: row.get(6),
            on_delete: action(row.get(7)),
            on_update: action(row.get(8)),
        })
        .collect();

    Ok(Diagram {
        schemas,
        tables,
        foreign_keys,
        truncated,
    })
}
