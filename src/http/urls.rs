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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_encoded_one_segment_at_a_time() {
        assert_eq!(database("app"), "/databases/app");
        assert_eq!(database("a b/c"), "/databases/a%20b%2Fc");
        assert_eq!(schema("año", "x?y"), "/databases/a%C3%B1o/schemas/x%3Fy");
    }
}
