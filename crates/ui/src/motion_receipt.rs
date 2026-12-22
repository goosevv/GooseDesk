//! Presentational receipts only. The caller owns the confirmed operation and the live label.
use crate::{Icon, W, model::Workspace};
use leptos::prelude::*;
pub(crate) fn is_done(ws: &Workspace, project: &str, tree: &str, id: &str) -> bool {
    ws.tree(project, tree)
        .and_then(|tr| tr.nodes.iter().find(|n| n.id == id))
        .is_some_and(|n| n.status == "done")
}
#[component]
pub(crate) fn Mark(key: W) -> impl IntoView {
    match key {
        W::StatusCompleted => view!{<svg class="motion-receipt status-done-receipt" aria-hidden="true" focusable="false" viewBox="0 0 24 24"><path pathLength="1" d="m4.5 12.7 5.1 4.5L20 6.5"/></svg>}.into_any(),
        W::ExportSaved | W::TransferExported | W::ExportDownloadStarted => view!{<svg class="motion-receipt export-delivery-receipt" aria-hidden="true" focusable="false" viewBox="0 0 24 24"><path class="receipt-arrow" d="M12 3.8v10.7m-3.5-3.5 3.5 3.5 3.5-3.5"/><path class="receipt-tray" d="M4.5 15.2v4.5h15v-4.5"/></svg>}.into_any(),
        W::ExportCancelled => ().into_any(),
        _ => view!{<Icon name="check"/>}.into_any(),
    }
}
