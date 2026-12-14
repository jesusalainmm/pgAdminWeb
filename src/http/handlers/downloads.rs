//! Handing over a file that an export request prepared. The address carries only a ticket: no SQL ends up in the
//! browser's history or in a log.

use laravel::http::Download;
use laravel::prelude::*;

use crate::connections::Connections;
use crate::transfers::Transfers;

pub async fn show(
    session: Session,
    connections: Inject<Connections>,
    transfers: Inject<Transfers>,
    Params(ticket): Params<String>,
) -> laravel::Result<Download> {
    let owner = connections.owner(&session)?;
    let prepared = transfers.take(&ticket, &owner).ok_or_else(|| laravel::abort(404))?;

    Ok(Download::try_stream(prepared.name, prepared.chunks))
}
