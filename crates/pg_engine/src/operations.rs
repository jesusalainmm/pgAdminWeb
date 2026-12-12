//! What can be done to one table, view, materialized view, foreign table or sequence as a whole: rename it, give
//! it away, move it to another schema, comment it, and run the maintenance commands on it.
//!
//! Names come from the browser, so they only ever reach PostgreSQL quoted by `quote_ident`; text goes through
//! `quote_literal` because `COMMENT ON` can't take a parameter.

use crate::catalog::Kind;
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal, quote_qualified};

/// The word that follows `ALTER` and `COMMENT ON` for this kind of object.
fn keyword(kind: Kind) -> Result<&'static str> {
    Ok(match kind {
        Kind::Tables => "TABLE",
        Kind::Views => "VIEW",
        Kind::MaterializedViews => "MATERIALIZED VIEW",
        Kind::ForeignTables => "FOREIGN TABLE",
        Kind::Sequences => "SEQUENCE",
        _ => return Err(Error::Invalid("this kind of object has no page of its own".into())),
    })
}

fn rename_sql(kind: Kind, schema: &str, name: &str, new_name: &str) -> Result<String> {
    Ok(format!(
        "ALTER {} {} RENAME TO {}",
        keyword(kind)?,
        quote_qualified(schema, name)?,
        quote_ident(new_name)?
    ))
}

fn move_sql(kind: Kind, schema: &str, name: &str, new_schema: &str) -> Result<String> {
    Ok(format!(
        "ALTER {} {} SET SCHEMA {}",
        keyword(kind)?,
        quote_qualified(schema, name)?,
        quote_ident(new_schema)?
    ))
}

fn owner_sql(kind: Kind, schema: &str, name: &str, owner: &str) -> Result<String> {
    Ok(format!(
        "ALTER {} {} OWNER TO {}",
        keyword(kind)?,
        quote_qualified(schema, name)?,
        quote_ident(owner)?
    ))
}

fn comment_sql(kind: Kind, schema: &str, name: &str, comment: Option<&str>) -> Result<String> {
    let text = match comment {
        Some(text) => quote_literal(text)?,
        None => "NULL".to_owned(),
    };

    Ok(format!(
        "COMMENT ON {} {} IS {text}",
        keyword(kind)?,
        quote_qualified(schema, name)?
    ))
}

/// What to change about a relation. What is `None` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// `Some(None)` removes the comment.
    pub comment: Option<Option<String>>,
    pub owner: Option<String>,
    /// The new name, in the schema it is in now.
    pub name: Option<String>,
    /// The schema to move it to, under its new name if it has one.
    pub schema: Option<String>,
}

/// The statements for `changes`, in the order that keeps each one pointing at the name the relation has by then:
/// comment and owner under the old name, then the rename, and the move last.
fn alter_sql(kind: Kind, schema: &str, name: &str, changes: &Changes) -> Result<Option<String>> {
    let mut statements = Vec::new();

    if let Some(comment) = &changes.comment {
        statements.push(comment_sql(kind, schema, name, comment.as_deref())?);
    }

    if let Some(owner) = &changes.owner {
        statements.push(owner_sql(kind, schema, name, owner)?);
    }

    let mut name = name;

    if let Some(new_name) = &changes.name {
        statements.push(rename_sql(kind, schema, name, new_name)?);
        name = new_name;
    }

    if let Some(new_schema) = &changes.schema {
        statements.push(move_sql(kind, schema, name, new_schema)?);
    }

    Ok((!statements.is_empty()).then(|| statements.join(";\n")))
}

/// Applies the changes in one transaction, so a refusal halfway leaves the relation exactly as it was.
pub async fn alter(client: &Client, kind: Kind, schema: &str, name: &str, changes: &Changes) -> Result<()> {
    if let Some(sql) = alter_sql(kind, schema, name, changes)? {
        client.batch_execute(&sql).await?;
    }

    Ok(())
}

/// A maintenance command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Maintenance {
    /// `FULL` rewrites the table and locks it against everything while it runs.
    Vacuum {
        full: bool,
        freeze: bool,
        analyze: bool,
    },
    Analyze,
    /// `CONCURRENTLY` builds the new indexes without blocking writes, and can't run inside a transaction.
    Reindex {
        concurrently: bool,
    },
    /// Rewrites the table in the order of the index, once.
    Cluster {
        index: String,
    },
}

fn maintenance_sql(kind: Kind, schema: &str, name: &str, task: &Maintenance) -> Result<String> {
    let table = quote_qualified(schema, name)?;
    let stored = matches!(kind, Kind::Tables | Kind::MaterializedViews);

    match task {
        Maintenance::Vacuum { full, freeze, analyze } if stored => {
            let options: Vec<&str> = [(*full, "FULL"), (*freeze, "FREEZE"), (*analyze, "ANALYZE")]
                .into_iter()
                .filter_map(|(on, option)| on.then_some(option))
                .collect();

            Ok(if options.is_empty() {
                format!("VACUUM {table}")
            } else {
                format!("VACUUM ({}) {table}", options.join(", "))
            })
        }
        Maintenance::Analyze if stored || kind == Kind::ForeignTables => Ok(format!("ANALYZE {table}")),
        Maintenance::Reindex { concurrently } if stored => Ok(format!(
            "REINDEX TABLE {}{table}",
            if *concurrently { "CONCURRENTLY " } else { "" }
        )),
        Maintenance::Cluster { index } if stored => Ok(format!("CLUSTER {table} USING {}", quote_ident(index)?)),
        _ => Err(Error::Invalid(
            "that command doesn't apply to this kind of object".into(),
        )),
    }
}

/// Runs the command on its own, outside any transaction, as `VACUUM` and `REINDEX CONCURRENTLY` require.
pub async fn maintain(client: &Client, kind: Kind, schema: &str, name: &str, task: &Maintenance) -> Result<()> {
    client
        .batch_execute(&maintenance_sql(kind, schema, name, task)?)
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_use_the_keyword_of_the_kind_and_quote_every_name() {
        assert_eq!(
            rename_sql(Kind::Views, "s", "v", "we\"ird").unwrap(),
            "ALTER VIEW \"s\".\"v\" RENAME TO \"we\"\"ird\""
        );
        assert_eq!(
            move_sql(Kind::MaterializedViews, "s", "m", "other schema").unwrap(),
            "ALTER MATERIALIZED VIEW \"s\".\"m\" SET SCHEMA \"other schema\""
        );
        assert_eq!(
            owner_sql(Kind::Sequences, "s", "q", "app user").unwrap(),
            "ALTER SEQUENCE \"s\".\"q\" OWNER TO \"app user\""
        );
        assert_eq!(
            comment_sql(Kind::ForeignTables, "s", "f", Some("it's")).unwrap(),
            "COMMENT ON FOREIGN TABLE \"s\".\"f\" IS 'it''s'"
        );
        assert_eq!(
            comment_sql(Kind::Tables, "s", "t", None).unwrap(),
            "COMMENT ON TABLE \"s\".\"t\" IS NULL"
        );
    }

    #[test]
    fn changes_apply_under_the_name_each_step_leaves() {
        let changes = Changes {
            comment: Some(None),
            owner: Some("app".into()),
            name: Some("sales".into()),
            schema: Some("archive".into()),
        };

        assert_eq!(
            alter_sql(Kind::Tables, "shop", "orders", &changes).unwrap().unwrap(),
            "COMMENT ON TABLE \"shop\".\"orders\" IS NULL;\n\
             ALTER TABLE \"shop\".\"orders\" OWNER TO \"app\";\n\
             ALTER TABLE \"shop\".\"orders\" RENAME TO \"sales\";\n\
             ALTER TABLE \"shop\".\"sales\" SET SCHEMA \"archive\""
        );
        assert_eq!(
            alter_sql(Kind::Tables, "shop", "orders", &Changes::default()).unwrap(),
            None
        );
    }

    #[test]
    fn only_objects_with_a_page_can_be_altered() {
        assert!(rename_sql(Kind::Functions, "s", "f", "g").is_err());
        assert!(rename_sql(Kind::Tables, "s", "t", "").is_err());
    }

    #[test]
    fn vacuum_lists_only_the_options_asked_for() {
        let vacuum = |full, freeze, analyze| {
            maintenance_sql(Kind::Tables, "s", "t", &Maintenance::Vacuum { full, freeze, analyze }).unwrap()
        };

        assert_eq!(vacuum(false, false, false), "VACUUM \"s\".\"t\"");
        assert_eq!(vacuum(true, false, true), "VACUUM (FULL, ANALYZE) \"s\".\"t\"");
        assert_eq!(vacuum(true, true, true), "VACUUM (FULL, FREEZE, ANALYZE) \"s\".\"t\"");
    }

    #[test]
    fn reindex_and_cluster_build_their_statements() {
        let reindex = Maintenance::Reindex { concurrently: true };
        let cluster = Maintenance::Cluster { index: "t pkey".into() };

        assert_eq!(
            maintenance_sql(Kind::Tables, "s", "t", &reindex).unwrap(),
            "REINDEX TABLE CONCURRENTLY \"s\".\"t\""
        );
        assert_eq!(
            maintenance_sql(Kind::Tables, "s", "t", &Maintenance::Reindex { concurrently: false }).unwrap(),
            "REINDEX TABLE \"s\".\"t\""
        );
        assert_eq!(
            maintenance_sql(Kind::MaterializedViews, "s", "m", &cluster).unwrap(),
            "CLUSTER \"s\".\"m\" USING \"t pkey\""
        );
    }

    #[test]
    fn maintenance_that_does_not_apply_is_refused_before_reaching_the_server() {
        assert!(maintenance_sql(Kind::Views, "s", "v", &Maintenance::Analyze).is_err());
        assert!(maintenance_sql(Kind::Sequences, "s", "q", &Maintenance::Reindex { concurrently: false }).is_err());
        assert!(
            maintenance_sql(
                Kind::ForeignTables,
                "s",
                "f",
                &Maintenance::Cluster { index: "i".into() }
            )
            .is_err()
        );
        assert!(maintenance_sql(Kind::ForeignTables, "s", "f", &Maintenance::Analyze).is_ok());
    }
}
