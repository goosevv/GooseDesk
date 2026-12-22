use crate::{
    App, Icon, Lang, Value, W, api, focus_after_render, put_setting,
    search::{SearchHit, search},
    setting, trap_tab,
};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

impl App {
    pub(super) fn remembered_tree(self, project: &str) -> String {
        setting(&format!("goosedesk.tree.{project}")).unwrap_or_default()
    }
    pub(super) fn remembered_node(self, project: &str, tree: &str) -> String {
        setting(&format!("goosedesk.node.{project}.{tree}")).unwrap_or_default()
    }
    pub(super) fn remember_selection(self) {
        let (p, t) = self.ids();
        if p.is_empty() {
            return;
        }
        put_setting("goosedesk.project", &p);
        if !t.is_empty() {
            put_setting(&format!("goosedesk.tree.{p}"), &t);
            put_setting(
                &format!("goosedesk.node.{p}.{t}"),
                &self.node.get_untracked(),
            );
        }
    }
    pub(super) fn restore_selection(self, project: String, tree: String) {
        let stored = self.remembered_node(&project, &tree);
        let ok = self.ws.with_untracked(|w| {
            w.as_ref()
                .and_then(|w| w.tree(&project, &tree))
                .is_some_and(|t| t.nodes.iter().any(|n| n.id == stored))
        });
        self.project.set(project);
        self.tree.set(tree);
        self.node.set(if ok { stored } else { String::new() });
        self.project_map_open.set(false);
        self.remember_selection();
    }
    pub(super) fn choose_node(self, id: String) {
        self.node.set(id);
        if self.preview.with_untracked(|p| p.is_some()) {
            return;
        }
        self.remember_selection();
        if self.branch_scope.get_untracked() && self.ai.get_untracked() {
            self.refresh_ai();
        }
    }
    pub(super) fn open_finder(self) {
        if self.busy.get_untracked() {
            return;
        }
        self.finder_query.set(String::new());
        self.finder_active.set(0);
        self.finder.set(true);
        focus_after_render(".finder input");
    }
    fn close_finder(self) {
        self.finder.set(false);
        focus_after_render(".search-trigger");
    }
    fn hits(self, track: bool) -> Vec<SearchHit> {
        if track {
            let q = self.finder_query.get();
            self.ws
                .with(|w| w.as_ref().map(|w| search(w, &q, 25)).unwrap_or_default())
        } else {
            let q = self.finder_query.get_untracked();
            self.ws
                .with_untracked(|w| w.as_ref().map(|w| search(w, &q, 25)).unwrap_or_default())
        }
    }
    pub(super) fn reveal(self, hit: SearchHit) {
        self.finder.set(false);
        self.clear_preview();
        match hit.tree_id {
            None => self.pick_project(hit.project_id),
            Some(tree) => {
                let same_tree = self.ids() == (hit.project_id.clone(), tree.clone());
                self.restore_selection(hit.project_id, tree);
                if !same_tree {
                    self.pick_end();
                }
                if let Some(id) = hit.node_id {
                    self.list.set(false);
                    self.folded
                        .update(|f| f.retain(|id| !hit.ancestor_ids.contains(id)));
                    self.choose_node(id);
                    focus_after_render(".node.selected");
                }
            }
        }
    }
    fn handle_finder_keys(self, e: web_sys::KeyboardEvent) {
        match e.key().as_str() {
            "Escape" => {
                e.prevent_default();
                self.close_finder();
            }
            "ArrowDown" | "ArrowUp" => {
                let len = self.hits(false).len();
                if len == 0 {
                    return;
                }
                e.prevent_default();
                let current = self.finder_active.get_untracked();
                let next = if e.key() == "ArrowDown" {
                    (current + 1) % len
                } else {
                    (current + len - 1) % len
                };
                self.finder_active.set(next);
                if let Some(item) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id(&format!("finder-result-{next}")))
                {
                    item.scroll_into_view();
                }
            }
            "Enter"
                if e.target()
                    .and_then(|el| el.dyn_into::<web_sys::HtmlInputElement>().ok())
                    .is_some() =>
            {
                e.prevent_default();
                if let Some(hit) = self
                    .hits(false)
                    .into_iter()
                    .nth(self.finder_active.get_untracked())
                {
                    self.reveal(hit);
                }
            }
            "Tab" => trap_tab(e),
            _ => {}
        }
    }
    pub(super) fn selected_scope(self) -> Option<String> {
        let id = self.node.get_untracked();
        (self.branch_scope.get_untracked() && !id.is_empty()).then_some(id)
    }
    fn displayed_patch_scope(self) -> Option<String> {
        // Map selection can move independently of the scope fenced at preview time.
        if self.preview.with(Option::is_some) {
            return self.preview_scope.get();
        }
        self.branch_scope
            .get()
            .then(|| self.node.get())
            .filter(|id| !id.is_empty())
    }
    fn scope_title(self, id: &str) -> String {
        let (p, t) = (self.project.get(), self.tree.get());
        // A patch may rename the branch. Identify it by its saved name, not
        // by a prospective title that only exists in the preview.
        self.ws
            .with(|ws| {
                ws.as_ref()?
                    .tree(&p, &t)?
                    .nodes
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| n.title.clone())
            })
            .unwrap_or_else(|| id.to_owned())
    }
    pub(super) fn clear_preview(self) {
        // Typing in an unpreviewed draft must not rebuild the whole graph on every input.
        if self.preview.with_untracked(Option::is_some) {
            self.preview.set(None);
        }
        if self.preview_scope.with_untracked(Option::is_some) {
            self.preview_scope.set(None);
        }
        if self.checkpoint.with_untracked(Option::is_some) {
            self.checkpoint.set(None);
        }
    }
    fn set_scope(self, branch: bool) {
        if self.preview.with_untracked(|v| v.is_some()) || self.busy.get_untracked() {
            return;
        }
        self.branch_scope
            .set(branch && !self.node.get_untracked().is_empty());
        self.refresh_ai();
    }
    pub(super) fn lock_patch_scope(self, value: &mut Value, scope: Option<&str>) -> bool {
        let Some(obj) = value.as_object_mut() else {
            return false;
        };
        if !obj
            .get("base_revision")
            .is_some_and(|v| v.as_u64().is_some())
            || !obj
                .get("operations")
                .and_then(Value::as_array)
                .is_some_and(|ops| {
                    !ops.is_empty()
                        && ops.len() <= 100
                        && ops.iter().all(|v| {
                            matches!(
                                v.get("op").and_then(Value::as_str),
                                Some("add" | "update" | "move")
                            )
                        })
                })
        {
            self.error.set(self.label(W::Invalid).into());
            return false;
        }
        if let Some(value) = obj.get("scope_node_id") {
            if (value.is_null() && scope.is_some())
                || (!value.is_null() && (value.as_str().is_none() || value.as_str() != scope))
            {
                self.error.set(self.label(W::BadScope).into());
                return false;
            }
        }
        if let Some(scope) = scope {
            obj.insert("scope_node_id".into(), Value::String(scope.into()));
        } else {
            obj.remove("scope_node_id");
        }
        true
    }
    pub(super) fn refresh_ai(self) {
        match self.tab.get_untracked() {
            "checkpoints" => self.fetch_checkpoints(),
            "patch" => {}
            _ => self.export(),
        }
    }
    fn fetch_checkpoints(self) {
        let (p, t) = self.ids();
        if p.is_empty() || t.is_empty() {
            return;
        }
        self.checkpoints_loading.set(true);
        self.checkpoints.set(Vec::new());
        let transaction = self.export_seq.get_untracked().wrapping_add(1);
        self.export_seq.set(transaction);
        spawn_local(async move {
            let result = api::checkpoints(&p, &t).await;
            if self.export_seq.get_untracked() != transaction
                || self.tab.get_untracked() != "checkpoints"
            {
                return;
            }
            match result {
                Ok(items) => self.checkpoints.set(items),
                Err(err) => self.fail(err, W::Failed),
            }
            self.checkpoints_loading.set(false);
        });
    }
    fn open_checkpoint(self, id: String) {
        let Some(revision) = self.ws.with_untracked(|w| w.as_ref().map(|w| w.revision)) else {
            return;
        };
        if !self.begin() {
            return;
        }
        self.clear_preview();
        spawn_local(async move {
            match api::checkpoint_preview(&id, revision).await {
                Ok(preview) => {
                    self.checkpoint.set(Some((id, revision)));
                    self.folded.set(Vec::new());
                    self.zoom.set(0);
                    self.list.set(false);
                    self.preview.set(Some(preview));
                }
                Err(e) => self.fail(e, W::Failed),
            }
            self.busy.set(false);
        });
    }
    fn apply_checkpoint(self) {
        let Some((id, revision)) = self.checkpoint.get_untracked() else {
            return;
        };
        if !self.begin() {
            return;
        }
        spawn_local(async move {
            match api::checkpoint_restore(&id, revision).await {
                Ok(w) => {
                    self.clear_preview();
                    self.receive(w);
                    self.notify(W::Restored);
                    self.fetch_checkpoints();
                }
                Err(e) => self.fail(e, W::Failed),
            }
            self.busy.set(false);
        });
    }
}

use wasm_bindgen::JsCast;
#[component]
pub fn Finder(a: App) -> impl IntoView {
    view! { <div class="modal-backdrop">
        <section class="modal finder" role="dialog" aria-modal="true" aria-labelledby="finder-title" on:keydown=move|e|a.handle_finder_keys(e)>
            <div class="modal-top"><h2 id="finder-title">{move||a.s(W::Search)}</h2>
                <button class="icon-button" aria-label=move||a.s(W::Close) on:click=move|_|a.close_finder()><Icon name="close"/></button></div>
            <label class="finder-input"><Icon name="search"/><input type="search"
                autocomplete="off" maxlength="128" placeholder=move||a.s(W::SearchIn) aria-label=move||a.s(W::SearchIn)
                on:input=move|e|{a.finder_query.set(event_target_value(&e));a.finder_active.set(0);}/></label>
            <div class="finder-results">{move||{
                let hits=a.hits(true);
                if hits.is_empty(){return view!{<p class="quiet finder-empty">{move||a.s(W::SearchEmpty)}</p>}.into_any();}
                hits.into_iter().enumerate().map(|(i,hit)|{
                    let title=hit.title.clone();let path=hit.breadcrumb.join(" › ");
                    let icon=if hit.node_id.is_some(){"square-check"}else if hit.tree_id.is_some(){"git-branch"}else{"folder"};
                    view!{<button class="search-hit" class:active=move||a.finder_active.get()==i id=format!("finder-result-{i}")
                        on:click=move|_|a.reveal(hit.clone())><Icon name=icon/>
                        <span><strong>{title}</strong><small>{path}</small></span><Icon name="chevron-right"/></button>}
                }).collect_view().into_any()
            }}</div>
        </section>
    </div> }
}
#[component]
pub fn ScopeSelector(a: App) -> impl IntoView {
    let previewing = move || a.preview.with(Option::is_some);
    let label = move || {
        a.s(if previewing() {
            W::PreviewScope
        } else {
            W::Scope
        })
    };
    let scoped = move || a.displayed_patch_scope().is_some();
    view! { <label class="field scope-field">{label}
        <select aria-label=label prop:value=move||if scoped(){"branch"}else{"whole"}
            aria-describedby=move||(scoped() || previewing()).then_some("ai-scope-title")
            disabled=move||a.busy.get()||previewing()
            on:change=move|e|a.set_scope(event_target_value(&e)=="branch")>
            <option value="whole">{move||a.s(W::Whole)}</option>
            <option value="branch" disabled=move||!previewing()&&a.node.get().is_empty()>
                {move||a.s(if previewing(){W::PreviewBranch}else{W::Branch})}
            </option>
        </select>
        {move|| {
            // A whole-tree preview deserves the same explicit, saved identity as a branch.
            // Retain the existing branch lock even when the user inspects another card.
            let title = if let Some(id) = a.displayed_patch_scope() {
                Some(a.scope_title(&id))
            } else if previewing() {
                let (project,tree) = (a.project.get(),a.tree.get());
                a.ws.with(|ws| ws.as_ref()?.tree(&project,&tree).map(|t| t.title.clone()))
            } else { None };
            title.map(|name| view!{<small class="quiet scope-title" id="ai-scope-title" tabindex="-1">{name}</small>})
        }}
    </label> }
}
#[component]
pub fn CheckpointList(a: App) -> impl IntoView {
    view! { <div class="checkpoint-list">
        {move|| {
            let entries=a.checkpoints.get();
            if a.checkpoints_loading.get(){return view!{<p class="quiet">{move||a.s(W::Loading)}</p>}.into_any();}
            if entries.is_empty(){return view!{<p class="quiet">{move||a.s(W::CheckpointsEmpty)}</p>}.into_any();}
            entries.into_iter().map(|entry|{
                let id=entry.id;
                let active=id.clone();
                let revision=entry.revision;
                let branch=entry.node_id.is_some();
                let source=entry.created_at;
                let ts_display=move||{
                    let date=js_sys::Date::new(&wasm_bindgen::JsValue::from_str(&source));
                    let locale=match a.lang.get(){Lang::Ru=>"ru-RU",Lang::Uk=>"uk-UA",Lang::En=>"en-GB"};
                    date.to_locale_string(locale, &wasm_bindgen::JsValue::UNDEFINED).as_string().unwrap_or(source.clone())
                };
                view!{<div class="checkpoint" class:active=move||a.checkpoint.with(|current|current.as_ref().is_some_and(|(id,_)|id==&active))>
                    <strong>{entry.title}</strong>
                    <small>{move||a.s(if branch {W::CheckpointBranch} else {W::Whole})}" · "{move||a.s(W::Revision)}" "{revision}" · "{ts_display}</small>
                    <button class="secondary" disabled=move||a.busy.get() on:click=move|_|a.open_checkpoint(id.clone())><Icon name="history"/>{move||a.s(W::Preview)}</button>
                </div>}
            }).collect_view().into_any()
        }}
        <Show when=move||a.checkpoint.get().is_some()>
            {move||{
                let (id,_)=a.checkpoint.get()?;
                let (branch,title)=a.checkpoints.with(|items|items.iter().find(|item|item.id==id)
                    .map(|item|(item.node_id.is_some(),item.title.clone())))?;
                Some(view!{<p class="quiet checkpoint-target" id="checkpoint-restore-scope">
                    {move||a.s(W::RestoreScope)}": "{move||a.s(if branch{W::CheckpointBranch}else{W::Whole})}
                    " · "{title}
                </p>})
            }}
            <button class="primary" aria-describedby="checkpoint-restore-scope" disabled=move||a.busy.get() on:click=move|_|a.apply_checkpoint()><Icon name="undo-2"/>{move||a.s(W::Restore)}</button>
            {move||a.preview.get().map(|v|{
                let changes=match a.lang.get() {Lang::En if !v.changes_en.is_empty()=>v.changes_en, Lang::Uk if !v.changes_uk.is_empty()=>v.changes_uk, _=>v.changes};
                view!{<ul class="changes">{changes.into_iter().map(|line|view!{<li>{line}</li>}).collect_view()}</ul>}
            })}
        </Show>
    </div> }
}
