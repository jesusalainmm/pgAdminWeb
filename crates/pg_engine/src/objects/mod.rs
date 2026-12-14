//! What a schema holds beyond the shape of its tables: views, routines, sequences, types, triggers, row-level
//! security and partitions.
//!
//! As in `design`: names reach PostgreSQL quoted by `quote_ident`; what an OID identifies (a routine, a type) is
//! named from the catalog, not from the request; and the SQL a person writes (a query, a body, an expression) runs
//! alone over the extended protocol, so it can't carry a second command along.

pub mod partitions;
pub mod policies;
pub mod routines;
pub mod sequences;
pub mod triggers;
pub mod types;
pub mod views;

use crate::error::{Error, Result};

/// Longest a query or a definition may be, in bytes.
const MAX_BODY: usize = 512 * 1024;

/// The free text of a query or a definition, without the blanks around it.
fn body<'a>(text: &'a str, what: &str) -> Result<&'a str> {
    let text = text.trim();

    if text.is_empty() {
        return Err(Error::Invalid(format!("the {what} is empty")));
    }

    if text.len() > MAX_BODY || text.contains('\0') {
        return Err(Error::Invalid(format!("the {what} is not valid")));
    }

    Ok(text)
}

/// What to change about an object as a whole. What is `None` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// `Some(None)` removes the comment.
    pub comment: Option<Option<String>>,
    pub owner: Option<String>,
    pub name: Option<String>,
    pub schema: Option<String>,
}

/// The statements for `changes` on the object `keyword` calls `name`: comment and owner under the old name, then
/// the rename, and the move last. `renamed` says how the object is named once it has its new name.
fn alter_statements(
    keyword: &str,
    name: &str,
    changes: &Changes,
    renamed: impl FnOnce(&str) -> Result<String>,
) -> Result<Vec<String>> {
    use crate::quoting::{quote_ident, quote_literal};

    let mut statements = Vec::new();

    if let Some(comment) = &changes.comment {
        let text = match comment {
            Some(text) => quote_literal(text)?,
            None => "NULL".to_owned(),
        };

        statements.push(format!("COMMENT ON {keyword} {name} IS {text}"));
    }

    if let Some(owner) = &changes.owner {
        statements.push(format!("ALTER {keyword} {name} OWNER TO {}", quote_ident(owner)?));
    }

    let mut current = name.to_owned();

    if let Some(new_name) = &changes.name {
        statements.push(format!("ALTER {keyword} {name} RENAME TO {}", quote_ident(new_name)?));
        current = renamed(new_name)?;
    }

    if let Some(schema) = &changes.schema {
        statements.push(format!("ALTER {keyword} {current} SET SCHEMA {}", quote_ident(schema)?));
    }

    Ok(statements)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_is_trimmed_and_never_empty() {
        assert_eq!(body("  SELECT 1 \n", "query").unwrap(), "SELECT 1");
        assert!(body(" \n ", "query").is_err());
        assert!(body("SELECT '\0'", "query").is_err());
        assert!(body(&"x".repeat(MAX_BODY + 1), "query").is_err());
    }

    #[test]
    fn changes_apply_under_the_name_each_step_leaves() {
        let changes = Changes {
            comment: Some(Some("it's".into())),
            owner: Some("app".into()),
            name: Some("new".into()),
            schema: Some("other".into()),
        };
        let statements = alter_statements("TYPE", "\"s\".\"old\"", &changes, |name| {
            Ok(format!("\"s\".\"{name}\""))
        })
        .unwrap();

        assert_eq!(
            statements,
            [
                "COMMENT ON TYPE \"s\".\"old\" IS 'it''s'",
                "ALTER TYPE \"s\".\"old\" OWNER TO \"app\"",
                "ALTER TYPE \"s\".\"old\" RENAME TO \"new\"",
                "ALTER TYPE \"s\".\"new\" SET SCHEMA \"other\"",
            ]
        );
    }
}
