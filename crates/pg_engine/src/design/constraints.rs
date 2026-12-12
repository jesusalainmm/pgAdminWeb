//! Adding, validating, renaming and dropping the constraints of a table: primary key, unique, check and foreign key.

use super::{expression, run};
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_qualified};

/// What a foreign key does to a row when the row it points at is deleted or updated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    NoAction,
    Restrict,
    Cascade,
    SetNull,
    SetDefault,
}

impl Action {
    fn sql(self) -> &'static str {
        match self {
            Self::NoAction => "NO ACTION",
            Self::Restrict => "RESTRICT",
            Self::Cascade => "CASCADE",
            Self::SetNull => "SET NULL",
            Self::SetDefault => "SET DEFAULT",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Definition {
    PrimaryKey {
        columns: Vec<String>,
    },
    Unique {
        columns: Vec<String>,
        /// Two rows with a `NULL` in the key count as equal.
        nulls_not_distinct: bool,
    },
    Check {
        expression: String,
    },
    Foreign {
        columns: Vec<String>,
        schema: String,
        table: String,
        referenced: Vec<String>,
        on_delete: Action,
        on_update: Action,
        deferrable: bool,
        initially_deferred: bool,
        /// `MATCH FULL`: a key with some columns `NULL` and some not is refused.
        full: bool,
    },
}

#[derive(Debug, Clone)]
pub struct NewConstraint {
    /// PostgreSQL names it when this is left out.
    pub name: Option<String>,
    pub definition: Definition,
    /// Adds it without checking the rows already there, which is quick; `validate` checks them later. Only for
    /// checks and foreign keys.
    pub not_valid: bool,
}

fn columns_sql(columns: &[String]) -> Result<String> {
    if columns.is_empty() {
        return Err(Error::Invalid("a constraint needs at least one column".to_owned()));
    }

    Ok(columns
        .iter()
        .map(|column| quote_ident(column))
        .collect::<Result<Vec<_>>>()?
        .join(", "))
}

fn add_sql(schema: &str, table: &str, new: &NewConstraint) -> Result<String> {
    let mut sql = format!("ALTER TABLE {} ADD", quote_qualified(schema, table)?);

    if let Some(name) = &new.name {
        sql.push_str(&format!(" CONSTRAINT {}", quote_ident(name)?));
    }

    match &new.definition {
        Definition::PrimaryKey { columns } => sql.push_str(&format!(" PRIMARY KEY ({})", columns_sql(columns)?)),
        Definition::Unique {
            columns,
            nulls_not_distinct,
        } => sql.push_str(&format!(
            " UNIQUE{} ({})",
            if *nulls_not_distinct { " NULLS NOT DISTINCT" } else { "" },
            columns_sql(columns)?
        )),
        Definition::Check { expression: text } => sql.push_str(&format!(" CHECK {}", expression(text, "condition")?)),
        Definition::Foreign {
            columns,
            schema: target_schema,
            table: target,
            referenced,
            on_delete,
            on_update,
            deferrable,
            initially_deferred,
            full,
        } => {
            if *initially_deferred && !deferrable {
                return Err(Error::Invalid(
                    "a constraint that starts deferred has to be deferrable".to_owned(),
                ));
            }

            if columns.len() != referenced.len() {
                return Err(Error::Invalid(
                    "the key and the columns it points at are not the same number".to_owned(),
                ));
            }

            sql.push_str(&format!(
                " FOREIGN KEY ({}) REFERENCES {} ({}){} ON DELETE {} ON UPDATE {}",
                columns_sql(columns)?,
                quote_qualified(target_schema, target)?,
                columns_sql(referenced)?,
                if *full { " MATCH FULL" } else { "" },
                on_delete.sql(),
                on_update.sql()
            ));

            if *deferrable {
                sql.push_str(if *initially_deferred {
                    " DEFERRABLE INITIALLY DEFERRED"
                } else {
                    " DEFERRABLE"
                });
            }
        }
    }

    if new.not_valid {
        if !matches!(new.definition, Definition::Check { .. } | Definition::Foreign { .. }) {
            return Err(Error::Invalid(
                "only a check or a foreign key can be added without validating the rows".to_owned(),
            ));
        }

        sql.push_str(" NOT VALID");
    }

    Ok(sql)
}

/// Adds the constraint. PostgreSQL checks the rows the table already has, unless `not_valid`, and holds its lock
/// while it does.
pub async fn add(client: &mut Client, schema: &str, table: &str, new: &NewConstraint) -> Result<()> {
    run(client, &[add_sql(schema, table, new)?]).await
}

/// Checks the rows against a constraint that was added `NOT VALID`.
pub async fn validate(client: &mut Client, schema: &str, table: &str, name: &str) -> Result<()> {
    run(
        client,
        &[format!(
            "ALTER TABLE {} VALIDATE CONSTRAINT {}",
            quote_qualified(schema, table)?,
            quote_ident(name)?
        )],
    )
    .await
}

pub async fn rename(client: &mut Client, schema: &str, table: &str, name: &str, new_name: &str) -> Result<()> {
    run(
        client,
        &[format!(
            "ALTER TABLE {} RENAME CONSTRAINT {} TO {}",
            quote_qualified(schema, table)?,
            quote_ident(name)?,
            quote_ident(new_name)?
        )],
    )
    .await
}

/// Drops the constraint. Without `cascade`, PostgreSQL refuses if a foreign key of another table needs it.
pub async fn remove(client: &mut Client, schema: &str, table: &str, name: &str, cascade: bool) -> Result<()> {
    run(
        client,
        &[format!(
            "ALTER TABLE {} DROP CONSTRAINT {}{}",
            quote_qualified(schema, table)?,
            quote_ident(name)?,
            if cascade { " CASCADE" } else { "" }
        )],
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn foreign(deferrable: bool, initially_deferred: bool) -> Definition {
        Definition::Foreign {
            columns: names(&["customer_id"]),
            schema: "shop".to_owned(),
            table: "customers".to_owned(),
            referenced: names(&["id"]),
            on_delete: Action::Cascade,
            on_update: Action::NoAction,
            deferrable,
            initially_deferred,
            full: false,
        }
    }

    fn new(definition: Definition) -> NewConstraint {
        NewConstraint {
            name: None,
            definition,
            not_valid: false,
        }
    }

    #[test]
    fn each_kind_of_constraint_is_written_with_its_own_clauses() {
        assert_eq!(
            add_sql(
                "s",
                "t",
                &NewConstraint {
                    name: Some("pk".to_owned()),
                    ..new(Definition::PrimaryKey {
                        columns: names(&["a", "b c"])
                    })
                }
            )
            .unwrap(),
            "ALTER TABLE \"s\".\"t\" ADD CONSTRAINT \"pk\" PRIMARY KEY (\"a\", \"b c\")"
        );
        assert_eq!(
            add_sql(
                "s",
                "t",
                &new(Definition::Unique {
                    columns: names(&["email"]),
                    nulls_not_distinct: true
                })
            )
            .unwrap(),
            "ALTER TABLE \"s\".\"t\" ADD UNIQUE NULLS NOT DISTINCT (\"email\")"
        );
        assert_eq!(
            add_sql(
                "s",
                "t",
                &NewConstraint {
                    not_valid: true,
                    ..new(Definition::Check {
                        expression: " net >= 0 ".to_owned()
                    })
                }
            )
            .unwrap(),
            "ALTER TABLE \"s\".\"t\" ADD CHECK (net >= 0) NOT VALID"
        );
        assert_eq!(
            add_sql("s", "t", &new(foreign(true, true))).unwrap(),
            "ALTER TABLE \"s\".\"t\" ADD FOREIGN KEY (\"customer_id\") REFERENCES \"shop\".\"customers\" (\"id\") \
             ON DELETE CASCADE ON UPDATE NO ACTION DEFERRABLE INITIALLY DEFERRED"
        );
    }

    #[test]
    fn what_makes_no_sense_is_refused_before_asking_the_server() {
        let key = Definition::PrimaryKey { columns: names(&["a"]) };
        let broken = [
            NewConstraint {
                not_valid: true,
                ..new(key)
            },
            new(Definition::PrimaryKey { columns: Vec::new() }),
            new(foreign(false, true)),
            new(Definition::Foreign {
                columns: names(&["a", "b"]),
                schema: "s".to_owned(),
                table: "t".to_owned(),
                referenced: names(&["id"]),
                on_delete: Action::NoAction,
                on_update: Action::NoAction,
                deferrable: false,
                initially_deferred: false,
                full: false,
            }),
            new(Definition::Check {
                expression: "  ".to_owned(),
            }),
        ];

        for constraint in broken {
            assert!(add_sql("s", "t", &constraint).is_err(), "{constraint:?}");
        }
    }
}
