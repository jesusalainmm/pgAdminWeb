//! The partitions of a partitioned table: listing them, making new ones, and attaching or detaching tables.

use serde::Serialize;

use crate::connect::Client;
use crate::design::{run, run_alone};
use crate::error::{Error, Result};
use crate::quoting::{quote_literal, quote_qualified};

/// A partition key has at most 32 columns; a list partition has no such bound, but a form has no use for more.
const MAX_VALUES: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Strategy {
    Range,
    List,
    Hash,
}

impl Strategy {
    pub fn sql(self) -> &'static str {
        match self {
            Self::Range => "RANGE",
            Self::List => "LIST",
            Self::Hash => "HASH",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Partition {
    pub schema: String,
    pub name: String,
    /// `FOR VALUES …` or `DEFAULT`.
    pub bound: String,
    /// Partitioned in turn.
    pub partitioned: bool,
    pub estimated_rows: Option<i64>,
    pub size: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Partitioning {
    pub strategy: Strategy,
    /// `RANGE (created_at)`.
    pub key: String,
    /// How many columns or expressions the key has.
    pub columns: i32,
    pub partitions: Vec<Partition>,
}

/// How a table is partitioned, or `None` if it isn't.
pub async fn get(client: &Client, schema: &str, table: &str) -> Result<Option<Partitioning>> {
    let Some(head) = client
        .query_opt(
            "SELECT c.oid, p.partstrat::text, pg_catalog.pg_get_partkeydef(c.oid), p.partnatts::int4
               FROM pg_catalog.pg_class c
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
               JOIN pg_catalog.pg_partitioned_table p ON p.partrelid = c.oid
              WHERE n.nspname = $1 AND c.relname = $2",
            &[&schema, &table],
        )
        .await?
    else {
        return Ok(None);
    };
    let oid: u32 = head.get(0);
    let partitions = client
        .query(
            "SELECT n.nspname::text, c.relname::text, pg_catalog.pg_get_expr(c.relpartbound, c.oid),
                    c.relkind = 'p',
                    CASE WHEN c.reltuples >= 0 THEN c.reltuples::int8 END,
                    CASE WHEN c.relkind = 'r' THEN pg_catalog.pg_total_relation_size(c.oid)
                         ELSE COALESCE((SELECT sum(pg_catalog.pg_total_relation_size(t.relid))
                                          FROM pg_catalog.pg_partition_tree(c.oid) t WHERE t.isleaf), 0)
                    END::int8
               FROM pg_catalog.pg_inherits i
               JOIN pg_catalog.pg_class c ON c.oid = i.inhrelid AND c.relispartition
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
              WHERE i.inhparent = $1
              ORDER BY pg_catalog.pg_get_expr(c.relpartbound, c.oid) = 'DEFAULT', c.relname",
            &[&oid],
        )
        .await?;

    Ok(Some(Partitioning {
        strategy: match head.get::<_, String>(1).as_str() {
            "l" => Strategy::List,
            "h" => Strategy::Hash,
            _ => Strategy::Range,
        },
        key: head.get(2),
        columns: head.get(3),
        partitions: partitions
            .iter()
            .map(|row| Partition {
                schema: row.get(0),
                name: row.get(1),
                bound: row.get(2),
                partitioned: row.get(3),
                estimated_rows: row.get(4),
                size: row.get(5),
            })
            .collect(),
    }))
}

/// One end of a range, or one value of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundValue {
    /// Written as a literal, which PostgreSQL reads as the type of the key column.
    Value(String),
    MinValue,
    MaxValue,
    Null,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bound {
    /// Takes what no other partition does.
    Default,
    /// From `from`, included, to `to`, excluded: one value per column of the key.
    Range {
        from: Vec<BoundValue>,
        to: Vec<BoundValue>,
    },
    List {
        values: Vec<BoundValue>,
    },
    Hash {
        modulus: u32,
        remainder: u32,
    },
}

fn values_sql(values: &[BoundValue], extremes: bool) -> Result<String> {
    if values.is_empty() || values.len() > MAX_VALUES {
        return Err(Error::Invalid("say which values the partition holds".to_owned()));
    }

    let values = values
        .iter()
        .map(|value| match value {
            BoundValue::Value(text) => quote_literal(text),
            BoundValue::MinValue if extremes => Ok("MINVALUE".to_owned()),
            BoundValue::MaxValue if extremes => Ok("MAXVALUE".to_owned()),
            BoundValue::Null if !extremes => Ok("NULL".to_owned()),
            _ => Err(Error::Invalid(
                "that value doesn't fit this kind of partition".to_owned(),
            )),
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(values.join(", "))
}

fn bound_sql(bound: &Bound) -> Result<String> {
    Ok(match bound {
        Bound::Default => "DEFAULT".to_owned(),
        Bound::Range { from, to } => format!(
            "FOR VALUES FROM ({}) TO ({})",
            values_sql(from, true)?,
            values_sql(to, true)?
        ),
        Bound::List { values } => format!("FOR VALUES IN ({})", values_sql(values, false)?),
        Bound::Hash { modulus, remainder } => {
            if *modulus == 0 || remainder >= modulus {
                return Err(Error::Invalid(
                    "the remainder goes from 0 to the modulus, excluded".to_owned(),
                ));
            }

            format!("FOR VALUES WITH (MODULUS {modulus}, REMAINDER {remainder})")
        }
    })
}

/// Makes a new, empty partition of `parent`.
pub async fn create(
    client: &mut Client,
    parent_schema: &str,
    parent: &str,
    schema: &str,
    name: &str,
    bound: &Bound,
) -> Result<()> {
    let statement = format!(
        "CREATE TABLE {} PARTITION OF {} {}",
        quote_qualified(schema, name)?,
        quote_qualified(parent_schema, parent)?,
        bound_sql(bound)?
    );

    run(client, &[statement]).await
}

/// Makes an existing table a partition of `parent`. PostgreSQL checks that its rows fit the bound.
pub async fn attach(
    client: &mut Client,
    parent_schema: &str,
    parent: &str,
    schema: &str,
    name: &str,
    bound: &Bound,
) -> Result<()> {
    let statement = format!(
        "ALTER TABLE {} ATTACH PARTITION {} {}",
        quote_qualified(parent_schema, parent)?,
        quote_qualified(schema, name)?,
        bound_sql(bound)?
    );

    run(client, &[statement]).await
}

/// Turns a partition back into a table of its own, with its rows. `concurrently` blocks less, can't run inside a
/// transaction, and isn't allowed while there is a default partition.
pub async fn detach(
    client: &mut Client,
    parent_schema: &str,
    parent: &str,
    schema: &str,
    name: &str,
    concurrently: bool,
) -> Result<()> {
    let statement = format!(
        "ALTER TABLE {} DETACH PARTITION {}{}",
        quote_qualified(parent_schema, parent)?,
        quote_qualified(schema, name)?,
        if concurrently { " CONCURRENTLY" } else { "" }
    );

    if concurrently {
        run_alone(client, &statement).await
    } else {
        run(client, &[statement]).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> BoundValue {
        BoundValue::Value(text.to_owned())
    }

    #[test]
    fn bounds_write_their_values_as_literals() {
        assert_eq!(bound_sql(&Bound::Default).unwrap(), "DEFAULT");
        assert_eq!(
            bound_sql(&Bound::Range {
                from: vec![BoundValue::MinValue, value("a")],
                to: vec![value("2026'; --"), BoundValue::MaxValue],
            })
            .unwrap(),
            "FOR VALUES FROM (MINVALUE, 'a') TO ('2026''; --', MAXVALUE)"
        );
        assert_eq!(
            bound_sql(&Bound::List {
                values: vec![value("es"), BoundValue::Null]
            })
            .unwrap(),
            "FOR VALUES IN ('es', NULL)"
        );
        assert_eq!(
            bound_sql(&Bound::Hash {
                modulus: 4,
                remainder: 3
            })
            .unwrap(),
            "FOR VALUES WITH (MODULUS 4, REMAINDER 3)"
        );
    }

    #[test]
    fn bounds_that_cannot_be_are_refused() {
        assert!(bound_sql(&Bound::List { values: Vec::new() }).is_err());
        assert!(
            bound_sql(&Bound::List {
                values: vec![BoundValue::MaxValue]
            })
            .is_err()
        );
        assert!(
            bound_sql(&Bound::Range {
                from: vec![BoundValue::Null],
                to: vec![value("1")],
            })
            .is_err()
        );
        assert!(
            bound_sql(&Bound::Hash {
                modulus: 2,
                remainder: 2
            })
            .is_err()
        );
    }
}
