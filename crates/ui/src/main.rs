mod ai_preview;
mod api;
mod blank_map_menu;
mod branch_recipe;
mod branch_templates;
mod canvas;
mod card_relations;
mod codex_desktop;
mod comment_actions;
mod daily;
mod export_save;
mod icons;
mod language_picker;
mod locale;
mod model;
mod motion;
mod motion_receipt;
mod next_step;
mod node_menu;
mod project_actions;
mod project_links;
mod project_map;
mod search;
mod titlebar;
mod tree_export;
mod undo_shortcut;
mod update_control;
mod workspace_nav;
mod workspace_transfer;
use icons::Icon;
use leptos::prelude::*;
use locale::{Lang, Word as W, kind, status, text};
use model::{Node, Project, Tree, Workspace};
use node_menu::NodeMenu;
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{FormData, HtmlFormElement};

#[derive(Copy, Clone, PartialEq)]
enum Dialog {
    Project,
    Tree,
    RenameTree,
    Node,
    MapNode,
    EditNode,
    QuickChild,
    QuickChildFromCard,
}
impl Dialog {
    fn is_quick_child(self) -> bool {
        matches!(self, Self::QuickChild | Self::QuickChildFromCard)
    }
}
#[derive(Copy, Clone)]
struct App {
    ws: RwSignal<Option<Workspace>>,
    undo_runtime: StoredValue<undo_shortcut::Runtime>,
    busy: RwSignal<bool>,
    error: RwSignal<String>,
    notice: RwSignal<Option<W>>,
    notice_tick: RwSignal<u32>,
    project: RwSignal<String>,
    tree: RwSignal<String>,
    node: RwSignal<String>,
    lang: RwSignal<Lang>,
    dark: RwSignal<bool>,
    motion: RwSignal<motion::Preferences>,
    motion_open: RwSignal<bool>,
    side: RwSignal<bool>,
    finder: RwSignal<bool>,
    daily_open: RwSignal<bool>,
    project_map_open: RwSignal<bool>,
    transfer_open: RwSignal<bool>,
    template_scope: RwSignal<Option<branch_templates::Scope>>,
    finder_query: RwSignal<String>,
    finder_active: RwSignal<usize>,
    branch_scope: RwSignal<bool>,
    preview_scope: RwSignal<Option<String>>,
    checkpoint: RwSignal<Option<(String, u64)>>,
    checkpoints: RwSignal<Vec<api::Checkpoint>>,
    checkpoints_loading: RwSignal<bool>,
    list: RwSignal<bool>,
    zoom: RwSignal<i32>,
    folded: RwSignal<Vec<String>>,
    dialog: RwSignal<Option<Dialog>>,
    canvas_dialog: RwSignal<Option<canvas::NodeAction>>,
    branch_list: RwSignal<Option<branch_recipe::ListTarget>>,
    relations: RwSignal<Option<card_relations::Scope>>,
    project_action: RwSignal<Option<project_actions::Action>>,
    canvas_comment_focus: RwSignal<Option<String>>,
    ai: RwSignal<bool>,
    tab: RwSignal<&'static str>,
    exported: RwSignal<String>,
    patch: RwSignal<String>,
    preview: RwSignal<Option<api::Preview>>,
    export_seq: RwSignal<u32>,
}
fn setting(key: &str) -> Option<String> {
    web_sys::window()?
        .local_storage()
        .ok()
        .flatten()?
        .get_item(key)
        .ok()
        .flatten()
}
fn put_setting(key: &str, value: &str) {
    if let Some(store) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = store.set_item(key, value);
    }
}
impl App {
    fn new() -> Self {
        Self {
            ws: RwSignal::new(None),
            undo_runtime: StoredValue::new(undo_shortcut::Runtime::new()),
            busy: RwSignal::new(false),
            error: RwSignal::new(String::new()),
            notice: RwSignal::new(None),
            notice_tick: RwSignal::new(0),
            project: RwSignal::new(String::new()),
            tree: RwSignal::new(String::new()),
            node: RwSignal::new(String::new()),
            lang: RwSignal::new(Lang::parse(&setting("goosedesk.lang").unwrap_or_default())),
            dark: RwSignal::new(setting("goosedesk.theme").as_deref() == Some("dark")),
            motion: RwSignal::new(motion::Preferences::load()),
            motion_open: RwSignal::new(false),
            side: RwSignal::new(false),
            finder: RwSignal::new(false),
            daily_open: RwSignal::new(false),
            project_map_open: RwSignal::new(false),
            transfer_open: RwSignal::new(false),
            template_scope: RwSignal::new(None),
            finder_query: RwSignal::new(String::new()),
            finder_active: RwSignal::new(0),
            branch_scope: RwSignal::new(false),
            preview_scope: RwSignal::new(None),
            checkpoint: RwSignal::new(None),
            checkpoints: RwSignal::new(Vec::new()),
            checkpoints_loading: RwSignal::new(false),
            list: RwSignal::new(false),
            zoom: RwSignal::new(100),
            folded: RwSignal::new(Vec::new()),
            dialog: RwSignal::new(None),
            canvas_dialog: RwSignal::new(None),
            branch_list: RwSignal::new(None),
            relations: RwSignal::new(None),
            project_action: RwSignal::new(None),
            canvas_comment_focus: RwSignal::new(None),
            ai: RwSignal::new(false),
            tab: RwSignal::new("markdown"),
            exported: RwSignal::new(String::new()),
            patch: RwSignal::new(String::new()),
            preview: RwSignal::new(None),
            export_seq: RwSignal::new(0),
        }
    }
    fn s(&self, key: W) -> &'static str {
        text(self.lang.get(), key)
    }
    fn label(&self, key: W) -> &'static str {
        text(self.lang.get_untracked(), key)
    }
    fn ids(&self) -> (String, String) {
        (self.project.get_untracked(), self.tree.get_untracked())
    }
    fn tree_view(&self) -> Option<Tree> {
        let p = self.project.get();
        let t = self.tree.get();
        if let Some(v) = self.preview.get() {
            return v.workspace.tree(&p, &t).cloned();
        }
        self.ws.with(|w| w.as_ref()?.tree(&p, &t).cloned())
    }
    fn receive(&self, workspace: Workspace) {
        let initial = self.ws.with_untracked(|v| v.is_none());
        let p = if initial {
            setting("goosedesk.project").unwrap_or_default()
        } else {
            self.project.get_untracked()
        };
        let t = if initial {
            self.remembered_tree(&p)
        } else {
            self.tree.get_untracked()
        };
        let picked = workspace
            .projects
            .iter()
            .find(|entry| entry.id == p)
            .or(workspace.projects.first());
        let next_project = picked.map(|entry| entry.id.clone()).unwrap_or_default();
        let picked_tree = picked.and_then(|entry| {
            entry
                .trees
                .iter()
                .find(|entry| entry.id == t)
                .or(entry.trees.first())
        });
        let next_tree = picked_tree
            .map(|entry| entry.id.clone())
            .unwrap_or_default();
        let n = if initial {
            self.remembered_node(&next_project, &next_tree)
        } else {
            self.node.get_untracked()
        };
        self.node.set(n.clone());
        if !picked_tree.is_some_and(|tr| tr.nodes.iter().any(|entry| entry.id == n)) {
            self.node.set(String::new());
        }
        self.project.set(next_project);
        self.tree.set(next_tree);
        let revision = workspace.revision;
        self.ws.set(Some(workspace));
        self.remember_selection();
        undo_shortcut::refresh(*self, revision);
    }
    fn fail(&self, error: api::Error, when: W) {
        let start = self.label(if error.status == Some(409) {
            W::Conflict
        } else {
            when
        });
        self.error.set(if error.detail.is_empty() {
            start.into()
        } else {
            format!("{start}: {}", error.detail)
        });
    }
    fn begin(&self) -> bool {
        if self.busy.get_untracked() {
            return false;
        }
        self.busy.set(true);
        self.error.set(String::new());
        self.notice.set(None);
        true
    }
    fn load(self) {
        if !self.begin() {
            return;
        }
        spawn_local(async move {
            match api::load().await {
                Ok(workspace) => {
                    self.preview.set(None);
                    self.receive(workspace);
                    if self.ai.get_untracked() && self.tab.get_untracked() != "patch" {
                        self.export();
                    }
                }
                Err(error) => self.fail(error, W::Disconnected),
            }
            self.busy.set(false);
        });
    }
    fn save(self, workspace: Workspace, select: Option<(String, String, String)>) {
        self.save_with_focus(workspace, select, None);
    }
    fn save_with_focus(
        self,
        workspace: Workspace,
        select: Option<(String, String, String)>,
        return_focus: Option<String>,
    ) {
        self.save_with_layout(workspace, select, return_focus, None);
    }
    fn save_with_layout(
        self,
        workspace: Workspace,
        select: Option<(String, String, String)>,
        return_focus: Option<String>,
        placement: Option<canvas::InitialCardPlacement>,
    ) {
        if !self.begin() {
            return;
        }
        // Retain only the target identity. New cards or unrelated saves must not animate.
        let completed = select
            .as_ref()
            .filter(|(p, t, n)| {
                let was_open = self.ws.with_untracked(|v| {
                    v.as_ref()
                        .and_then(|w| w.tree(p, t))
                        .and_then(|tr| tr.nodes.iter().find(|x| &x.id == n))
                        .is_some_and(|x| x.status != "done")
                });
                was_open && motion_receipt::is_done(&workspace, p, t, n)
            })
            .cloned();
        spawn_local(async move {
            match api::save(workspace).await {
                Ok(saved) => {
                    if let Some(placement) = placement {
                        placement.store();
                    }
                    let quick_child = self
                        .dialog
                        .get_untracked()
                        .filter(|mode| mode.is_quick_child());
                    if let Some(mode) = quick_child {
                        let parent = self.node.get_untracked();
                        self.folded
                            .update(|folded| folded.retain(|id| id != &parent));
                        if mode == Dialog::QuickChild {
                            self.list.set(false);
                        }
                    }
                    let project_before = self.project.get_untracked();
                    if let Some((p, t, n)) = select {
                        self.project.set(p);
                        self.tree.set(t);
                        self.node.set(n);
                    }
                    let completed = completed
                        .as_ref()
                        .is_some_and(|(p, t, n)| motion_receipt::is_done(&saved, p, t, n));
                    self.receive(saved);
                    let is_project_action = self.project_action.get_untracked().is_some();
                    let project_switched =
                        is_project_action && project_before != self.project.get_untracked();
                    if project_switched {
                        project_actions::reset_scope(self);
                    }
                    if is_project_action {
                        project_actions::close_action(self);
                    } else if self.canvas_dialog.get_untracked().is_some() {
                        canvas::close_action(self);
                    } else if self.relations.get_untracked().is_some() {
                        focus_after_render("#relations-close");
                    } else {
                        self.close_dialog();
                    }
                    if quick_child == Some(Dialog::QuickChild) {
                        focus_after_render(".node.selected");
                    }
                    self.notify(if completed {
                        W::StatusCompleted
                    } else {
                        W::Saved
                    });
                    if !project_switched
                        && self.ai.get_untracked()
                        && self.tab.get_untracked() != "patch"
                    {
                        self.refresh_ai();
                    }
                }
                Err(error) => self.fail(error, W::Failed),
            }
            self.busy.set(false);
            if let Some(id) = return_focus {
                node_menu::focus_id(id);
            }
        });
    }
    fn pick_project(self, id: String) {
        if self.busy.get_untracked() {
            return;
        }
        self.clear_preview();
        let remembered = self.remembered_tree(&id);
        let tree = self
            .ws
            .with_untracked(|w| {
                w.as_ref()?
                    .projects
                    .iter()
                    .find(|p| p.id == id)?
                    .trees
                    .iter()
                    .find(|t| t.id == remembered)
                    .or(w
                        .as_ref()?
                        .projects
                        .iter()
                        .find(|p| p.id == id)?
                        .trees
                        .first())
                    .map(|t| t.id.clone())
            })
            .unwrap_or_default();
        self.restore_selection(id, tree);
        self.pick_end();
    }
    fn pick_tree(self, id: String) {
        if self.busy.get_untracked() {
            return;
        }
        self.clear_preview();
        self.restore_selection(self.project.get_untracked(), id);
        self.pick_end();
    }
    fn pick_end(self) {
        self.folded.set(Vec::new());
        self.branch_scope.set(false);
        self.zoom.set(100);
        self.patch.set(String::new());
        if self.ai.get_untracked() {
            self.refresh_ai();
        }
    }
    fn export(self) {
        let (p, t) = self.ids();
        let format = self.tab.get_untracked();
        if p.is_empty() || t.is_empty() || matches!(format, "patch" | "checkpoints") {
            return;
        }
        let transaction = self.export_seq.get_untracked().wrapping_add(1);
        self.export_seq.set(transaction);
        self.exported.set(String::new());
        let scope = self.selected_scope();
        spawn_local(async move {
            let result = api::export(&p, &t, format, scope.as_deref()).await;
            if self.export_seq.get_untracked() != transaction || self.tab.get_untracked() != format
            {
                return;
            }
            match result {
                Ok(output) => self.exported.set(output),
                Err(err) => self.fail(err, W::Failed),
            }
        });
    }
    fn choose_tab(self, tab: &'static str) {
        self.tab.set(tab);
        self.clear_preview();
        self.refresh_ai();
    }
    fn copy(self) {
        let data = self.exported.get_untracked();
        if data.is_empty() {
            return;
        }
        spawn_local(async move {
            if let Some(w) = web_sys::window() {
                if JsFuture::from(w.navigator().clipboard().write_text(&data))
                    .await
                    .is_ok()
                {
                    self.notify(W::Copied);
                } else {
                    self.error.set(self.label(W::Failed).into());
                }
            }
        });
    }
    fn download(self) {
        let data = self.exported.get_untracked();
        if data.is_empty() {
            return;
        }
        self.notice.set(None);
        let name = format!("GooseDesk-{}.md", self.tab.get_untracked());
        let lang = self.lang.get_untracked().code();
        spawn_local(async move {
            let result = match export_save::text(&data, "text/markdown;charset=utf-8") {
                Ok(blob) => export_save::save(&blob, &name, lang).await,
                Err(error) => Err(error),
            };
            export_save::report(self, result);
        });
    }
    fn baseline(self) {
        if self.branch_scope.get_untracked() || !self.begin() {
            return;
        }
        let (p, t) = self.ids();
        spawn_local(async move {
            match api::baseline(&p, &t).await {
                Ok(()) => {
                    match api::load().await {
                        Ok(w) => self.receive(w),
                        Err(e) => self.fail(e, W::Failed),
                    }
                    self.notify(W::Saved);
                    self.export();
                }
                Err(e) => self.fail(e, W::Failed),
            }
            self.busy.set(false);
        });
    }
    fn review(self, apply: bool) {
        if apply && self.preview.with_untracked(|p| p.is_none()) {
            return;
        }
        if !self.begin() {
            return;
        }
        let draft = self.patch.get_untracked();
        if draft.len() > 192_000 {
            self.error.set(self.label(W::Size).into());
            self.busy.set(false);
            return;
        }
        let cleaned = draft
            .trim()
            .strip_prefix("```json")
            .or_else(|| draft.trim().strip_prefix("```"))
            .unwrap_or(draft.trim())
            .trim()
            .trim_end_matches("```")
            .trim();
        let parsed = serde_json::from_str::<Value>(cleaned)
            .ok()
            .filter(|v| v.is_object());
        let Some(mut value) = parsed else {
            self.error.set(self.label(W::Invalid).into());
            self.busy.set(false);
            return;
        };
        let (p, t) = self.ids();
        if value.get("project_id").and_then(Value::as_str) != Some(p.as_str())
            || value.get("tree_id").and_then(Value::as_str) != Some(t.as_str())
        {
            self.error.set(
                match self.lang.get_untracked() {
                    Lang::Ru => "Правки подготовлены для другого проекта или дерева",
                    Lang::Uk => "Правки підготовлено для іншого проєкту чи дерева",
                    Lang::En => "The patch targets a different project or tree",
                }
                .into(),
            );
            self.busy.set(false);
            return;
        }
        // Refreshing an open preview must not retarget it to an inspected card.
        let expected = if self.preview.with_untracked(Option::is_some) {
            self.preview_scope.get_untracked()
        } else {
            self.selected_scope()
        };
        if !self.lock_patch_scope(&mut value, expected.as_deref()) {
            self.busy.set(false);
            return;
        }
        spawn_local(async move {
            if apply {
                match api::apply(&value).await {
                    Ok(w) => {
                        self.clear_preview();
                        self.patch.set(String::new());
                        self.receive(w);
                        self.notify(W::Applied);
                    }
                    Err(e) => self.fail(e, W::Failed),
                }
            } else {
                match api::preview(&value).await {
                    Ok(p) => {
                        self.checkpoint.set(None);
                        self.preview_scope.set(expected);
                        self.folded.set(Vec::new());
                        self.preview.set(Some(p));
                        self.zoom.set(0);
                        self.list.set(false);
                        focus_after_render("#ai-scope-title");
                    }
                    Err(e) => self.fail(e, W::Failed),
                }
            }
            self.busy.set(false);
        });
    }
    fn undo(self) -> bool {
        let Some(revision) = self.ws.with_untracked(|w| w.as_ref().map(|w| w.revision)) else {
            return false;
        };
        if self.preview.with_untracked(|p| p.is_some()) || !self.begin() {
            return false;
        }
        spawn_local(async move {
            match api::undo(revision).await {
                Ok(w) => {
                    self.clear_preview();
                    branch_recipe::before_undo(self, revision, &w);
                    self.undo_runtime
                        .get_value()
                        .state
                        .set(Some(api::UndoState {
                            revision: w.revision,
                            available: false,
                        }));
                    self.receive(w);
                    self.notify(W::Restored);
                    if self.ai.get_untracked() {
                        self.refresh_ai();
                    }
                }
                Err(e) => self.fail(e, W::Failed),
            }
            self.busy.set(false);
        });
        true
    }
    fn notify(self, key: W) {
        let tick = self.notice_tick.get_untracked().wrapping_add(1);
        self.notice_tick.set(tick);
        self.notice.set(Some(key));
        leptos::leptos_dom::helpers::set_timeout(
            move || {
                if self.notice_tick.get_untracked() == tick {
                    self.notice.set(None);
                }
            },
            std::time::Duration::from_millis(2500),
        );
    }
    fn choose_lang(self, lang: Lang) {
        self.lang.set(lang);
        put_setting("goosedesk.lang", lang.code());
        if let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = root.set_attribute("lang", lang.code());
        }
    }
    fn mobile_sidebar(self) -> bool {
        web_sys::window()
            .and_then(|w| w.inner_width().ok())
            .and_then(|w| w.as_f64())
            .is_some_and(|w| w <= 650.0)
    }
    fn sidebar_label(self) -> &'static str {
        self.s(if self.side.get() != self.mobile_sidebar() {
            W::Show
        } else {
            W::Hide
        })
    }
    fn open_dialog(self, mode: Dialog) {
        if mode.is_quick_child() {
            self.error.set(String::new());
        }
        self.dialog.set(Some(mode));
        focus_after_render(".modal input[name=title]");
    }
    fn close_dialog(self) {
        let dialog = self.dialog.get_untracked();
        if dialog == Some(Dialog::QuickChildFromCard) {
            self.dialog.set(None);
            let prefix = if self.list.get_untracked() {
                "list-node-"
            } else {
                "canvas-node-"
            };
            node_menu::focus_id(format!("{prefix}{}", self.node.get_untracked()));
            return;
        }
        let target = match dialog {
            Some(Dialog::Project) => ".rail-new",
            Some(Dialog::Tree) => ".tree-controls button:last-child",
            Some(Dialog::RenameTree) => ".tree-controls button:first-of-type",
            Some(Dialog::Node) => ".actions .primary",
            Some(Dialog::MapNode) => "#map-background",
            Some(Dialog::EditNode) => ".inspector-edit",
            Some(Dialog::QuickChild | Dialog::QuickChildFromCard) => ".quick-child-trigger",
            None => ".appbar button",
        };
        self.dialog.set(None);
        focus_after_render(target);
    }
    fn toggle_theme(self) {
        self.dark.update(|v| *v = !*v);
        put_setting(
            "goosedesk.theme",
            if self.dark.get_untracked() {
                "dark"
            } else {
                "light"
            },
        );
    }
}

#[component]
fn Desk() -> impl IntoView {
    let a = App::new();
    let transfer = workspace_transfer::Transfer::new(a);
    let has_workspace = Memo::new(move |_| a.ws.with(Option::is_some));
    a.choose_lang(a.lang.get_untracked());
    a.load();
    let _search_shortcut =
        leptos::leptos_dom::helpers::window_event_listener(leptos::ev::keydown, move |event| {
            undo_shortcut::dispatch(a, &event);
            if (event.ctrl_key() || event.meta_key())
                && (event.key().eq_ignore_ascii_case("k") || event.code() == "KeyK")
                && a.dialog.get_untracked().is_none()
                && a.canvas_dialog.get_untracked().is_none()
                && a.branch_list.get_untracked().is_none()
                && a.relations.get_untracked().is_none()
                && a.project_action.get_untracked().is_none()
                && !a.daily_open.get_untracked()
                && !a.transfer_open.get_untracked()
                && !a.motion_open.get_untracked()
                && a.template_scope.get_untracked().is_none()
                && web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| {
                        d.query_selector(".update-dialog,.window-confirm")
                            .ok()
                            .flatten()
                    })
                    .is_none()
            {
                event.prevent_default();
                a.open_finder();
            }
        });
    view! {
        <div class="desk" class:sidebar-hidden=move||a.side.get() data-theme=move||if a.dark.get() {"dark"} else {"light"}
            data-motion=move||a.motion.get().mode.token() data-motion-speed=move||a.motion.get().speed.token()
            data-motion-controls=move||a.motion.get().controls.to_string() data-motion-panels=move||a.motion.get().panels.to_string()
            data-motion-lines=move||a.motion.get().lines.to_string()>
            <aside class="sidebar" aria-label=move||a.s(W::Projects)>
                <div class="wordmark caption-brand"><img src="/logo.svg" alt=""/><span>"GooseDesk"</span></div>
                <button class="search search-trigger" aria-label=move||a.s(W::OpenSearch) aria-keyshortcuts="Control+K Meta+K" on:click=move|_|a.open_finder()>
                    <Icon name="search"/><span>{move||a.s(W::Search)}</span><kbd>"Ctrl K"</kbd></button>
                <daily::Trigger a/>
                <project_map::Trigger a/>
                <div class="rail-heading"><span>{move||a.s(W::Projects)}</span></div>
                <project_actions::Rail a/>
                <button class="rail-new" disabled=move||a.ws.get().is_none() on:click=move|_|a.open_dialog(Dialog::Project)><Icon name="plus"/>{move||a.s(W::NewProject)}</button>
                <div class="rail-bottom"><workspace_transfer::TransferTrigger transfer/><update_control::UpdateControl a/><language_picker::LanguagePicker a/></div>
            </aside>
            <main class="body">
                <titlebar::Titlebar a/>
                <Show when=move|| !a.error.get().is_empty()>
                    <div class="error" role="alert"><span>{move||a.error.get()}</span><button class="secondary" on:click=move|_|a.load()>{move||a.s(W::Retry)}</button><button class="icon-button" aria-label=move||a.s(W::Close) on:click=move|_|a.error.set(String::new())><Icon name="close"/></button></div>
                </Show>
                {move||{
                    if !has_workspace.get() {
                        return view!{<section class="empty"><h1>"GooseDesk"</h1><p>{move||if a.busy.get(){a.s(W::Loading)}else{a.s(W::Disconnected)}}</p></section>}.into_any();
                    }
                    if a.project_map_open.get() {
                        return view!{<project_map::Constellation a/>}.into_any();
                    }
                    let p=a.project.get();
                    let project=a.ws.with(|w|w.as_ref()?.projects.iter().find(|row|row.id==p).cloned());
                    match project {
                        Some(project)=>view!{<ProjectView a project/>}.into_any(),
                        None=>view!{<section class="empty"><h1>{move||a.s(W::Start)}</h1><p>{move||a.s(W::EmptyProjects)}</p><button class="primary empty-new-project" on:click=move|_|a.open_dialog(Dialog::Project)><Icon name="plus"/>{move||a.s(W::NewProject)}</button></section>}.into_any(),
                    }
                }}
            </main>
            <Show when=move||a.dialog.get().is_some_and(|d|!d.is_quick_child())><DialogView a/></Show>
            <Show when=move||a.dialog.get().is_some_and(Dialog::is_quick_child)><daily::QuickChild a/></Show>
            <Show when=move||a.daily_open.get()><daily::DailyDialog a/></Show>
            <Show when=move||a.canvas_dialog.get().is_some()><canvas::ActionDialog a/></Show>
            <Show when=move||a.branch_list.get().is_some()><branch_recipe::BranchListDialog a/></Show>
            <Show when=move||a.project_action.get().is_some()><project_actions::ActionDialog a/></Show>
            <Show when=move||a.finder.get()><workspace_nav::Finder a/></Show>
            <Show when=move||a.relations.get().is_some()><card_relations::Dialog a/></Show>
            <Show when=move||a.template_scope.with(Option::is_some)><branch_templates::TemplateDialog a/></Show>
            <workspace_transfer::TransferDialog transfer/>
            <Show when=move||a.motion_open.get()><motion::Settings a/></Show>
        </div>
    }
}

fn focus_after_render(selector: &'static str) {
    if let Some(window) = web_sys::window() {
        let run = wasm_bindgen::closure::Closure::once_into_js(move || {
            if let Some(el) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.query_selector(selector).ok().flatten())
                .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = el.focus();
            }
        });
        let _ = window.request_animation_frame(run.unchecked_ref());
    }
}

fn trap_tab(event: web_sys::KeyboardEvent) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(modal) = document.query_selector(".modal").ok().flatten() else {
        return;
    };
    let Ok(focusables) = modal.query_selector_all(
        r#"button:not(:disabled),input:not(:disabled),select:not(:disabled),textarea:not(:disabled),a[href]:not([tabindex="-1"])"#,
    ) else {
        return;
    };
    if focusables.length() == 0 {
        event.prevent_default();
        return;
    }
    let get = |index| {
        focusables
            .item(index)
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
    };
    let (Some(first), Some(last)) = (get(0), get(focusables.length() - 1)) else {
        return;
    };
    let active = document.active_element();
    if active.as_ref().is_none_or(|el| !modal.contains(Some(el))) {
        event.prevent_default();
        let _ = first.focus();
        return;
    }
    if event.shift_key() && active.as_ref().is_some_and(|e| e == &*first) {
        event.prevent_default();
        let _ = last.focus();
    } else if !event.shift_key() && active.as_ref().is_some_and(|e| e == &*last) {
        event.prevent_default();
        let _ = first.focus();
    }
}
fn main() {
    leptos::mount::mount_to_body(Desk);
}

#[component]
fn ProjectView(a: App, project: Project) -> impl IntoView {
    let title = project.title;
    let trees = project.trees;
    view! {
        <section class="project-head">
            <div class="project-heading"><h1>{title}</h1><button class="icon-button" aria-label=move||a.s(W::RenameProject) title=move||a.s(W::RenameProject) disabled=move||a.busy.get()||a.preview.get().is_some() on:click=move|_|project_actions::open_action(a,a.project.get_untracked(),project_actions::Mode::Rename,true)><Icon name="pencil"/></button></div>
            <div class="actions">
                <button class="secondary" aria-expanded=move||a.ai.get().to_string() disabled=move||a.tree.get().is_empty()||a.busy.get()
                    on:click=move|_|{ if a.ai.get_untracked(){a.clear_preview();a.ai.set(false);}else{a.ai.set(true);a.refresh_ai();} }><Icon name="clipboard-copy"/>{move||a.s(W::Ai)}</button>
                <button class="primary" disabled=move||a.tree.get().is_empty()||a.busy.get()||a.preview.get().is_some() on:click=move|_|a.open_dialog(Dialog::Node)><Icon name="plus"/>{move||a.s(W::NewNode)}</button>
            </div>
        </section>
        <div class="tree-tabs">
            <div class="tree-controls"><Icon name="git-branch"/><select aria-label=move||a.s(W::Tree) prop:value=move||a.tree.get() on:change=move|e|a.pick_tree(event_target_value(&e))>
                {trees.into_iter().map(|t|view!{<option value=t.id>{t.title}</option>}).collect_view()}
            </select>
            <button class="icon-button" title=move||a.s(W::RenameTree) aria-label=move||a.s(W::RenameTree) disabled=move||a.tree.get().is_empty()||a.busy.get()||a.preview.get().is_some() on:click=move|_|a.open_dialog(Dialog::RenameTree)><Icon name="pencil"/></button>
            <button class="icon-button" title=move||a.s(W::NewTree) aria-label=move||a.s(W::NewTree) disabled=move||a.busy.get()||a.preview.get().is_some() on:click=move|_|a.open_dialog(Dialog::Tree)><Icon name="plus"/></button>
            </div>
            <div class="view-tabs">
                <branch_templates::ShelfButton a/>
                <tree_export::TreeExport a/>
                <button class:current=move||!a.list.get() aria-pressed=move||(!a.list.get()).to_string() on:click=move|_|a.list.set(false)><Icon name="network"/>{move||a.s(W::Map)}</button>
                <button class:current=move||a.list.get() aria-pressed=move||a.list.get().to_string() on:click=move|_|a.list.set(true)><Icon name="list-tree"/>{move||a.s(W::List)}</button>
            </div>
        </div>
        <Show when=move||a.preview.get().is_some()>
            <div class="preview-banner" role="status"><Icon name="history"/><span><strong>{move||a.s(if a.checkpoint.get().is_some(){W::ReviewCheckpoint}else{W::Review})}</strong>" · "{move||a.s(W::NotSaved)}</span>
                <button class="secondary" disabled=move||a.busy.get() on:click=move|_|{
                    let patch_review = a.checkpoint.get_untracked().is_none();
                    a.clear_preview();
                    if patch_review { focus_after_render("#patch-preview-trigger"); }
                }>{move||a.s(W::Cancel)}</button></div>
        </Show>
        <div class="content" class:has-ai=move||a.ai.get()>
            <div class="workspace">
                {move||{
                    let tree=a.tree_view();
                    match tree {
                        Some(mut tree) if !tree.nodes.is_empty() => {
                            tree.mark_frozen_for_display();
                            if a.list.get(){view!{<List a tree/>}.into_any()}else{
                            let folded=a.folded.get();
                            let parents=tree.nodes.iter().filter_map(|n|n.parent_id.clone()).collect::<std::collections::HashSet<_>>();
                            model::hide_folded(&mut tree, &folded);
                            view!{<canvas::Graph a tree parents/>}.into_any()
                            }
                        },
                        Some(_) if !a.list.get() => view!{<blank_map_menu::EmptyMap a/>}.into_any(),
                        Some(_) => view!{<section class="empty mini"><Icon name="git-branch"/><p>{move||a.s(W::EmptyTree)}</p><button class="primary" on:click=move|_|a.open_dialog(Dialog::Node)><Icon name="plus"/>{move||a.s(W::NewNode)}</button></section>}.into_any(),
                        None => view!{<section class="empty mini"><button class="primary" on:click=move|_|a.open_dialog(Dialog::Tree)><Icon name="plus"/>{move||a.s(W::NewTree)}</button></section>}.into_any()
                    }
                }}
                <Inspector a/>
            </div>
            <Show when=move||a.ai.get()><AiDrawer a/></Show>
        </div>
    }
}
#[component]
fn List(a: App, tree: Tree) -> impl IntoView {
    let (mut positions, _, _) = model::graph(&tree.nodes);
    positions.sort_by_key(|p| (p.y, p.x));
    let menu = node_menu::NodeMenuState::new(a);
    view! {<section class="node-list" aria-label=move||a.s(W::List)>
        {positions.into_iter().map(|p|{
            let id=p.node.id;
            let active=id.clone();
            let changed=id.clone();
            let node=StoredValue::new(id);
            let status_value=p.node.status.clone();
            view!{<button class="list-node" id=format!("list-node-{}",node.get_value()) style=format!("--indent:{}px",(p.x-310).clamp(0,1692)/282*19)
                aria-haspopup=move||menu.enabled().then_some("menu")
                aria-expanded=move||menu.enabled().then(||node.with_value(|id|menu.is_open(id)).to_string())
                class:selected=move||a.node.with(|s|*s==active)
                class:affected=move||a.preview.with(|v|v.as_ref().is_some_and(|c|c.affected_node_ids.iter().any(|x|*x==changed)))
                on:contextmenu=move|e|menu.pointer(node.get_value(),e)
                on:keydown=move|e|menu.keyboard(node.get_value(),e)
                on:click=move|_|a.choose_node(node.get_value())>
                <Icon name=if p.node.kind=="task"{icons::task_icon(&status_value)}else{"git-branch"}/><strong>{p.node.title}</strong>
                <small data-status=p.node.status>{move||status(a.lang.get(),&status_value)}</small></button>}
        }).collect_view()}
        <NodeMenu state=menu/>
    </section>}
}
#[component]
fn Inspector(a: App) -> impl IntoView {
    view! { <section class="inspector">
        {move||{
            let chosen=a.node.get();
            let tree=a.tree_view();
            let node=tree.as_ref().and_then(|t|t.nodes.iter().find(|n| n.id==chosen).cloned());
            match node.zip(tree.as_ref()) {
                Some((node,tree))=> {
                    let kind_code=node.kind;
                    let frozen=tree.frozen_ids().contains(node.id.as_str());
                    let inherited=frozen && node.status!="frozen";
                    let status_code=if frozen {"frozen".into()} else {node.status};
                    let status_color=status_code.clone();
                    let target=next_step::linked_step(tree,&node.id).map(|n|(n.id.clone(),n.title.clone()));
                    view!{
                        <div class="selected-detail"><small class="quiet">{move||a.s(W::Selected)}</small><h2>{node.title}</h2>
                            <div class="detail-state"><span>{move||kind(a.lang.get(), &kind_code)}</span><small data-status=status_color>{move||status(a.lang.get(),&status_code)}</small></div>
                            {inherited.then(||view!{<small class="quiet frozen-branch-hint">{move||a.s(W::FrozenByParent)}</small>})}
                            <card_relations::ProjectBadge a project_id=node.linked_project_id.clone()/>
                        </div>
                        <div class="selected-next">
                            {(!frozen).then(||view!{<next_step::NextStep a source=node.id.clone() target manual=node.next_step/>})}
                        <span class="inspector-note">{node.notes}</span><canvas::Comments a node_id=node.id comments=node.comments/></div>
                        <div class="inspector-node-actions">
                            <button class="secondary quick-child-trigger" disabled=move||a.preview.get().is_some()||a.busy.get()
                                title=move||a.s(W::QuickChild) aria-label=move||a.s(W::QuickChild)
                                on:click=move|_|a.open_dialog(Dialog::QuickChild)><Icon name="plus"/><span>{move||a.s(W::QuickChildShort)}</span></button>
                            <button id="inspector-edit" class="secondary inspector-edit" disabled=move||a.preview.get().is_some()||a.busy.get()
                                on:click=move|_|a.open_dialog(Dialog::EditNode)><Icon name="pencil"/>{move||a.s(W::Edit)}</button>
                        </div>
                    }.into_any()
                },
                None=>view!{<p class="quiet">{move||a.s(W::SelectNode)}</p>}.into_any()
            }
        }}
    </section>}
}
#[component]
fn AiDrawer(a: App) -> impl IntoView {
    view! {
        <aside class="ai" aria-label=move||a.s(W::Ai)>
            <div class="ai-heading"><Icon name="file-text"/><h2>{move||a.s(W::Ai)}</h2><button class="icon-button" aria-label=move||a.s(W::Close) on:click=move|_|{a.clear_preview();a.ai.set(false);} disabled=move||a.busy.get()><Icon name="close"/></button></div>
            <div class="ai-tabs">
                { [("markdown",None),("prompt",Some(W::Prompt)),("changes",Some(W::Changes)),("patch",Some(W::Patch)),("checkpoints",Some(W::Checkpoints))].into_iter().map(|(id,label)|view!{
                    <button class:current=move||a.tab.get()==id disabled=move||a.busy.get()
                        on:click=move|_|a.choose_tab(id)>{move||label.map(|l|a.s(l)).unwrap_or("Markdown")}</button>
                }).collect_view() }
            </div>
            <Show when=move||a.tab.get()!="checkpoints"><workspace_nav::ScopeSelector a/></Show>
            {move||if a.tab.get()=="checkpoints" {
                view!{<workspace_nav::CheckpointList a/>}.into_any()
            } else if a.tab.get()=="patch" {
                view!{
                    <ai_preview::PreviewChanges a/>
                    <details class="patch-source" class:reviewed=move||a.preview.with(Option::is_some)
                        prop:open=move||a.preview.with(Option::is_none)>
                        <summary>{move||a.s(W::PatchSource)}</summary>
                        <label class="field quiet">{move||a.s(W::Paste)}
                            <textarea class="patch-input" spellcheck="false" prop:value=move||a.patch.get()
                                maxlength="192000" disabled=move||a.busy.get() on:input=move|e|{a.clear_preview();a.patch.set(event_target_value(&e));}></textarea>
                        </label>
                    </details>
                    <div class="ai-buttons">
                        <button id="patch-preview-trigger" class="secondary" disabled=move||a.busy.get()||a.patch.with(|s|s.trim().is_empty()) on:click=move|_|a.review(false)>{move||a.s(W::Preview)}</button>
                        <button class="primary" disabled=move||a.busy.get()||a.preview.get().is_none() on:click=move|_|a.review(true)>{move||a.s(W::Apply)}</button>
                    </div>
                }.into_any()
            } else {
                view!{
                    <pre class="exported" tabindex="0">{move||a.exported.get()}</pre>
                    <div class="ai-buttons">
                        <button class="primary" disabled=move||a.exported.with(|s|s.is_empty()) on:click=move|_|a.copy()><Icon name="clipboard-copy"/>{move||a.s(W::Copy)}</button>
                        <button class="secondary" disabled=move||a.exported.with(|s|s.is_empty()) on:click=move|_|a.download()><Icon name="download"/>{move||a.s(W::Download)}</button>
                    </div>
                    <Show when=move||a.tab.get()=="changes">
                        <Show when=move||a.branch_scope.get()>
                            <p class="quiet">{move||a.s(W::BaselineWholeTreeOnly)}</p>
                        </Show>
                        <button class="secondary" disabled=move||a.busy.get()||a.branch_scope.get()
                            on:click=move|_|a.baseline()>{move||a.s(W::Baseline)}</button>
                    </Show>
                }.into_any()
            }}
        </aside>
    }
}
fn dialog_title(dialog: Dialog) -> W {
    match dialog {
        Dialog::Project => W::NewProject,
        Dialog::Tree => W::NewTree,
        Dialog::RenameTree => W::RenameTree,
        Dialog::Node => W::NewNode,
        Dialog::MapNode => W::CreateMapNode,
        Dialog::EditNode => W::Edit,
        Dialog::QuickChild | Dialog::QuickChildFromCard => W::QuickChild,
    }
}
fn submit(a: App, dialog: Dialog, event: web_sys::SubmitEvent) {
    event.prevent_default();
    if a.busy.get_untracked() || a.preview.get_untracked().is_some() {
        return;
    }
    let Some(form) = event
        .target()
        .and_then(|target| target.dyn_into::<HtmlFormElement>().ok())
    else {
        return;
    };
    let Ok(data) = FormData::new_with_form(&form) else {
        return;
    };
    let get = |key: &str| data.get(key).as_string().unwrap_or_default();
    let title = get("title").trim().to_owned();
    if title.is_empty() || title.chars().count() > 160 {
        a.error.set(a.label(W::Failed).into());
        return;
    }
    let Some(mut w) = a.ws.get_untracked() else {
        return;
    };
    let (p, t) = a.ids();
    let n = a.node.get_untracked();
    let tree = |title: String| Tree {
        id: model::id(),
        title,
        nodes: Vec::new(),
        links: Vec::new(),
    };
    let select = match dialog {
        Dialog::QuickChild | Dialog::QuickChildFromCard => return,
        Dialog::Project => {
            let tr = tree(a.label(W::DefaultTree).into());
            let key = tr.id.clone();
            let new = Project {
                id: model::id(),
                title,
                trees: vec![tr],
            };
            let pid = new.id.clone();
            w.projects.push(new);
            Some((pid, key, String::new()))
        }
        Dialog::Tree => {
            let Some(proj) = w.projects.iter_mut().find(|x| x.id == p) else {
                return;
            };
            let tr = tree(title);
            let key = tr.id.clone();
            proj.trees.push(tr);
            Some((p, key, String::new()))
        }
        Dialog::RenameTree => {
            let Some(tr) = w.tree_mut(&p, &t) else { return };
            tr.title = title;
            None
        }
        Dialog::Node | Dialog::MapNode | Dialog::EditNode => {
            let Some(tr) = w.tree_mut(&p, &t) else { return };
            let parent = get("parent");
            let id = if matches!(dialog, Dialog::Node | Dialog::MapNode) {
                model::id()
            } else {
                n
            };
            if !parent.is_empty()
                && (!tr.nodes.iter().any(|v| v.id == parent) || !tr.can_parent(&id, &parent))
            {
                a.error.set(a.label(W::Failed).into());
                return;
            }
            let node = Node {
                id: id.clone(),
                parent_id: if parent.is_empty() {
                    None
                } else {
                    Some(parent)
                },
                title,
                kind: get("kind"),
                status: get("status"),
                notes: get("notes"),
                next_step: get("next_step"),
                linked_project_id: tr
                    .nodes
                    .iter()
                    .find(|old| old.id == id)
                    .and_then(|old| old.linked_project_id.clone()),
                comments: tr
                    .nodes
                    .iter()
                    .find(|old| old.id == id)
                    .map(|old| old.comments.clone())
                    .unwrap_or_default(),
            };
            match dialog {
                Dialog::EditNode => {
                    let Some(old) = tr.nodes.iter_mut().find(|j| j.id == id) else {
                        return;
                    };
                    let promoted_parent = node
                        .parent_id
                        .clone()
                        .filter(|p| old.parent_id.as_ref() != Some(p));
                    *old = node;
                    if let Some(parent) = promoted_parent {
                        tr.remove_link_covered_by_parent(&parent, &id);
                    }
                }
                _ => tr.nodes.push(node),
            }
            Some((p, t, id))
        }
    };
    a.save(w, select);
}
#[component]
fn DialogView(a: App) -> impl IntoView {
    {
        move || {
            a.dialog.get().map(|mode|{
        let (p,t)=a.ids();
        let n=a.node.get_untracked();
        let workspace=a.ws.get_untracked().unwrap_or_default();
        let current=workspace.tree(&p,&t);
        let original=current.and_then(|tr|tr.nodes.iter().find(|row|row.id==n));
        let is_node=matches!(mode,Dialog::Node|Dialog::MapNode|Dialog::EditNode);
        let old=if mode==Dialog::EditNode{original.cloned()}else{None};
        let initial=match mode{
            Dialog::RenameTree=>current.map(|v|v.title.clone()).unwrap_or_default(),
            Dialog::EditNode=>old.as_ref().map(|n|n.title.clone()).unwrap_or_default(),
            _=>String::new(),
        };
        let parent=match mode{Dialog::Node=>n.clone(),Dialog::EditNode=>old.as_ref().and_then(|v|v.parent_id.clone()).unwrap_or_default(),_=>String::new()};
        let nodes=current.map(|tr|tr.nodes.iter().filter(|row|matches!(mode,Dialog::Node|Dialog::MapNode)||tr.can_parent(&n,&row.id)).cloned().collect::<Vec<_>>()).unwrap_or_default();
        let kind_value=old.as_ref().map(|v|v.kind.clone()).unwrap_or_else(||if parent.is_empty(){"idea".into()}else{"task".into()});
        let status_value=old.as_ref().map(|v|v.status.clone()).unwrap_or_else(||"todo".into());
        let notes=old.as_ref().map(|v|v.notes.clone()).unwrap_or_default();
        let next=old.map(|v|v.next_step).unwrap_or_default();
        view!{
            <div class="modal-backdrop">
                <section class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title"
                    on:keydown=move|e|{
                        if e.key()=="Escape"&&!a.busy.get_untracked(){a.close_dialog();}
                        if e.key()=="Tab" { trap_tab(e); }
                    }>
                    <div class="modal-top"><h2 id="modal-title">{move||a.s(dialog_title(mode))}</h2>
                        <button class="icon-button" disabled=move||a.busy.get() aria-label=move||a.s(W::Close) on:click=move|_|a.close_dialog()><Icon name="close"/></button></div>
                    <form on:submit=move|event|submit(a,mode,event)>
                        <label class="field">{move||a.s(W::Title)}<input name="title" value=initial required maxlength="160" autofocus/></label>
                        {is_node.then(move||view!{
                            <div class="pair">
                                <label class="field">{move||a.s(W::Kind)}<select name="kind">
                                    {["idea","milestone","task"].into_iter().map(|v|view!{<option value=v selected=v==kind_value>{move||kind(a.lang.get(),v)}</option>}).collect_view()}
                                </select></label>
                                <label class="field">{move||a.s(W::Status)}<select name="status">
                                    {node_menu::NODE_STATUSES.into_iter().map(|v|view!{<option value=v selected=v==status_value>{move||status(a.lang.get(),v)}</option>}).collect_view()}
                                </select></label>
                            </div>
                            <label class="field">{move||a.s(W::Parent)}<select name="parent">
                                <option value="" selected=parent.is_empty()>{move||a.s(W::Root)}</option>
                                {nodes.into_iter().map(|r|{let chosen=r.id==parent;view!{<option value=r.id selected=chosen>{r.title}</option>}}).collect_view()}
                            </select></label>
                            <label class="field">{move||a.s(W::NextNote)}<input name="next_step" value=next maxlength="1000"/></label>
                            <label class="field">{move||a.s(W::Notes)}<textarea name="notes" rows="4" maxlength="16000" prop:value=notes></textarea></label>
                        })}
                        <div class="modal-actions"><button class="secondary" type="button" disabled=move||a.busy.get() on:click=move|_|a.close_dialog()>{move||a.s(W::Cancel)}</button>
                            <button class="primary" type="submit" disabled=move||a.busy.get()>{move||a.s(W::Save)}</button></div>
                    </form>
                </section>
            </div>
        }
    })
        }
    }
}
