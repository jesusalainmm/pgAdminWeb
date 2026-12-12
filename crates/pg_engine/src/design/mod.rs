//! Changing the structure of a table: its columns, its indexes and its constraints.
//!
//! Names only ever reach PostgreSQL quoted by `quote_ident`, and a type is looked up in the catalog and written
//! back by `format_type`. What DDL can't take as a parameter and is SQL by nature (a default, a `CHECK`, the `WHERE`
//! of an index) is the person's own expression, and every statement runs on its own over the extended protocol, so
//! an expression can't carry a second command along: PostgreSQL refuses "multiple commands in a prepared statement".

pub mod columns;
pub mod constraints;
pub mod indexes;
pub mod tables;

use crate::connect::Client;
use crate::error::{Error, Result};

/// Longest an expression or a type may be.
const MAX_SQL: usize = 2000;
/// How long a change waits for the lock it needs. `ALTER TABLE` queues behind any open transaction that touched the
/// table, and everything that arrives after it queues behind `ALTER TABLE`: better to give up quickly.
const LOCK_TIMEOUT: &str = "5s";

/// The statements, each on its own and all of them in one transaction: a refusal leaves the table as it was.
pub(crate) async fn run(client: &mut Client, statements: &[String]) -> Result<()> {
    let transaction = client.build_transaction().start().await?;

    transaction
        .batch_execute(&format!("SET LOCAL lock_timeout = '{LOCK_TIMEOUT}'"))
        .await?;

    for statement in statements {
        transaction.execute(statement.as_str(), &[]).await?;
    }

    transaction.commit().await?;

    Ok(())
}

/// One statement outside any transaction, as `CREATE INDEX CONCURRENTLY` and `DROP INDEX CONCURRENTLY` require.
pub(crate) async fn run_alone(client: &Client, statement: &str) -> Result<()> {
    client.execute(statement, &[]).await?;

    Ok(())
}

/// An expression to put inside parentheses: a default, a check, a predicate.
pub(crate) fn expression(text: &str, what: &str) -> Result<String> {
    let text = text.trim();

    if text.is_empty() {
        return Err(Error::Invalid(format!("the {what} is empty")));
    }

    if text.chars().count() > MAX_SQL || text.contains('\0') {
        return Err(Error::Invalid(format!("the {what} is not valid")));
    }

    Ok(format!("({text})"))
}

/// The type a person wrote (`varchar(40)`, `numeric(10,2)`, `text[]`, `shop.mood`) as PostgreSQL writes it, or an
/// error if it isn't one. What comes back is safe to put in a statement: it is the catalog's own spelling.
pub async fn resolve_type(client: &Client, text: &str) -> Result<String> {
    let text = text.trim();

    if text.is_empty() || text.chars().count() > 200 || text.contains('\0') {
        return Err(Error::Invalid("the type is not valid".to_owned()));
    }

    let row = client
        .query_one(
            "SELECT pg_catalog.format_type(pg_catalog.to_regtype($1), pg_catalog.to_regtypemod($1))",
            &[&text],
        )
        .await?;

    row.get::<_, Option<String>>(0)
        .ok_or_else(|| Error::Invalid(format!("PostgreSQL has no type `{text}`")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expression_goes_in_parentheses_and_is_never_empty() {
        assert_eq!(expression("  now() ", "default").unwrap(), "(now())");
        assert!(expression("   ", "default").is_err());
        assert!(expression(&"x".repeat(MAX_SQL + 1), "default").is_err());
        assert!(expression("1\0", "default").is_err());
    }
}
