use std::fmt;

use serde::Serialize;

/// Oldest major version with full support.
pub const MIN_SUPPORTED_MAJOR: u32 = 17;

/// Newest major version the catalog queries have been checked against.
pub const MAX_VERIFIED_MAJOR: u32 = 19;

/// A server version as `server_version_num` reports it, such as `170012` for 17.12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ServerVersion(u32);

impl ServerVersion {
    pub fn from_num(num: u32) -> Self {
        Self(num)
    }

    pub fn num(self) -> u32 {
        self.0
    }

    pub fn major(self) -> u32 {
        self.0 / 10_000
    }

    pub fn minor(self) -> u32 {
        self.0 % 10_000
    }

    pub fn support(self) -> Support {
        match self.major() {
            major if major < MIN_SUPPORTED_MAJOR => Support::TooOld,
            major if major > MAX_VERIFIED_MAJOR => Support::Unverified,
            _ => Support::Full,
        }
    }
}

impl fmt::Display for ServerVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Before 10 the number was major.minor.patch (90624 is 9.6.24)...
        if self.0 < 100_000 {
            return write!(formatter, "{}.{}.{}", self.0 / 10_000, self.0 / 100 % 100, self.0 % 100);
        }

        write!(formatter, "{}.{}", self.major(), self.minor())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Support {
    Full,
    /// Older than 17: most screens work, but some catalog queries are degraded.
    TooOld,
    /// Newer than the newest version tested.
    Unverified,
}

/// What the server offers, from its version. Catalog queries branch on these instead of comparing numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub version: ServerVersion,
    /// `pg_stat_checkpointer`; the checkpoint counters left `pg_stat_bgwriter` in 17.
    pub stat_checkpointer: bool,
    /// The `pg_wait_events` view.
    pub wait_events: bool,
    /// The `MAINTAIN` privilege.
    pub maintain_privilege: bool,
    /// `GENERATED ALWAYS AS (...) VIRTUAL` columns (`pg_attribute.attgenerated = 'v'`).
    pub virtual_generated_columns: bool,
    /// Column NOT NULL stored in `pg_constraint` with `contype = 'n'`.
    pub not_null_constraints: bool,
    /// `pg_constraint.conenforced`, for NOT ENFORCED foreign keys and checks.
    pub not_enforced_constraints: bool,
    /// The `uuidv7()` function.
    pub uuidv7: bool,
    /// The `pg_aios` view of asynchronous I/O.
    pub async_io: bool,
    /// The `pg_stat_io` view.
    pub stat_io: bool,
    /// `pg_stat_io` counts bytes (`read_bytes`...) instead of giving the size of each operation (`op_bytes`).
    pub stat_io_bytes: bool,
    /// `pg_stat_checkpointer.num_done`.
    pub checkpoints_done: bool,
    /// `pg_replication_slots` says since when a slot is idle and why it was invalidated.
    pub slot_invalidation: bool,
}

impl Capabilities {
    pub fn for_version(version: ServerVersion) -> Self {
        let major = version.major();

        Self {
            version,
            stat_checkpointer: major >= 17,
            wait_events: major >= 17,
            maintain_privilege: major >= 17,
            virtual_generated_columns: major >= 18,
            not_null_constraints: major >= 18,
            not_enforced_constraints: major >= 18,
            uuidv7: major >= 18,
            async_io: major >= 18,
            stat_io: major >= 16,
            stat_io_bytes: major >= 18,
            checkpoints_done: major >= 18,
            slot_invalidation: major >= 17,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_number_into_major_and_minor() {
        let version = ServerVersion::from_num(170_012);

        assert_eq!(version.major(), 17);
        assert_eq!(version.minor(), 12);
        assert_eq!(version.to_string(), "17.12");
        assert_eq!(ServerVersion::from_num(190_000).to_string(), "19.0");
    }

    #[test]
    fn prints_the_old_three_part_numbering() {
        assert_eq!(ServerVersion::from_num(90_624).to_string(), "9.6.24");
    }

    #[test]
    fn support_depends_on_the_major_version() {
        assert_eq!(ServerVersion::from_num(160_010).support(), Support::TooOld);
        assert_eq!(ServerVersion::from_num(170_000).support(), Support::Full);
        assert_eq!(ServerVersion::from_num(180_007).support(), Support::Full);
        assert_eq!(ServerVersion::from_num(190_000).support(), Support::Full);
        assert_eq!(ServerVersion::from_num(200_000).support(), Support::Unverified);
    }

    #[test]
    fn eighteen_adds_what_seventeen_lacks() {
        let seventeen = Capabilities::for_version(ServerVersion::from_num(170_012));
        let eighteen = Capabilities::for_version(ServerVersion::from_num(180_007));

        assert!(seventeen.stat_checkpointer && eighteen.stat_checkpointer);
        assert!(!seventeen.virtual_generated_columns && eighteen.virtual_generated_columns);
        assert!(!seventeen.not_null_constraints && eighteen.not_null_constraints);
        assert!(!seventeen.uuidv7 && eighteen.uuidv7);
    }

    #[test]
    fn a_nineteen_server_keeps_everything_eighteen_has() {
        let nineteen = Capabilities::for_version(ServerVersion::from_num(190_000));

        assert!(nineteen.virtual_generated_columns && nineteen.not_enforced_constraints && nineteen.async_io);
    }

    #[test]
    fn serializes_for_the_frontend_in_camel_case() {
        let capabilities = Capabilities::for_version(ServerVersion::from_num(180_007));
        let value = serde_json::to_value(capabilities).unwrap();

        assert_eq!(value["version"], 180_007);
        assert_eq!(value["statCheckpointer"], true);
        assert_eq!(value["virtualGeneratedColumns"], true);
    }
}
