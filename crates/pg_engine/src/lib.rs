//! PostgreSQL engine for PostgreAdmin, independent of the web framework.

pub mod browse;
pub mod catalog;
mod connect;
pub mod ddl;
pub mod design;
pub mod dump;
pub mod edit;
mod error;
pub mod export;
pub mod foreign;
pub mod import;
pub mod objects;
pub mod operations;
mod params;
pub mod privileges;
mod quoting;
pub mod references;
mod registry;
pub mod relations;
pub mod replication;
pub mod schemas;
mod secret;
pub mod server;
pub mod sql;
pub mod structure;
mod tls;
pub mod tunnel;
mod version;

pub use connect::{Canceller, Client, Notice, ServerInfo, connect};
pub use error::{DbError, Error, Result};
pub use params::{ConnectionParams, SessionOptions, SslMode, SslOptions};
pub use quoting::{quote_ident, quote_literal, quote_qualified};
pub use registry::{ActiveConnection, Editor, Pool, PooledClient, Registry};
pub use secret::Secret;
pub use version::{Capabilities, MAX_VERIFIED_MAJOR, MIN_SUPPORTED_MAJOR, ServerVersion, Support};
