//! The audit entries of the server the root user signed in to.

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::config::pgweb::Pgweb;
use crate::connections::Connections;
use crate::models::{AuditEntry, AuditWanted};

const PER_PAGE: u64 = 50;

#[laravel::query]
pub struct Filter {
    user: Option<String>,
    #[default]
    failed: bool,
    #[default]
    page: u64,
}

pub async fn index(
    session: Session,
    connections: Inject<Connections>,
    config: Section<Pgweb>,
    Query(filter): Query<Filter>,
) -> laravel::Result<Page> {
    // Root of one server says nothing about another, so the entries are those of this login's server alone.
    let login = connections.principal(&session)?;
    let server = format!("{}:{}", login.host, login.port);
    let user = filter.user.as_deref().map(str::trim).filter(|user| !user.is_empty());
    let page = filter.page.clamp(1, 10_000);
    let mut entries = if config.audit {
        let wanted = AuditWanted {
            server: &server,
            username: user,
            failed_only: filter.failed,
        };

        AuditEntry::page(&wanted, page, PER_PAGE).await?
    } else {
        Vec::new()
    };
    let older = entries.len() as u64 > PER_PAGE;

    entries.truncate(usize::try_from(PER_PAGE).unwrap_or(usize::MAX));

    Ok(inertia::render(
        "Audit/Index",
        props! {
            enabled => config.audit,
            days => config.audit_days,
            server => server,
            entries => entries,
            user => user.map(str::to_owned),
            failed => filter.failed,
            page => page,
            older => older,
        },
    ))
}
