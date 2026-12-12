//! The rows of a table, view, materialized view or foreign table: one page at a time, sorted and filtered on the
//! server, and the deletion of rows picked from that page.
//!
//! Names only ever reach PostgreSQL quoted by `quote_ident`, and what the person typed as a value goes as a
//! parameter, cast to the column's own type by PostgreSQL (`$1::text::integer`), so nothing needs to know how each
//! type writes its values. Every value comes back as the text PostgreSQL itself prints, which is exact for the
//! types a JavaScript number or date would round (`bigint`, `numeric`, `timestamptz`), and `NULL` stays `None`.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use tokio_postgres::types::ToSql;

use crate::catalog::contains_pattern;
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal, quote_qualified};
use crate::relations::MAX_BATCH;

pub const DEFAULT_PAGE_SIZE: i64 = 50;
pub const MAX_PAGE_SIZE: i64 = 500;
/// Characters of a value a page carries. A longer value is cut, and marked, so one huge cell can't make a page
/// that big. The columns that identify a row are never cut: a cut key would delete the wrong row.
pub const MAX_CELL: usize = 1000;
/// Rows counted before giving up and saying "more than". Counting a large table to the end is slow.
pub const COUNT_CAP: i64 = 10_000;
pub const MAX_CONDITIONS: usize = 12;
pub const MAX_SORTS: usize = 4;
pub const MAX_VALUE: usize = 2000;
/// Longest a browse query may run, so one on a large table can't hold the server for ever.
const QUERY_TIMEOUT: &str = "20s";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub name: String,
    /// As PostgreSQL writes it: `character varying(40)`, `numeric(10,2)`.
    pub data_type: String,
    /// The type's own name, such as `int4`, `jsonb` or `bytea`.
    pub type_name: String,
    /// `pg_type.typcategory`: `N` numeric, `B` boolean, `D` date and time, `S` string, `A` array…
    pub category: String,
    pub not_null: bool,
    /// The expression that fills the column when a row doesn't give it. Not set for a generated column.
    pub default: Option<String>,
    /// `always` or `by_default` for an identity column.
    pub identity: Option<&'static str>,
    /// Computed by PostgreSQL from other columns: it can't be given a value.
    pub generated: bool,
    /// The labels of an enum type, in their order.
    pub enum_values: Option<Vec<String>>,
    /// The type without its modifier, the one a value is cast to.
    #[serde(skip)]
    pub(crate) cast: String,
}

impl Column {
    /// PostgreSQL decides its value: a row can only leave it at `DEFAULT`.
    pub fn locked(&self) -> bool {
        self.generated || self.identity == Some("always")
    }
}

/// A foreign key, so a value in its columns can link to the row it points at.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKey {
    pub columns: Vec<String>,
    pub schema: String,
    pub table: String,
    pub referenced_columns: Vec<String>,
}

/// What a page needs to know about a relation before it reads any row.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    pub columns: Vec<Column>,
    /// The columns that identify one row, in order: the primary key, or else the smallest unique index whose
    /// columns can't be null. Empty when there is none, or the relation isn't a table: its rows are read-only.
    pub key: Vec<String>,
    pub foreign_keys: Vec<ForeignKey>,
    /// `reltuples`, for a page of a large table that can't afford to count.
    pub estimate: Option<i64>,
    /// Whether rows can be inserted: plain and partitioned tables.
    pub writable: bool,
    /// Whether rows have a `ctid`: plain tables and materialized views, but not views or partitioned tables.
    #[serde(skip)]
    pub(crate) has_ctid: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// Text contains the value, ignoring case.
    Contains,
    Begins,
    Ends,
    Null,
    NotNull,
}

impl Operator {
    fn takes_value(self) -> bool {
        !matches!(self, Self::Null | Self::NotNull)
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "<>",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            _ => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    pub column: String,
    pub operator: Operator,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sort {
    pub column: String,
    #[serde(default)]
    pub descending: bool,
}

/// Which rows, in which order.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub offset: i64,
    pub limit: i64,
    /// All of them have to hold.
    pub conditions: Vec<Condition>,
    pub sort: Vec<Sort>,
}

/// One page of rows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rows {
    /// One entry per column of the table, in its order. `None` is `NULL`.
    pub rows: Vec<Vec<Option<String>>>,
    /// The `[row, column]` cells whose value was cut at `MAX_CELL` characters.
    pub truncated: Vec<[usize; 2]>,
    pub offset: i64,
    pub has_more: bool,
    /// How many rows match, up to `COUNT_CAP`.
    pub total: i64,
    /// `false` when `total` stopped at `COUNT_CAP`: there are more.
    pub total_exact: bool,
    /// The query as it reads with the values in place, to show and copy. It is not what ran.
    pub sql: String,
}

const HEAD: &str = "
    SELECT c.oid, c.relkind::text, CASE WHEN c.reltuples < 0 THEN NULL ELSE c.reltuples::int8 END
      FROM pg_catalog.pg_class c
      JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
     WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p', 'v', 'm', 'f')";

const COLUMNS: &str = "
    SELECT a.attname::text,
           pg_catalog.format_type(a.atttypid, a.atttypmod),
           pg_catalog.format_type(a.atttypid, NULL),
           t.typname::text,
           t.typcategory::text,
           a.attnotnull,
           CASE WHEN a.attgenerated = '' THEN pg_catalog.pg_get_expr(d.adbin, d.adrelid) END,
           a.attidentity::text,
           a.attgenerated <> '',
           CASE WHEN t.typtype = 'e'
                THEN ARRAY(SELECT e.enumlabel::text FROM pg_catalog.pg_enum e
                            WHERE e.enumtypid = t.oid ORDER BY e.enumsortorder) END
      FROM pg_catalog.pg_attribute a
      JOIN pg_catalog.pg_type t ON t.oid = a.atttypid
      LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
     WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped
     ORDER BY a.attnum";

/// The primary key, or else the smallest unique index with no expression, no `WHERE` and only `NOT NULL` columns.
const KEY: &str = "
    SELECT ARRAY(SELECT a.attname::text
                   FROM generate_subscripts(i.indkey, 1) AS s
                   JOIN pg_catalog.pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = i.indkey[s]
                  WHERE s < i.indnkeyatts
                  ORDER BY s)
      FROM pg_catalog.pg_index i
     WHERE i.indrelid = $1 AND i.indisunique AND i.indisvalid AND i.indpred IS NULL AND i.indimmediate
       AND NOT EXISTS (SELECT 1
                         FROM generate_subscripts(i.indkey, 1) AS s
                         LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = i.indkey[s]
                        WHERE s < i.indnkeyatts AND (a.attnum IS NULL OR NOT a.attnotnull))
     ORDER BY i.indisprimary DESC, i.indnkeyatts, i.indexrelid
     LIMIT 1";

const FOREIGN_KEYS: &str = "
    SELECT ARRAY(SELECT a.attname::text
                   FROM unnest(c.conkey) WITH ORDINALITY AS k(attnum, position)
                   JOIN pg_catalog.pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum
                  ORDER BY k.position),
           rn.nspname::text,
           rc.relname::text,
           ARRAY(SELECT a.attname::text
                   FROM unnest(c.confkey) WITH ORDINALITY AS k(attnum, position)
                   JOIN pg_catalog.pg_attribute a ON a.attrelid = c.confrelid AND a.attnum = k.attnum
                  ORDER BY k.position)
      FROM pg_catalog.pg_constraint c
      JOIN pg_catalog.pg_class rc ON rc.oid = c.confrelid
      JOIN pg_catalog.pg_namespace rn ON rn.oid = rc.relnamespace
     WHERE c.conrelid = $1 AND c.contype = 'f'
     ORDER BY c.conname";

/// The relation's columns, key and foreign keys, or `None` if there is no such table, view, materialized view or
/// foreign table. A sequence has no rows worth browsing.
pub async fn describe(client: &Client, schema: &str, name: &str) -> Result<Option<Table>> {
    let Some(head) = client.query_opt(HEAD, &[&schema, &name]).await? else {
        return Ok(None);
    };
    let oid: u32 = head.get(0);
    let relkind: String = head.get(1);
    let is_table = matches!(relkind.as_str(), "r" | "p");
    let (columns, key, foreign_keys) = tokio::try_join!(
        async { client.query(COLUMNS, &[&oid]).await },
        async {
            if is_table {
                client.query_opt(KEY, &[&oid]).await
            } else {
                Ok(None)
            }
        },
        async {
            if is_table {
                client.query(FOREIGN_KEYS, &[&oid]).await
            } else {
                Ok(Vec::new())
            }
        },
    )?;

    Ok(Some(Table {
        columns: columns
            .iter()
            .map(|row| Column {
                name: row.get(0),
                data_type: row.get(1),
                cast: row.get(2),
                type_name: row.get(3),
                category: row.get(4),
                not_null: row.get(5),
                default: row.get(6),
                identity: match row.get::<_, String>(7).as_str() {
                    "a" => Some("always"),
                    "d" => Some("by_default"),
                    _ => None,
                },
                generated: row.get(8),
                enum_values: row.get(9),
            })
            .collect(),
        key: key.map(|row| row.get(0)).unwrap_or_default(),
        foreign_keys: foreign_keys
            .iter()
            .map(|row| ForeignKey {
                columns: row.get(0),
                schema: row.get(1),
                table: row.get(2),
                referenced_columns: row.get(3),
            })
            .collect(),
        estimate: head.get(2),
        writable: is_table,
        has_ctid: matches!(relkind.as_str(), "r" | "m"),
    }))
}

impl Table {
    pub(crate) fn column(&self, name: &str) -> Result<&Column> {
        self.columns
            .iter()
            .find(|column| column.name == name)
            .ok_or_else(|| Error::Invalid(format!("there is no column `{name}`")))
    }

    /// Whether a person can pick rows of it to change or delete.
    pub fn editable(&self) -> bool {
        !self.key.is_empty()
    }

    /// The condition that picks the row whose key is `key` (the values of `self.key`, in order), its values added
    /// to `params`.
    pub(crate) fn matching(&self, key: &[String], params: &mut Vec<String>) -> Result<String> {
        if key.len() != self.key.len() || key.iter().any(|value| value.chars().count() > MAX_VALUE) {
            return Err(Error::Invalid("a row's key doesn't match the table's".to_owned()));
        }

        let mut parts = Vec::with_capacity(key.len());

        for (name, value) in self.key.iter().zip(key) {
            let column = self.column(name)?;

            params.push(value.clone());
            parts.push(format!(
                "{} = (${}::text)::{}",
                quote_ident(&column.name)?,
                params.len(),
                column.cast
            ));
        }

        Ok(format!("({})", parts.join(" AND ")))
    }
}

/// The text parameters of a statement, and the statement with them written in, for showing.
#[derive(Default)]
struct Filter {
    /// `WHERE …`, or nothing.
    clause: String,
    params: Vec<String>,
    display: String,
}

fn filter(table: &Table, conditions: &[Condition]) -> Result<Filter> {
    if conditions.len() > MAX_CONDITIONS {
        return Err(Error::Invalid(format!("at most {MAX_CONDITIONS} conditions")));
    }

    let mut parts = Vec::new();
    let mut shown = Vec::new();
    let mut params = Vec::new();

    for condition in conditions {
        let column = table.column(&condition.column)?;
        let name = quote_ident(&column.name)?;
        let operator = condition.operator;

        if operator.takes_value() && condition.value.chars().count() > MAX_VALUE {
            return Err(Error::Invalid(format!("a value is longer than {MAX_VALUE} characters")));
        }

        let (clause, display) = match operator {
            Operator::Null => (format!("{name} IS NULL"), format!("{name} IS NULL")),
            Operator::NotNull => (format!("{name} IS NOT NULL"), format!("{name} IS NOT NULL")),
            Operator::Contains | Operator::Begins | Operator::Ends => {
                let pattern = contains_pattern(&condition.value);
                let pattern = match operator {
                    Operator::Begins => pattern[1..].to_owned(),
                    Operator::Ends => pattern[..pattern.len() - 1].to_owned(),
                    _ => pattern,
                };

                params.push(pattern.clone());

                (
                    format!("{name}::text ILIKE ${}", params.len()),
                    format!("{name}::text ILIKE {}", quote_literal(&pattern)?),
                )
            }
            _ => {
                params.push(condition.value.clone());

                (
                    format!(
                        "{name} {} (${}::text)::{}",
                        operator.symbol(),
                        params.len(),
                        column.cast
                    ),
                    format!("{name} {} {}", operator.symbol(), quote_literal(&condition.value)?),
                )
            }
        };

        parts.push(clause);
        shown.push(display);
    }

    if parts.is_empty() {
        return Ok(Filter::default());
    }

    Ok(Filter {
        clause: format!(" WHERE {}", parts.join(" AND ")),
        params,
        display: format!(" WHERE {}", shown.join(" AND ")),
    })
}

/// `ORDER BY`: what was asked for, or else the key. A table that is sorted gets its physical position as the last
/// criterion, so two rows that tie never swap between pages.
///
/// A bare name in `ORDER BY` means the output column of that name before it means the input column, and the keys
/// are selected as text under their own name. So the statement that runs qualifies the columns with `relation`
/// (`"s"."t"."id"`), which only ever means the input column; the one shown to the person doesn't need to.
fn order(table: &Table, sort: &[Sort], relation: Option<&str>) -> Result<String> {
    if sort.len() > MAX_SORTS {
        return Err(Error::Invalid(format!("at most {MAX_SORTS} sort columns")));
    }

    let name = |column: &str| -> Result<String> {
        Ok(match relation {
            Some(relation) => format!("{relation}.{}", quote_ident(column)?),
            None => quote_ident(column)?,
        })
    };
    let mut parts = Vec::new();
    let mut seen = HashSet::new();

    for criterion in sort {
        let column = table.column(&criterion.column)?;

        if seen.insert(&column.name) {
            parts.push(format!(
                "{}{}",
                name(&column.name)?,
                if criterion.descending { " DESC" } else { "" }
            ));
        }
    }

    if parts.is_empty() {
        for key in &table.key {
            parts.push(name(key)?);
        }
    } else if table.has_ctid {
        parts.push("ctid".to_owned());
    }

    Ok(if parts.is_empty() {
        String::new()
    } else {
        format!(" ORDER BY {}", parts.join(", "))
    })
}

/// How a column is read: as PostgreSQL prints it, cut when it's long. `bytea` is cut before it is printed.
fn select_item(table: &Table, column: &Column) -> Result<String> {
    let name = quote_ident(&column.name)?;

    Ok(if table.key.contains(&column.name) {
        format!("{name}::text")
    } else if column.type_name == "bytea" {
        format!(
            "left('\\x' || encode(substring({name} from 1 for {}), 'hex'), {})",
            MAX_CELL / 2 + 100,
            MAX_CELL + 1
        )
    } else {
        format!("left({name}::text, {})", MAX_CELL + 1)
    })
}

pub(crate) fn bind<'a>(params: &'a [String], numbers: &'a [i64]) -> Vec<&'a (dyn ToSql + Sync)> {
    params
        .iter()
        .map(|param| param as &(dyn ToSql + Sync))
        .chain(numbers.iter().map(|number| number as &(dyn ToSql + Sync)))
        .collect()
}

/// A page of rows, and how many rows match. It runs in a read-only transaction with a time limit.
pub async fn rows(client: &mut Client, schema: &str, name: &str, table: &Table, request: &Request) -> Result<Rows> {
    let limit = request.limit.clamp(1, MAX_PAGE_SIZE);
    let offset = request.offset.max(0);
    let relation = quote_qualified(schema, name)?;
    let filter = filter(table, &request.conditions)?;
    let shown_order = order(table, &request.sort, None)?;
    let order = order(table, &request.sort, Some(&relation))?;
    let items = table
        .columns
        .iter()
        .map(|column| select_item(table, column))
        .collect::<Result<Vec<_>>>()?
        .join(", ");
    let count = filter.params.len();
    let select = format!(
        "SELECT {items} FROM {relation}{}{order} LIMIT ${} OFFSET ${}",
        filter.clause,
        count + 1,
        count + 2
    );
    let tail = format!(" LIMIT {limit} OFFSET {offset}");
    let sql = format!("SELECT * FROM {relation}{}{shown_order}{tail}", filter.display);

    let transaction = client.build_transaction().read_only(true).start().await?;

    transaction
        .batch_execute(&format!("SET LOCAL statement_timeout = '{QUERY_TIMEOUT}'"))
        .await?;

    // One more row than the page holds says whether there is a next page without counting.
    let fetched = transaction
        .query(&select, &bind(&filter.params, &[limit + 1, offset]))
        .await?;
    let has_more = fetched.len() as i64 > limit;
    let mut rows = Vec::with_capacity(fetched.len().min(limit as usize));
    let mut truncated = Vec::new();

    for (index, row) in fetched.iter().take(limit as usize).enumerate() {
        let mut cells = Vec::with_capacity(table.columns.len());

        for (position, _) in table.columns.iter().enumerate() {
            let mut value: Option<String> = row.get(position);

            // The key came whole from the query; every other value came with one character over the limit.
            if !table.key.contains(&table.columns[position].name)
                && let Some(text) = &mut value
                && let Some((cut, _)) = text.char_indices().nth(MAX_CELL)
            {
                text.truncate(cut);
                truncated.push([index, position]);
            }

            cells.push(value);
        }

        rows.push(cells);
    }

    let (total, total_exact) = if !has_more {
        (offset + rows.len() as i64, true)
    } else {
        let counted: i64 = transaction
            .query_one(
                &format!(
                    "SELECT count(*) FROM (SELECT 1 FROM {relation}{} LIMIT {}) AS counted",
                    filter.clause,
                    COUNT_CAP + 1
                ),
                &bind(&filter.params, &[]),
            )
            .await?
            .get(0);

        (counted.min(COUNT_CAP), counted <= COUNT_CAP)
    };

    transaction.commit().await?;

    Ok(Rows {
        rows,
        truncated,
        offset,
        has_more,
        total,
        total_exact,
        sql,
    })
}

/// Deletes the rows whose key is one of `keys`, each the values of `Table::key` in order. All of them or none,
/// and the number deleted is returned: fewer than asked means another session got to some first.
pub async fn delete(client: &Client, schema: &str, name: &str, table: &Table, keys: &[Vec<String>]) -> Result<u64> {
    if !table.editable() {
        return Err(Error::Invalid(
            "this table has no key that identifies its rows".to_owned(),
        ));
    }

    if keys.is_empty() || keys.len() > MAX_BATCH {
        return Err(Error::Invalid(format!("choose between 1 and {MAX_BATCH} rows")));
    }

    let mut params = Vec::with_capacity(keys.len() * table.key.len());
    let alternatives = keys
        .iter()
        .map(|key| table.matching(key, &mut params))
        .collect::<Result<Vec<_>>>()?;

    let affected = client
        .execute(
            &format!(
                "DELETE FROM {} WHERE {}",
                quote_qualified(schema, name)?,
                alternatives.join(" OR ")
            ),
            &bind(&params, &[]),
        )
        .await?;

    Ok(affected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, cast: &str, type_name: &str) -> Column {
        Column {
            name: name.to_owned(),
            data_type: cast.to_owned(),
            type_name: type_name.to_owned(),
            category: "S".to_owned(),
            not_null: false,
            default: None,
            identity: None,
            generated: false,
            enum_values: None,
            cast: cast.to_owned(),
        }
    }

    fn table(key: &[&str], heap: bool) -> Table {
        Table {
            columns: vec![
                column("id", "integer", "int4"),
                column("name", "text", "text"),
                column("blob", "bytea", "bytea"),
            ],
            key: key.iter().map(|name| (*name).to_owned()).collect(),
            foreign_keys: Vec::new(),
            estimate: None,
            writable: heap,
            has_ctid: heap,
        }
    }

    fn condition(column: &str, operator: Operator, value: &str) -> Condition {
        Condition {
            column: column.to_owned(),
            operator,
            value: value.to_owned(),
        }
    }

    #[test]
    fn values_are_parameters_cast_to_the_columns_type() {
        let table = table(&["id"], true);
        let filter = filter(
            &table,
            &[
                condition("id", Operator::Ge, "5"),
                condition("name", Operator::Contains, "50%_off"),
                condition("name", Operator::Begins, "a"),
                condition("blob", Operator::Null, ""),
            ],
        )
        .unwrap();

        assert_eq!(
            filter.clause,
            " WHERE \"id\" >= ($1::text)::integer AND \"name\"::text ILIKE $2 AND \"name\"::text ILIKE $3 AND \"blob\" IS NULL"
        );
        assert_eq!(filter.params, ["5", "%50\\%\\_off%", "a%"]);
        assert_eq!(
            filter.display,
            " WHERE \"id\" >= '5' AND \"name\"::text ILIKE E'%50\\\\%\\\\_off%' AND \"name\"::text ILIKE 'a%' AND \"blob\" IS NULL"
        );
    }

    #[test]
    fn a_value_never_reaches_the_statement_text() {
        let table = table(&[], true);
        let hostile = "x'; DROP TABLE users; --";
        let filter = filter(&table, &[condition("name", Operator::Eq, hostile)]).unwrap();

        assert!(!filter.clause.contains("DROP"), "{}", filter.clause);
        assert_eq!(filter.params, [hostile]);
    }

    #[test]
    fn only_the_tables_own_columns_can_be_named() {
        let table = table(&[], true);

        assert!(filter(&table, &[condition("nope", Operator::Eq, "1")]).is_err());
        assert!(filter(&table, &[condition("id\" = 1 OR \"1", Operator::Eq, "1")]).is_err());
        assert!(
            order(
                &table,
                &[Sort {
                    column: "nope".into(),
                    descending: false
                }],
                None
            )
            .is_err()
        );
        assert!(filter(&table, &vec![condition("id", Operator::Null, ""); MAX_CONDITIONS + 1]).is_err());
        assert!(filter(&table, &[condition("name", Operator::Eq, &"x".repeat(MAX_VALUE + 1))]).is_err());
    }

    #[test]
    fn rows_come_in_key_order_unless_sorted_and_ties_keep_their_place() {
        let sort = |column: &str, descending| Sort {
            column: column.to_owned(),
            descending,
        };

        assert_eq!(order(&table(&["id"], true), &[], None).unwrap(), " ORDER BY \"id\"");
        assert_eq!(
            order(&table(&["id"], true), &[], Some("\"s\".\"t\"")).unwrap(),
            " ORDER BY \"s\".\"t\".\"id\"",
            "qualified, so it can't mean the key as text"
        );
        assert_eq!(
            order(&table(&[], true), &[], None).unwrap(),
            "",
            "no key: leave the order alone"
        );
        assert_eq!(
            order(
                &table(&["id"], true),
                &[sort("name", true), sort("name", false), sort("id", false)],
                None
            )
            .unwrap(),
            " ORDER BY \"name\" DESC, \"id\", ctid"
        );
        assert_eq!(
            order(&table(&[], false), &[sort("name", false)], None).unwrap(),
            " ORDER BY \"name\"",
            "a view has no ctid"
        );
    }

    #[test]
    fn long_values_are_cut_in_the_query_except_the_keys() {
        let table = table(&["id"], true);
        let item = |name: &str| select_item(&table, table.column(name).unwrap()).unwrap();

        assert_eq!(item("id"), "\"id\"::text");
        assert_eq!(item("name"), "left(\"name\"::text, 1001)");
        assert!(
            item("blob").starts_with("left('\\x' || encode(substring(\"blob\" from 1 for 600)"),
            "{}",
            item("blob")
        );
    }
}
