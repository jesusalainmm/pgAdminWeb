//! Creating, switching and dropping the triggers of a table or a view.

use serde::Serialize;

use crate::connect::Client;
use crate::design::{expression, run};
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal, quote_qualified};
use crate::structure::TriggerState;

const MAX_ARGUMENTS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timing {
    Before,
    After,
    /// Only on a view.
    InsteadOf,
}

#[derive(Debug, Clone, Default)]
pub struct NewTrigger {
    pub name: String,
    pub timing: Option<Timing>,
    pub insert: bool,
    pub update: bool,
    pub delete: bool,
    pub truncate: bool,
    /// Fire on `UPDATE` only when one of these columns is assigned.
    pub update_columns: Vec<String>,
    pub for_each_row: bool,
    /// The function that does the work, which returns `trigger`.
    pub function_schema: String,
    pub function_name: String,
    /// Texts handed to the function in `TG_ARGV`.
    pub arguments: Vec<String>,
    /// The condition under which it fires.
    pub when: Option<String>,
}

fn create_sql(table: &str, trigger: &NewTrigger) -> Result<String> {
    let timing = match trigger.timing {
        Some(Timing::Before) => "BEFORE",
        Some(Timing::After) => "AFTER",
        Some(Timing::InsteadOf) => "INSTEAD OF",
        None => return Err(Error::Invalid("say when the trigger fires".to_owned())),
    };
    let mut events = Vec::new();

    if trigger.insert {
        events.push("INSERT".to_owned());
    }

    if trigger.update {
        let columns = trigger
            .update_columns
            .iter()
            .map(|column| quote_ident(column))
            .collect::<Result<Vec<_>>>()?;

        events.push(if columns.is_empty() {
            "UPDATE".to_owned()
        } else {
            format!("UPDATE OF {}", columns.join(", "))
        });
    }

    if trigger.delete {
        events.push("DELETE".to_owned());
    }

    if trigger.truncate {
        events.push("TRUNCATE".to_owned());
    }

    if events.is_empty() {
        return Err(Error::Invalid("choose at least one event".to_owned()));
    }

    if trigger.arguments.len() > MAX_ARGUMENTS {
        return Err(Error::Invalid("there are too many arguments".to_owned()));
    }

    let arguments = trigger
        .arguments
        .iter()
        .map(|argument| quote_literal(argument))
        .collect::<Result<Vec<_>>>()?;
    let when = match &trigger.when {
        Some(when) => format!(" WHEN {}", expression(when, "condition")?),
        None => String::new(),
    };

    Ok(format!(
        "CREATE TRIGGER {} {timing} {} ON {table} FOR EACH {}{when} EXECUTE FUNCTION {}({})",
        quote_ident(&trigger.name)?,
        events.join(" OR "),
        if trigger.for_each_row { "ROW" } else { "STATEMENT" },
        quote_qualified(&trigger.function_schema, &trigger.function_name)?,
        arguments.join(", ")
    ))
}

pub async fn create(client: &mut Client, schema: &str, table: &str, trigger: &NewTrigger) -> Result<()> {
    let statement = create_sql(&quote_qualified(schema, table)?, trigger)?;

    run(client, &[statement]).await
}

/// Switches a trigger off, or says in which sessions it fires.
pub async fn set_state(client: &mut Client, schema: &str, table: &str, name: &str, state: TriggerState) -> Result<()> {
    let action = match state {
        TriggerState::Enabled => "ENABLE",
        TriggerState::Disabled => "DISABLE",
        TriggerState::Replica => "ENABLE REPLICA",
        TriggerState::Always => "ENABLE ALWAYS",
    };
    let statement = format!(
        "ALTER TABLE {} {action} TRIGGER {}",
        quote_qualified(schema, table)?,
        quote_ident(name)?
    );

    run(client, &[statement]).await
}

pub async fn remove(client: &mut Client, schema: &str, table: &str, name: &str, cascade: bool) -> Result<()> {
    let cascade = if cascade { " CASCADE" } else { "" };
    let statement = format!(
        "DROP TRIGGER {} ON {}{cascade}",
        quote_ident(name)?,
        quote_qualified(schema, table)?
    );

    run(client, &[statement]).await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerFunction {
    pub schema: String,
    pub name: String,
}

/// The functions a trigger can call, those of the database's own schemas first.
pub async fn functions(client: &Client) -> Result<Vec<TriggerFunction>> {
    let rows = client
        .query(
            "SELECT n.nspname::text, p.proname::text
               FROM pg_catalog.pg_proc p
               JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
              WHERE p.prorettype = 'pg_catalog.trigger'::regtype AND p.pronargs = 0
                AND pg_catalog.has_schema_privilege(n.oid, 'USAGE')
              ORDER BY n.nspname = 'pg_catalog', n.nspname, p.proname
              LIMIT 500",
            &[],
        )
        .await?;

    Ok(rows
        .iter()
        .map(|row| TriggerFunction {
            schema: row.get(0),
            name: row.get(1),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger() -> NewTrigger {
        NewTrigger {
            name: "audit".into(),
            timing: Some(Timing::After),
            insert: true,
            function_schema: "s".into(),
            function_name: "f".into(),
            ..NewTrigger::default()
        }
    }

    #[test]
    fn the_statement_names_events_level_and_function() {
        assert_eq!(
            create_sql("\"s\".\"t\"", &trigger()).unwrap(),
            "CREATE TRIGGER \"audit\" AFTER INSERT ON \"s\".\"t\" FOR EACH STATEMENT EXECUTE FUNCTION \"s\".\"f\"()"
        );

        let full = NewTrigger {
            timing: Some(Timing::Before),
            update: true,
            delete: true,
            update_columns: vec!["a".into(), "b c".into()],
            for_each_row: true,
            arguments: vec!["it's".into()],
            when: Some("NEW.a > 0".into()),
            ..trigger()
        };

        assert_eq!(
            create_sql("\"s\".\"t\"", &full).unwrap(),
            "CREATE TRIGGER \"audit\" BEFORE INSERT OR UPDATE OF \"a\", \"b c\" OR DELETE ON \"s\".\"t\" FOR EACH ROW \
             WHEN (NEW.a > 0) EXECUTE FUNCTION \"s\".\"f\"('it''s')"
        );
    }

    #[test]
    fn a_trigger_needs_a_moment_and_an_event() {
        let timeless = NewTrigger {
            timing: None,
            ..trigger()
        };
        let idle = NewTrigger {
            insert: false,
            ..trigger()
        };

        assert!(create_sql("t", &timeless).is_err());
        assert!(create_sql("t", &idle).is_err());
    }
}
