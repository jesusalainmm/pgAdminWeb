//! The schemas of a database: what the structure page lists, and the statements that change them.
//!
//! Names come from the browser, so they only ever reach PostgreSQL quoted by `quote_ident`; text goes through
//! `quote_literal` because `COMMENT ON` can't take a parameter.

use serde::Serialize;
use tokio_postgres::Row;

use crate::connect::Client;
use crate::error::Result;
use crate::quoting::{quote_ident, quote_literal};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaDetail {
    pub name: String,
    pub owner: String,
    /// `pg_catalog`, `information_schema` and the `pg_*` ones: PostgreSQL won't let them be renamed or dropped.
    pub system: bool,
    pub comment: Option<String>,
    /// Tables, partitions and foreign tables.
    pub tables: i64,
    /// Views and materialized views.
    pub views: i64,
    pub sequences: i64,
    /// What the tables and materialized views take on disk, with their indexes and TOAST.
    pub size: i64,
    pub can_use: bool,
    pub can_create: bool,
}

const LIST: &str = "
    SELECT n.nspname::text,
           pg_catalog.pg_get_userbyid(n.nspowner)::text,
           (n.nspname = 'information_schema' OR n.nspname ~ '^pg_') AS system,
           pg_catalog.obj_description(n.oid, 'pg_namespace'),
           count(c.oid) FILTER (WHERE c.relkind IN ('r', 'p', 'f')),
           count(c.oid) FILTER (WHERE c.relkind IN ('v', 'm')),
           count(c.oid) FILTER (WHERE c.relkind = 'S'),
           COALESCE(sum(pg_catalog.pg_total_relation_size(c.oid)) FILTER (WHERE c.relkind IN ('r', 'p', 'm')), 0)::int8,
           pg_catalog.has_schema_privilege(n.oid, 'USAGE'),
           pg_catalog.has_schema_privilege(n.oid, 'CREATE')
      FROM pg_catalog.pg_namespace n
      LEFT JOIN pg_catalog.pg_class c ON c.relnamespace = n.oid AND c.relkind IN ('r', 'p', 'v', 'm', 'f', 'S')
     WHERE n.nspname !~ '^pg_(toast|temp)'
       AND ($1::text IS NULL OR n.nspname = $1)
     GROUP BY n.oid, n.nspname, n.nspowner
     ORDER BY system, n.nspname";

fn detail(row: &Row) -> SchemaDetail {
    SchemaDetail {
        name: row.get(0),
        owner: row.get(1),
        system: row.get(2),
        comment: row.get(3),
        tables: row.get(4),
        views: row.get(5),
        sequences: row.get(6),
        size: row.get(7),
        can_use: row.get(8),
        can_create: row.get(9),
    }
}

/// Every schema of the database, the user ones first.
pub async fn list(client: &Client) -> Result<Vec<SchemaDetail>> {
    let none: Option<&str> = None;

    Ok(client.query(LIST, &[&none]).await?.iter().map(detail).collect())
}

pub async fn get(client: &Client, name: &str) -> Result<Option<SchemaDetail>> {
    Ok(client.query(LIST, &[&name]).await?.first().map(detail))
}

fn create_sql(name: &str, owner: Option<&str>) -> Result<String> {
    Ok(match owner {
        Some(owner) => format!(
            "CREATE SCHEMA {} AUTHORIZATION {}",
            quote_ident(name)?,
            quote_ident(owner)?
        ),
        None => format!("CREATE SCHEMA {}", quote_ident(name)?),
    })
}

pub async fn create(client: &Client, name: &str, owner: Option<&str>) -> Result<()> {
    client.batch_execute(&create_sql(name, owner)?).await?;

    Ok(())
}

pub async fn rename(client: &Client, name: &str, new_name: &str) -> Result<()> {
    client
        .batch_execute(&format!(
            "ALTER SCHEMA {} RENAME TO {}",
            quote_ident(name)?,
            quote_ident(new_name)?
        ))
        .await?;

    Ok(())
}

pub async fn set_owner(client: &Client, name: &str, owner: &str) -> Result<()> {
    client
        .batch_execute(&format!(
            "ALTER SCHEMA {} OWNER TO {}",
            quote_ident(name)?,
            quote_ident(owner)?
        ))
        .await?;

    Ok(())
}

fn comment_sql(name: &str, comment: Option<&str>) -> Result<String> {
    let text = match comment {
        Some(text) => quote_literal(text)?,
        None => "NULL".to_owned(),
    };

    Ok(format!("COMMENT ON SCHEMA {} IS {text}", quote_ident(name)?))
}

/// `None` removes the comment.
pub async fn set_comment(client: &Client, name: &str, comment: Option<&str>) -> Result<()> {
    client.batch_execute(&comment_sql(name, comment)?).await?;

    Ok(())
}

fn drop_sql(name: &str, cascade: bool) -> Result<String> {
    Ok(format!(
        "DROP SCHEMA {}{}",
        quote_ident(name)?,
        if cascade { " CASCADE" } else { "" }
    ))
}

/// Without `cascade` PostgreSQL refuses a schema that still holds objects (`2BP01`), and says which ones.
pub async fn remove(client: &Client, name: &str, cascade: bool) -> Result<()> {
    client.batch_execute(&drop_sql(name, cascade)?).await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_quote_every_name() {
        assert_eq!(create_sql("sales", None).unwrap(), "CREATE SCHEMA \"sales\"");
        assert_eq!(
            create_sql("we\"ird", Some("app user")).unwrap(),
            "CREATE SCHEMA \"we\"\"ird\" AUTHORIZATION \"app user\""
        );
        assert_eq!(drop_sql("old", false).unwrap(), "DROP SCHEMA \"old\"");
        assert_eq!(drop_sql("old", true).unwrap(), "DROP SCHEMA \"old\" CASCADE");
    }

    #[test]
    fn a_comment_is_a_literal_and_none_clears_it() {
        assert_eq!(
            comment_sql("s", Some("it's")).unwrap(),
            "COMMENT ON SCHEMA \"s\" IS 'it''s'"
        );
        assert_eq!(comment_sql("s", None).unwrap(), "COMMENT ON SCHEMA \"s\" IS NULL");
    }

    #[test]
    fn an_empty_or_oversized_name_never_reaches_the_server() {
        assert!(create_sql("", None).is_err());
        assert!(drop_sql(&"x".repeat(64), false).is_err());
    }
}
