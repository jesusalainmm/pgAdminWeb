//! The tables, views and sequences of a schema as the structure page shows them, and the statements that
//! empty or drop several of them at once.

use serde::{Deserialize, Serialize};

use crate::catalog::{Kind, MAX_PAGE, contains_pattern};
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::quote_qualified;

/// The most objects one `TRUNCATE` or `DROP` takes, so a request can't build an enormous statement.
pub const MAX_BATCH: usize = 500;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationEntry {
    pub name: String,
    pub kind: Kind,
    pub owner: String,
    /// The planner's estimate: `None` until the first `ANALYZE` or `VACUUM`, and for views and sequences.
    pub estimated_rows: Option<i64>,
    /// With indexes and TOAST. A partitioned table adds up its partitions.
    pub size: Option<i64>,
    pub comment: Option<String>,
    /// The partitioned table this one is a partition of.
    pub partition_of: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationPage {
    pub items: Vec<RelationEntry>,
    /// How many match, not how many are in `items`.
    pub total: i64,
}

const LIST: &str = "
    SELECT c.relname::text,
           c.relkind::text,
           pg_catalog.pg_get_userbyid(c.relowner)::text,
           CASE WHEN c.relkind IN ('r', 'p', 'm', 'f') AND c.reltuples >= 0 THEN c.reltuples::int8 END,
           CASE c.relkind
                WHEN 'p' THEN (SELECT sum(pg_catalog.pg_total_relation_size(pt.relid))::int8
                                 FROM pg_catalog.pg_partition_tree(c.oid) pt WHERE pt.isleaf)
                WHEN 'r' THEN pg_catalog.pg_total_relation_size(c.oid)
                WHEN 'm' THEN pg_catalog.pg_total_relation_size(c.oid)
           END,
           pg_catalog.obj_description(c.oid, 'pg_class'),
           (SELECT p.relname::text
              FROM pg_catalog.pg_inherits i
              JOIN pg_catalog.pg_class p ON p.oid = i.inhparent
             WHERE i.inhrelid = c.oid AND c.relispartition),
           count(*) OVER ()
      FROM pg_catalog.pg_class c
      JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
     WHERE n.nspname = $1
       AND c.relkind::text = ANY($2)
       AND ($3::text IS NULL OR c.relname ILIKE $3)
     ORDER BY c.relname
    OFFSET $4 LIMIT $5";

/// How many relations match, for a page past the last one, which has no row to carry the total.
const COUNT: &str = "
    SELECT count(*)
      FROM pg_catalog.pg_class c
      JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
     WHERE n.nspname = $1
       AND c.relkind::text = ANY($2)
       AND ($3::text IS NULL OR c.relname ILIKE $3)";

/// One page of the relations of a schema: those of one `kind`, or all of them, optionally only those whose
/// name contains `filter`.
pub async fn list(
    client: &Client,
    schema: &str,
    kind: Option<Kind>,
    filter: Option<&str>,
    offset: i64,
    limit: i64,
) -> Result<RelationPage> {
    let codes: Vec<&str> = match kind {
        Some(kind) if kind.is_relation() => kind.codes().to_vec(),
        Some(_) => {
            return Ok(RelationPage {
                items: Vec::new(),
                total: 0,
            });
        }
        None => Kind::ALL
            .into_iter()
            .filter(|kind| kind.is_relation())
            .flat_map(Kind::codes)
            .copied()
            .collect(),
    };
    let pattern = filter.filter(|text| !text.is_empty()).map(contains_pattern);
    let offset = offset.max(0);
    let rows = client
        .query(LIST, &[&schema, &codes, &pattern, &offset, &limit.clamp(1, MAX_PAGE)])
        .await?;
    let total = match rows.first() {
        Some(row) => row.get(7),
        None if offset > 0 => client.query_one(COUNT, &[&schema, &codes, &pattern]).await?.get(0),
        None => 0,
    };

    Ok(RelationPage {
        total,
        items: rows
            .iter()
            .map(|row| RelationEntry {
                name: row.get(0),
                kind: Kind::from_relkind(&row.get::<_, String>(1)),
                owner: row.get(2),
                estimated_rows: row.get(3),
                size: row.get(4),
                comment: row.get(5),
                partition_of: row.get(6),
            })
            .collect(),
    })
}

/// The sequences of the schema that columns of these tables own (`serial`, `OWNED BY`), which a script for the
/// tables needs too: their defaults call `nextval` on them. Identity columns keep their own, so those aren't here.
pub async fn owned_sequences(client: &Client, schema: &str, tables: &[String]) -> Result<Vec<String>> {
    let rows = client
        .query(
            "SELECT DISTINCT s.relname::text
               FROM pg_catalog.pg_depend d
               JOIN pg_catalog.pg_class s ON s.oid = d.objid AND s.relkind = 'S'
               JOIN pg_catalog.pg_class t ON t.oid = d.refobjid AND t.relnamespace = s.relnamespace
               JOIN pg_catalog.pg_namespace n ON n.oid = t.relnamespace
              WHERE d.classid = 'pg_catalog.pg_class'::regclass
                AND d.refclassid = 'pg_catalog.pg_class'::regclass
                AND d.deptype = 'a'
                AND n.nspname = $1
                AND t.relname = ANY($2)
              ORDER BY 1",
            &[&schema, &tables],
        )
        .await?;

    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// What `TRUNCATE` does besides emptying the tables.
#[derive(Debug, Clone, Copy, Default)]
pub struct TruncateOptions {
    /// `RESTART IDENTITY`: sequences owned by the tables start over.
    pub restart_identity: bool,
    /// `CASCADE`: also empties the tables that reference these.
    pub cascade: bool,
}

fn truncate_sql(schema: &str, names: &[String], options: TruncateOptions) -> Result<String> {
    let names = distinct(names)?;
    let tables = names
        .iter()
        .map(|name| quote_qualified(schema, name))
        .collect::<Result<Vec<_>>>()?;

    Ok(format!(
        "TRUNCATE TABLE {}{}{}",
        tables.join(", "),
        if options.restart_identity {
            " RESTART IDENTITY"
        } else {
            ""
        },
        if options.cascade { " CASCADE" } else { "" }
    ))
}

/// Empties the tables in one statement, so either all of them are or none is.
pub async fn truncate(client: &Client, schema: &str, names: &[String], options: TruncateOptions) -> Result<()> {
    client.batch_execute(&truncate_sql(schema, names, options)?).await?;

    Ok(())
}

/// One object to drop. The kind says which `DROP` statement applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub kind: Kind,
    pub name: String,
}

/// Views go before the tables they read, and sequences last: dropping a table also drops the sequences it owns,
/// so those are dropped `IF EXISTS`.
const DROP_ORDER: [(Kind, &str); 5] = [
    (Kind::Views, "VIEW"),
    (Kind::MaterializedViews, "MATERIALIZED VIEW"),
    (Kind::ForeignTables, "FOREIGN TABLE"),
    (Kind::Tables, "TABLE"),
    (Kind::Sequences, "SEQUENCE IF EXISTS"),
];

fn drop_sql(schema: &str, targets: &[Target], cascade: bool) -> Result<String> {
    if targets.is_empty() || targets.len() > MAX_BATCH {
        return Err(Error::Invalid(format!("choose between 1 and {MAX_BATCH} objects")));
    }

    if let Some(other) = targets.iter().find(|target| !target.kind.is_relation()) {
        return Err(Error::Invalid(format!(
            "`{}` isn't a table, view or sequence",
            other.name
        )));
    }

    let mut statements = Vec::new();

    for (kind, keyword) in DROP_ORDER {
        let names: Vec<String> = targets
            .iter()
            .filter(|target| target.kind == kind)
            .map(|target| target.name.clone())
            .collect();

        if names.is_empty() {
            continue;
        }

        let names = distinct(&names)?
            .iter()
            .map(|name| quote_qualified(schema, name))
            .collect::<Result<Vec<_>>>()?;

        statements.push(format!(
            "DROP {keyword} {}{}",
            names.join(", "),
            if cascade { " CASCADE" } else { "" }
        ));
    }

    Ok(statements.join(";\n"))
}

/// Drops the objects in one transaction. Without `cascade`, PostgreSQL refuses while something depends on them.
pub async fn remove(client: &Client, schema: &str, targets: &[Target], cascade: bool) -> Result<()> {
    client.batch_execute(&drop_sql(schema, targets, cascade)?).await?;

    Ok(())
}

/// The names without repeats, in the order given; and not none, and not too many.
fn distinct(names: &[String]) -> Result<Vec<&String>> {
    if names.is_empty() || names.len() > MAX_BATCH {
        return Err(Error::Invalid(format!("choose between 1 and {MAX_BATCH} objects")));
    }

    let mut seen = Vec::new();

    for name in names {
        if !seen.contains(&name) {
            seen.push(name);
        }
    }

    Ok(seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn target(kind: Kind, name: &str) -> Target {
        Target {
            kind,
            name: name.to_owned(),
        }
    }

    #[test]
    fn truncate_lists_the_tables_once_each_with_its_options() {
        let options = TruncateOptions {
            restart_identity: true,
            cascade: true,
        };

        assert_eq!(
            truncate_sql("sales", &names(&["a", "b\"c", "a"]), options).unwrap(),
            "TRUNCATE TABLE \"sales\".\"a\", \"sales\".\"b\"\"c\" RESTART IDENTITY CASCADE"
        );
        assert_eq!(
            truncate_sql("s", &names(&["t"]), TruncateOptions::default()).unwrap(),
            "TRUNCATE TABLE \"s\".\"t\""
        );
        assert!(truncate_sql("s", &[], TruncateOptions::default()).is_err());
    }

    #[test]
    fn drop_goes_by_kind_with_views_before_tables() {
        let targets = [
            target(Kind::Tables, "t"),
            target(Kind::Sequences, "q"),
            target(Kind::Views, "v"),
            target(Kind::Views, "w"),
        ];

        assert_eq!(
            drop_sql("s", &targets, false).unwrap(),
            "DROP VIEW \"s\".\"v\", \"s\".\"w\";\nDROP TABLE \"s\".\"t\";\nDROP SEQUENCE IF EXISTS \"s\".\"q\""
        );
        assert_eq!(
            drop_sql("s", &[target(Kind::MaterializedViews, "m")], true).unwrap(),
            "DROP MATERIALIZED VIEW \"s\".\"m\" CASCADE"
        );
    }

    #[test]
    fn only_relations_can_be_dropped_this_way() {
        assert!(drop_sql("s", &[target(Kind::Functions, "f")], false).is_err());
        assert!(drop_sql("s", &[], false).is_err());
    }

    #[test]
    fn a_batch_has_a_size_limit() {
        let many: Vec<String> = (0..=MAX_BATCH).map(|index| format!("t{index}")).collect();

        assert!(truncate_sql("s", &many, TruncateOptions::default()).is_err());
    }
}
