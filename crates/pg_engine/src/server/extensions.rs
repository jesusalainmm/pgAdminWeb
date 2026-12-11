use std::collections::HashMap;

use serde::Serialize;

use crate::connect::Client;
use crate::error::Result;
use crate::quoting::{quote_ident, quote_literal};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionEntry {
    pub name: String,
    pub installed_version: Option<String>,
    /// The version `CREATE EXTENSION` installs; `None` when the extension's files are gone from the server.
    pub default_version: Option<String>,
    pub schema: Option<String>,
    pub comment: Option<String>,
    /// Every version the server can install, oldest first.
    pub versions: Vec<String>,
    /// Whether the extension can be moved to another schema.
    pub relocatable: bool,
    /// A non-superuser may install a trusted extension if they can create objects in the database.
    pub trusted: bool,
    pub superuser: bool,
    /// Extensions it needs first; `CASCADE` installs them too.
    pub requires: Vec<String>,
    pub update_available: bool,
}

const LIST_SQL: &str = "
    SELECT COALESCE(a.name, e.extname)::text,
           e.extversion,
           a.default_version,
           n.nspname::text,
           a.comment,
           COALESCE(e.extrelocatable, false)
      FROM pg_catalog.pg_available_extensions a
      FULL JOIN pg_catalog.pg_extension e ON e.extname = a.name
      LEFT JOIN pg_catalog.pg_namespace n ON n.oid = e.extnamespace
     ORDER BY 1";

const VERSIONS_SQL: &str = "
    SELECT name::text, version, superuser, trusted, relocatable, COALESCE(requires::text[], '{}'::text[])
      FROM pg_catalog.pg_available_extension_versions
     ORDER BY name, version";

/// What is installed in the database this client is connected to, and what the server could install.
pub async fn list(client: &Client) -> Result<Vec<ExtensionEntry>> {
    #[derive(Default)]
    struct Available {
        versions: Vec<String>,
        /// `(superuser, trusted, relocatable, requires)` per version.
        flags: HashMap<String, (bool, bool, bool, Vec<String>)>,
    }

    let mut available: HashMap<String, Available> = HashMap::new();

    for row in client.query(VERSIONS_SQL, &[]).await? {
        let name: String = row.get(0);
        let version: String = row.get(1);
        let entry = available.entry(name).or_default();

        entry
            .flags
            .insert(version.clone(), (row.get(2), row.get(3), row.get(4), row.get(5)));
        entry.versions.push(version);
    }

    Ok(client
        .query(LIST_SQL, &[])
        .await?
        .iter()
        .map(|row| {
            let name: String = row.get(0);
            let installed_version: Option<String> = row.get(1);
            let default_version: Option<String> = row.get(2);
            let known = available.remove(&name).unwrap_or_default();
            let (superuser, trusted, relocatable, requires) = default_version
                .as_ref()
                .and_then(|version| known.flags.get(version).cloned())
                .unwrap_or((false, false, row.get(5), Vec::new()));

            ExtensionEntry {
                update_available: matches!((&installed_version, &default_version),
                    (Some(installed), Some(default)) if installed != default),
                name,
                installed_version,
                default_version,
                schema: row.get(3),
                comment: row.get(4),
                versions: known.versions,
                relocatable,
                trusted,
                superuser,
                requires,
            }
        })
        .collect())
}

#[derive(Debug, Clone, Default)]
pub struct NewExtension {
    pub name: String,
    pub schema: Option<String>,
    pub version: Option<String>,
    /// Install the extensions it requires too.
    pub cascade: bool,
}

impl NewExtension {
    pub fn sql(&self) -> Result<String> {
        let mut sql = format!("CREATE EXTENSION {}", quote_ident(&self.name)?);

        if let Some(schema) = &self.schema {
            sql.push_str(&format!(" SCHEMA {}", quote_ident(schema)?));
        }

        if let Some(version) = &self.version {
            sql.push_str(&format!(" VERSION {}", quote_literal(version)?));
        }

        if self.cascade {
            sql.push_str(" CASCADE");
        }

        Ok(sql)
    }
}

pub async fn create(client: &Client, extension: &NewExtension) -> Result<()> {
    client.batch_execute(&extension.sql()?).await?;

    Ok(())
}

/// `ALTER EXTENSION ... UPDATE`: to the newest version the server has.
pub async fn update(client: &Client, name: &str) -> Result<()> {
    client
        .batch_execute(&format!("ALTER EXTENSION {} UPDATE", quote_ident(name)?))
        .await?;

    Ok(())
}

/// Without `CASCADE`: objects that use the extension make the server refuse, and say which.
pub async fn remove(client: &Client, name: &str) -> Result<()> {
    client
        .batch_execute(&format!("DROP EXTENSION {}", quote_ident(name)?))
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creating_quotes_and_orders_its_clauses() {
        let extension = NewExtension {
            name: "pg_trgm".to_owned(),
            schema: Some("ext".to_owned()),
            version: Some("1.6".to_owned()),
            cascade: true,
        };

        assert_eq!(
            extension.sql().unwrap(),
            "CREATE EXTENSION \"pg_trgm\" SCHEMA \"ext\" VERSION '1.6' CASCADE"
        );
        assert_eq!(
            NewExtension {
                name: "x".to_owned(),
                ..NewExtension::default()
            }
            .sql()
            .unwrap(),
            "CREATE EXTENSION \"x\""
        );
        assert!(NewExtension::default().sql().is_err());
    }
}
