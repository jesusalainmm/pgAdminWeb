//! The addresses of the pages that live in the hierarchy, for redirecting to a name that has just changed.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

/// What a path segment may keep as it is: the unreserved characters of RFC 3986.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

fn segment(value: &str) -> String {
    utf8_percent_encode(value, SEGMENT).to_string()
}

pub fn database(database: &str) -> String {
    format!("/databases/{}", segment(database))
}

pub fn schema(database: &str, schema: &str) -> String {
    format!("{}/schemas/{}", self::database(database), segment(schema))
}

pub fn relation(database: &str, schema: &str, kind: &str, name: &str) -> String {
    format!("{}/{}/{}", self::schema(database, schema), segment(kind), segment(name))
}

pub fn routines(database: &str) -> String {
    format!("{}/routines", self::database(database))
}

pub fn routine(database: &str, oid: u32) -> String {
    format!("{}/{oid}", routines(database))
}

pub fn types(database: &str) -> String {
    format!("{}/types", self::database(database))
}

pub fn data_type(database: &str, oid: u32) -> String {
    format!("{}/{oid}", types(database))
}

/// The rows of a table.
pub fn rows(database: &str, schema: &str, kind: &str, name: &str) -> String {
    format!("{}/rows", relation(database, schema, kind, name))
}

/// The rows of a table filtered to the one whose key is `values`, for showing a row that was just written.
pub fn row(database: &str, schema: &str, kind: &str, name: &str, columns: &[String], values: &[String]) -> String {
    let rows = rows(database, schema, kind, name);

    if columns.is_empty() || columns.len() != values.len() {
        return rows;
    }

    let conditions: Vec<_> = columns
        .iter()
        .zip(values)
        .map(|(column, value)| serde_json::json!({ "column": column, "operator": "eq", "value": value }))
        .collect();

    format!(
        "{rows}?filter={}",
        utf8_percent_encode(&serde_json::Value::Array(conditions).to_string(), NON_ALPHANUMERIC)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_encoded_one_segment_at_a_time() {
        assert_eq!(database("app"), "/databases/app");
        assert_eq!(database("a b/c"), "/databases/a%20b%2Fc");
        assert_eq!(schema("año", "x?y"), "/databases/a%C3%B1o/schemas/x%3Fy");
        assert_eq!(
            relation("app", "public", "tables", "a/b"),
            "/databases/app/schemas/public/tables/a%2Fb"
        );
    }

    #[test]
    fn a_row_is_the_rows_page_filtered_by_its_key() {
        let columns = ["id".to_owned(), "b c".to_owned()];
        let values = ["7".to_owned(), "x&y".to_owned()];

        assert_eq!(
            row("app", "public", "tables", "t", &columns, &values),
            "/databases/app/schemas/public/tables/t/rows?filter=%5B%7B%22column%22%3A%22id%22%2C%22operator%22%3A%22eq%22%2C%22value%22%3A%227%22%7D%2C%7B%22column%22%3A%22b%20c%22%2C%22operator%22%3A%22eq%22%2C%22value%22%3A%22x%26y%22%7D%5D"
        );
        assert_eq!(
            row("app", "public", "tables", "t", &[], &[]),
            "/databases/app/schemas/public/tables/t/rows",
            "no key, no filter"
        );
    }
}
