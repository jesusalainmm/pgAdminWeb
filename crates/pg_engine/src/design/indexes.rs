//! Creating, renaming and dropping the indexes of a table.

use super::{expression, run, run_alone};
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_qualified};

/// What PostgreSQL allows in an index (`INDEX_MAX_KEYS`).
const MAX_COLUMNS: usize = 32;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Nulls {
    /// Last when ascending, first when descending.
    #[default]
    Default,
    First,
    Last,
}

/// One key of an index: a column of the table, or an expression over them.
#[derive(Debug, Clone, Default)]
pub struct Key {
    pub column: Option<String>,
    pub expression: Option<String>,
    pub descending: bool,
    pub nulls: Nulls,
}

#[derive(Debug, Clone, Default)]
pub struct NewIndex {
    /// PostgreSQL names it after the table and the columns when this is left out.
    pub name: Option<String>,
    /// `btree`, `hash`, `gist`, `gin`…: one of `methods`.
    pub method: String,
    pub unique: bool,
    pub keys: Vec<Key>,
    /// Columns carried along in the index, not part of its key.
    pub include: Vec<String>,
    /// The condition of a partial index.
    pub predicate: Option<String>,
    /// Builds it without blocking writes, in more passes and only outside a transaction. If it fails it leaves an
    /// invalid index behind, which has to be dropped.
    pub concurrently: bool,
}

/// The access methods an index can use on this server, the usual ones first.
pub async fn methods(client: &Client) -> Result<Vec<String>> {
    let rows = client
        .query(
            "SELECT amname::text FROM pg_catalog.pg_am WHERE amtype = 'i'
              ORDER BY array_position(ARRAY['btree', 'hash', 'gin', 'gist', 'spgist', 'brin'], amname::text), amname",
            &[],
        )
        .await?;

    Ok(rows.iter().map(|row| row.get(0)).collect())
}

fn key_sql(key: &Key) -> Result<String> {
    let mut sql = match (&key.column, &key.expression) {
        (Some(column), None) => quote_ident(column)?,
        (None, Some(text)) => expression(text, "index expression")?,
        _ => {
            return Err(Error::Invalid(
                "each key of an index is a column or an expression".to_owned(),
            ));
        }
    };

    if key.descending {
        sql.push_str(" DESC");
    }

    match key.nulls {
        Nulls::Default => {}
        Nulls::First => sql.push_str(" NULLS FIRST"),
        Nulls::Last => sql.push_str(" NULLS LAST"),
    }

    Ok(sql)
}

fn create_sql(schema: &str, table: &str, new: &NewIndex) -> Result<String> {
    if new.keys.is_empty() || new.keys.len() + new.include.len() > MAX_COLUMNS {
        return Err(Error::Invalid(format!(
            "an index has between 1 and {MAX_COLUMNS} columns"
        )));
    }

    let keys = new.keys.iter().map(key_sql).collect::<Result<Vec<_>>>()?.join(", ");
    let mut sql = format!(
        "CREATE {}INDEX {}{}ON {} USING {} ({keys})",
        if new.unique { "UNIQUE " } else { "" },
        if new.concurrently { "CONCURRENTLY " } else { "" },
        match &new.name {
            Some(name) => format!("{} ", quote_ident(name)?),
            None => String::new(),
        },
        quote_qualified(schema, table)?,
        quote_ident(&new.method)?
    );

    if !new.include.is_empty() {
        let include = new
            .include
            .iter()
            .map(|column| quote_ident(column))
            .collect::<Result<Vec<_>>>()?
            .join(", ");

        sql.push_str(&format!(" INCLUDE ({include})"));
    }

    if let Some(predicate) = &new.predicate {
        sql.push_str(&format!(" WHERE {}", expression(predicate, "condition")?));
    }

    Ok(sql)
}

/// Creates the index. A concurrent build runs on its own, outside a transaction; the other waits for its lock no
/// longer than a few seconds.
pub async fn create(client: &mut Client, schema: &str, table: &str, new: &NewIndex) -> Result<()> {
    let known: bool = client
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_am WHERE amname = $1 AND amtype = 'i')",
            &[&new.method],
        )
        .await?
        .get(0);

    if !known {
        return Err(Error::Invalid(format!("there is no index method `{}`", new.method)));
    }

    let sql = create_sql(schema, table, new)?;

    if new.concurrently {
        run_alone(client, &sql).await
    } else {
        run(client, &[sql]).await
    }
}

/// Drops the index. `CONCURRENTLY` doesn't block writes, and can't be combined with `CASCADE`.
pub async fn remove(client: &mut Client, schema: &str, name: &str, concurrently: bool, cascade: bool) -> Result<()> {
    if concurrently && cascade {
        return Err(Error::Invalid(
            "`CONCURRENTLY` can't be combined with `CASCADE`".to_owned(),
        ));
    }

    let sql = format!(
        "DROP INDEX {}{}{}",
        if concurrently { "CONCURRENTLY " } else { "" },
        quote_qualified(schema, name)?,
        if cascade { " CASCADE" } else { "" }
    );

    if concurrently {
        run_alone(client, &sql).await
    } else {
        run(client, &[sql]).await
    }
}

pub async fn rename(client: &mut Client, schema: &str, name: &str, new_name: &str) -> Result<()> {
    run(
        client,
        &[format!(
            "ALTER INDEX {} RENAME TO {}",
            quote_qualified(schema, name)?,
            quote_ident(new_name)?
        )],
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str) -> Key {
        Key {
            column: Some(name.to_owned()),
            ..Key::default()
        }
    }

    #[test]
    fn an_index_names_its_method_keys_and_conditions() {
        let new = NewIndex {
            name: Some("by customer".to_owned()),
            method: "btree".to_owned(),
            unique: true,
            keys: vec![
                column("customer_id"),
                Key {
                    descending: true,
                    nulls: Nulls::First,
                    ..column("net")
                },
                Key {
                    expression: Some(" lower(email) ".to_owned()),
                    ..Key::default()
                },
            ],
            include: vec!["note".to_owned()],
            predicate: Some("net > 0".to_owned()),
            concurrently: true,
        };

        assert_eq!(
            create_sql("s", "t", &new).unwrap(),
            "CREATE UNIQUE INDEX CONCURRENTLY \"by customer\" ON \"s\".\"t\" USING \"btree\" \
             (\"customer_id\", \"net\" DESC NULLS FIRST, (lower(email))) INCLUDE (\"note\") WHERE (net > 0)"
        );
        assert_eq!(
            create_sql(
                "s",
                "t",
                &NewIndex {
                    method: "gin".to_owned(),
                    keys: vec![column("tags")],
                    ..NewIndex::default()
                }
            )
            .unwrap(),
            "CREATE INDEX ON \"s\".\"t\" USING \"gin\" (\"tags\")"
        );
    }

    #[test]
    fn a_key_is_a_column_or_an_expression_and_an_index_has_keys() {
        let neither = Key::default();
        let both = Key {
            expression: Some("1".to_owned()),
            ..column("a")
        };

        for key in [neither, both] {
            assert!(key_sql(&key).is_err());
        }

        assert!(create_sql("s", "t", &NewIndex::default()).is_err());
        assert!(
            create_sql(
                "s",
                "t",
                &NewIndex {
                    method: "btree".to_owned(),
                    keys: vec![column("a"); MAX_COLUMNS + 1],
                    ..NewIndex::default()
                }
            )
            .is_err()
        );
    }
}
