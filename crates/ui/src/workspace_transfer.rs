//! Workspace files represent the user's selected data, not browser settings or native paths.
use crate::{App, Icon, W, Workspace, api, canvas, focus_after_render, project_actions, trap_tab};
use gloo_net::http::Request;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, rc::Rc};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{File, HtmlInputElement};

const MAX_BYTES: f64 = 8.0 * 1024.0 * 1024.0;
const FILE_NAME: &str = "GooseDesk.goosedesk";
const TRIGGER: &str = "#workspace-transfer-trigger";
const HEADING: &str = "#workspace-transfer-heading";
const REVIEW: &str = "#workspace-transfer-review";

#[derive(Clone, Deserialize, Default)]
struct Counts {
    projects: usize,
    trees: usize,
    nodes: usize,
    comments: usize,
    #[serde(default)]
    project_names: Vec<String>,
}

impl Counts {
    fn from_workspace(workspace: &Workspace) -> Self {
        let mut counts = Self::default();
        counts.projects = workspace.projects.len();
        counts.project_names = workspace
            .projects
            .iter()
            .take(8)
            .map(|project| project.title.clone())
            .collect();
        for project in &workspace.projects {
            counts.trees += project.trees.len();
            for tree in &project.trees {
                counts.nodes += tree.nodes.len();
                counts.comments += tree
                    .nodes
                    .iter()
                    .map(|node| node.comments.len())
                    .sum::<usize>();
            }
        }
        counts
    }
}

#[derive(Clone, Deserialize)]
struct Recovery {
    available: bool,
    counts: Option<Counts>,
}

#[derive(Clone, Deserialize)]
struct TransferPreview {
    base_revision: u64,
    current: Counts,
    incoming: Counts,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Position {
    tree_id: String,
    node_id: String,
    x: i32,
    y: i32,
}

#[derive(Deserialize)]
struct Applied {
    workspace: Workspace,
    positions: Vec<Position>,
    recovery: Recovery,
}

#[derive(Clone)]
enum Review {
    Import {
        preview: TransferPreview,
        bundle: Rc<Value>,
        name: String,
    },
    Restore(TransferPreview),
}

impl Review {
    fn preview(&self) -> &TransferPreview {
        match self {
            Self::Import { preview, .. } | Self::Restore(preview) => preview,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Transfer {
    a: App,
    work: RwSignal<bool>,
    recovery: RwSignal<Option<Recovery>>,
    review: RwSignal<Option<Review>, LocalStorage>,
    receipt: RwSignal<Option<W>>,
    error: RwSignal<Option<(W, String)>>,
    epoch: RwSignal<u32>,
}

impl Transfer {
    pub(super) fn new(a: App) -> Self {
        Self {
            a,
            work: RwSignal::new(false),
            recovery: RwSignal::new(None),
            review: RwSignal::new_local(None),
            receipt: RwSignal::new(None),
            error: RwSignal::new(None),
            epoch: RwSignal::new(0),
        }
    }

    fn next(self) -> u32 {
        let epoch = self.epoch.get_untracked().wrapping_add(1);
        self.epoch.set(epoch);
        epoch
    }

    fn start(self) -> Option<u32> {
        if self.work.get_untracked()
            || self.a.busy.get_untracked()
            || !self.a.transfer_open.get_untracked()
        {
            return None;
        }
        self.error.set(None);
        self.receipt.set(None);
        self.work.set(true);
        Some(self.next())
    }

    fn current(self, epoch: u32) -> bool {
        self.a.transfer_open.get_untracked() && self.epoch.get_untracked() == epoch
    }

    fn note_error(self, message: W, e: api::Error) {
        if e.status == Some(409) {
            self.error.set(Some((W::TransferStale, String::new())));
        } else {
            self.error.set(Some((message, e.detail)));
        }
    }

    fn open(self) {
        let a = self.a;
        if a.busy.get_untracked()
            || a.ws.with_untracked(Option::is_none)
            || a.preview.with_untracked(Option::is_some)
            || a.dialog.with_untracked(Option::is_some)
            || a.canvas_dialog.with_untracked(Option::is_some)
            || a.project_action.with_untracked(Option::is_some)
            || a.daily_open.get_untracked()
            || a.finder.get_untracked()
        {
            return;
        }
        self.recovery.set(None);
        a.transfer_open.set(true);
        focus_after_render(HEADING);
        self.recovery_status();
    }

    fn cancel(self) {
        if self.a.busy.get_untracked() {
            return; // A confirmed mutation is already in flight.
        }
        self.next(); // Ignore an unfinished file read or preview after closing.
        self.work.set(false);
        self.review.set(None);
        self.error.set(None);
        self.receipt.set(None);
        self.a.transfer_open.set(false);
        focus_after_render(TRIGGER);
    }

    fn back(self) {
        self.review.set(None);
        self.error.set(None);
        focus_after_render(HEADING);
    }

    fn reload(self) {
        if self.work.get_untracked() || self.a.busy.get_untracked() {
            return;
        }
        self.back();
        self.recovery.set(None);
        self.a.load();
        self.recovery_status();
    }

    fn recovery_status(self) {
        let epoch = self.epoch.get_untracked();
        spawn_local(async move {
            let response = async {
                api::decode(
                    Request::get("/api/transfer/recovery")
                        .send()
                        .await
                        .map_err(api::net)?,
                )
                .await
            }
            .await;
            if self.current(epoch) {
                match response {
                    Ok(recovery) => self.recovery.set(Some(recovery)),
                    Err(e) => self.note_error(W::TransferRecoveryError, e),
                }
            }
        });
    }

    fn download(self) {
        let Some(epoch) = self.start() else { return };
        let Some(workspace) = self.a.ws.get_untracked() else {
            self.work.set(false);
            return;
        };
        spawn_local(async move {
            let result = async {
                let response = post(
                    "/api/transfer/export",
                    &serde_json::json!({
                        "base_revision": workspace.revision, "positions": placed(&workspace),
                    }),
                )
                .await?;
                api::checked(response).await?.text().await.map_err(api::net)
            }
            .await;
            if !self.current(epoch) {
                return;
            }
            match result {
                Ok(contents) => {
                    let result =
                        match crate::export_save::text(&contents, "application/json;charset=utf-8")
                        {
                            Ok(blob) => {
                                crate::export_save::save(
                                    &blob,
                                    FILE_NAME,
                                    self.a.lang.get_untracked().code(),
                                )
                                .await
                            }
                            Err(error) => Err(error),
                        };
                    if !self.current(epoch) {
                        return;
                    }
                    match result {
                        Ok(crate::export_save::Outcome::Saved) => {
                            self.receipt.set(Some(W::ExportSaved))
                        }
                        Ok(crate::export_save::Outcome::Cancelled) => {
                            self.receipt.set(Some(W::ExportCancelled))
                        }
                        Ok(crate::export_save::Outcome::BrowserDownload) => {
                            self.receipt.set(Some(W::TransferExported))
                        }
                        Err(error) => self.error.set(Some((error, String::new()))),
                    }
                }
                Err(e) => self.note_error(W::TransferExportFailed, e),
            }
            self.work.set(false);
            focus_after_render("#workspace-transfer-save");
            if self.recovery.get_untracked().is_none() {
                self.recovery_status();
            }
        });
    }

    fn load_file(self, file: File) {
        let Some(epoch) = self.start() else { return };
        self.review.set(None);
        let phase = if file.size() > MAX_BYTES {
            Some(W::TransferTooLarge)
        } else if file.size() == 0.0 {
            Some(W::TransferBadFile)
        } else {
            None
        };
        if let Some(phase) = phase {
            self.error.set(Some((phase, String::new())));
            self.work.set(false);
            if self.recovery.get_untracked().is_none() {
                self.recovery_status();
            }
            return;
        }
        spawn_local(async move {
            let result = async {
                let buffer = JsFuture::from(file.array_buffer())
                    .await
                    .map_err(|_| api::net("Could not read text file"))?;
                let raw = String::from_utf8(js_sys::Uint8Array::new(&buffer).to_vec())
                    .map_err(api::net)?;
                // The backend validates the *original* JSON. Don't transparently drop
                // duplicate/unknown fields or change values before it checks the bundle.
                let verified = Request::post("/api/transfer/preview")
                    .header("Content-Type", "application/json")
                    .body(raw.as_str())
                    .map_err(api::net)?
                    .send()
                    .await
                    .map_err(api::net)?;
                let preview: TransferPreview = api::decode(verified).await?;
                let bundle: Value = serde_json::from_str(&raw).map_err(api::net)?;
                Ok(Review::Import {
                    preview,
                    bundle: Rc::new(bundle),
                    name: file.name(),
                })
            }
            .await;
            if !self.current(epoch) {
                return;
            }
            self.work.set(false);
            match result {
                Ok(ready) => {
                    self.review.set(Some(ready));
                    focus_after_render(REVIEW);
                }
                Err(e) => self.note_error(W::TransferBadFile, e),
            }
            if self.recovery.get_untracked().is_none() {
                self.recovery_status();
            }
        });
    }

    fn open_restore(self) {
        if self.work.get_untracked() {
            return;
        }
        let Some(prior) = self.recovery.with_untracked(|r| {
            r.as_ref()
                .filter(|backup| backup.available)
                .and_then(|backup| backup.counts.clone())
        }) else {
            return;
        };
        let Some(workspace) = self.a.ws.get_untracked() else {
            return;
        };
        self.error.set(None);
        self.receipt.set(None);
        self.review.set(Some(Review::Restore(TransferPreview {
            base_revision: workspace.revision,
            current: Counts::from_workspace(&workspace),
            incoming: prior,
        })));
        focus_after_render(REVIEW);
    }

    fn confirm(self) {
        let Some(review) = self.review.get_untracked() else {
            return;
        };
        let Some(workspace) = self.a.ws.get_untracked() else {
            return;
        };
        let revision = review.preview().base_revision;
        if revision != workspace.revision {
            self.error.set(Some((W::TransferStale, String::new())));
            return;
        }
        if self.work.get_untracked() || !self.a.begin() {
            return;
        }
        self.work.set(true);
        self.error.set(None);
        spawn_local(async move {
            let restore = matches!(review, Review::Restore(_));
            let positions = placed(&workspace);
            let (endpoint, body) = match review {
                Review::Import { bundle, .. } => (
                    "/api/transfer/import",
                    serde_json::json!({
                        "base_revision": revision, "current_positions": positions, "bundle": &*bundle,
                    }),
                ),
                Review::Restore(_) => (
                    "/api/transfer/recover",
                    serde_json::json!({
                        "base_revision": revision, "current_positions": positions,
                    }),
                ),
            };
            let result = async { api::decode::<Applied>(post(endpoint, &body).await?).await }.await;
            self.a.busy.set(false);
            self.work.set(false);
            match result {
                Ok(result) => {
                    let layout =
                        update_placements(&workspace, &result.workspace, &result.positions);
                    canvas::reset_transfer_camera();
                    self.a.canvas_comment_focus.set(None);
                    self.a.receive(result.workspace);
                    project_actions::reset_scope(self.a);
                    self.recovery.set(Some(result.recovery));
                    self.review.set(None);
                    let receipt = if restore {
                        W::TransferRestored
                    } else {
                        W::TransferImported
                    };
                    self.receipt.set(Some(receipt));
                    self.a.notify(receipt);
                    if !layout {
                        self.error
                            .set(Some((W::TransferLayoutPartial, String::new())));
                    }
                    focus_after_render(HEADING);
                }
                Err(error) => self.note_error(W::TransferApplyFailed, error),
            }
        });
    }
}

async fn post(url: &str, body: &Value) -> Result<gloo_net::http::Response, api::Error> {
    Request::post(url)
        .json(body)
        .map_err(api::net)?
        .send()
        .await
        .map_err(api::net)
}

fn keys(workspace: &Workspace) -> impl Iterator<Item = (&str, &str)> {
    workspace.projects.iter().flat_map(|project| {
        project.trees.iter().flat_map(|tree| {
            tree.nodes
                .iter()
                .map(|node| (tree.id.as_str(), node.id.as_str()))
        })
    })
}

fn placed(workspace: &Workspace) -> Vec<Position> {
    workspace
        .projects
        .iter()
        .flat_map(|p| &p.trees)
        .flat_map(|tree| {
            let layout = canvas::Layout::load(&tree.id);
            tree.nodes.iter().filter_map(move |node| {
                layout.offset(&tree.id, &node.id).map(|(x, y)| Position {
                    tree_id: tree.id.clone(),
                    node_id: node.id.clone(),
                    x,
                    y,
                })
            })
        })
        .collect()
}

fn update_placements(before: &Workspace, after: &Workspace, positions: &[Position]) -> bool {
    let Some(store) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return false;
    };
    let incoming: HashSet<_> = keys(after).collect();
    let mut ok = true;
    let trees: HashSet<_> = before
        .projects
        .iter()
        .chain(&after.projects)
        .flat_map(|p| p.trees.iter().map(|t| t.id.as_str()))
        .collect();
    for (tree, node) in keys(before).chain(incoming.iter().copied()) {
        if store.remove_item(&canvas::offset_key(tree, node)).is_err() {
            ok = false;
        }
    }
    for position in positions {
        let pair = (position.tree_id.as_str(), position.node_id.as_str());
        if !incoming.contains(&pair)
            || position.x.unsigned_abs() > 32_000
            || position.y.unsigned_abs() > 32_000
        {
            ok = false;
            continue;
        }
        if store
            .set_item(
                &canvas::offset_key(pair.0, pair.1),
                &format!("{},{}", position.x, position.y),
            )
            .is_err()
        {
            ok = false;
        }
    }
    // Remove old group overrides only after all incoming legacy keys have been
    // written. On a failure, the durable group record remains recoverable.
    if ok {
        for tree in trees {
            if store.remove_item(&canvas::batch_key(tree)).is_err() {
                ok = false;
            }
        }
    }
    ok
}

#[component]
pub(super) fn TransferTrigger(transfer: Transfer) -> impl IntoView {
    let a = transfer.a;
    view! {
        <button type="button" id="workspace-transfer-trigger" class="workspace-transfer-trigger"
            aria-haspopup="dialog" aria-expanded=move||a.transfer_open.get().to_string()
            disabled=move||a.busy.get()||a.ws.with(Option::is_none)||a.preview.with(Option::is_some)
            on:keydown=move|event| {
                if event.key()=="Escape"&&a.transfer_open.get_untracked(){
                    event.prevent_default();
                    transfer.cancel();
                }
            }
            on:click=move|_|transfer.open()>
            <Icon name="arrow-right-left"/><span>{move||a.s(W::Transfer)}</span>
        </button>
    }
}

#[component]
pub(super) fn TransferDialog(transfer: Transfer) -> impl IntoView {
    let a = transfer.a;
    let input: NodeRef<leptos::html::Input> = NodeRef::new();
    view! {
        <Show when=move||a.transfer_open.get()>
            <div class="modal-backdrop">
                <section class="modal workspace-transfer" role="dialog" aria-modal="true"
                    aria-labelledby="workspace-transfer-heading"
                    on:keydown=move|event|{
                        if event.key()=="Escape" {
                            event.prevent_default();
                            if !transfer.work.get_untracked()&&transfer.review.with_untracked(Option::is_some){
                                transfer.back();
                            } else {transfer.cancel();}
                        }
                        if event.key()=="Tab" {trap_tab(event);}
                    }>
                    <div class="modal-top transfer-header">
                        <div>
                            <p class="transfer-eyebrow">"GooseDesk"</p>
                            <h2 id="workspace-transfer-heading" tabindex="-1">{move||a.s(W::Transfer)}</h2>
                        </div>
                        <button type="button" class="icon-button" aria-label=move||a.s(W::Close)
                            disabled=move||a.busy.get() on:click=move|_|transfer.cancel()><Icon name="close"/></button>
                    </div>
                    <input node_ref=input type="file" accept=".goosedesk,application/json" hidden
                        on:change=move|event|{
                            if let Some(el)=event.target().and_then(|el|el.dyn_into::<HtmlInputElement>().ok()){
                                let file=el.files().and_then(|list|list.get(0));
                                el.set_value("");
                                if let Some(file)=file{transfer.load_file(file);}
                            }
                        }/>
                    {move||match transfer.review.get() {
                        Some(review)=>view!{<Compare a transfer review/>}.into_any(),
                        None=>view!{
                            <p class="transfer-intro">{move||a.s(W::TransferIntro)}</p>
                            <div class="transfer-choices">
                                <div class="transfer-action">
                                    <span class="transfer-action-icon"><Icon name="download"/></span>
                                    <div><h3>{move||a.s(W::TransferExport)}</h3>
                                    <p>{move||a.s(W::TransferExportHelp)}</p></div>
                                    <button type="button" class="secondary" id="workspace-transfer-save" disabled=move||a.busy.get()||transfer.work.get()
                                        on:click=move|_|transfer.download()>{move||a.s(W::TransferSaveFile)}</button>
                                </div>
                                <div class="transfer-action">
                                    <span class="transfer-action-icon"><Icon name="upload"/></span>
                                    <div><h3>{move||a.s(W::TransferImport)}</h3>
                                    <p>{move||a.s(W::TransferImportHelp)}</p></div>
                                    <button type="button" class="primary" disabled=move||a.busy.get()||transfer.work.get()
                                        on:click=move|_|if let Some(input)=input.get_untracked(){input.click();}>{move||a.s(W::TransferChoose)}</button>
                                </div>
                            </div>
                            <div class="transfer-recovery-panel">
                               <div><h3>{move||a.s(W::TransferBackup)}</h3>
                               <p>{move||transfer.recovery.with(|r| {
                                   if let Some(counts)=r.as_ref().and_then(|r|r.counts.as_ref()){
                                       format!("{}: {} · {}: {}",a.s(W::TransferProjectsCount),counts.projects,
                                           a.s(W::TransferNodesCount),counts.nodes)
                                   } else {a.s(W::TransferBackupHelp).to_owned()}
                               })}</p>
                               </div>
                               <button type="button" class="secondary" disabled=move||a.busy.get()||transfer.work.get()||!transfer.recovery.with(|r|r.as_ref().is_some_and(|r|r.available))
                                   on:click=move|_|transfer.open_restore()>{move||a.s(W::TransferCheckBackup)}</button>
                            </div>
                        }.into_any()
                    }}
                    <Show when=move||transfer.work.get()||a.busy.get()>
                        <p class="transfer-status" role="status">{move||a.s(W::TransferWorking)}</p>
                    </Show>
                    {move||transfer.receipt.get().map(|text|view!{
                        <p class="transfer-status" role="status">{(text!=W::ExportCancelled).then(||view!{<Icon name="check"/>})}{move||a.s(text)}</p>
                    })}
                    {move||transfer.error.get().map(|(text,detail)| view!{
                        <div class="transfer-error" role="alert"><strong>{move||a.s(text)}</strong>
                            {(!detail.is_empty()).then(||view!{<span>{detail}</span>})}
                            {(text==W::TransferStale).then(||view!{
                                <button type="button" class="secondary transfer-reload"
                                    on:click=move|_|transfer.reload()>{move||a.s(W::TransferReload)}</button>
                            })}
                        </div>
                    })}
                </section>
            </div>
        </Show>
    }
}

#[component]
fn Compare(a: App, transfer: Transfer, review: Review) -> impl IntoView {
    let restore = matches!(review, Review::Restore(_));
    let file = match &review {
        Review::Import { name, .. } => Some(name.clone()),
        Review::Restore(_) => None,
    };
    let preview = review.preview().clone();
    let confirm = if restore {
        W::TransferRestore
    } else {
        W::TransferReplace
    };
    let warning = if restore {
        W::TransferRestoreWarning
    } else {
        W::TransferReplaceWarning
    };
    view! {
        <div class="transfer-review">
            <h3 id="workspace-transfer-review" tabindex="-1">{move||a.s(W::TransferReview)}</h3>
            {file.map(|name|view!{<p class="transfer-filename"><Icon name="file-text"/><bdi>{name}</bdi></p>})}
            <div class="transfer-comparison">
                <Summary a heading=W::TransferCurrent counts=preview.current/>
                <Summary a heading=if restore {W::TransferBackup} else {W::TransferIncoming} counts=preview.incoming/>
            </div>
            <p class="transfer-warning">{move||a.s(warning)}</p>
            <div class="modal-actions">
                <button type="button" class="secondary" disabled=move||transfer.work.get()
                    on:click=move|_|transfer.back()>{move||a.s(W::Cancel)}</button>
                <button type="button" class="primary transfer-confirm" disabled=move||transfer.work.get()||transfer.error.with(|error|error.as_ref().is_some_and(|(text,_)|*text==W::TransferStale))
                    on:click=move|_|transfer.confirm()>{move||a.s(confirm)}</button>
            </div>
        </div>
    }
}

#[component]
fn Summary(a: App, heading: W, counts: Counts) -> impl IntoView {
    let remaining = counts.projects.saturating_sub(counts.project_names.len());
    let metrics = [
        (W::TransferProjectsCount, counts.projects),
        (W::TransferTreesCount, counts.trees),
        (W::TransferNodesCount, counts.nodes),
        (W::TransferCommentsCount, counts.comments),
    ];
    view! {
        <section class="transfer-summary">
            <h4>{move||a.s(heading)}</h4>
            <dl>{metrics.into_iter().map(|(word,value)|view!{
                <div><dt>{move||a.s(word)}</dt><dd>{value}</dd></div>
            }).collect_view()}</dl>
            {(!counts.project_names.is_empty()).then(||view!{
                <ul>{counts.project_names.into_iter().map(|name|view!{<li><bdi>{name}</bdi></li>}).collect_view()}</ul>
            })}
            {(remaining>0).then(||view!{<p class="transfer-more">"+"{remaining}</p>})}
        </section>
    }
}
