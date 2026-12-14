use serde::Serialize;
use tokio_postgres::error::SqlState;

use super::encodings;
use crate::connect::Client;
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseEntry {
    pub name: String,
    pub owner: String,
    pub encoding: String,
    /// `libc`, `icu` or `builtin`.
    pub locale_provider: String,
    pub collation: Option<String>,
    pub ctype: Option<String>,
    /// The ICU or builtin locale, when that is the provider.
    pub locale: Option<String>,
    pub tablespace: String,
    /// `-1` means no limit.
    pub connection_limit: i32,
    pub is_template: bool,
    pub allow_connections: bool,
    /// Whether this login may connect, which is also what lets the size be read.
    pub can_connect: bool,
    pub size: Option<i64>,
    /// Sessions connected right now.
    pub connections: i32,
    pub comment: Option<String>,
}

const LIST_SQL: &str = "
    SELECT d.datname::text,
           pg_catalog.pg_get_userbyid(d.datdba)::text,
           pg_catalog.pg_encoding_to_char(d.encoding)::text,
           CASE d.datlocprovider WHEN 'c' THEN 'libc' WHEN 'i' THEN 'icu' WHEN 'b' THEN 'builtin' ELSE 'libc' END,
           d.datcollate::text,
           d.datctype::text,
           d.datlocale::text,
           t.spcname::text,
           d.datconnlimit,
           d.datistemplate,
           d.datallowconn,
           COALESCE(pg_catalog.has_database_privilege(d.oid, 'CONNECT'), false),
           CASE WHEN pg_catalog.has_database_privilege(d.oid, 'CONNECT') THEN pg_catalog.pg_database_size(d.oid) END,
           COALESCE(s.numbackends, 0),
           pg_catalog.shobj_description(d.oid, 'pg_database')
      FROM pg_catalog.pg_database d
      JOIN pg_catalog.pg_tablespace t ON t.oid = d.dattablespace
      LEFT JOIN pg_catalog.pg_stat_database s ON s.datid = d.oid
     WHERE $1::text IS NULL OR d.datname = $1
     ORDER BY d.datname";

/// How often the listing is read again when a database vanishes under it.
const RETRIES: u32 = 5;

/// Every database, templates included: the server page decides whether to show them.
pub async fn list(client: &Client) -> Result<Vec<DatabaseEntry>> {
    read(client, None).await
}

/// `pg_database_size` looks at the current catalog, not at the query's snapshot, so it fails (`42704`) when a
/// database is dropped while the sizes are being added up. Reading again no longer sees that database.
async fn read(client: &Client, name: Option<&str>) -> Result<Vec<DatabaseEntry>> {
    let mut attempts = 1;
    let rows = loop {
        match client.query(LIST_SQL, &[&name]).await {
            Err(error) if attempts < RETRIES && error.code() == Some(&SqlState::UNDEFINED_OBJECT) => attempts += 1,
            result => break result?,
        }
    };

    Ok(rows
        .iter()
        .map(|row| DatabaseEntry {
            name: row.get(0),
            owner: row.get(1),
            encoding: row.get(2),
            locale_provider: row.get(3),
            collation: row.get(4),
            ctype: row.get(5),
            locale: row.get(6),
            tablespace: row.get(7),
            connection_limit: row.get(8),
            is_template: row.get(9),
            allow_connections: row.get(10),
            can_connect: row.get(11),
            size: row.get(12),
            connections: row.get(13),
            comment: row.get(14),
        })
        .collect())
}

/// The choices the "new database" form offers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    /// Whether this login may create databases (a superuser, or a role with `CREATEDB`).
    pub can_create: bool,
    pub owners: Vec<String>,
    pub templates: Vec<String>,
    pub tablespaces: Vec<String>,
    pub encodings: Vec<String>,
    /// Operating system locales the `libc` provider can use.
    pub locales: Vec<String>,
}

pub async fn options(client: &Client) -> Result<Options> {
    let names = async |sql: &str| -> Result<Vec<String>> {
        Ok(client.query(sql, &[]).await?.iter().map(|row| row.get(0)).collect())
    };

    let can_create = client
        .query_one(
            "SELECT COALESCE((SELECT rolsuper OR rolcreatedb FROM pg_catalog.pg_roles WHERE rolname = session_user), false)",
            &[],
        )
        .await?
        .get(0);

    Ok(Options {
        can_create,
        owners: names("SELECT rolname::text FROM pg_catalog.pg_roles WHERE rolname NOT LIKE 'pg\\_%' ORDER BY 1")
            .await?,
        templates: names(
            "SELECT datname::text FROM pg_catalog.pg_database WHERE datistemplate OR datallowconn ORDER BY 1",
        )
        .await?,
        tablespaces: names(
            "SELECT spcname::text FROM pg_catalog.pg_tablespace
              WHERE spcname = 'pg_default'
                 OR (spcname <> 'pg_global' AND pg_catalog.has_tablespace_privilege(oid, 'CREATE'))
              ORDER BY 1",
        )
        .await?,
        encodings: encodings::server_encodings(client).await?,
        locales: names(
            "SELECT DISTINCT collcollate::text FROM pg_catalog.pg_collation
              WHERE collprovider = 'c' AND collcollate IS NOT NULL ORDER BY 1",
        )
        .await?,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocaleProvider {
    Libc,
    Icu,
    Builtin,
}

impl LocaleProvider {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "libc" => Some(Self::Libc),
            "icu" => Some(Self::Icu),
            "builtin" => Some(Self::Builtin),
            _ => None,
        }
    }

    fn keyword(self) -> &'static str {
        match self {
            Self::Libc => "libc",
            Self::Icu => "icu",
            Self::Builtin => "builtin",
        }
    }
}

/// What `CREATE DATABASE` takes. A field left as `None` keeps what the template has.
#[derive(Debug, Clone, Default)]
pub struct NewDatabase {
    pub name: String,
    pub owner: Option<String>,
    pub template: Option<String>,
    pub encoding: Option<String>,
    pub locale_provider: Option<LocaleProvider>,
    pub collation: Option<String>,
    pub ctype: Option<String>,
    /// The ICU or builtin locale; ignored for `libc`, which uses `collation` and `ctype`.
    pub locale: Option<String>,
    pub tablespace: Option<String>,
    pub connection_limit: Option<i32>,
}

impl NewDatabase {
    pub fn sql(&self) -> Result<String> {
        let mut options = Vec::new();

        if let Some(owner) = &self.owner {
            options.push(format!("OWNER {}", quote_ident(owner)?));
        }

        if let Some(template) = &self.template {
            options.push(format!("TEMPLATE {}", quote_ident(template)?));
        }

        if let Some(encoding) = &self.encoding {
            options.push(format!("ENCODING {}", quote_literal(encoding)?));
        }

        if let Some(provider) = self.locale_provider {
            options.push(format!("LOCALE_PROVIDER {}", quote_literal(provider.keyword())?));
        }

        if let Some(collation) = &self.collation {
            options.push(format!("LC_COLLATE {}", quote_literal(collation)?));
        }

        if let Some(ctype) = &self.ctype {
            options.push(format!("LC_CTYPE {}", quote_literal(ctype)?));
        }

        if let Some(locale) = &self.locale {
            match self.locale_provider {
                Some(LocaleProvider::Icu) => options.push(format!("ICU_LOCALE {}", quote_literal(locale)?)),
                Some(LocaleProvider::Builtin) => options.push(format!("BUILTIN_LOCALE {}", quote_literal(locale)?)),
                _ => {}
            }
        }

        if let Some(tablespace) = &self.tablespace {
            options.push(format!("TABLESPACE {}", quote_ident(tablespace)?));
        }

        if let Some(limit) = self.connection_limit {
            if limit < -1 {
                return Err(Error::Invalid("the connection limit can't be below -1".to_owned()));
            }

            options.push(format!("CONNECTION LIMIT {limit}"));
        }

        let name = quote_ident(&self.name)?;

        Ok(if options.is_empty() {
            format!("CREATE DATABASE {name}")
        } else {
            format!("CREATE DATABASE {name} WITH {}", options.join(" "))
        })
    }
}

/// `CREATE DATABASE` can't run inside a transaction block, so this is a statement of its own.
pub async fn create(client: &Client, database: &NewDatabase) -> Result<()> {
    client.batch_execute(&database.sql()?).await?;

    Ok(())
}

/// `force` ends the other sessions on the database (`WITH (FORCE)`). Without it the server waits up to five
/// seconds for them to leave, which also covers our own pooled connections closing, and then refuses (`55006`).
pub async fn remove(client: &Client, name: &str, force: bool) -> Result<()> {
    client
        .batch_execute(&format!(
            "DROP DATABASE {}{}",
            quote_ident(name)?,
            if force { " WITH (FORCE)" } else { "" }
        ))
        .await?;

    Ok(())
}

/// One database of the server, or `None` if there is none with that name.
pub async fn get(client: &Client, name: &str) -> Result<Option<DatabaseEntry>> {
    Ok(read(client, Some(name)).await?.pop())
}

/// `ALTER DATABASE ... RENAME` can't run from a session that is connected to the database, and the server refuses
/// while anybody else is (`55006`). So it has to be sent from another database, with the pool of this one closed.
pub async fn rename(client: &Client, name: &str, new_name: &str) -> Result<()> {
    client
        .batch_execute(&format!(
            "ALTER DATABASE {} RENAME TO {}",
            quote_ident(name)?,
            quote_ident(new_name)?
        ))
        .await?;

    Ok(())
}

pub async fn set_owner(client: &Client, name: &str, owner: &str) -> Result<()> {
    client
        .batch_execute(&format!(
            "ALTER DATABASE {} OWNER TO {}",
            quote_ident(name)?,
            quote_ident(owner)?
        ))
        .await?;

    Ok(())
}

/// `None` removes the comment. `COMMENT ON DATABASE` works from any database of the server.
pub async fn set_comment(client: &Client, name: &str, comment: Option<&str>) -> Result<()> {
    let text = match comment {
        Some(text) => quote_literal(text)?,
        None => "NULL".to_owned(),
    };

    client
        .batch_execute(&format!("COMMENT ON DATABASE {} IS {text}", quote_ident(name)?))
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> NewDatabase {
        NewDatabase {
            name: name.to_owned(),
            ..NewDatabase::default()
        }
    }

    #[test]
    fn a_bare_database_has_no_options() {
        assert_eq!(named("shop").sql().unwrap(), "CREATE DATABASE \"shop\"");
    }

    #[test]
    fn identifiers_are_quoted_and_text_is_a_literal() {
        let database = NewDatabase {
            owner: Some("app\"user".to_owned()),
            template: Some("template0".to_owned()),
            encoding: Some("UTF8".to_owned()),
            locale_provider: Some(LocaleProvider::Libc),
            collation: Some("en_US.utf8".to_owned()),
            ctype: Some("en_US.utf8".to_owned()),
            tablespace: Some("fast".to_owned()),
            connection_limit: Some(20),
            ..named("Shop")
        };

        assert_eq!(
            database.sql().unwrap(),
            "CREATE DATABASE \"Shop\" WITH OWNER \"app\"\"user\" TEMPLATE \"template0\" ENCODING 'UTF8' \
             LOCALE_PROVIDER 'libc' LC_COLLATE 'en_US.utf8' LC_CTYPE 'en_US.utf8' TABLESPACE \"fast\" CONNECTION LIMIT 20"
        );
    }

    #[test]
    fn a_value_can_not_break_out_of_its_literal() {
        let database = NewDatabase {
            encoding: Some("UTF8'; DROP DATABASE postgres; --".to_owned()),
            ..named("x")
        };

        assert!(
            database
                .sql()
                .unwrap()
                .contains("ENCODING 'UTF8''; DROP DATABASE postgres; --'")
        );
    }

    #[test]
    fn the_icu_locale_follows_the_provider() {
        let icu = NewDatabase {
            locale_provider: Some(LocaleProvider::Icu),
            locale: Some("es-ES".to_owned()),
            ..named("x")
        };
        let libc = NewDatabase {
            locale_provider: Some(LocaleProvider::Libc),
            locale: Some("es-ES".to_owned()),
            ..named("x")
        };

        assert!(icu.sql().unwrap().contains("ICU_LOCALE 'es-ES'"));
        assert!(!libc.sql().unwrap().contains("es-ES"));
    }

    #[test]
    fn bad_names_and_limits_are_refused() {
        assert!(named("").sql().is_err());
        assert!(named(&"x".repeat(64)).sql().is_err());
        assert!(
            NewDatabase {
                connection_limit: Some(-2),
                ..named("x")
            }
            .sql()
            .is_err()
        );
    }
}
