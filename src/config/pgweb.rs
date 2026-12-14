use laravel::config::Section;

/// Settings of PostgreAdmin itself, not of the PostgreSQL servers it manages.
#[derive(Debug, Clone, Section)]
pub struct Pgweb {
    /// Host the login form offers and the only one it accepts unless `PGWEB_ALLOWED_LOGIN_HOSTS` says more.
    #[env("PGWEB_DEFAULT_HOST", default = "127.0.0.1")]
    pub default_host: String,

    #[env("PGWEB_DEFAULT_PORT", default = 5432)]
    pub default_port: u16,

    /// Hosts a user may log in to, as names, `*.example.com` suffixes or `*` for any. Empty means the default host only.
    #[env("PGWEB_ALLOWED_LOGIN_HOSTS", separator = ",")]
    pub allowed_login_hosts: Vec<String>,

    /// Hosts a root user may save as connection profiles, in the login list's format. Empty means any host.
    #[env("PGWEB_ALLOWED_PROFILE_HOSTS", separator = ",")]
    pub allowed_profile_hosts: Vec<String>,

    /// Roles that count as root besides superusers, for managed services without one (such as `rds_superuser`).
    #[env("PGWEB_ROOT_ROLES", separator = ",")]
    pub root_roles: Vec<String>,

    /// Minutes without requests before a server connection is closed.
    #[env("PGWEB_IDLE_MINUTES", default = 30)]
    pub idle_minutes: u64,

    /// The `pg_dump` for full dumps, or its folder. Unset, the one on `PATH` or the newest installed. It has to be at
    /// least as new as the servers it dumps.
    #[env("PGWEB_PG_DUMP")]
    pub pg_dump: Option<String>,

    /// The largest file that can be imported, in megabytes.
    #[env("PGWEB_MAX_IMPORT_MB", default = 64)]
    pub max_import_mb: u64,

    /// Addresses or networks of the reverse proxies in front of the app, whose `X-Forwarded-*` headers are believed.
    /// `*` trusts whoever calls, which is only safe when nothing but the proxy can reach the app.
    #[env("PGWEB_TRUSTED_PROXIES", separator = ",")]
    pub trusted_proxies: Vec<String>,

    /// Keeps a record of sign-ins and of what changes data, which root users of a server can read.
    #[env("PGWEB_AUDIT", default = false)]
    pub audit: bool,

    /// Days an audit entry is kept.
    #[env("PGWEB_AUDIT_DAYS", default = 90)]
    pub audit_days: u64,
}

/// The most an upload may weigh whatever `PGWEB_MAX_IMPORT_MB` says: an import is held in memory while it runs.
pub const IMPORT_CEILING_MB: u64 = 256;

impl Pgweb {
    pub fn import_limit_mb(&self) -> u64 {
        self.max_import_mb.clamp(1, IMPORT_CEILING_MB)
    }

    pub fn login_host_allowed(&self, host: &str) -> bool {
        if self.allowed_login_hosts.iter().all(|pattern| pattern.trim().is_empty()) {
            return host.eq_ignore_ascii_case(&self.default_host);
        }

        host_matches(&self.allowed_login_hosts, host)
    }

    pub fn profile_host_allowed(&self, host: &str) -> bool {
        self.allowed_profile_hosts
            .iter()
            .all(|pattern| pattern.trim().is_empty())
            || host_matches(&self.allowed_profile_hosts, host)
    }
}

fn host_matches(patterns: &[String], host: &str) -> bool {
    let host = host.to_ascii_lowercase();

    patterns
        .iter()
        .map(|pattern| pattern.trim().to_ascii_lowercase())
        .any(|pattern| match pattern.strip_prefix("*.") {
            Some(suffix) => host.len() > suffix.len() + 1 && host.ends_with(&format!(".{suffix}")),
            None => pattern == "*" || pattern == host,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(login: &[&str]) -> Pgweb {
        Pgweb {
            default_host: "127.0.0.1".into(),
            default_port: 5432,
            allowed_login_hosts: login.iter().map(|host| host.to_string()).collect(),
            allowed_profile_hosts: vec![],
            root_roles: vec![],
            idle_minutes: 30,
            pg_dump: None,
            max_import_mb: 64,
            trusted_proxies: vec![],
            audit: false,
            audit_days: 90,
        }
    }

    #[test]
    fn without_a_list_only_the_default_host_is_allowed() {
        let config = config(&[]);

        assert!(config.login_host_allowed("127.0.0.1"));
        assert!(!config.login_host_allowed("db.internal"));
    }

    #[test]
    fn lists_match_names_suffixes_and_wildcards() {
        let config = config(&["localhost", "*.example.com"]);

        assert!(config.login_host_allowed("LOCALHOST"));
        assert!(config.login_host_allowed("db.example.com"));
        assert!(!config.login_host_allowed("example.com"));
        assert!(!config.login_host_allowed("evilexample.com"));
        assert!(!config.login_host_allowed("127.0.0.1"));
        assert!(self::config(&["*"]).login_host_allowed("anything"));
    }
}
