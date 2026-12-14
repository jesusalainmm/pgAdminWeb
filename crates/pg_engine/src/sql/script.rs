//! A script as the statements in it, and what can be told about each one before it runs: whether it destroys
//! something, whether it only reads, and what it does to the transaction.
//!
//! This is a safety net for a person at the keyboard, not a security control: a function or a `DO` block can destroy
//! data that no reading of the text would show. PostgreSQL's privileges are what limits a login.

use serde::Serialize;

use super::lex::{Kind, Token, next_token, tokens};

/// What running a statement can destroy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Drop,
    Truncate,
    /// `ALTER ... DROP` of a column, a constraint and the like.
    AlterDrop,
    /// `DELETE` without `WHERE`.
    DeleteAll,
    /// `UPDATE` without `WHERE`.
    UpdateAll,
}

/// What a statement that succeeds does to the transaction it runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Begins,
    /// `COMMIT` or `ROLLBACK`; `chained` opens the next one at once.
    Ends {
        chained: bool,
    },
    /// `ROLLBACK TO SAVEPOINT`, which recovers a failed transaction.
    Recovers,
    Other,
}

#[derive(Debug, Clone)]
struct Part {
    kind: Kind,
    /// Lower case for words, as written for symbols, empty for the rest.
    value: String,
}

impl Part {
    fn is(&self, word: &str) -> bool {
        self.kind == Kind::Word && self.value == word
    }

    fn symbol(&self, symbol: &str) -> bool {
        self.kind == Kind::Symbol && self.value == symbol
    }
}

#[derive(Debug, Clone)]
pub struct Statement<'a> {
    /// The statement alone, without the `;` that ends it or the comments around it.
    pub text: &'a str,
    /// Characters of the script before it, to place the positions PostgreSQL reports.
    pub offset: usize,
    parts: Vec<Part>,
}

impl Statement<'_> {
    /// Whether it starts with these words, in lower case, whatever comments are between them.
    pub(crate) fn starts_with(&self, words: &[&str]) -> bool {
        self.parts.len() >= words.len() && self.parts.iter().zip(words).all(|(part, word)| part.is(word))
    }
}

/// The statements of a script, as `psql` would cut them: at each `;` that isn't inside a string, a comment,
/// parentheses or the `BEGIN ATOMIC ... END` body of a function.
pub fn split(script: &str, backslashes: bool) -> Vec<Statement<'_>> {
    let mut splitter = Splitter::new(script, backslashes);

    std::iter::from_fn(|| splitter.next_statement()).collect()
}

/// `split`, one statement at a time, for a file whose text holds things that aren't SQL between its statements.
pub(super) struct Splitter<'a> {
    script: &'a str,
    backslashes: bool,
    /// The byte where reading goes on.
    at: usize,
    /// Bytes counted so far, and the characters and lines in them, so that no count starts from the start again.
    counted: usize,
    characters: usize,
    lines: usize,
}

impl<'a> Splitter<'a> {
    pub(super) fn new(script: &'a str, backslashes: bool) -> Self {
        Self {
            script,
            backslashes,
            at: 0,
            counted: 0,
            characters: 0,
            lines: 0,
        }
    }

    pub(super) fn position(&self) -> usize {
        self.at
    }

    /// Goes on reading at byte `at`, past what was read by other means.
    pub(super) fn skip_to(&mut self, at: usize) {
        self.at = at.clamp(self.at, self.script.len());
    }

    /// The line, from 1, of byte `at`. It only counts forwards.
    pub(super) fn line(&mut self, at: usize) -> usize {
        self.count(at);

        self.lines + 1
    }

    fn count(&mut self, to: usize) {
        if to > self.counted {
            let passed = &self.script[self.counted..to];

            self.characters += passed.chars().count();
            self.lines += passed.bytes().filter(|&byte| byte == b'\n').count();
            self.counted = to;
        }
    }

    /// A psql command such as `\restrict`, first on its line between two statements: it is taken whole, to the end of
    /// the line, with the byte it starts at.
    pub(super) fn meta_command(&mut self) -> Option<(usize, &'a str)> {
        let mut from = self.at;

        let token = loop {
            let token = next_token(self.script, from, self.backslashes)?;

            if token.kind != Kind::Comment {
                break token;
            }

            from = token.end;
        };
        let before = &self.script[..token.start];
        let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
        let first = before[line_start..].trim().is_empty();

        if !first || !self.script[token.start..].starts_with('\\') {
            return None;
        }

        let rest = &self.script[token.start..];
        let length = rest.find('\n').unwrap_or(rest.len());

        self.at = token.start + length;

        Some((token.start, rest[..length].trim_end()))
    }

    pub(super) fn next_statement(&mut self) -> Option<Statement<'a>> {
        let mut parts: Vec<Part> = Vec::new();
        let mut span: Option<(usize, usize)> = None;
        let mut parentheses = 0_usize;
        let mut blocks = 0_usize;

        while let Some(Token { kind, start, end }) = next_token(self.script, self.at, self.backslashes) {
            self.at = end;

            if kind == Kind::Comment {
                continue;
            }

            let value = match kind {
                Kind::Word => self.script[start..end].to_lowercase(),
                Kind::Symbol => self.script[start..end].to_owned(),
                _ => String::new(),
            };

            if kind == Kind::Symbol {
                match value.as_str() {
                    ";" if parentheses == 0 && blocks == 0 => {
                        if let Some(span) = span {
                            return Some(self.statement(span, parts));
                        }

                        continue;
                    }
                    "(" => parentheses += 1,
                    ")" => parentheses = parentheses.saturating_sub(1),
                    _ => {}
                }
            }

            if kind == Kind::Word && parentheses == 0 && defines_routine(&parts) {
                match value.as_str() {
                    "begin" => blocks += 1,
                    "case" if blocks > 0 => blocks += 1,
                    "end" => blocks = blocks.saturating_sub(1),
                    _ => {}
                }
            }

            span = Some((span.map_or(start, |(first, _)| first), end));
            parts.push(Part { kind, value });
        }

        span.map(|span| self.statement(span, parts))
    }

    fn statement(&mut self, (start, end): (usize, usize), parts: Vec<Part>) -> Statement<'a> {
        self.count(start);

        Statement {
            text: &self.script[start..end],
            offset: self.characters,
            parts,
        }
    }
}

/// `CREATE [OR REPLACE] FUNCTION | PROCEDURE`: only these have bodies with `;` inside and no quotes around.
fn defines_routine(parts: &[Part]) -> bool {
    let words: Vec<&str> = parts
        .iter()
        .take(4)
        .filter(|part| part.kind == Kind::Word)
        .map(|part| part.value.as_str())
        .collect();

    matches!(
        words.as_slice(),
        ["create", "function" | "procedure", ..] | ["create", "or", "replace", "function" | "procedure"]
    )
}

/// One level of parentheses while looking for the statements that write.
#[derive(Default)]
struct Frame<'a> {
    verb: Option<&'a str>,
    with: bool,
    filtered: bool,
    into: bool,
}

impl Statement<'_> {
    /// The first keyword, upper case: what the result of running it is called.
    pub fn verb(&self) -> String {
        self.parts
            .iter()
            .find(|part| part.kind == Kind::Word)
            .map_or_else(String::new, |part| part.value.to_uppercase())
    }

    /// Why this can't be run from the editor, when it can't.
    pub fn unsupported(&self) -> Option<&'static str> {
        if self.parts.first().is_some_and(|part| part.symbol("\\")) {
            return Some("Los comandos de psql (\\d, \\c…) no se admiten: escribe SQL.");
        }

        let streams = self.parts.first().is_some_and(|part| part.is("copy"))
            && self.parts.iter().any(|part| part.is("stdin") || part.is("stdout"));

        streams.then_some("COPY ... FROM STDIN y TO STDOUT no se admiten en el editor.")
    }

    /// `COPY … FROM STDIN`, whose rows follow the statement in a script file.
    pub fn copies_from_stdin(&self) -> bool {
        self.parts.first().is_some_and(|part| part.is("copy"))
            && outermost(&self.parts)
                .zip(outermost(&self.parts).skip(1))
                .any(|((_, from), (_, stdin))| from.is("from") && stdin.is("stdin"))
    }

    /// A query that can be put inside `COPY (…) TO STDOUT` or `FROM (…)` as it is: it only reads, and every
    /// parenthesis it closes is one it opened, so nothing of it can end the one around it.
    pub fn is_exportable(&self) -> bool {
        let mut depth = 0_usize;

        for part in &self.parts {
            if part.symbol("(") {
                depth += 1;
            } else if part.symbol(")") {
                let Some(outer) = depth.checked_sub(1) else {
                    return false;
                };

                depth = outer;
            }
        }

        depth == 0 && self.is_query()
    }

    pub fn has_parentheses(&self) -> bool {
        self.parts.iter().any(|part| part.symbol("("))
    }

    pub fn risks(&self) -> Vec<Risk> {
        // `EXPLAIN` alone runs nothing; with `ANALYZE` it runs what follows.
        let (parts, runs) = explained(&self.parts);

        if !runs {
            return Vec::new();
        }

        let mut risks = Vec::new();
        let mut add = |risk: Risk| {
            if !risks.contains(&risk) {
                risks.push(risk);
            }
        };

        match parts
            .iter()
            .find(|part| part.kind == Kind::Word)
            .map(|part| part.value.as_str())
        {
            Some("drop") => add(Risk::Drop),
            Some("truncate") => add(Risk::Truncate),
            Some("alter") => {
                let drops = parts.windows(2).any(|pair| {
                    pair[0].is("drop")
                        && !["not", "default", "expression", "identity"]
                            .iter()
                            .any(|w| pair[1].is(w))
                });

                if drops {
                    add(Risk::AlterDrop);
                }
            }
            _ => {}
        }

        for frame in frames(parts) {
            match frame.verb {
                Some("delete") if !frame.filtered => add(Risk::DeleteAll),
                Some("update") if !frame.filtered => add(Risk::UpdateAll),
                _ => {}
            }
        }

        risks
    }

    /// A query that only reads, so it can go through a cursor and be brought a page at a time.
    pub fn is_query(&self) -> bool {
        let first = self.parts.iter().find(|part| part.kind == Kind::Word);

        if !first.is_some_and(|part| ["select", "with", "values", "table"].iter().any(|w| part.is(w))) {
            return false;
        }

        frames(&self.parts).iter().all(|frame| {
            !matches!(frame.verb, Some("insert" | "update" | "delete" | "merge"))
                // `SELECT ... INTO` creates a table.
                && !(frame.verb == Some("select") && frame.into)
        })
    }

    /// `SELECT … FROM one_table …` or `TABLE one_table`, so every row of the result is a row of that table and
    /// can be edited. Narrow on purpose: a table joined with itself reports the columns of both sides as its own,
    /// and an edit would write the wrong row.
    pub fn reads_one_table(&self) -> bool {
        let relation = match self.parts.first() {
            Some(part) if part.is("table") => 1,
            Some(part) if part.is("select") => match from_clause(&self.parts) {
                Some(at) => at + 1,
                None => return false,
            },
            _ => return false,
        };

        after_relation(&self.parts[relation..]).is_some_and(|rest| {
            let clause = rest.first().is_none_or(|part| CLAUSES.iter().any(|word| part.is(word)));

            clause && outermost(rest).all(|(_, part)| !["union", "intersect", "except"].iter().any(|w| part.is(w)))
        })
    }

    pub fn effect(&self) -> Effect {
        let words: Vec<&str> = self
            .parts
            .iter()
            .filter(|part| part.kind == Kind::Word)
            .map(|part| part.value.as_str())
            .collect();
        let chained = words.windows(2).any(|pair| pair == ["and", "chain"]);

        match words.as_slice() {
            ["begin", ..] | ["start", "transaction", ..] => Effect::Begins,
            ["commit" | "rollback", "prepared", ..] => Effect::Other,
            ["rollback" | "abort", rest @ ..] if rest.contains(&"to") => Effect::Recovers,
            ["commit" | "end" | "rollback" | "abort", ..] => Effect::Ends { chained },
            ["prepare", "transaction", ..] => Effect::Ends { chained: false },
            _ => Effect::Other,
        }
    }
}

/// What can follow the one table of a query that reads nothing else.
const CLAUSES: [&str; 9] = [
    "where", "group", "having", "window", "order", "limit", "offset", "fetch", "for",
];

/// The parts that are not inside parentheses, with their place among all of them.
fn outermost(parts: &[Part]) -> impl Iterator<Item = (usize, &Part)> {
    let mut depth = 0_usize;

    parts.iter().enumerate().filter(move |(_, part)| {
        if part.symbol("(") {
            depth += 1;
        } else if part.symbol(")") {
            depth = depth.saturating_sub(1);
        }

        depth == 0
    })
}

/// Where the `FROM` of the query itself is: not one inside parentheses, nor that of `IS DISTINCT FROM`.
fn from_clause(parts: &[Part]) -> Option<usize> {
    outermost(parts)
        .find(|&(at, part)| part.is("from") && !parts[..at].last().is_some_and(|before| before.is("distinct")))
        .map(|(at, _)| at)
}

/// What follows `[ONLY] name [*] [[AS] alias [(columns)]]`, or `None` if that isn't what `parts` starts with.
fn after_relation(parts: &[Part]) -> Option<&[Part]> {
    let names = |part: &Part| matches!(part.kind, Kind::Word | Kind::Quoted);
    let mut rest = parts;

    if rest.first()?.is("only") {
        rest = &rest[1..];
    }

    // `name`, `schema.name` or `database.schema.name`.
    loop {
        rest = rest.first().filter(|part| names(part)).map(|_| &rest[1..])?;

        match rest.first() {
            Some(part) if part.symbol(".") => rest = &rest[1..],
            _ => break,
        }
    }

    if rest.first().is_some_and(|part| part.symbol("*")) {
        rest = &rest[1..];
    }

    let as_written = rest.first().is_some_and(|part| part.is("as"));

    if as_written {
        rest = &rest[1..];
    }

    let alias = rest
        .first()
        .is_some_and(|part| names(part) && (as_written || !CLAUSES.iter().any(|word| part.is(word))));

    if !alias {
        return Some(rest);
    }

    rest = &rest[1..];

    if rest.first().is_some_and(|part| part.symbol("(")) {
        let end = rest.iter().position(|part| part.symbol(")"))?;
        rest = &rest[end + 1..];
    }

    Some(rest)
}

/// What `EXPLAIN` is about, and whether running the statement would run it.
fn explained(parts: &[Part]) -> (&[Part], bool) {
    if !parts.first().is_some_and(|part| part.is("explain")) {
        return (parts, true);
    }

    let mut rest = &parts[1..];
    let mut runs = false;
    let analyzes = |part: &Part| part.is("analyze") || part.is("analyse");

    if rest.first().is_some_and(|part| part.symbol("(")) {
        let end = rest.iter().position(|part| part.symbol(")")).unwrap_or(rest.len() - 1);
        let options = &rest[1..end.max(1)];

        runs = options.iter().enumerate().any(|(at, part)| {
            analyzes(part)
                && !options
                    .get(at + 1)
                    .is_some_and(|value| value.is("false") || value.is("off"))
        });
        rest = &rest[end + 1..];
    } else {
        while let Some(part) = rest.first() {
            if analyzes(part) {
                runs = true;
            } else if !part.is("verbose") {
                break;
            }

            rest = &rest[1..];
        }
    }

    (rest, runs)
}

/// Each level of parentheses with the statement it holds, so `WITH x AS (DELETE FROM t) SELECT ...` shows its delete
/// and a `WHERE` in a subquery doesn't count for the statement around it.
fn frames(parts: &[Part]) -> Vec<Frame<'_>> {
    let mut open = vec![Frame::default()];
    let mut closed = Vec::new();

    for part in parts {
        if part.symbol("(") {
            open.push(Frame::default());
            continue;
        }

        if part.symbol(")") {
            if open.len() > 1 {
                closed.extend(open.pop());
            }

            continue;
        }

        let Some(frame) = open.last_mut().filter(|_| part.kind == Kind::Word) else {
            continue;
        };
        let word = part.value.as_str();

        match frame.verb {
            Some(_) if word == "where" => frame.filtered = true,
            Some(_) if word == "into" => frame.into = true,
            Some(_) => {}
            None if word == "with" => frame.with = true,
            // After `WITH`, names and `AS` come before the statement's own verb.
            None if frame.with => {
                if ["select", "insert", "update", "delete", "merge", "values", "table"].contains(&word) {
                    frame.verb = Some(word);
                }
            }
            None => frame.verb = Some(word),
        }
    }

    closed.extend(open);

    closed
}

/// The script with the passwords written in it replaced, for keeping it in a history. It finds the ways SQL itself
/// writes one (`PASSWORD '...'`, `password = '...'`, a connection string); a password that is merely a value in an
/// `INSERT` can't be told from any other value.
pub fn redact(script: &str, backslashes: bool) -> String {
    const HIDDEN: &str = "'***'";

    let secret = |name: &str| {
        let name = name.trim_matches('"').to_lowercase();

        name == "password" || name == "passwd"
    };
    let mut result = String::with_capacity(script.len());
    let mut copied = 0;
    let mut before: [String; 2] = Default::default();

    for Token { kind, start, end } in tokens(script, backslashes) {
        let text = &script[start..end];

        if kind == Kind::Comment {
            continue;
        }

        if kind == Kind::Text {
            let named = secret(&before[1]) || (matches!(before[1].as_str(), "=" | "to") && secret(&before[0]));
            let dollar = text.starts_with('$');
            let connection = {
                let lower = text.to_lowercase();

                !dollar && (lower.contains("password=") || lower.contains("passwd="))
            };
            let replacement = if named || connection {
                Some(HIDDEN.to_owned())
            } else if dollar {
                redact_body(text, backslashes)
            } else {
                None
            };

            if let Some(replacement) = replacement {
                result.push_str(&script[copied..start]);
                result.push_str(&replacement);
                copied = end;
            }
        }

        before = [std::mem::take(&mut before[1]), text.to_lowercase()];
    }

    result.push_str(&script[copied..]);

    result
}

/// A dollar-quoted body is SQL too, as often as not: what is written in it is redacted the same way. One that was
/// never closed runs to the end, and is read just as well.
fn redact_body(text: &str, backslashes: bool) -> Option<String> {
    let tag = &text[..=text[1..].find('$')? + 1];
    let rest = text.strip_prefix(tag)?;
    let (body, closing) = rest.strip_suffix(tag).map_or((rest, ""), |body| (body, tag));
    let redacted = redact(body, backslashes);

    (redacted != body).then(|| format!("{tag}{redacted}{closing}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(script: &str) -> Vec<&str> {
        split(script, false).iter().map(|statement| statement.text).collect()
    }

    fn risks(sql: &str) -> Vec<Risk> {
        split(sql, false).iter().flat_map(Statement::risks).collect()
    }

    fn only(sql: &str) -> Statement<'_> {
        let mut statements = split(sql, false);

        assert_eq!(statements.len(), 1, "{sql}");

        statements.remove(0)
    }

    #[test]
    fn statements_end_at_the_semicolons_that_are_theirs() {
        assert_eq!(texts("SELECT 1; SELECT 2;\n"), ["SELECT 1", "SELECT 2"]);
        assert_eq!(texts("SELECT ';'; -- a; b\nSELECT 2"), ["SELECT ';'", "SELECT 2"]);
        assert_eq!(texts(";; /* only a comment */ ;"), Vec::<&str>::new());
        assert_eq!(
            texts(
                "CREATE RULE r AS ON INSERT TO t DO ALSO (INSERT INTO a VALUES (1); INSERT INTO b VALUES (2)); SELECT 1"
            ),
            [
                "CREATE RULE r AS ON INSERT TO t DO ALSO (INSERT INTO a VALUES (1); INSERT INTO b VALUES (2))",
                "SELECT 1"
            ]
        );
    }

    #[test]
    fn a_function_body_without_quotes_is_one_statement() {
        let atomic = "CREATE OR REPLACE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC \
                      SELECT CASE WHEN true THEN 1 END; SELECT 2; END";

        assert_eq!(texts(&format!("{atomic}; SELECT 3")), [atomic, "SELECT 3"]);
        // `BEGIN` anywhere else opens a transaction and ends where it says.
        assert_eq!(texts("BEGIN; SELECT 1; END"), ["BEGIN", "SELECT 1", "END"]);
    }

    #[test]
    fn each_statement_says_where_it_starts_in_characters() {
        let script = "SELECT 'ñañá';\n  SELECT 2";
        let statements = split(script, false);

        assert_eq!(statements[0].offset, 0);
        assert_eq!(
            statements[1].offset,
            script.chars().position(|c| c == '\n').unwrap() + 3
        );
    }

    #[test]
    fn what_destroys_is_named() {
        assert_eq!(risks("DROP TABLE t"), [Risk::Drop]);
        assert_eq!(risks("  drop database x"), [Risk::Drop]);
        assert_eq!(risks("TRUNCATE a, b"), [Risk::Truncate]);
        assert_eq!(risks("ALTER TABLE t DROP COLUMN c"), [Risk::AlterDrop]);
        assert_eq!(risks("ALTER TABLE t ADD c int, DROP CONSTRAINT k"), [Risk::AlterDrop]);
        assert_eq!(risks("DELETE FROM t"), [Risk::DeleteAll]);
        assert_eq!(risks("UPDATE t SET a = 1"), [Risk::UpdateAll]);
        assert_eq!(
            risks("UPDATE t SET a = (SELECT b FROM u WHERE u.id = 1)"),
            [Risk::UpdateAll]
        );
        assert_eq!(
            risks("WITH x AS (DELETE FROM t RETURNING *) SELECT * FROM x"),
            [Risk::DeleteAll]
        );
        assert_eq!(risks("WITH x AS (SELECT 1) DELETE FROM t"), [Risk::DeleteAll]);
        assert_eq!(risks("EXPLAIN ANALYZE DELETE FROM t"), [Risk::DeleteAll]);
        assert_eq!(
            risks("EXPLAIN (ANALYZE, BUFFERS) UPDATE t SET a = 1"),
            [Risk::UpdateAll]
        );
        assert_eq!(risks("-- why\nDROP TABLE t"), [Risk::Drop]);
    }

    #[test]
    fn what_destroys_nothing_is_left_alone() {
        for sql in [
            "SELECT * FROM t",
            "DELETE FROM t WHERE id = 1",
            "DELETE FROM t WHERE CURRENT OF c",
            "UPDATE t SET a = 1 WHERE b",
            "SELECT * FROM t FOR UPDATE",
            "INSERT INTO t VALUES (1) ON CONFLICT (id) DO UPDATE SET a = 2",
            "ALTER TABLE t ALTER c DROP NOT NULL",
            "ALTER TABLE t ALTER c DROP DEFAULT",
            "CREATE TABLE t (id int REFERENCES u ON DELETE CASCADE)",
            "GRANT UPDATE, DELETE ON t TO x",
            "EXPLAIN DELETE FROM t",
            "EXPLAIN (ANALYZE false) DELETE FROM t",
            "SELECT 'DROP TABLE t'",
            "SELECT 1 -- ; DROP TABLE t",
            "SELECT drop_it FROM t",
        ] {
            assert_eq!(risks(sql), [], "{sql}");
        }
    }

    #[test]
    fn only_reading_queries_go_through_a_cursor() {
        for sql in [
            "SELECT 1",
            "(SELECT 1) UNION (SELECT 2)",
            "with x as (select 1) select * from x",
            "VALUES (1), (2)",
            "TABLE t",
            "SELECT * FROM t FOR UPDATE",
        ] {
            assert!(only(sql).is_query(), "{sql}");
        }

        for sql in [
            "INSERT INTO t VALUES (1)",
            "UPDATE t SET a = 1",
            "SELECT * INTO copy FROM t",
            "WITH x AS (DELETE FROM t RETURNING *) SELECT * FROM x",
            "WITH x AS (SELECT 1) INSERT INTO t SELECT * FROM x",
            "SHOW search_path",
            "EXPLAIN SELECT 1",
            "BEGIN",
        ] {
            assert!(!only(sql).is_query(), "{sql}");
        }
    }

    #[test]
    fn only_a_query_of_one_table_can_be_edited() {
        for sql in [
            "SELECT * FROM t",
            "select id, name from public.t where id > 1 order by 2 limit 10",
            r#"SELECT * FROM "Ventas"."Pedidos" AS p (a, b) FOR UPDATE"#,
            "SELECT * FROM ONLY t * x",
            "TABLE t",
            "TABLE ventas.t ORDER BY 1",
            "SELECT extract(year FROM creado) FROM t",
            "SELECT a IS DISTINCT FROM b, id FROM t",
            "SELECT id, (SELECT name FROM u WHERE u.id = t.id) FROM t",
            "SELECT * FROM t WHERE id IN (SELECT id FROM u UNION SELECT 1)",
        ] {
            assert!(only(sql).reads_one_table(), "{sql}");
        }

        for sql in [
            "SELECT * FROM t, t AS u",
            "SELECT a.id, b.name FROM t a JOIN t b ON a.parent = b.id",
            "SELECT * FROM t a CROSS JOIN u",
            "SELECT * FROM t NATURAL JOIN u",
            "SELECT * FROM t left join u using (id)",
            "SELECT * FROM (SELECT a.id, b.name FROM t a, t b) s",
            "SELECT * FROM generate_series(1, 3)",
            "SELECT * FROM t UNION SELECT * FROM u",
            "SELECT * FROM t WHERE id > 1 EXCEPT SELECT * FROM u",
            "WITH t AS (SELECT 1) SELECT * FROM t",
            "(SELECT * FROM t)",
            "SELECT 1",
            "SELECT * FROM",
            "UPDATE t SET a = 1",
        ] {
            assert!(!only(sql).reads_one_table(), "{sql}");
        }
    }

    #[test]
    fn what_a_statement_does_to_the_transaction_is_read_from_its_words() {
        for (sql, effect) in [
            ("BEGIN", Effect::Begins),
            ("start transaction isolation level serializable", Effect::Begins),
            ("COMMIT", Effect::Ends { chained: false }),
            ("end work", Effect::Ends { chained: false }),
            ("ROLLBACK", Effect::Ends { chained: false }),
            ("ABORT", Effect::Ends { chained: false }),
            ("COMMIT AND CHAIN", Effect::Ends { chained: true }),
            ("ROLLBACK AND NO CHAIN", Effect::Ends { chained: false }),
            ("ROLLBACK TO SAVEPOINT a", Effect::Recovers),
            ("rollback transaction to a", Effect::Recovers),
            ("PREPARE TRANSACTION 'x'", Effect::Ends { chained: false }),
            ("PREPARE q AS SELECT 1", Effect::Other),
            ("COMMIT PREPARED 'x'", Effect::Other),
            ("SAVEPOINT a", Effect::Other),
            ("SELECT 'commit'", Effect::Other),
        ] {
            assert_eq!(only(sql).effect(), effect, "{sql}");
        }
    }

    #[test]
    fn what_the_editor_cannot_carry_is_said_before_anything_runs() {
        assert!(only("\\dt").unsupported().is_some());
        assert!(only("COPY t FROM STDIN").unsupported().is_some());
        assert!(only("copy t to stdout with csv").unsupported().is_some());
        assert!(only("COPY t TO '/tmp/x.csv'").unsupported().is_none());
        assert!(only("SELECT 1").unsupported().is_none());
    }

    #[test]
    fn passwords_are_not_kept() {
        for (sql, kept) in [
            (
                "CREATE ROLE a LOGIN PASSWORD 'hunter2'",
                "CREATE ROLE a LOGIN PASSWORD '***'",
            ),
            (
                "alter user a encrypted password $$hunter2$$",
                "alter user a encrypted password '***'",
            ),
            (
                "UPDATE u SET \"password\" = 'hunter2' WHERE id = 1",
                "UPDATE u SET \"password\" = '***' WHERE id = 1",
            ),
            (
                "CREATE USER MAPPING FOR a SERVER s OPTIONS (user 'a', password 'hunter2')",
                "CREATE USER MAPPING FOR a SERVER s OPTIONS (user 'a', password '***')",
            ),
            (
                "SELECT dblink_connect('host=x password=hunter2')",
                "SELECT dblink_connect('***')",
            ),
            (
                "DO $do$ BEGIN CREATE ROLE b PASSWORD 'hunter2'; END $do$",
                "DO $do$ BEGIN CREATE ROLE b PASSWORD '***'; END $do$",
            ),
        ] {
            assert_eq!(redact(sql, false), kept);
        }

        assert_eq!(
            redact("DO $$ ALTER ROLE b PASSWORD 'hunter2'", false),
            "DO $$ ALTER ROLE b PASSWORD '***'"
        );
        assert_eq!(
            redact("ALTER ROLE b PASSWORD 'hunter2", false),
            "ALTER ROLE b PASSWORD '***'"
        );

        let harmless = "SELECT * FROM t WHERE name = 'password' AND note = 'x'";

        assert_eq!(redact(harmless, false), harmless);
    }
}
