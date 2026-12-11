//! PostgreSQL engine for PostgreAdmin, independent of the web framework.

pub mod catalog;
mod connect;
pub mod ddl;
mod error;
mod params;
pub mod privileges;
mod quoting;
mod registry;
pub mod relations;
pub mod schemas;
mod secret;
pub mod server;
mod tls;
mod version;

pub use connect::{Client, ServerInfo, connect};
pub use error::{DbError, Error, Result};
pub use params::{ConnectionParams, SessionOptions, SslMode, SslOptions};
pub use quoting::{quote_ident, quote_literal, quote_qualified};
pub use registry::{ActiveConnection, Pool, PooledClient, Registry};
pub use secret::Secret;
pub use version::{Capabilities, MAX_VERIFIED_MAJOR, MIN_SUPPORTED_MAJOR, ServerVersion, Support};
