//! Writes a `SELECT` over related tables from what a form chose. Tables join only through their foreign keys,
//! names are checked against the catalog and quoted, and values go as literals: the script ends up in the editor,
//! where the person reads it before running it with their own privileges.

use serde::Deserialize;

use crate::diagram::{Diagram, ForeignKey, Table};
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal, quote_qualified};

pub const MAX_TABLES: usize = 16;
pub const MAX_COLUMNS: usize = 200;
pub const MAX_FILTERS: usize = 50;
const MAX_VALUE: usize = 10_000;
const MAX_ROWS: u32 = 1_000_000;
const MAX_NAME_BYTES: usize = 63;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub tables: Vec<Source>,
    pub columns: Vec<Output>,
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// Keeps the rows that meet any filter, instead of all of them.
    #[serde(default)]
    pub match_any: bool,
    #[serde(default)]
    pub distinct: bool,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub schema: String,
    pub name: String,
    /// How it joins the ones before. `None` only for the first.
    #[serde(default)]
    pub join: Option<Join>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Join {
    /// The earlier table, by its place in `tables`.
    pub from: usize,
    /// The foreign key that relates both.
    pub constraint: String,
    /// The earlier table holds the key and this one is referenced; otherwise the other way round.
    pub to_parent: bool,
    /// Keeps the rows before that have no match.
    #[serde(default)]
    pub left: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    pub table: usize,
    /// `None` only for `count(*)`.
    pub column: Option<String>,
    #[serde(default)]
    pub aggregate: Option<Aggregate>,
    #[serde(default)]
    pub alias: Option<String>,
    /// Outputs sort in the order they are listed.
    #[serde(default)]
    pub sort: Option<Direction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Aggregate {
    Count,
    CountDistinct,
    Sum,
    Average,
    Minimum,
    Maximum,
}

impl Aggregate {
    fn function(self) -> &'static str {
        match self {
            Self::Count | Self::CountDistinct => "count",
            Self::Sum => "sum",
            Self::Average => "avg",
            Self::Minimum => "min",
            Self::Maximum => "max",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    pub table: usize,
    pub column: String,
    pub operator: Operator,
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Operator {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Like,
    Ilike,
    In,
    IsNull,
    IsNotNull,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

/// A table of the selection, as found in the catalog, and the name the script calls it by.
struct Named<'a> {
    table: &'a Table,
    name: String,
}

/// `base`, or `base_2`, `base_3`..., cut to what an identifier may hold.
fn unused(base: &str, taken: &[String]) -> String {
    let mut number = 1;

    loop {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!("_{number}")
        };
        let mut end = base.len().min(MAX_NAME_BYTES - suffix.len());

        while !base.is_char_boundary(end) {
            end -= 1;
        }

        let name = format!("{}{suffix}", &base[..end]);

        if !taken.contains(&name) {
            return name;
        }

        number += 1;
    }
}

fn column(sources: &[Named<'_>], table: usize, column: &str) -> Result<(String, String)> {
    let source = sources.get(table).ok_or_else(|| invalid("no existe esa tabla"))?;
    let found = source
        .table
        .columns
        .iter()
        .find(|candidate| candidate.name == column)
        .ok_or_else(|| invalid(format!("no existe la columna «{column}»")))?;

    Ok((
        format!("{}.{}", quote_ident(&source.name)?, quote_ident(column)?),
        found.type_name.clone(),
    ))
}

/// The key that joins `new` to the table `join` names, with the side that holds it.
fn key<'a>(diagram: &'a Diagram, sources: &[Named<'_>], new: &Table, join: &Join) -> Result<&'a ForeignKey> {
    let earlier = sources
        .get(join.from)
        .ok_or_else(|| invalid("una tabla solo se une a una anterior"))?
        .table;
    let (child, parent) = if join.to_parent { (earlier, new) } else { (new, earlier) };

    diagram
        .foreign_keys
        .iter()
        .find(|key| {
            key.name == join.constraint
                && key.schema == child.schema
                && key.table == child.name
                && key.target_schema == parent.schema
                && key.target_table == parent.name
        })
        .ok_or_else(|| {
            invalid(format!(
                "ninguna clave foránea «{}» relaciona esas tablas",
                join.constraint
            ))
        })
}

/// `FROM` and its joins, and the tables by the names they got there.
fn from<'a>(diagram: &'a Diagram, chosen: &[Source]) -> Result<(String, Vec<Named<'a>>)> {
    let mut sources: Vec<Named<'a>> = Vec::with_capacity(chosen.len());
    let mut taken = Vec::with_capacity(chosen.len());
    let mut text = String::new();

    for source in chosen {
        let table = diagram
            .tables
            .iter()
            .find(|table| table.schema == source.schema && table.name == source.name)
            .ok_or_else(|| invalid(format!("no existe la tabla «{}.{}»", source.schema, source.name)))?;
        let name = unused(&table.name, &taken);
        let mut target = quote_qualified(&table.schema, &table.name)?;

        if name != table.name {
            target.push_str(&format!(" AS {}", quote_ident(&name)?));
        }

        match (&source.join, sources.is_empty()) {
            (None, true) => text.push_str(&format!("FROM {target}")),
            (Some(join), false) => {
                let key = key(diagram, &sources, table, join)?;
                let this = quote_ident(&name)?;
                let other = quote_ident(&sources[join.from].name)?;
                let (child, parent) = if join.to_parent {
                    (&other, &this)
                } else {
                    (&this, &other)
                };
                let conditions = key
                    .columns
                    .iter()
                    .zip(&key.target_columns)
                    .map(|(referencing, referenced)| {
                        Ok(format!(
                            "{parent}.{} = {child}.{}",
                            quote_ident(referenced)?,
                            quote_ident(referencing)?
                        ))
                    })
                    .collect::<Result<Vec<_>>>()?;
                let kind = if join.left { "LEFT JOIN" } else { "JOIN" };

                text.push_str(&format!("\n{kind} {target} ON {}", conditions.join(" AND ")));
            }
            _ => return Err(invalid("la primera tabla abre la consulta y las demás se unen a ella")),
        }

        taken.push(name.clone());
        sources.push(Named { table, name });
    }

    Ok((text, sources))
}

/// The lines of the select list, what to group by and what to sort by.
fn outputs(sources: &[Named<'_>], chosen: &[Output]) -> Result<(Vec<String>, Vec<String>, Vec<String>)> {
    // What PostgreSQL would call each one; two alike get a name that tells them apart.
    let implicit: Vec<String> = chosen
        .iter()
        .map(|output| match (output.aggregate, &output.column) {
            (Some(aggregate), _) => aggregate.function().to_owned(),
            (None, column) => column.clone().unwrap_or_default(),
        })
        .collect();
    let mut taken: Vec<String> = chosen
        .iter()
        .filter_map(|output| output.alias.clone().filter(|alias| !alias.is_empty()))
        .collect();
    let mut lines = Vec::with_capacity(chosen.len());
    let mut plain: Vec<String> = Vec::new();
    let mut sorted = Vec::new();
    let aggregated = chosen.iter().any(|output| output.aggregate.is_some());

    for (place, output) in chosen.iter().enumerate() {
        let expression = match (&output.column, output.aggregate) {
            (Some(name), aggregate) => {
                let (expression, _) = column(sources, output.table, name)?;

                match aggregate {
                    Some(Aggregate::CountDistinct) => format!("count(DISTINCT {expression})"),
                    Some(aggregate) => format!("{}({expression})", aggregate.function()),
                    None => expression,
                }
            }
            (None, Some(Aggregate::Count)) => "count(*)".to_owned(),
            (None, _) => return Err(invalid("solo count(*) va sin columna")),
        };
        let alias = match output.alias.as_deref().filter(|alias| !alias.is_empty()) {
            Some(alias) => Some(alias.to_owned()),
            None if implicit.iter().filter(|name| **name == implicit[place]).count() > 1 => {
                let prefix = match output.aggregate {
                    Some(aggregate) => aggregate.function(),
                    None => sources.get(output.table).map_or("", |source| source.name.as_str()),
                };
                let base = match &output.column {
                    Some(column) => format!("{prefix}_{column}"),
                    None => prefix.to_owned(),
                };
                let name = unused(&base, &taken);

                taken.push(name.clone());

                Some(name)
            }
            None => None,
        };

        if aggregated && output.aggregate.is_none() && !plain.contains(&expression) {
            plain.push(expression.clone());
        }

        match output.sort {
            Some(Direction::Ascending) => sorted.push(expression.clone()),
            Some(Direction::Descending) => sorted.push(format!("{expression} DESC")),
            None => {}
        }

        lines.push(match alias {
            Some(alias) => format!("{expression} AS {}", quote_ident(&alias)?),
            None => expression,
        });
    }

    Ok((lines, plain, sorted))
}

/// Whether `LIKE` can compare the type as it is.
fn textual(type_name: &str) -> bool {
    !type_name.ends_with("[]")
        && (type_name == "text"
            || type_name == "name"
            || type_name.starts_with("character")
            || type_name.ends_with("citext"))
}

/// Whether an empty value can only fail for the type, as `id = ''` does. Domains and the rest are left to PostgreSQL.
fn refuses_empty(type_name: &str) -> bool {
    type_name.ends_with("[]")
        || type_name.starts_with("numeric")
        || type_name.starts_with("time")
        || matches!(
            type_name,
            "smallint"
                | "integer"
                | "bigint"
                | "real"
                | "double precision"
                | "boolean"
                | "date"
                | "interval"
                | "uuid"
                | "json"
                | "jsonb"
        )
}

fn condition(sources: &[Named<'_>], filter: &Filter) -> Result<String> {
    let (expression, type_name) = column(sources, filter.table, &filter.column)?;
    let value = || {
        filter
            .value
            .as_deref()
            .filter(|value| value.len() <= MAX_VALUE)
            .ok_or_else(|| {
                invalid(format!(
                    "el filtro de «{}» necesita un valor de hasta {MAX_VALUE} bytes",
                    filter.column
                ))
            })
    };
    let compared = |operator: &str| {
        let value = value()?;

        if value.is_empty() && refuses_empty(&type_name) {
            return Err(invalid(format!("escribe un valor en el filtro de «{}»", filter.column)));
        }

        Ok(format!("{expression} {operator} {}", quote_literal(value)?))
    };
    let matched = |operator: &str| {
        let cast = if textual(&type_name) { "" } else { "::text" };

        Ok(format!("{expression}{cast} {operator} {}", quote_literal(value()?)?))
    };

    match filter.operator {
        Operator::Equal => compared("="),
        Operator::NotEqual => compared("<>"),
        Operator::Less => compared("<"),
        Operator::LessOrEqual => compared("<="),
        Operator::Greater => compared(">"),
        Operator::GreaterOrEqual => compared(">="),
        Operator::Like => matched("LIKE"),
        Operator::Ilike => matched("ILIKE"),
        Operator::In => {
            let items = value()?
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(quote_literal)
                .collect::<Result<Vec<_>>>()?;

            if items.is_empty() {
                return Err(invalid(format!("la lista de «{}» está vacía", filter.column)));
            }

            Ok(format!("{expression} IN ({})", items.join(", ")))
        }
        Operator::IsNull => Ok(format!("{expression} IS NULL")),
        Operator::IsNotNull => Ok(format!("{expression} IS NOT NULL")),
    }
}

/// The script for `selection`, over the tables `diagram` found.
pub fn build(diagram: &Diagram, selection: &Selection) -> Result<String> {
    if !(1..=MAX_TABLES).contains(&selection.tables.len()) {
        return Err(invalid(format!("elige entre 1 y {MAX_TABLES} tablas")));
    }

    if !(1..=MAX_COLUMNS).contains(&selection.columns.len()) {
        return Err(invalid(format!("elige entre 1 y {MAX_COLUMNS} columnas")));
    }

    if selection.filters.len() > MAX_FILTERS {
        return Err(invalid(format!("como máximo {MAX_FILTERS} filtros")));
    }

    let (from, sources) = from(diagram, &selection.tables)?;
    let (lines, plain, sorted) = outputs(&sources, &selection.columns)?;
    let distinct = if selection.distinct { " DISTINCT" } else { "" };
    let mut script = format!("SELECT{distinct}\n    {}\n{from}", lines.join(",\n    "));
    let conditions = selection
        .filters
        .iter()
        .map(|filter| condition(&sources, filter))
        .collect::<Result<Vec<_>>>()?;

    if !conditions.is_empty() {
        let joiner = if selection.match_any { "\n   OR " } else { "\n  AND " };

        script.push_str(&format!("\nWHERE {}", conditions.join(joiner)));
    }

    if !plain.is_empty() {
        script.push_str(&format!("\nGROUP BY {}", plain.join(", ")));
    }

    if !sorted.is_empty() {
        script.push_str(&format!("\nORDER BY {}", sorted.join(", ")));
    }

    if let Some(limit) = selection.limit {
        if !(1..=MAX_ROWS).contains(&limit) {
            return Err(invalid(format!("el límite va de 1 a {MAX_ROWS}")));
        }

        script.push_str(&format!("\nLIMIT {limit}"));
    }

    script.push(';');

    Ok(script)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::diagram::Column;

    fn table(name: &str, columns: &[(&str, &str)]) -> Table {
        Table {
            schema: "shop".to_owned(),
            name: name.to_owned(),
            kind: "tables",
            columns: columns
                .iter()
                .map(|(name, type_name)| Column {
                    name: (*name).to_owned(),
                    type_name: (*type_name).to_owned(),
                    not_null: false,
                    primary_key: *name == "id",
                })
                .collect(),
        }
    }

    fn foreign(name: &str, table: &str, column: &str, target: &str) -> ForeignKey {
        ForeignKey {
            name: name.to_owned(),
            schema: "shop".to_owned(),
            table: table.to_owned(),
            columns: vec![column.to_owned()],
            target_schema: "shop".to_owned(),
            target_table: target.to_owned(),
            target_columns: vec!["id".to_owned()],
            on_delete: "NO ACTION".to_owned(),
            on_update: "NO ACTION".to_owned(),
        }
    }

    fn catalog() -> Diagram {
        Diagram {
            schemas: vec!["shop".to_owned()],
            tables: vec![
                table(
                    "orders",
                    &[("id", "integer"), ("buyer", "integer"), ("total", "numeric(10,2)")],
                ),
                table(
                    "buyers",
                    &[
                        ("id", "integer"),
                        ("name", "text"),
                        ("boss", "integer"),
                        ("a\"b", "text"),
                    ],
                ),
            ],
            foreign_keys: vec![
                foreign("orders_buyer", "orders", "buyer", "buyers"),
                foreign("buyers_boss", "buyers", "boss", "buyers"),
            ],
            truncated: false,
        }
    }

    fn written(selection: Value) -> Result<String> {
        build(&catalog(), &serde_json::from_value(selection).unwrap())
    }

    fn refused(selection: Value) -> String {
        written(selection).unwrap_err().to_string()
    }

    #[test]
    fn joins_filters_groups_and_sorts() {
        let script = written(json!({
            "tables": [
                { "schema": "shop", "name": "orders" },
                { "schema": "shop", "name": "buyers", "join": { "from": 0, "constraint": "orders_buyer", "toParent": true, "left": true } },
            ],
            "columns": [
                { "table": 1, "column": "name", "sort": "ascending" },
                { "table": 0, "column": null, "aggregate": "count", "alias": "orders" },
                { "table": 0, "column": "total", "aggregate": "sum", "sort": "descending" },
            ],
            "filters": [
                { "table": 0, "column": "total", "operator": "greater", "value": "10" },
                { "table": 1, "column": "name", "operator": "ilike", "value": "a%" },
                { "table": 0, "column": "id", "operator": "like", "value": "1%" },
                { "table": 0, "column": "buyer", "operator": "isNotNull" },
            ],
            "limit": 50,
        }))
        .unwrap();

        assert_eq!(
            script,
            r#"SELECT
    "buyers"."name",
    count(*) AS "orders",
    sum("orders"."total")
FROM "shop"."orders"
LEFT JOIN "shop"."buyers" ON "buyers"."id" = "orders"."buyer"
WHERE "orders"."total" > '10'
  AND "buyers"."name" ILIKE 'a%'
  AND "orders"."id"::text LIKE '1%'
  AND "orders"."buyer" IS NOT NULL
GROUP BY "buyers"."name"
ORDER BY "buyers"."name", sum("orders"."total") DESC
LIMIT 50;"#
        );
    }

    #[test]
    fn a_table_joined_twice_gets_a_second_name_and_its_columns_tell_apart() {
        let script = written(json!({
            "tables": [
                { "schema": "shop", "name": "buyers" },
                { "schema": "shop", "name": "buyers", "join": { "from": 0, "constraint": "buyers_boss", "toParent": true } },
            ],
            "columns": [{ "table": 0, "column": "name" }, { "table": 1, "column": "name" }],
            "distinct": true,
        }))
        .unwrap();

        assert_eq!(
            script,
            r#"SELECT DISTINCT
    "buyers"."name" AS "buyers_name",
    "buyers_2"."name" AS "buyers_2_name"
FROM "shop"."buyers"
JOIN "shop"."buyers" AS "buyers_2" ON "buyers_2"."id" = "buyers"."boss";"#
        );
    }

    #[test]
    fn the_other_way_round_the_new_table_holds_the_key() {
        let script = written(json!({
            "tables": [
                { "schema": "shop", "name": "buyers" },
                { "schema": "shop", "name": "orders", "join": { "from": 0, "constraint": "orders_buyer", "toParent": false } },
            ],
            "columns": [{ "table": 1, "column": "id" }],
        }))
        .unwrap();

        assert!(
            script.ends_with(r#"JOIN "shop"."orders" ON "buyers"."id" = "orders"."buyer";"#),
            "{script}"
        );
    }

    #[test]
    fn values_and_names_cannot_leave_their_quotes() {
        let script = written(json!({
            "tables": [{ "schema": "shop", "name": "buyers" }],
            "columns": [{ "table": 0, "column": "a\"b", "alias": "x\"; DROP TABLE y; --" }],
            "filters": [{ "table": 0, "column": "name", "operator": "in", "value": "o'hara, a\\' OR 1=1 --" }],
            "matchAny": true,
        }))
        .unwrap();

        assert!(
            script.contains(r#""buyers"."a""b" AS "x""; DROP TABLE y; --""#),
            "{script}"
        );
        assert!(script.contains(r#"IN ('o''hara', E'a\\'' OR 1=1 --')"#), "{script}");
    }

    #[test]
    fn refuses_what_the_catalog_does_not_have() {
        let one = json!([{ "schema": "shop", "name": "buyers" }]);
        let column = json!([{ "table": 0, "column": "id" }]);

        assert!(refused(json!({ "tables": [], "columns": column })).contains("tablas"));
        assert!(refused(json!({ "tables": one, "columns": [] })).contains("columnas"));
        assert!(
            refused(json!({ "tables": [{ "schema": "shop", "name": "nope" }], "columns": column }))
                .contains("no existe la tabla")
        );
        assert!(
            refused(json!({ "tables": one, "columns": [{ "table": 0, "column": "nope" }] }))
                .contains("no existe la columna")
        );
        assert!(
            refused(json!({ "tables": one, "columns": [{ "table": 3, "column": "id" }] }))
                .contains("no existe esa tabla")
        );
        assert!(refused(json!({ "tables": one, "columns": [{ "table": 0, "column": null }] })).contains("count(*)"));
        assert!(refused(json!({ "tables": one, "columns": column, "limit": 0 })).contains("límite"));

        let empty = |column_name: &str| {
            written(json!({
                "tables": one,
                "columns": column,
                "filters": [{ "table": 0, "column": column_name, "operator": "equal", "value": "" }],
            }))
        };

        // Nothing equals the empty string in a number, but a text may well be it.
        assert!(empty("id").unwrap_err().to_string().contains("escribe un valor"));
        assert!(empty("name").unwrap().contains(r#""buyers"."name" = ''"#));
        assert!(
            refused(json!({
                "tables": [
                    { "schema": "shop", "name": "buyers" },
                    { "schema": "shop", "name": "orders", "join": { "from": 0, "constraint": "orders_buyer", "toParent": true } },
                ],
                "columns": column,
            }))
            .contains("ninguna clave foránea")
        );
        assert!(
            refused(json!({
                "tables": [{ "schema": "shop", "name": "buyers" }, { "schema": "shop", "name": "orders" }],
                "columns": column,
            }))
            .contains("la primera tabla")
        );
    }
}
