use serde::Serialize;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The server could not be reached or refused the login. The message never contains the password.
    #[error("{0}")]
    Connect(String),

    #[error("TLS: {0}")]
    Tls(String),

    #[error(transparent)]
    Db(#[from] DbError),

    /// The SSH tunnel the connection goes through failed.
    #[error(transparent)]
    Ssh(#[from] crate::tunnel::SshError),

    /// The caller sent something that cannot be valid, such as an empty or oversized identifier.
    #[error("{0}")]
    Invalid(String),
}

/// An error reported by PostgreSQL itself, with the fields psql shows.
#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{message}")]
pub struct DbError {
    pub message: String,
    /// SQLSTATE, such as `42P01`.
    pub code: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
    /// 1-based character position in the statement.
    pub position: Option<u32>,
}

impl DbError {
    /// Blots out a secret the server repeated in what it said.
    pub(crate) fn redact(&mut self, secret: &str) {
        if secret.is_empty() {
            return;
        }

        for text in [Some(&mut self.message), self.detail.as_mut(), self.hint.as_mut()]
            .into_iter()
            .flatten()
        {
            *text = text.replace(secret, "•••");
        }
    }
}

impl From<tokio_postgres::Error> for Error {
    fn from(error: tokio_postgres::Error) -> Self {
        match error.as_db_error() {
            Some(db) => Self::Db(DbError {
                message: db.message().to_owned(),
                code: db.code().code().to_owned(),
                detail: db.detail().map(str::to_owned),
                hint: db.hint().map(str::to_owned),
                position: match db.position() {
                    Some(tokio_postgres::error::ErrorPosition::Original(position)) => Some(*position),
                    _ => None,
                },
            }),
            None => Self::Connect(connection_message(&error)),
        }
    }
}

/// `tokio_postgres::Error` prints only "error connecting to server"; the cause says why.
fn connection_message(error: &tokio_postgres::Error) -> String {
    let mut message = error.to_string();
    let mut source = std::error::Error::source(error);

    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }

    message
}
