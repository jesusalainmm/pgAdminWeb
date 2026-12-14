//! Exporting the server: its databases one by one, and the roles and tablespaces that belong to none of them. The
//! other export handlers share what is here.

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use pg_engine::dump::{self, Contents, Dump, Tool};
use pg_engine::export::{Chunks, Csv, Format};
use pg_engine::{ActiveConnection, Error, catalog};
use serde::Deserialize;
use serde_json::{Value, json};

use super::sql_runs::reason;
use crate::config::pgweb::Pgweb;
use crate::connections::Connections;
use crate::transfers::{Prepared, Transfers};

/// How to export, as one JSON text: as fields of their own, a tab as separator and an empty text for `NULL` would be
/// trimmed away.
#[laravel::input]
#[validate(anyone)]
pub struct ExportForm {
    #[validate(required, label = "exportación")]
    pub payload: String,
}

#[derive(Deserialize)]
#[serde(tag = "format", rename_all = "lowercase")]
pub enum Wanted {
    Csv {
        delimiter: char,
        header: bool,
        null: String,
        bom: bool,
    },
    Json {
        lines: bool,
    },
    Sql {
        #[serde(rename = "skipConflicts")]
        skip_conflicts: bool,
    },
    Dump(DumpWanted),
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct DumpWanted {
    pub custom: bool,
    /// `all`, `schema` or `data`.
    pub contents: String,
    pub clean: bool,
    pub owners: bool,
    pub privileges: bool,
    pub inserts: bool,
    /// Only this schema of the database.
    pub schema: Option<String>,
}

impl DumpWanted {
    pub fn options(self) -> laravel::Result<Dump> {
        let contents = match self.contents.as_str() {
            "" | "all" => Contents::All,
            "schema" => Contents::Schema,
            "data" => Contents::Data,
            _ => return Err(laravel::abort(422)),
        };

        Ok(Dump {
            custom: self.custom,
            contents,
            clean: self.clean,
            owners: self.owners,
            privileges: self.privileges,
            inserts: self.inserts,
            schema: self.schema.filter(|schema| !schema.is_empty()),
            table: None,
        })
    }

    pub fn extension(&self) -> &'static str {
        if self.custom { "dump" } else { "sql" }
    }
}

impl Wanted {
    /// The format of one that isn't a full dump.
    pub fn format(self) -> Option<(Format, &'static str)> {
        match self {
            Self::Csv {
                delimiter,
                header,
                null,
                bom,
            } => Some((
                Format::Csv(Csv {
                    delimiter,
                    header,
                    null,
                    bom,
                }),
                "csv",
            )),
            Self::Json { lines } => Some((Format::Json { lines }, if lines { "jsonl" } else { "json" })),
            Self::Sql { skip_conflicts } => Some((Format::Sql { skip_conflicts }, "sql")),
            Self::Dump(_) => None,
        }
    }
}

pub fn parse(form: &ExportForm) -> laravel::Result<Wanted> {
    serde_json::from_str(&form.payload).map_err(|_| laravel::abort(422))
}

/// A file name made of names from the database, without what a file system or a header would not take.
pub fn file_name(parts: &[&str], extension: &str) -> String {
    let stem: String = parts
        .join(".")
        .chars()
        .map(|character| {
            if character.is_control() || "\\/:*?\"<>|".contains(character) {
                '_'
            } else {
                character
            }
        })
        .take(100)
        .collect();
    let stem = stem.trim_matches(['.', ' ']);

    format!("{}.{extension}", if stem.is_empty() { "exportacion" } else { stem })
}

pub fn invalid_form(message: impl Into<String>) -> laravel::Error {
    let mut errors = InvalidInput::new();

    errors.add("form", message.into());

    errors.into()
}

/// Who a download belongs to, once it is known that they may start another.
pub fn owner(session: &Session, connections: &Connections, transfers: &Transfers) -> laravel::Result<String> {
    let owner = connections.owner(session)?;

    if !transfers.may_prepare(&owner) {
        return Err(invalid_form(
            "Hay varias descargas esperando: espera un momento y vuelve a intentarlo.",
        ));
    }

    Ok(owner)
}

/// Holds a started export until the browser asks for it, and says where. A refusal before the first byte is an
/// error of the form.
pub fn prepared(
    transfers: &Transfers,
    owner: String,
    name: String,
    chunks: Result<Chunks, Error>,
) -> laravel::Result<Json<Value>> {
    let chunks = match chunks {
        Ok(chunks) => chunks,
        Err(error) => return Err(invalid_form(reason(error)?)),
    };
    let ticket = transfers.hold(
        owner,
        Prepared {
            name: name.clone(),
            chunks,
        },
    );

    Ok(Json(json!({ "url": format!("/downloads/{ticket}"), "name": name })))
}

/// The `pg_dump` to use, checked against the server of this connection.
pub async fn tool(config: &Pgweb, active: &ActiveConnection) -> Result<(Tool, u32), Error> {
    let tool = dump::locate(config.pg_dump.as_deref()).await?;
    let major = active.info().version.major();

    tool.check(major)?;

    Ok((tool, major))
}

/// What a page says about full dumps: the version of `pg_dump`, or why there is none.
pub async fn dump_status(config: &Pgweb, active: &ActiveConnection) -> laravel::Result<Value> {
    Ok(match tool(config, active).await {
        Ok((tool, _)) => json!({ "version": tool.major, "error": null }),
        Err(error) => json!({ "version": null, "error": reason(error)? }),
    })
}

pub async fn show(session: Session, connections: Inject<Connections>, config: Section<Pgweb>) -> laravel::Result<Page> {
    let active = connections.current(&session).await?;
    let databases = catalog::databases(&*active.client(None).await?).await?;
    let dump = dump_status(&config, &active).await?;

    Ok(inertia::render("Export/Server", props! { databases, dump }))
}

/// The roles and tablespaces, with `pg_dumpall`.
pub async fn store(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    config: Section<Pgweb>,
) -> laravel::Result<Json<Value>> {
    let owner = owner(&session, &connections, &transfers)?;
    let active = connections.current(&session).await?;
    let params = connections.active_params(&session).await?;
    let name = file_name(&[&params.host, "roles"], "sql");
    let params = params.with_database(active.default_database());
    let chunks = match tool(&config, &active).await {
        Ok((tool, major)) => dump::globals(&tool, &params, major).await,
        Err(error) => Err(error),
    };

    prepared(&transfers, owner, name, chunks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_keep_what_a_file_system_takes() {
        assert_eq!(file_name(&["ventas", "pedidos"], "csv"), "ventas.pedidos.csv");
        assert_eq!(file_name(&["a/b\\c", "d\"e\n"], "sql"), "a_b_c.d_e_.sql");
        assert_eq!(file_name(&[".."], "sql"), "exportacion.sql");
        assert_eq!(file_name(&["año"], "json"), "año.json");
    }
}
