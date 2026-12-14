//! Enums, composite types, domains and ranges. One is named by its OID.

use serde::Serialize;
use tokio_postgres::Row;

use super::{Changes, alter_statements};
use crate::catalog::{MAX_PAGE, contains_pattern};
use crate::connect::Client;
use crate::design::{expression, resolve_type, run};
use crate::error::{Error, Result};
use crate::quoting::{quote_ident, quote_literal, quote_qualified};

/// What a composite type or an enum may be asked to hold.
const MAX_ITEMS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TypeKind {
    Enum,
    Composite,
    Domain,
    Range,
    Multirange,
}

impl TypeKind {
    fn from_code(code: &str) -> Self {
        match code {
            "c" => Self::Composite,
            "d" => Self::Domain,
            "r" => Self::Range,
            "m" => Self::Multirange,
            _ => Self::Enum,
        }
    }

    /// The word that follows `ALTER`, `DROP` and `COMMENT ON`.
    fn keyword(self) -> &'static str {
        match self {
            Self::Domain => "DOMAIN",
            _ => "TYPE",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeSummary {
    pub oid: u32,
    pub schema: String,
    pub name: String,
    pub kind: TypeKind,
    pub owner: String,
    pub comment: Option<String>,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypePage {
    pub items: Vec<TypeSummary>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attribute {
    pub name: String,
    pub data_type: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainConstraint {
    pub name: String,
    pub definition: String,
    /// `false` for one added `NOT VALID`.
    pub validated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Domain {
    pub base_type: String,
    pub not_null: bool,
    pub default: Option<String>,
    /// The `CHECK` constraints.
    pub constraints: Vec<DomainConstraint>,
}

/// A column that holds values of the type, or arrays of them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub schema: String,
    pub relation: String,
    pub column: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeDetail {
    #[serde(flatten)]
    pub summary: TypeSummary,
    /// The labels of an enum, in their order.
    pub labels: Vec<String>,
    /// The attributes of a composite type.
    pub attributes: Vec<Attribute>,
    pub domain: Option<Domain>,
    /// What a range is a range of.
    pub subtype: Option<String>,
    /// The first 100 columns that use it.
    pub used_by: Vec<Usage>,
}

const SUMMARY: &str = "
    t.oid,
    n.nspname::text,
    t.typname::text,
    t.typtype::text,
    pg_catalog.pg_get_userbyid(t.typowner)::text,
    pg_catalog.obj_description(t.oid, 'pg_type'),
    (SELECT e.extname::text
       FROM pg_catalog.pg_depend d
       JOIN pg_catalog.pg_extension e ON e.oid = d.refobjid
      WHERE d.classid = 'pg_catalog.pg_type'::regclass AND d.objid = t.oid AND d.deptype = 'e'
        AND d.refclassid = 'pg_catalog.pg_extension'::regclass
      LIMIT 1)";

const FROM: &str = "
    FROM pg_catalog.pg_type t
    JOIN pg_catalog.pg_namespace n ON n.oid = t.typnamespace";

/// The types a person makes: not the row type every table has.
const OWN: &str = "
    t.typtype IN ('e', 'c', 'd', 'r', 'm')
    AND (t.typtype <> 'c' OR EXISTS (SELECT 1 FROM pg_catalog.pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'c'))";

const MATCHING: &str = "
    AND CASE WHEN $1::text IS NULL THEN n.nspname NOT IN ('pg_catalog', 'information_schema')
                                   ELSE n.nspname = $1 END
    AND pg_catalog.has_schema_privilege(n.oid, 'USAGE')
    AND ($2::text IS NULL OR t.typname ILIKE $2)";

fn summary(row: &Row) -> TypeSummary {
    TypeSummary {
        oid: row.get(0),
        schema: row.get(1),
        name: row.get(2),
        kind: TypeKind::from_code(&row.get::<_, String>(3)),
        owner: row.get(4),
        comment: row.get(5),
        extension: row.get(6),
    }
}

/// One page of the types and domains of a schema, or of all of them, whose name contains `filter`.
pub async fn list(
    client: &Client,
    schema: Option<&str>,
    filter: Option<&str>,
    offset: i64,
    limit: i64,
) -> Result<TypePage> {
    let pattern = filter.filter(|text| !text.is_empty()).map(contains_pattern);
    let sql =
        format!("SELECT {SUMMARY} {FROM} WHERE {OWN} {MATCHING} ORDER BY n.nspname, t.typname OFFSET $3 LIMIT $4");
    let count = format!("SELECT count(*) {FROM} WHERE {OWN} {MATCHING}");
    let offset = offset.max(0);
    let limit = limit.clamp(1, MAX_PAGE);
    let rows = client.query(&sql, &[&schema, &pattern, &offset, &limit]).await?;
    let total = client.query_one(&count, &[&schema, &pattern]).await?;

    Ok(TypePage {
        items: rows.iter().map(summary).collect(),
        total: total.get(0),
    })
}

async fn find(client: &Client, oid: u32) -> Result<Option<TypeSummary>> {
    let sql = format!("SELECT {SUMMARY} {FROM} WHERE t.oid = $1 AND {OWN}");

    Ok(client.query_opt(&sql, &[&oid]).await?.map(|row| summary(&row)))
}

pub async fn get(client: &Client, oid: u32) -> Result<Option<TypeDetail>> {
    let Some(summary) = find(client, oid).await? else {
        return Ok(None);
    };
    let kind = summary.kind;
    let mut detail = TypeDetail {
        summary,
        labels: Vec::new(),
        attributes: Vec::new(),
        domain: None,
        subtype: None,
        used_by: Vec::new(),
    };

    match kind {
        TypeKind::Enum => {
            detail.labels = client
                .query(
                    "SELECT e.enumlabel::text FROM pg_catalog.pg_enum e WHERE e.enumtypid = $1 ORDER BY e.enumsortorder",
                    &[&oid],
                )
                .await?
                .iter()
                .map(|row| row.get(0))
                .collect();
        }
        TypeKind::Composite => {
            detail.attributes = client
                .query(
                    "SELECT a.attname::text, pg_catalog.format_type(a.atttypid, a.atttypmod)
                       FROM pg_catalog.pg_type t
                       JOIN pg_catalog.pg_attribute a ON a.attrelid = t.typrelid AND a.attnum > 0 AND NOT a.attisdropped
                      WHERE t.oid = $1
                      ORDER BY a.attnum",
                    &[&oid],
                )
                .await?
                .iter()
                .map(|row| Attribute {
                    name: row.get(0),
                    data_type: row.get(1),
                })
                .collect();
        }
        TypeKind::Domain => {
            let base = client
                .query_one(
                    "SELECT pg_catalog.format_type(t.typbasetype, t.typtypmod), t.typnotnull, t.typdefault
                       FROM pg_catalog.pg_type t WHERE t.oid = $1",
                    &[&oid],
                )
                .await?;
            let constraints = client
                .query(
                    "SELECT c.conname::text, pg_catalog.pg_get_constraintdef(c.oid, true), c.convalidated
                       FROM pg_catalog.pg_constraint c
                      WHERE c.contypid = $1 AND c.contype = 'c'
                      ORDER BY c.conname",
                    &[&oid],
                )
                .await?;

            detail.domain = Some(Domain {
                base_type: base.get(0),
                not_null: base.get(1),
                default: base.get(2),
                constraints: constraints
                    .iter()
                    .map(|row| DomainConstraint {
                        name: row.get(0),
                        definition: row.get(1),
                        validated: row.get(2),
                    })
                    .collect(),
            });
        }
        TypeKind::Range | TypeKind::Multirange => {
            detail.subtype = client
                .query_opt(
                    "SELECT pg_catalog.format_type(r.rngsubtype, NULL)
                       FROM pg_catalog.pg_range r WHERE r.rngtypid = $1 OR r.rngmultitypid = $1",
                    &[&oid],
                )
                .await?
                .map(|row| row.get(0));
        }
    }

    detail.used_by = client
        .query(
            "SELECT n.nspname::text, c.relname::text, a.attname::text
               FROM pg_catalog.pg_type t
               JOIN pg_catalog.pg_attribute a ON a.atttypid IN (t.oid, t.typarray) AND NOT a.attisdropped
               JOIN pg_catalog.pg_class c ON c.oid = a.attrelid AND c.relkind IN ('r', 'p', 'v', 'm', 'f')
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
              WHERE t.oid = $1 AND a.attnum > 0
              ORDER BY n.nspname, c.relname, a.attnum
              LIMIT 100",
            &[&oid],
        )
        .await?
        .iter()
        .map(|row| Usage {
            schema: row.get(0),
            relation: row.get(1),
            column: row.get(2),
        })
        .collect();

    Ok(Some(detail))
}

/// The type an OID names, quoted, with the word its statements take.
async fn named(client: &Client, oid: u32) -> Result<(TypeKind, TypeSummary, String)> {
    let summary = find(client, oid)
        .await?
        .ok_or_else(|| Error::Invalid("that type no longer exists".to_owned()))?;
    let name = quote_qualified(&summary.schema, &summary.name)?;

    Ok((summary.kind, summary, name))
}

/// As `named`, refusing a type of another kind than the statement is for.
async fn of_kind(client: &Client, oid: u32, kind: TypeKind) -> Result<String> {
    let (actual, _, name) = named(client, oid).await?;

    if actual != kind {
        return Err(Error::Invalid("that doesn't apply to this kind of type".to_owned()));
    }

    Ok(name)
}

/// An enum label is stored in a `name`, which holds 63 bytes.
fn label(value: &str) -> Result<String> {
    if value.len() > 63 {
        return Err(Error::Invalid("a label is longer than 63 bytes".to_owned()));
    }

    quote_literal(value)
}

fn counted<T>(items: &[T], what: &str) -> Result<()> {
    if items.len() > MAX_ITEMS {
        return Err(Error::Invalid(format!("there are too many {what}")));
    }

    Ok(())
}

pub async fn create_enum(client: &mut Client, schema: &str, name: &str, labels: &[String]) -> Result<()> {
    counted(labels, "labels")?;

    let labels = labels.iter().map(|value| label(value)).collect::<Result<Vec<_>>>()?;
    let statement = format!(
        "CREATE TYPE {} AS ENUM ({})",
        quote_qualified(schema, name)?,
        labels.join(", ")
    );

    run(client, &[statement]).await
}

pub async fn create_composite(client: &mut Client, schema: &str, name: &str, attributes: &[Attribute]) -> Result<()> {
    if attributes.is_empty() {
        return Err(Error::Invalid(
            "a composite type needs at least one attribute".to_owned(),
        ));
    }

    counted(attributes, "attributes")?;

    let mut items = Vec::with_capacity(attributes.len());

    for attribute in attributes {
        let data_type = resolve_type(client, &attribute.data_type).await?;

        items.push(format!("{} {data_type}", quote_ident(&attribute.name)?));
    }

    let statement = format!(
        "CREATE TYPE {} AS ({})",
        quote_qualified(schema, name)?,
        items.join(", ")
    );

    run(client, &[statement]).await
}

#[derive(Debug, Clone, Default)]
pub struct NewDomain {
    pub base_type: String,
    pub not_null: bool,
    pub default: Option<String>,
    /// The condition every value must meet, which calls the value `VALUE`.
    pub check: Option<String>,
}

pub async fn create_domain(client: &mut Client, schema: &str, name: &str, domain: &NewDomain) -> Result<()> {
    let mut statement = format!(
        "CREATE DOMAIN {} AS {}",
        quote_qualified(schema, name)?,
        resolve_type(client, &domain.base_type).await?
    );

    if let Some(default) = &domain.default {
        statement.push_str(&format!(" DEFAULT {}", expression(default, "default")?));
    }

    if domain.not_null {
        statement.push_str(" NOT NULL");
    }

    if let Some(check) = &domain.check {
        statement.push_str(&format!(" CHECK {}", expression(check, "condition")?));
    }

    run(client, &[statement]).await
}

/// Adds a label to an enum: at the end, or before another.
pub async fn add_value(client: &mut Client, oid: u32, value: &str, before: Option<&str>) -> Result<()> {
    let name = of_kind(client, oid, TypeKind::Enum).await?;
    let mut statement = format!("ALTER TYPE {name} ADD VALUE {}", label(value)?);

    if let Some(before) = before {
        statement.push_str(&format!(" BEFORE {}", label(before)?));
    }

    run(client, &[statement]).await
}

pub async fn rename_value(client: &mut Client, oid: u32, from: &str, to: &str) -> Result<()> {
    let name = of_kind(client, oid, TypeKind::Enum).await?;
    let statement = format!("ALTER TYPE {name} RENAME VALUE {} TO {}", label(from)?, label(to)?);

    run(client, &[statement]).await
}

pub async fn add_attribute(client: &mut Client, oid: u32, attribute: &Attribute) -> Result<()> {
    let name = of_kind(client, oid, TypeKind::Composite).await?;
    let data_type = resolve_type(client, &attribute.data_type).await?;
    let statement = format!(
        "ALTER TYPE {name} ADD ATTRIBUTE {} {data_type}",
        quote_ident(&attribute.name)?
    );

    run(client, &[statement]).await
}

pub async fn drop_attribute(client: &mut Client, oid: u32, attribute: &str, cascade: bool) -> Result<()> {
    let name = of_kind(client, oid, TypeKind::Composite).await?;
    let cascade = if cascade { " CASCADE" } else { "" };
    let statement = format!("ALTER TYPE {name} DROP ATTRIBUTE {}{cascade}", quote_ident(attribute)?);

    run(client, &[statement]).await
}

/// The default and `NOT NULL` of a domain. `None` for the default removes it.
pub async fn alter_domain(client: &mut Client, oid: u32, default: Option<&str>, not_null: bool) -> Result<()> {
    let name = of_kind(client, oid, TypeKind::Domain).await?;
    let default = match default {
        Some(default) => format!("ALTER DOMAIN {name} SET DEFAULT {}", expression(default, "default")?),
        None => format!("ALTER DOMAIN {name} DROP DEFAULT"),
    };
    let null = if not_null { "SET" } else { "DROP" };

    run(client, &[default, format!("ALTER DOMAIN {name} {null} NOT NULL")]).await
}

pub async fn add_check(
    client: &mut Client,
    oid: u32,
    constraint: Option<&str>,
    check: &str,
    not_valid: bool,
) -> Result<()> {
    let name = of_kind(client, oid, TypeKind::Domain).await?;
    let mut statement = format!("ALTER DOMAIN {name} ADD");

    if let Some(constraint) = constraint {
        statement.push_str(&format!(" CONSTRAINT {}", quote_ident(constraint)?));
    }

    statement.push_str(&format!(" CHECK {}", expression(check, "condition")?));

    if not_valid {
        statement.push_str(" NOT VALID");
    }

    run(client, &[statement]).await
}

/// Checks the values already stored against a constraint added `NOT VALID`.
pub async fn validate_check(client: &mut Client, oid: u32, constraint: &str) -> Result<()> {
    let name = of_kind(client, oid, TypeKind::Domain).await?;
    let statement = format!("ALTER DOMAIN {name} VALIDATE CONSTRAINT {}", quote_ident(constraint)?);

    run(client, &[statement]).await
}

pub async fn drop_check(client: &mut Client, oid: u32, constraint: &str, cascade: bool) -> Result<()> {
    let name = of_kind(client, oid, TypeKind::Domain).await?;
    let cascade = if cascade { " CASCADE" } else { "" };
    let statement = format!(
        "ALTER DOMAIN {name} DROP CONSTRAINT {}{cascade}",
        quote_ident(constraint)?
    );

    run(client, &[statement]).await
}

/// Renames, moves, gives away and comments a type, all in one transaction.
pub async fn alter(client: &mut Client, oid: u32, changes: &Changes) -> Result<()> {
    let (kind, summary, name) = named(client, oid).await?;
    let statements = alter_statements(kind.keyword(), &name, changes, |new_name| {
        quote_qualified(&summary.schema, new_name)
    })?;

    run(client, &statements).await
}

pub async fn remove(client: &mut Client, oid: u32, cascade: bool) -> Result<()> {
    let (kind, _, name) = named(client, oid).await?;
    let cascade = if cascade { " CASCADE" } else { "" };

    run(client, &[format!("DROP {} {name}{cascade}", kind.keyword())]).await
}
