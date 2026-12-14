//! Views and materialized views: their query, and refreshing the ones that keep their rows.

use serde::Serialize;

use super::body;
use crate::connect::Client;
use crate::design::run;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_qualified};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// The query, as the server writes it back.
    pub definition: String,
    pub materialized: bool,
    /// A materialized view made `WITH NO DATA` holds nothing until it is refreshed.
    pub populated: bool,
    /// It has the unique index over plain columns, without `WHERE`, that `REFRESH … CONCURRENTLY` asks for.
    pub concurrently: bool,
    /// Such as `security_invoker=true`: replacing a view without them would drop them.
    pub options: Vec<String>,
}

pub async fn get(client: &Client, schema: &str, name: &str) -> Result<Option<View>> {
    let row = client
        .query_opt(
            "SELECT pg_catalog.pg_get_viewdef(c.oid, true),
                    c.relkind = 'm',
                    c.relispopulated,
                    EXISTS (SELECT 1 FROM pg_catalog.pg_index i
                             WHERE i.indrelid = c.oid AND i.indisunique AND i.indisvalid
                               AND i.indpred IS NULL AND i.indexprs IS NULL),
                    c.reloptions
               FROM pg_catalog.pg_class c
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
              WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('v', 'm')",
            &[&schema, &name],
        )
        .await?;

    Ok(row.map(|row| {
        let materialized: bool = row.get(1);

        View {
            definition: row.get(0),
            materialized,
            populated: row.get(2),
            concurrently: materialized && row.get::<_, bool>(3),
            options: row.get::<_, Option<Vec<String>>>(4).unwrap_or_default(),
        }
    }))
}

#[derive(Debug, Clone, Default)]
pub struct NewView {
    pub name: String,
    /// The `SELECT` it stands for.
    pub query: String,
    pub materialized: bool,
    /// For a materialized view: run the query now, or leave it empty until it is refreshed.
    pub with_data: bool,
}

pub async fn create(client: &mut Client, schema: &str, new: &NewView) -> Result<()> {
    // Without the `;` of the statement it was copied from, which `WITH DATA` could not follow.
    let query = body(&new.query, "query")?.trim_end_matches(';').trim_end();
    let name = quote_qualified(schema, &new.name)?;
    let statement = if new.materialized {
        let data = if new.with_data { "" } else { "NO " };

        format!("CREATE MATERIALIZED VIEW {name} AS\n{query}\nWITH {data}DATA")
    } else {
        format!("CREATE VIEW {name} AS\n{query}")
    };

    run(client, &[statement]).await
}

/// ` WITH (…)` from `reloptions` entries (`name=value`), or nothing.
fn with_options(options: &[String]) -> Result<String> {
    if options.is_empty() {
        return Ok(String::new());
    }

    let options = options
        .iter()
        .map(|option| {
            let (name, value) = option.split_once('=').unwrap_or((option, "true"));

            if !value.chars().all(|character| character.is_ascii_alphanumeric()) {
                return Err(Error::Invalid(format!(
                    "the view has an option this can't keep: {name}"
                )));
            }

            Ok(format!("{} = {value}", quote_ident(name)?))
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(format!(" WITH ({})", options.join(", ")))
}

/// Gives a view another query. PostgreSQL only lets it add columns at the end; a materialized view can't be
/// replaced at all.
pub async fn replace(client: &mut Client, schema: &str, name: &str, query: &str) -> Result<()> {
    let query = body(query, "query")?;
    let view = get(client, schema, name)
        .await?
        .filter(|view| !view.materialized)
        .ok_or_else(|| Error::Invalid("only a view can be given another query".to_owned()))?;
    let statement = format!(
        "CREATE OR REPLACE VIEW {}{} AS\n{query}",
        quote_qualified(schema, name)?,
        with_options(&view.options)?
    );

    run(client, &[statement]).await
}

/// Runs the query of a materialized view again. `concurrently` keeps it readable meanwhile.
pub async fn refresh(client: &mut Client, schema: &str, name: &str, concurrently: bool, with_data: bool) -> Result<()> {
    if concurrently && !with_data {
        return Err(Error::Invalid("a refresh without data can't be concurrent".to_owned()));
    }

    let statement = format!(
        "REFRESH MATERIALIZED VIEW {}{}{}",
        if concurrently { "CONCURRENTLY " } else { "" },
        quote_qualified(schema, name)?,
        if with_data { "" } else { " WITH NO DATA" }
    );

    run(client, &[statement]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_of_a_view_are_written_back() {
        assert_eq!(with_options(&[]).unwrap(), "");
        assert_eq!(
            with_options(&["security_invoker=true".into(), "check_option=local".into()]).unwrap(),
            " WITH (\"security_invoker\" = true, \"check_option\" = local)"
        );
        assert!(with_options(&["x=1); DROP".into()]).is_err());
    }
}
