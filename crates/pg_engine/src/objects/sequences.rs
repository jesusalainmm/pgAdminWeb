//! Creating and changing sequences.

use crate::connect::Client;
use crate::design::run;
use crate::error::{Error, Result};
use crate::quoting::quote_qualified;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceType {
    SmallInt,
    Integer,
    BigInt,
}

impl SequenceType {
    fn sql(self) -> &'static str {
        match self {
            Self::SmallInt => "smallint",
            Self::Integer => "integer",
            Self::BigInt => "bigint",
        }
    }
}

/// What to set of a sequence. What is `None` stays as it is, or as PostgreSQL picks it.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub data_type: Option<SequenceType>,
    pub increment: Option<i64>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub start: Option<i64>,
    pub cache: Option<i64>,
    pub cycle: Option<bool>,
}

impl Settings {
    fn clauses(&self) -> Result<Vec<String>> {
        if self.increment == Some(0) {
            return Err(Error::Invalid("the increment can't be zero".to_owned()));
        }

        if self.cache.is_some_and(|cache| cache < 1) {
            return Err(Error::Invalid("the cache holds at least one value".to_owned()));
        }

        let mut clauses = Vec::new();

        if let Some(data_type) = self.data_type {
            clauses.push(format!("AS {}", data_type.sql()));
        }

        let numbers = [
            ("INCREMENT BY", self.increment),
            ("MINVALUE", self.min),
            ("MAXVALUE", self.max),
            ("START WITH", self.start),
            ("CACHE", self.cache),
        ];

        for (clause, value) in numbers {
            if let Some(value) = value {
                clauses.push(format!("{clause} {value}"));
            }
        }

        if let Some(cycle) = self.cycle {
            clauses.push(if cycle { "CYCLE" } else { "NO CYCLE" }.to_owned());
        }

        Ok(clauses)
    }
}

pub async fn create(client: &mut Client, schema: &str, name: &str, settings: &Settings) -> Result<()> {
    let mut statement = format!("CREATE SEQUENCE {}", quote_qualified(schema, name)?);

    for clause in settings.clauses()? {
        statement.push(' ');
        statement.push_str(&clause);
    }

    run(client, &[statement]).await
}

/// Changes a sequence. `restart` is the value the next `nextval` returns.
pub async fn alter(
    client: &mut Client,
    schema: &str,
    name: &str,
    settings: &Settings,
    restart: Option<i64>,
) -> Result<()> {
    let mut clauses = settings.clauses()?;

    if let Some(restart) = restart {
        clauses.push(format!("RESTART WITH {restart}"));
    }

    if clauses.is_empty() {
        return Ok(());
    }

    let statement = format!(
        "ALTER SEQUENCE {} {}",
        quote_qualified(schema, name)?,
        clauses.join(" ")
    );

    run(client, &[statement]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_set_becomes_a_clause() {
        let settings = Settings {
            data_type: Some(SequenceType::Integer),
            increment: Some(-2),
            cycle: Some(false),
            ..Settings::default()
        };

        assert_eq!(
            settings.clauses().unwrap(),
            ["AS integer", "INCREMENT BY -2", "NO CYCLE"]
        );
        assert!(Settings::default().clauses().unwrap().is_empty());
    }

    #[test]
    fn nonsense_is_refused_before_reaching_the_server() {
        let still = Settings {
            increment: Some(0),
            ..Settings::default()
        };
        let empty = Settings {
            cache: Some(0),
            ..Settings::default()
        };

        assert!(still.clauses().is_err());
        assert!(empty.clauses().is_err());
    }
}
