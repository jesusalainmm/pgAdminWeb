//! What the server-level pages read and change: databases, roles, settings, extensions, tablespaces
//! and encodings. Reads go through `pg_catalog` with values as parameters. The statements that can't
//! take a parameter (DDL) quote identifiers with `quote_ident` and text with `quote_literal`.

pub mod databases;
pub mod encodings;
pub mod extensions;
pub mod roles;
pub mod settings;
pub mod tablespaces;
