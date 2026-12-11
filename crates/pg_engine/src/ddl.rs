//! "Show CREATE": the statements that would recreate a table, view, materialized view, foreign table or sequence.
//!
//! Everything comes from `pg_catalog`, and names are quoted by the server (`quote_ident`, `%I`, `%L`) so they
//! read as a person would write them. The script is split in two, because a foreign key can only be added
//! once the table it points at exists: `create` holds the objects, and `after` what hangs from them.

use std::fmt::Write as _;

use serde::Serialize;
use tokio_postgres::Row;

use crate::catalog::Kind;
use crate::connect::Client;
use crate::error::Result;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Script {
    /// The `CREATE` of the object itself.
    pub create: String,
    /// Indexes, foreign keys, triggers, policies, comments and owner.
    pub after: String,
    /// Where it goes when several are shown together, so that what an object needs comes before it: sequences,
    /// then tables, then partitions and children, then views and materialized views.
    #[serde(skip)]
    pub rank: u8,
}

impl Script {
    /// Several scripts as one: every object first, then everything that hangs from them. The order within a
    /// rank is the order given; views that read other views are the person's to arrange.
    pub fn combine(scripts: &[Script]) -> String {
        let mut ordered: Vec<&Script> = scripts.iter().collect();

        ordered.sort_by_key(|script| script.rank);

        let creates = ordered
            .iter()
            .map(|script| script.create.trim())
            .filter(|text| !text.is_empty());
        let afters = ordered
            .iter()
            .map(|script| script.after.trim())
            .filter(|text| !text.is_empty());

        creates.chain(afters).collect::<Vec<_>>().join("\n\n") + "\n"
    }
}

/// The script of a relation, or `None` if it doesn't exist.
pub async fn relation(client: &Client, schema: &str, name: &str) -> Result<Option<Script>> {
    let Some(row) = client
        .query_opt(
            "SELECT c.oid::int8, c.relkind::text, format('%I.%I', n.nspname, c.relname),
                    pg_catalog.pg_get_userbyid(c.relowner)::text, c.reloptions, c.relispartition,
                    c.relpersistence::text, c.relispopulated, c.relrowsecurity, c.relforcerowsecurity,
                    (SELECT quote_ident(t.spcname) FROM pg_catalog.pg_tablespace t WHERE t.oid = c.reltablespace),
                    pg_catalog.pg_get_expr(c.relpartbound, c.oid),
                    CASE WHEN c.relkind = 'p' THEN pg_catalog.pg_get_partkeydef(c.oid) END,
                    pg_catalog.obj_description(c.oid, 'pg_class'),
                    (SELECT array_agg(format('%I.%I', pn.nspname, pc.relname) ORDER BY i.inhseqno)
                       FROM pg_catalog.pg_inherits i
                       JOIN pg_catalog.pg_class pc ON pc.oid = i.inhparent
                       JOIN pg_catalog.pg_namespace pn ON pn.oid = pc.relnamespace
                      WHERE i.inhrelid = c.oid)
               FROM pg_catalog.pg_class c
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
              WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p', 'v', 'm', 'f', 'S')",
            &[&schema, &name],
        )
        .await?
    else {
        return Ok(None);
    };

    let head = Head::from(&row);
    let kind = Kind::from_relkind(&head.relkind);
    let mut script = match kind {
        Kind::Views | Kind::MaterializedViews => view(client, &head, kind).await?,
        Kind::Sequences => sequence(client, &head).await?,
        _ => table(client, &head, kind).await?,
    };

    script.rank = match kind {
        Kind::Sequences => 0,
        Kind::Views => 3,
        Kind::MaterializedViews => 4,
        _ if head.parents.is_empty() => 1,
        _ => 2,
    };

    comments_and_owner(client, &head, kind, &mut script.after).await?;

    Ok(Some(script))
}

struct Head {
    oid: i64,
    relkind: String,
    qualified: String,
    owner: String,
    options: Vec<String>,
    is_partition: bool,
    persistence: String,
    populated: bool,
    row_security: bool,
    force_row_security: bool,
    tablespace: Option<String>,
    bound: Option<String>,
    partition_key: Option<String>,
    comment: Option<String>,
    parents: Vec<String>,
}

impl Head {
    fn from(row: &Row) -> Self {
        Self {
            oid: row.get(0),
            relkind: row.get(1),
            qualified: row.get(2),
            owner: row.get(3),
            options: row.get::<_, Option<Vec<String>>>(4).unwrap_or_default(),
            is_partition: row.get(5),
            persistence: row.get(6),
            populated: row.get(7),
            row_security: row.get(8),
            force_row_security: row.get(9),
            tablespace: row.get(10),
            bound: row.get(11),
            partition_key: row.get(12),
            comment: row.get(13),
            parents: row.get::<_, Option<Vec<String>>>(14).unwrap_or_default(),
        }
    }

    fn with_options(&self) -> Option<String> {
        (!self.options.is_empty()).then(|| format!("WITH ({})", self.options.join(", ")))
    }
}

struct SequenceFacts {
    type_name: String,
    start: i64,
    increment: i64,
    min: i64,
    max: i64,
    cache: i64,
    cycle: bool,
}

impl SequenceFacts {
    fn from(row: &Row) -> Self {
        Self {
            type_name: row.get(0),
            start: row.get(1),
            increment: row.get(2),
            max: row.get(3),
            min: row.get(4),
            cache: row.get(5),
            cycle: row.get(6),
        }
    }
}

/// The options of a sequence or an identity. An identity leaves out what PostgreSQL would pick on its own;
/// a sequence of its own (`always_all`) spells out its range and start, as `pg_dump` does.
fn sequence_options(sequence: &SequenceFacts, always_all: bool) -> Vec<String> {
    let (type_max, type_min) = match sequence.type_name.as_str() {
        "smallint" => (i64::from(i16::MAX), i64::from(i16::MIN)),
        "integer" => (i64::from(i32::MAX), i64::from(i32::MIN)),
        _ => (i64::MAX, i64::MIN),
    };
    let ascending = sequence.increment > 0;
    let default_min = if ascending { 1 } else { type_min };
    let default_max = if ascending { type_max } else { -1 };
    let default_start = if ascending { sequence.min } else { sequence.max };
    let mut options = Vec::new();

    if sequence.increment != 1 {
        options.push(format!("INCREMENT BY {}", sequence.increment));
    }

    if always_all || sequence.min != default_min {
        options.push(format!("MINVALUE {}", sequence.min));
    }

    if always_all || sequence.max != default_max {
        options.push(format!("MAXVALUE {}", sequence.max));
    }

    if always_all || sequence.start != default_start {
        options.push(format!("START WITH {}", sequence.start));
    }

    if sequence.cache != 1 {
        options.push(format!("CACHE {}", sequence.cache));
    }

    if sequence.cycle {
        options.push("CYCLE".to_owned());
    }

    options
}

/// `(a + b)` as `a + b`. The catalog's text for a generation expression comes wrapped in a pair of parentheses,
/// and the clause adds its own. A text like `(a) + (b)` is left alone: its first parenthesis closes early.
fn unwrapped(expression: &str) -> &str {
    let text = expression.trim();
    let Some(inner) = text.strip_prefix('(').and_then(|rest| rest.strip_suffix(')')) else {
        return text;
    };
    let mut depth = 0_i32;
    let mut quote = None;

    for character in inner.chars() {
        match (quote, character) {
            (Some(open), _) if character == open => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(character),
            (None, '(') => depth += 1,
            (None, ')') => {
                depth -= 1;

                if depth < 0 {
                    return text;
                }
            }
            _ => {}
        }
    }

    if depth == 0 && quote.is_none() { inner } else { text }
}

async fn table(client: &Client, head: &Head, kind: Kind) -> Result<Script> {
    let foreign = kind == Kind::ForeignTables;
    let keyword = match (foreign, head.persistence.as_str()) {
        (true, _) => "FOREIGN TABLE",
        (false, "u") => "UNLOGGED TABLE",
        _ => "TABLE",
    };
    let mut create = format!("CREATE {keyword} {}", head.qualified);
    let mut after = String::new();

    if head.is_partition {
        let parent = head.parents.first().map(String::as_str).unwrap_or_default();

        write!(
            create,
            " PARTITION OF {parent}\n    {}",
            head.bound.as_deref().unwrap_or("DEFAULT")
        )
        .ok();
    } else {
        let mut lines = columns(client, head).await?;

        // Primary keys, uniques, checks and exclusions go in the table; a foreign key waits for its target.
        for row in client
            .query(
                "SELECT quote_ident(conname), pg_catalog.pg_get_constraintdef(oid, true), contype::text
                   FROM pg_catalog.pg_constraint
                  WHERE conrelid = $1::int8::oid AND contype NOT IN ('n', 't') AND conparentid = 0 AND conislocal
                  ORDER BY (contype = 'p') DESC, contype, conname",
                &[&head.oid],
            )
            .await?
        {
            let (name, definition, contype): (String, String, String) = (row.get(0), row.get(1), row.get(2));
            let clause = format!("CONSTRAINT {name} {definition}");

            if contype == "f" {
                writeln!(after, "ALTER TABLE ONLY {} ADD {clause};", head.qualified).ok();
            } else {
                lines.push(clause);
            }
        }

        if lines.is_empty() {
            create.push_str(" ()");
        } else {
            write!(create, " (\n    {}\n)", lines.join(",\n    ")).ok();
        }
    }

    if !head.parents.is_empty() && !head.is_partition {
        write!(create, "\nINHERITS ({})", head.parents.join(", ")).ok();
    }

    if let Some(key) = &head.partition_key {
        write!(create, "\nPARTITION BY {key}").ok();
    }

    if foreign {
        let server = client
            .query_opt(
                "SELECT quote_ident(s.srvname),
                        (SELECT string_agg(format('%I %L', o.option_name, o.option_value), ', ')
                           FROM pg_catalog.pg_options_to_table(f.ftoptions) o)
                   FROM pg_catalog.pg_foreign_table f
                   JOIN pg_catalog.pg_foreign_server s ON s.oid = f.ftserver
                  WHERE f.ftrelid = $1::int8::oid",
                &[&head.oid],
            )
            .await?;

        if let Some(row) = server {
            write!(create, "\nSERVER {}", row.get::<_, String>(0)).ok();

            if let Some(options) = row.get::<_, Option<String>>(1) {
                write!(create, "\nOPTIONS ({options})").ok();
            }
        }
    } else {
        if let Some(options) = head.with_options() {
            write!(create, "\n{options}").ok();
        }

        if let Some(tablespace) = &head.tablespace {
            write!(create, "\nTABLESPACE {tablespace}").ok();
        }
    }

    create.push(';');

    indexes_and_triggers(client, head, &mut after).await?;
    policies(client, head, &mut after).await?;

    Ok(Script {
        create,
        after,
        ..Script::default()
    })
}

/// The column definitions a `CREATE TABLE` lists. Columns a table gets from its parent aren't repeated.
async fn columns(client: &Client, head: &Head) -> Result<Vec<String>> {
    let rows = client
        .query(
            "SELECT quote_ident(a.attname),
                    pg_catalog.format_type(a.atttypid, a.atttypmod),
                    a.attnotnull,
                    pg_catalog.pg_get_expr(d.adbin, d.adrelid, true),
                    a.attidentity::text,
                    a.attgenerated::text,
                    CASE WHEN a.attcollation <> t.typcollation
                         THEN (SELECT format('%I.%I', cn.nspname, co.collname)
                                 FROM pg_catalog.pg_collation co
                                 JOIN pg_catalog.pg_namespace cn ON cn.oid = co.collnamespace
                                WHERE co.oid = a.attcollation) END,
                    (SELECT ARRAY[pg_catalog.format_type(s.seqtypid, NULL), s.seqstart::text, s.seqincrement::text,
                                  s.seqmax::text, s.seqmin::text, s.seqcache::text, s.seqcycle::text]
                       FROM pg_catalog.pg_depend dep
                       JOIN pg_catalog.pg_sequence s ON s.seqrelid = dep.objid
                      WHERE dep.refobjid = a.attrelid AND dep.refobjsubid = a.attnum
                        AND dep.classid = 'pg_catalog.pg_class'::regclass AND dep.deptype = 'i')
               FROM pg_catalog.pg_attribute a
               JOIN pg_catalog.pg_type t ON t.oid = a.atttypid
               LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
              WHERE a.attrelid = $1::int8::oid AND a.attnum > 0 AND NOT a.attisdropped AND a.attislocal
              ORDER BY a.attnum",
            &[&head.oid],
        )
        .await?;
    let mut lines = Vec::new();

    for row in rows {
        let mut line = format!("{} {}", row.get::<_, String>(0), row.get::<_, String>(1));

        if let Some(collation) = row.get::<_, Option<String>>(6) {
            write!(line, " COLLATE {collation}").ok();
        }

        let expression: Option<String> = row.get(3);
        let identity: String = row.get(4);
        let generated: String = row.get(5);

        if !identity.is_empty() {
            let always = if identity == "a" { "ALWAYS" } else { "BY DEFAULT" };

            write!(line, " GENERATED {always} AS IDENTITY").ok();

            if let Some(facts) = row.get::<_, Option<Vec<String>>>(7) {
                let number = |index: usize| facts[index].parse::<i64>().unwrap_or_default();
                let options = sequence_options(
                    &SequenceFacts {
                        type_name: facts[0].clone(),
                        start: number(1),
                        increment: number(2),
                        max: number(3),
                        min: number(4),
                        cache: number(5),
                        cycle: facts[6] == "true",
                    },
                    false,
                );

                if !options.is_empty() {
                    write!(line, " ({})", options.join(" ")).ok();
                }
            }
        } else if let (Some(expression), false) = (&expression, generated.is_empty()) {
            // 's' is stored. 'v' is virtual, which PostgreSQL 18 has and which is its default.
            let storage = if generated == "s" { " STORED" } else { "" };

            write!(line, " GENERATED ALWAYS AS ({}){storage}", unwrapped(expression)).ok();
        } else if let Some(expression) = &expression {
            write!(line, " DEFAULT {expression}").ok();
        }

        if row.get::<_, bool>(2) {
            line.push_str(" NOT NULL");
        }

        lines.push(line);
    }

    Ok(lines)
}

async fn indexes_and_triggers(client: &Client, head: &Head, after: &mut String) -> Result<()> {
    // The index behind a primary key or unique constraint is made by the constraint itself.
    for row in client
        .query(
            "SELECT pg_catalog.pg_get_indexdef(i.indexrelid, 0, true)
               FROM pg_catalog.pg_index i
               JOIN pg_catalog.pg_class ic ON ic.oid = i.indexrelid
              WHERE i.indrelid = $1::int8::oid AND NOT ic.relispartition
                AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint k
                                 WHERE k.conindid = i.indexrelid AND k.contype IN ('p', 'u', 'x'))
              ORDER BY ic.relname",
            &[&head.oid],
        )
        .await?
    {
        writeln!(after, "{};", row.get::<_, String>(0)).ok();
    }

    for row in client
        .query(
            "SELECT pg_catalog.pg_get_triggerdef(t.oid, true), t.tgenabled::text, quote_ident(t.tgname)
               FROM pg_catalog.pg_trigger t
              WHERE t.tgrelid = $1::int8::oid AND NOT t.tgisinternal
              ORDER BY t.tgname",
            &[&head.oid],
        )
        .await?
    {
        writeln!(after, "{};", row.get::<_, String>(0)).ok();

        // 'O' is the usual "fires normally"; the rest were changed with ALTER TABLE ... TRIGGER.
        let state = match row.get::<_, String>(1).as_str() {
            "D" => Some("DISABLE TRIGGER"),
            "R" => Some("ENABLE REPLICA TRIGGER"),
            "A" => Some("ENABLE ALWAYS TRIGGER"),
            _ => None,
        };

        if let Some(state) = state {
            writeln!(
                after,
                "ALTER TABLE {} {state} {};",
                head.qualified,
                row.get::<_, String>(2)
            )
            .ok();
        }
    }

    Ok(())
}

async fn policies(client: &Client, head: &Head, after: &mut String) -> Result<()> {
    if head.row_security {
        writeln!(after, "ALTER TABLE {} ENABLE ROW LEVEL SECURITY;", head.qualified).ok();
    }

    if head.force_row_security {
        writeln!(after, "ALTER TABLE {} FORCE ROW LEVEL SECURITY;", head.qualified).ok();
    }

    for row in client
        .query(
            "SELECT quote_ident(p.policyname), p.permissive, p.cmd,
                    (SELECT string_agg(CASE WHEN r = 'public' THEN 'PUBLIC' ELSE quote_ident(r) END, ', ')
                       FROM unnest(p.roles::text[]) r),
                    p.roles::text[] = ARRAY['public'], p.qual, p.with_check
               FROM pg_catalog.pg_policies p
              WHERE format('%I.%I', p.schemaname, p.tablename) = $1
              ORDER BY p.policyname",
            &[&head.qualified],
        )
        .await?
    {
        let (name, permissive, command): (String, String, String) = (row.get(0), row.get(1), row.get(2));
        let mut statement = format!("CREATE POLICY {name} ON {}", head.qualified);

        if permissive == "RESTRICTIVE" {
            statement.push_str(" AS RESTRICTIVE");
        }

        if command != "ALL" {
            write!(statement, " FOR {command}").ok();
        }

        if let (Some(roles), false) = (row.get::<_, Option<String>>(3), row.get::<_, bool>(4)) {
            write!(statement, " TO {roles}").ok();
        }

        if let Some(using) = row.get::<_, Option<String>>(5) {
            write!(statement, " USING ({using})").ok();
        }

        if let Some(check) = row.get::<_, Option<String>>(6) {
            write!(statement, " WITH CHECK ({check})").ok();
        }

        writeln!(after, "{statement};").ok();
    }

    Ok(())
}

async fn view(client: &Client, head: &Head, kind: Kind) -> Result<Script> {
    let definition: String = client
        .query_one("SELECT pg_catalog.pg_get_viewdef($1::int8::oid, true)", &[&head.oid])
        .await?
        .get(0);
    let query = definition.trim().trim_end_matches(';').trim_end();
    let mut after = String::new();
    let create = if kind == Kind::MaterializedViews {
        let mut create = format!("CREATE MATERIALIZED VIEW {}", head.qualified);

        if let Some(options) = head.with_options() {
            write!(create, "\n{options}").ok();
        }

        if let Some(tablespace) = &head.tablespace {
            write!(create, "\nTABLESPACE {tablespace}").ok();
        }

        write!(
            create,
            " AS\n{query}\nWITH {}DATA;",
            if head.populated { "" } else { "NO " }
        )
        .ok();
        indexes_and_triggers(client, head, &mut after).await?;
        create
    } else {
        let options = head
            .with_options()
            .map(|options| format!("\n{options}"))
            .unwrap_or_default();

        format!("CREATE OR REPLACE VIEW {}{options} AS\n{query};", head.qualified)
    };

    Ok(Script {
        create,
        after,
        ..Script::default()
    })
}

async fn sequence(client: &Client, head: &Head) -> Result<Script> {
    let row = client
        .query_one(
            "SELECT pg_catalog.format_type(s.seqtypid, NULL), s.seqstart, s.seqincrement, s.seqmax, s.seqmin,
                    s.seqcache, s.seqcycle
               FROM pg_catalog.pg_sequence s WHERE s.seqrelid = $1::int8::oid",
            &[&head.oid],
        )
        .await?;
    let facts = SequenceFacts::from(&row);
    let mut create = format!("CREATE SEQUENCE {}", head.qualified);

    if facts.type_name != "bigint" {
        write!(create, "\n    AS {}", facts.type_name).ok();
    }

    for option in sequence_options(&facts, true) {
        write!(create, "\n    {option}").ok();
    }

    create.push(';');

    let mut after = String::new();

    // The column a sequence belongs to ('a'), unlike an identity column's own ('i'), is a separate statement.
    if let Some(owner) = client
        .query_opt(
            "SELECT format('%I.%I', n.nspname, c.relname), quote_ident(a.attname)
               FROM pg_catalog.pg_depend d
               JOIN pg_catalog.pg_class c ON c.oid = d.refobjid
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
               JOIN pg_catalog.pg_attribute a ON a.attrelid = d.refobjid AND a.attnum = d.refobjsubid
              WHERE d.objid = $1::int8::oid AND d.classid = 'pg_catalog.pg_class'::regclass
                AND d.refclassid = 'pg_catalog.pg_class'::regclass AND d.deptype = 'a'",
            &[&head.oid],
        )
        .await?
    {
        writeln!(
            after,
            "ALTER SEQUENCE {} OWNED BY {}.{};",
            head.qualified,
            owner.get::<_, String>(0),
            owner.get::<_, String>(1)
        )
        .ok();
    }

    Ok(Script {
        create,
        after,
        ..Script::default()
    })
}

/// The owner, the comment of the object and those of its columns.
async fn comments_and_owner(client: &Client, head: &Head, kind: Kind, after: &mut String) -> Result<()> {
    let what = match kind {
        Kind::Views => "VIEW",
        Kind::MaterializedViews => "MATERIALIZED VIEW",
        Kind::ForeignTables => "FOREIGN TABLE",
        Kind::Sequences => "SEQUENCE",
        _ => "TABLE",
    };
    let owner = client
        .query_one("SELECT quote_ident($1::text)", &[&head.owner])
        .await?
        .get::<_, String>(0);

    writeln!(after, "ALTER {what} {} OWNER TO {owner};", head.qualified).ok();

    if let Some(comment) = &head.comment {
        let literal = client
            .query_one("SELECT quote_literal($1::text)", &[comment])
            .await?
            .get::<_, String>(0);

        writeln!(after, "COMMENT ON {what} {} IS {literal};", head.qualified).ok();
    }

    if kind != Kind::Sequences {
        for row in client
            .query(
                "SELECT format('COMMENT ON COLUMN %s.%I IS %L;', $2::text, a.attname, d.description)
                   FROM pg_catalog.pg_attribute a
                   JOIN pg_catalog.pg_description d ON d.objoid = a.attrelid AND d.objsubid = a.attnum
                        AND d.classoid = 'pg_catalog.pg_class'::regclass
                  WHERE a.attrelid = $1::int8::oid AND a.attnum > 0 AND NOT a.attisdropped
                  ORDER BY a.attnum",
                &[&head.oid, &head.qualified],
            )
            .await?
        {
            writeln!(after, "{}", row.get::<_, String>(0)).ok();
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(type_name: &str, start: i64, increment: i64, min: i64, max: i64) -> SequenceFacts {
        SequenceFacts {
            type_name: type_name.to_owned(),
            start,
            increment,
            min,
            max,
            cache: 1,
            cycle: false,
        }
    }

    #[test]
    fn an_identity_with_the_usual_values_has_no_options() {
        assert!(sequence_options(&facts("integer", 1, 1, 1, i64::from(i32::MAX)), false).is_empty());
        assert!(sequence_options(&facts("bigint", 1, 1, 1, i64::MAX), false).is_empty());
        assert!(sequence_options(&facts("smallint", 1, 1, 1, i64::from(i16::MAX)), false).is_empty());
    }

    #[test]
    fn only_what_differs_is_written() {
        let mut sequence = facts("integer", 100, 5, 1, 9999);

        sequence.cache = 20;
        sequence.cycle = true;

        assert_eq!(
            sequence_options(&sequence, false),
            ["INCREMENT BY 5", "MAXVALUE 9999", "START WITH 100", "CACHE 20", "CYCLE"]
        );
    }

    #[test]
    fn a_descending_sequence_has_its_own_defaults() {
        let sequence = facts("bigint", -1, -1, i64::MIN, -1);

        assert_eq!(sequence_options(&sequence, false), ["INCREMENT BY -1"]);
    }

    #[test]
    fn a_generation_expression_loses_one_pair_of_parentheses_only_when_it_wraps_everything() {
        assert_eq!(unwrapped("(id * 2)"), "id * 2");
        assert_eq!(unwrapped("((a + b) * 2)"), "(a + b) * 2");
        assert_eq!(unwrapped("(a) + (b)"), "(a) + (b)");
        assert_eq!(unwrapped("lower(name)"), "lower(name)");
        assert_eq!(unwrapped("(name || ')')"), "name || ')'");
        assert_eq!(unwrapped("('(' || name)"), "'(' || name");
    }

    #[test]
    fn a_standalone_sequence_spells_out_its_range() {
        assert_eq!(
            sequence_options(&facts("bigint", 1, 1, 1, i64::MAX), true),
            ["MINVALUE 1", "MAXVALUE 9223372036854775807", "START WITH 1"]
        );
    }

    #[test]
    fn what_an_object_needs_comes_before_it() {
        let script = |create: &str, rank: u8| Script {
            create: create.to_owned(),
            after: String::new(),
            rank,
        };
        let scripts = [
            script("CREATE MATERIALIZED VIEW m", 4),
            script("CREATE VIEW v", 3),
            script("CREATE TABLE child PARTITION OF t", 2),
            script("CREATE TABLE t", 1),
            script("CREATE SEQUENCE q", 0),
        ];

        assert_eq!(
            Script::combine(&scripts),
            "CREATE SEQUENCE q\n\nCREATE TABLE t\n\nCREATE TABLE child PARTITION OF t\n\nCREATE VIEW v\n\nCREATE MATERIALIZED VIEW m\n"
        );
    }

    #[test]
    fn scripts_put_every_object_before_what_hangs_from_them() {
        let scripts = [
            Script {
                create: "CREATE TABLE a ();".to_owned(),
                after: "ALTER TABLE a ADD FOREIGN KEY (x) REFERENCES b;".to_owned(),
                rank: 1,
            },
            Script {
                create: "CREATE TABLE b ();".to_owned(),
                after: String::new(),
                rank: 1,
            },
        ];

        assert_eq!(
            Script::combine(&scripts),
            "CREATE TABLE a ();\n\nCREATE TABLE b ();\n\nALTER TABLE a ADD FOREIGN KEY (x) REFERENCES b;\n"
        );
    }
}
