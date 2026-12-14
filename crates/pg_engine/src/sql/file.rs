//! A script file as what has to be done with it, in order: statements, and the rows that a `COPY … FROM stdin`
//! carries behind it, as `pg_dump` writes them.

use super::script::{Splitter, Statement};
use crate::error::{Error, Result};

#[derive(Debug, Clone)]
pub enum Unit<'a> {
    Statement {
        statement: Statement<'a>,
        /// The line of the file it starts at, from 1.
        line: usize,
    },
    Copy {
        statement: Statement<'a>,
        line: usize,
        /// The rows, in `COPY`'s text format, without the `\.` that ends them.
        data: &'a str,
    },
}

/// The psql commands that `pg_dump` writes around a plain dump, which only guard psql itself.
const IGNORED_COMMANDS: [&str; 2] = ["\\restrict", "\\unrestrict"];

/// Reads a whole script file. A psql command other than the ones `pg_dump` adds, or a `COPY` whose rows have no end,
/// is refused before anything runs.
pub fn units(script: &str, backslashes: bool) -> Result<Vec<Unit<'_>>> {
    let mut splitter = Splitter::new(script, backslashes);
    let mut units = Vec::new();

    loop {
        if let Some((at, command)) = splitter.meta_command() {
            let name = command.split_whitespace().next().unwrap_or(command);

            if !IGNORED_COMMANDS.contains(&name) {
                let line = splitter.line(at);
                let shown: String = name.chars().take(40).collect();

                return Err(Error::Invalid(format!(
                    "Línea {line}: el comando de psql {shown} no se admite. Exporta sin comandos de psql (por ejemplo, \
                     sin --create)."
                )));
            }

            continue;
        }

        let Some(statement) = splitter.next_statement() else {
            return Ok(units);
        };
        // `text` is a slice of `script`, so its place in it is where its bytes are.
        let start = statement.text.as_ptr() as usize - script.as_ptr() as usize;
        let line = splitter.line(start);

        if !statement.copies_from_stdin() {
            units.push(Unit::Statement { statement, line });
            continue;
        }

        let (data, end) = rows(script, splitter.position()).ok_or_else(|| {
            Error::Invalid(format!(
                "Línea {line}: faltan las filas del COPY o la línea \\. que las termina."
            ))
        })?;

        splitter.skip_to(end);
        units.push(Unit::Copy { statement, line, data });
    }
}

/// The rows that follow a `COPY` whose `;` ends at byte `from`: from the next line to the line that is just `\.`, and
/// the byte after that one.
fn rows(script: &str, from: usize) -> Option<(&str, usize)> {
    let start = from + script[from..].find('\n')? + 1;
    let mut at = start;

    for line in script[start..].split_inclusive('\n') {
        if line.trim_end_matches(['\n', '\r']) == "\\." {
            return Some((&script[start..at], at + line.len()));
        }

        at += line.len();
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(script: &str) -> Vec<(usize, String, Option<String>)> {
        units(script, false)
            .unwrap()
            .into_iter()
            .map(|unit| match unit {
                Unit::Statement { statement, line } => (line, statement.text.to_owned(), None),
                Unit::Copy { statement, line, data } => (line, statement.text.to_owned(), Some(data.to_owned())),
            })
            .collect()
    }

    #[test]
    fn the_rows_of_a_copy_are_data_however_they_look() {
        let script = "\\restrict abc\n-- comentario\nSET x = 1;\nCOPY public.t (a, b) FROM stdin;\n1\t'; DROP TABLE x; --\n2\t\\N\n\\.\n\nSELECT 2;\n\\unrestrict abc\n";

        assert_eq!(
            read(script),
            [
                (3, "SET x = 1".to_owned(), None),
                (
                    4,
                    "COPY public.t (a, b) FROM stdin".to_owned(),
                    Some("1\t'; DROP TABLE x; --\n2\t\\N\n".to_owned())
                ),
                (9, "SELECT 2".to_owned(), None),
            ]
        );
    }

    #[test]
    fn windows_line_ends_work_too() {
        let script = "copy t from STDIN with (format text);\r\n1\r\n\\.\r\nselect 1";

        assert_eq!(read(script)[0].2.as_deref(), Some("1\r\n"));
        assert_eq!(read(script)[1], (4, "select 1".to_owned(), None));
    }

    #[test]
    fn a_backslash_inside_a_statement_is_not_a_command() {
        assert_eq!(read("SELECT 'a\n\\connect x';")[0].1, "SELECT 'a\n\\connect x'");
    }

    #[test]
    fn what_cannot_be_imported_is_refused_whole() {
        for script in [
            "SELECT 1;\n\\connect otra\nSELECT 2;",
            "\\i archivo.sql",
            "COPY t FROM stdin;\n1\n2\n",
            "COPY t FROM stdin;",
        ] {
            assert!(units(script, false).is_err(), "{script}");
        }
    }
}
