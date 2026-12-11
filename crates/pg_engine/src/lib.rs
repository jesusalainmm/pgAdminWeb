//! PostgreSQL engine for PostgreAdmin, independent of the web framework.

pub mod catalog;
mod connect;
mod error;
mod params;
mod quoting;
mod registry;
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
