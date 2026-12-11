use laravel::model::model;
use laravel::time::Timestamp;

/// A PostgreSQL login with root access (host, port and user). It owns the connection profiles it saves.
#[model]
pub struct Account {
    pub id: i64,
    pub host: String,
    pub port: i32,
    pub username: String,
    pub last_login_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
