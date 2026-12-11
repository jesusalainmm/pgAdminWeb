use crate::error::{Error, Result};

/// Longest identifier PostgreSQL keeps (NAMEDATALEN - 1). It truncates longer ones silently, which
/// would make a statement act on a different object than the user typed.
const MAX_IDENTIFIER_BYTES: usize = 63;

/// Quotes an identifier. It always quotes, so the name keeps its exact case and can't be read as a keyword.
pub fn quote_ident(name: &str) -> Result<String> {
    if name.is_empty() {
        return Err(Error::Invalid("an identifier can't be empty".to_owned()));
    }

    if name.len() > MAX_IDENTIFIER_BYTES {
        return Err(Error::Invalid(format!(
            "`{name}` is longer than {MAX_IDENTIFIER_BYTES} bytes"
        )));
    }

    if name.contains('\0') {
        return Err(Error::Invalid("an identifier can't contain a NUL byte".to_owned()));
    }

    Ok(format!("\"{}\"", name.replace('"', "\"\"")))
}

/// `"schema"."name"`.
pub fn quote_qualified(schema: &str, name: &str) -> Result<String> {
    Ok(format!("{}.{}", quote_ident(schema)?, quote_ident(name)?))
}

/// Quotes a string literal, for the statements that can't take a parameter (`COMMENT ON`, `ALTER ROLE ... PASSWORD`).
/// Anything that can be a parameter should be one instead.
pub fn quote_literal(value: &str) -> Result<String> {
    if value.contains('\0') {
        return Err(Error::Invalid("a literal can't contain a NUL byte".to_owned()));
    }

    // The E'' form reads backslashes the same way whatever standard_conforming_strings is...
    if value.contains('\\') {
        return Ok(format!("E'{}'", value.replace('\'', "''").replace('\\', "\\\\")));
    }

    Ok(format!("'{}'", value.replace('\'', "''")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_ident_wraps_and_keeps_case() {
        assert_eq!(quote_ident("Users").unwrap(), "\"Users\"");
        assert_eq!(quote_ident("select").unwrap(), "\"select\"");
        assert_eq!(quote_ident("with space").unwrap(), "\"with space\"");
        assert_eq!(quote_ident("ñandú").unwrap(), "\"ñandú\"");
    }

    #[test]
    fn quote_ident_doubles_embedded_quotes() {
        assert_eq!(quote_ident("a\"b").unwrap(), "\"a\"\"b\"");
        assert_eq!(
            quote_ident("\"; DROP TABLE x; --").unwrap(),
            "\"\"\"; DROP TABLE x; --\""
        );
    }

    #[test]
    fn quote_ident_rejects_what_postgres_would_alter_or_refuse() {
        assert!(quote_ident("").is_err());
        assert!(quote_ident("a\0b").is_err());
        assert!(quote_ident(&"x".repeat(64)).is_err());
        assert!(quote_ident(&"x".repeat(63)).is_ok());
    }

    #[test]
    fn the_length_limit_counts_bytes_not_characters() {
        assert!(quote_ident(&"ñ".repeat(32)).is_err());
        assert!(quote_ident(&"ñ".repeat(31)).is_ok());
    }

    #[test]
    fn quote_qualified_quotes_both_parts() {
        assert_eq!(
            quote_qualified("public", "My Table").unwrap(),
            "\"public\".\"My Table\""
        );
        assert!(quote_qualified("public", "").is_err());
    }

    #[test]
    fn quote_literal_doubles_single_quotes() {
        assert_eq!(quote_literal("it's").unwrap(), "'it''s'");
        assert_eq!(quote_literal("").unwrap(), "''");
    }

    #[test]
    fn quote_literal_uses_the_escape_form_for_backslashes() {
        assert_eq!(quote_literal("a\\b").unwrap(), "E'a\\\\b'");
        assert_eq!(quote_literal("\\'; DROP").unwrap(), "E'\\\\''; DROP'");
    }

    #[test]
    fn quote_literal_rejects_nul() {
        assert!(quote_literal("a\0b").is_err());
    }
}
