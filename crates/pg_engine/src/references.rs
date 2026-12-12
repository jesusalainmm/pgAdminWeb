//! The values a foreign key column can take: what the table it points at holds, for choosing among them.
//!
//! A small table is listed whole. A large one is never brought whole: a person types and only what matches comes
//! back, and a typed value is checked against the table with one lookup, so the answer to "does it exist there?" is
//! the table's own and not a guess from a partial list.

use serde::Serialize;
use tokio_postgres::Row;
use tokio_postgres::types::ToSql;

use crate::browse::{self, Column, MAX_VALUE, Table};
use crate::catalog::contains_pattern;
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_qualified};

/// Up to this many values are listed whole. With more, a person searches.
pub const LIST_WHOLE: usize = 10;
/// How much of the descriptive column is worth sending.
const MAX_LABEL: i32 = 200;
/// A search that hasn't answered by now is no use to someone typing, and the server shouldn't go on with it.
const SEARCH_TIMEOUT: &str = "5s";

/// A value of the referenced column, with the text that says what it stands for.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    /// `schema.table`, for the messages.
    pub target: String,
    /// The column of the target that describes its rows next to the key.
    pub label_column: Option<String>,
    /// `items` is every value there is. Otherwise a person has to search.
    pub complete: bool,
    pub items: Vec<Choice>,
    /// There were more matches than `items` holds.
    pub has_more: bool,
    /// The value the cell holds, even when it isn't among `items`.
    pub current: Option<Choice>,
    /// The value that was asked for exactly. `None` when the target has no such value.
    pub found: Option<Choice>,
}

/// What to look for. With neither `filter` nor `exact` it is the first look at the values.
#[derive(Debug, Clone, Copy, Default)]
pub struct Lookup<'a> {
    /// Text the key or the description contains.
    pub filter: Option<&'a str>,
    /// A value the key must equal: how a typed value is validated.
    pub exact: Option<&'a str>,
    /// The value the cell holds now, to say what it stands for.
    pub current: Option<&'a str>,
}

/// The column that says what a row of the target is, next to its key: the first text column after the key (a name,
/// a code), else the first one before it, else the column that follows the key whatever it holds.
fn label_column<'a>(target: &'a Table, referenced: &str) -> Option<&'a Column> {
    let at = target.columns.iter().position(|column| column.name == referenced)?;
    let others = |range: std::ops::Range<usize>| target.columns[range].iter();

    others(at + 1..target.columns.len())
        .find(|column| column.category == "S")
        .or_else(|| others(0..at).find(|column| column.category == "S"))
        .or_else(|| target.columns.get(at + 1))
}

fn bounded(text: Option<&str>) -> Result<Option<&str>> {
    match text {
        Some(text) if text.chars().count() > MAX_VALUE => {
            Err(Error::Invalid(format!("a value is longer than {MAX_VALUE} characters")))
        }
        other => Ok(other),
    }
}

/// One read, in a transaction of its own that can't write and doesn't run for long.
async fn read(client: &mut Client, sql: &str, params: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>> {
    let transaction = client.build_transaction().read_only(true).start().await?;

    transaction
        .batch_execute(&format!("SET LOCAL statement_timeout = '{SEARCH_TIMEOUT}'"))
        .await?;

    let rows = transaction.query(sql, params).await?;

    transaction.commit().await?;

    Ok(rows)
}

fn choice(row: &Row) -> Choice {
    Choice {
        value: row.get(0),
        label: row.get(1),
    }
}

/// The row whose key is `text`. A text the key's type can't read (a letter for a number) is a value the table doesn't
/// have, not a failure.
async fn one(client: &mut Client, sql: &str, text: &str) -> Result<Option<Choice>> {
    match read(client, sql, &[&text]).await {
        Ok(rows) => Ok(rows.first().map(choice)),
        Err(Error::Db(db)) if db.code.starts_with("22") => Ok(None),
        Err(other) => Err(other),
    }
}

/// The choices for `column` of `table`, or `None` when it isn't a foreign key of one column (a key of several can't
/// be chosen one value at a time) or the table it points at can't be described.
pub async fn choices(client: &mut Client, table: &Table, column: &str, lookup: &Lookup<'_>) -> Result<Option<Choices>> {
    let Some(key) = table
        .foreign_keys
        .iter()
        .find(|key| key.columns.len() == 1 && key.columns[0] == column)
    else {
        return Ok(None);
    };
    let Some(target) = browse::describe(client, &key.schema, &key.table).await? else {
        return Ok(None);
    };
    let (filter, exact, current) = (
        bounded(lookup.filter)?,
        bounded(lookup.exact)?,
        bounded(lookup.current)?,
    );
    let referenced = &key.referenced_columns[0];
    let referenced_column = target.column(referenced)?;
    let label = label_column(&target, referenced);
    let relation = quote_qualified(&key.schema, &key.table)?;
    let name = quote_ident(referenced)?;
    let selection = match label {
        Some(label) => format!("{name}::text, left({}::text, {MAX_LABEL})", quote_ident(&label.name)?),
        None => format!("{name}::text, NULL::text"),
    };
    let mut result = Choices {
        target: format!("{}.{}", key.schema, key.table),
        label_column: label.map(|label| label.name.clone()),
        ..Choices::default()
    };

    // Compared as the column's own type, so that its index is used.
    let by_key = format!(
        "SELECT {selection} FROM {relation} WHERE {name} = ($1::text)::{} LIMIT 1",
        referenced_column.cast
    );

    if let Some(exact) = exact {
        result.found = one(client, &by_key, exact).await?;

        return Ok(Some(result));
    }

    if let Some(current) = current {
        result.current = one(client, &by_key, current).await?;
    }

    let limit = i64::try_from(LIST_WHOLE + 1).unwrap_or(i64::MAX);

    // Without a search, a table of more than ten values isn't listed: a person types instead. That there are more
    // is learnt without ordering them all.
    if filter.is_none() {
        let some = format!("SELECT 1 FROM {relation} LIMIT $1");

        if read(client, &some, &[&limit]).await?.len() > LIST_WHOLE {
            result.has_more = true;

            return Ok(Some(result));
        }
    }

    let pattern = filter.map(contains_pattern);
    let matching = match label {
        Some(label) => format!(
            "($1::text IS NULL OR {name}::text ILIKE $1 OR {}::text ILIKE $1)",
            quote_ident(&label.name)?
        ),
        None => format!("($1::text IS NULL OR {name}::text ILIKE $1)"),
    };
    // What was typed, as the key itself, comes first.
    let order = match label {
        Some(label) => format!(
            "({name}::text = $2) DESC, {} NULLS LAST, {name}",
            quote_ident(&label.name)?
        ),
        None => format!("({name}::text = $2) DESC, {name}"),
    };
    let sql = format!("SELECT {selection} FROM {relation} WHERE {matching} ORDER BY {order} LIMIT $3");
    let wanted = filter.unwrap_or_default();
    let rows = read(client, &sql, &[&pattern, &wanted, &limit]).await?;

    result.has_more = rows.len() > LIST_WHOLE;
    result.complete = filter.is_none() && !result.has_more;
    result.items = rows.iter().take(LIST_WHOLE).map(choice).collect();

    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, category: &str) -> Column {
        Column {
            name: name.to_owned(),
            data_type: String::new(),
            type_name: String::new(),
            category: category.to_owned(),
            not_null: false,
            default: None,
            identity: None,
            generated: false,
            enum_values: None,
            cast: String::new(),
        }
    }

    fn table(columns: Vec<Column>) -> Table {
        Table {
            columns,
            ..Table::default()
        }
    }

    #[test]
    fn the_description_is_the_first_text_after_the_key() {
        let target = table(vec![
            column("id", "N"),
            column("created", "D"),
            column("name", "S"),
            column("code", "S"),
        ]);

        assert_eq!(label_column(&target, "id").unwrap().name, "name");
    }

    #[test]
    fn without_text_after_the_key_it_looks_before_and_then_takes_the_next_column() {
        let before = table(vec![column("name", "S"), column("id", "N"), column("qty", "N")]);
        let next = table(vec![column("id", "N"), column("qty", "N")]);
        let alone = table(vec![column("id", "N")]);

        assert_eq!(label_column(&before, "id").unwrap().name, "name");
        assert_eq!(label_column(&next, "id").unwrap().name, "qty");
        assert!(label_column(&alone, "id").is_none());
    }
}
