mod api;
mod icons;
mod locale;
mod model;
mod search;
mod workspace_nav;
use icons::Icon;
use leptos::prelude::*;
use locale::{Lang, Word as W, kind, status, text};
use model::{Node, Project, Tree, Workspace};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Blob, BlobPropertyBag, FormData, HtmlAnchorElement, HtmlFormElement, Url};

#[derive(Copy, Clone, PartialEq)]
enum Dialog {
    Project,
    RenameProject,
    Tree,
    RenameTree,
    Node,
    EditNode,
}
#[derive(Copy, Clone)]
struct App {
    ws: RwSignal<Option<Workspace>>,
    busy: RwSignal<bool>,
    error: RwSignal<String>,
    notice: RwSignal<String>,
    project: RwSignal<String>,
    tree: RwSignal<String>,
    node: RwSignal<String>,
    lang: RwSignal<Lang>,
    dark: RwSignal<bool>,
    side: RwSignal<bool>,
    finder: RwSignal<bool>,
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
            busy: RwSignal::new(false),
            error: RwSignal::new(String::new()),
            notice: RwSignal::new(String::new()),
            project: RwSignal::new(String::new()),
            tree: RwSignal::new(String::new()),
            node: RwSignal::new(String::new()),
            lang: RwSignal::new(Lang::parse(&setting("goosedesk.lang").unwrap_or_default())),
            dark: RwSignal::new(setting("goosedesk.theme").as_deref() == Some("dark")),
            side: RwSignal::new(false),
            finder: RwSignal::new(false),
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
        self.ws.set(Some(workspace));
        self.remember_selection();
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
        self.notice.set(String::new());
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
        if !self.begin() {
            return;
        }
        spawn_local(async move {
            match api::save(workspace).await {
                Ok(saved) => {
                    if let Some((p, t, n)) = select {
                        self.project.set(p);
                        self.tree.set(t);
                        self.node.set(n);
                    }
                    self.receive(saved);
                    self.close_dialog();
                    self.notice.set(self.label(W::Saved).into());
                    if self.ai.get_untracked() && self.tab.get_untracked() != "patch" {
                        self.export();
                    }
                }
                Err(error) => self.fail(error, W::Failed),
            }
            self.busy.set(false);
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
                    self.notice.set(self.label(W::Copied).into());
                } else {
                    self.error.set(self.label(W::Failed).into());
                }
            }
        });
    }
    fn download(self) {
        let data = self.exported.get_untracked();
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(&data));
        let options = BlobPropertyBag::new();
        options.set_type("text/markdown;charset=utf-8");
        if let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &options) {
            if let Ok(url) = Url::create_object_url_with_blob(&blob) {
                if let Ok(anchor) = doc
                    .create_element("a")
                    .and_then(|e| e.dyn_into::<HtmlAnchorElement>().map_err(Into::into))
                {
                    anchor.set_href(&url);
                    anchor.set_download(&format!("GooseDesk-{}.md", self.tab.get_untracked()));
                    anchor.click();
                }
                let _ = Url::revoke_object_url(&url);
            }
        }
    }
    fn baseline(self) {
        if !self.begin() {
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
                    self.notice.set(self.label(W::Saved).into());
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
        let expected = if apply {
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
                        self.notice.set(self.label(W::Applied).into());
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
                    }
                    Err(e) => self.fail(e, W::Failed),
                }
            }
            self.busy.set(false);
        });
    }
    fn undo(self) {
        let Some(revision) = self.ws.with_untracked(|w| w.as_ref().map(|w| w.revision)) else {
            return;
        };
        if !self.begin() {
            return;
        }
        spawn_local(async move {
            match api::undo(revision).await {
                Ok(w) => {
                    self.preview.set(None);
                    self.receive(w);
                    self.notice.set(self.label(W::Restored).into());
                    if self.ai.get_untracked() && self.tab.get_untracked() != "patch" {
                        self.export();
                    }
                }
                Err(e) => self.fail(e, W::Failed),
            }
            self.busy.set(false);
        });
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
        self.dialog.set(Some(mode));
        focus_after_render(".modal input[name=title]");
    }
    fn close_dialog(self) {
        let target = match self.dialog.get_untracked() {
            Some(Dialog::Project) => ".rail-new",
            Some(Dialog::RenameProject) => ".project-heading button",
            Some(Dialog::Tree) => ".tree-controls button:last-child",
            Some(Dialog::RenameTree) => ".tree-controls button:first-of-type",
            Some(Dialog::Node) => ".actions .primary",
            Some(Dialog::EditNode) => ".inspector button",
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
    a.choose_lang(a.lang.get_untracked());
    a.load();
    let _search_shortcut =
        leptos::leptos_dom::helpers::window_event_listener(leptos::ev::keydown, move |event| {
            if (event.ctrl_key() || event.meta_key())
                && (event.key().eq_ignore_ascii_case("k") || event.code() == "KeyK")
                && a.dialog.get_untracked().is_none()
            {
                event.prevent_default();
                a.open_finder();
            }
        });
    view! {
        <div class="desk" class:sidebar-hidden=move||a.side.get() data-theme=move||if a.dark.get() {"dark"} else {"light"}>
            <aside class="sidebar" aria-label=move||a.s(W::Projects)>
                <div class="wordmark"><img src="/logo.svg" alt=""/><span>"GooseDesk"</span></div>
                <div class="quiet sidebar-subtitle">{move||a.s(W::Personal)}</div>
                <button class="search search-trigger" aria-label=move||a.s(W::OpenSearch) aria-keyshortcuts="Control+K Meta+K" on:click=move|_|a.open_finder()>
                    <Icon name="search"/><span>{move||a.s(W::Search)}</span><kbd>"Ctrl K"</kbd></button>
                <div class="rail-heading"><span>{move||a.s(W::Projects)}</span><button class="icon-button" title=move||a.s(W::NewProject) aria-label=move||a.s(W::NewProject)
                    disabled=move||a.ws.get().is_none() on:click=move|_|a.open_dialog(Dialog::Project)><Icon name="plus"/></button></div>
                <nav class="project-links">{move||{
                    let current=a.project.get();
                    let projects=a.ws.with(|w|w.as_ref().map(|w| w.projects.clone())).unwrap_or_default();
                    projects.into_iter().map(|p|{
                        let active=p.id==current;
                        let total=p.trees.len();
                        let id=p.id;
                        view!{<button class="project-link" class:active=active aria-current=if active {"page"}else{"false"} on:click=move|_|a.pick_project(id.clone())>
                            <Icon name="folder"/><span>{p.title}</span><small>{total}</small></button>}
                    }).collect_view()
                }}</nav>
                <button class="rail-new" disabled=move||a.ws.get().is_none() on:click=move|_|a.open_dialog(Dialog::Project)><Icon name="plus"/>{move||a.s(W::NewProject)}</button>
                <div class="rail-bottom"><a class="update-link" href="https://github.com/goosevv/GooseDesk/releases/latest" target="_blank" rel="noopener noreferrer" title=move||a.s(W::UpdateHelp)><Icon name="download"/><span>{move||a.s(W::Update)}</span><small>{concat!("v", env!("CARGO_PKG_VERSION"))}</small></a><div class="language-rail"><Icon name="globe"/><select aria-label=move||a.s(W::Language) prop:value=move||a.lang.get().code() on:change=move|e|a.choose_lang(Lang::parse(&event_target_value(&e)))>
                    <option value="ru">"Русский"</option><option value="uk">"Українська"</option><option value="en">"English"</option></select></div></div>
            </aside>
            <main class="body">
                <header class="appbar">
                    <button class="icon-button" title=move||a.sidebar_label() aria-label=move||a.sidebar_label() on:click=move|_|a.side.update(|v|*v=!*v)><Icon name="panel-left-close"/></button>
                    <span class="quiet appbar-name">{move||a.s(W::Personal)}</span><span class="bar-spacer"></span>
                    <button class="icon-button" title=move||a.s(W::Undo) aria-label=move||a.s(W::Undo) disabled=move||a.busy.get()||a.ws.get().is_none()||a.preview.get().is_some() on:click=move|_|a.undo()><Icon name="undo-2"/></button>
                    <button class="icon-button" title=move||a.s(W::Theme) aria-label=move||a.s(W::Theme) on:click=move|_|a.toggle_theme()>
                        {move|| if a.dark.get() {view!{<Icon name="sun"/>}}else{view!{<Icon name="moon"/>}}}
                    </button>
                </header>
                <div class="toast" role="status">{move||a.notice.get()}</div>
                <Show when=move|| !a.error.get().is_empty()>
                    <div class="error" role="alert"><span>{move||a.error.get()}</span><button class="secondary" on:click=move|_|a.load()>{move||a.s(W::Retry)}</button><button class="icon-button" aria-label=move||a.s(W::Close) on:click=move|_|a.error.set(String::new())><Icon name="close"/></button></div>
                </Show>
                {move||{
                    if a.ws.with(|w|w.is_none()) {
                        return view!{<section class="empty"><h1>"GooseDesk"</h1><p>{move||if a.busy.get(){a.s(W::Loading)}else{a.s(W::Disconnected)}}</p></section>}.into_any();
                    }
                    let p=a.project.get();
                    let project=a.ws.with(|w|w.as_ref()?.projects.iter().find(|row|row.id==p).cloned());
                    match project {
                        Some(project)=>view!{<ProjectView a project/>}.into_any(),
                        None=>view!{<section class="empty"><h1>{move||a.s(W::Start)}</h1><p>{move||a.s(W::EmptyProjects)}</p><button class="primary" on:click=move|_|a.open_dialog(Dialog::Project)><Icon name="plus"/>{move||a.s(W::NewProject)}</button></section>}.into_any(),
                    }
                }}
            </main>
            <Show when=move||a.dialog.get().is_some()><DialogView a/></Show>
            <Show when=move||a.finder.get()><workspace_nav::Finder a/></Show>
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
        "button:not(:disabled),input:not(:disabled),select:not(:disabled),textarea:not(:disabled)",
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
            <div class="project-heading"><h1>{title}</h1><button class="icon-button" aria-label=move||a.s(W::RenameProject) title=move||a.s(W::RenameProject) disabled=move||a.busy.get()||a.preview.get().is_some() on:click=move|_|a.open_dialog(Dialog::RenameProject)><Icon name="pencil"/></button></div>
            <div class="actions">
                <button class="secondary" aria-expanded=move||a.ai.get().to_string() disabled=move||a.tree.get().is_empty()
                    on:click=move|_|{ if a.ai.get_untracked(){a.clear_preview();a.ai.set(false);a.zoom.set(100);}else{a.ai.set(true);a.zoom.set(0);a.refresh_ai();} }><Icon name="clipboard-copy"/>{move||a.s(W::Ai)}</button>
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
                <button class:current=move||!a.list.get() aria-pressed=move||(!a.list.get()).to_string() on:click=move|_|a.list.set(false)><Icon name="network"/>{move||a.s(W::Map)}</button>
                <button class:current=move||a.list.get() aria-pressed=move||a.list.get().to_string() on:click=move|_|a.list.set(true)><Icon name="list-tree"/>{move||a.s(W::List)}</button>
            </div>
        </div>
        <Show when=move||a.preview.get().is_some()>
            <div class="preview-banner" role="status"><Icon name="history"/><span><strong>{move||a.s(if a.checkpoint.get().is_some(){W::ReviewCheckpoint}else{W::Review})}</strong>" · "{move||a.s(W::NotSaved)}</span>
                <button class="secondary" disabled=move||a.busy.get() on:click=move|_|a.clear_preview()>{move||a.s(W::Cancel)}</button></div>
        </Show>
        <div class="content" class:has-ai=move||a.ai.get()>
            <div class="workspace">
                {move||{
                    let tree=a.tree_view();
                    match tree {
                        Some(mut tree) if !tree.nodes.is_empty() => if a.list.get(){view!{<List a tree/>}.into_any()}else{
                            let folded=a.folded.get();
                            let parents=tree.nodes.iter().filter_map(|n|n.parent_id.clone()).collect::<std::collections::HashSet<_>>();
                            model::hide_folded(&mut tree, &folded);
                            view!{<Graph a tree parents/>}.into_any()
                        },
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
fn zoom_scale(width: i32, a: App) -> f64 {
    let zoom = a.zoom.get();
    if zoom == 0 {
        // use the workspace's actual width rather than the full window width
        let shown = web_sys::window()
            .map(|w| {
                w.document()
                    .and_then(|d| d.query_selector(".map-grid").ok().flatten())
                    .map(|e| e.client_width())
                    .filter(|&n| n > 0)
                    .unwrap_or_else(|| {
                        let viewport = w
                            .inner_width()
                            .ok()
                            .and_then(|v| v.as_f64())
                            .unwrap_or(1200.0) as i32;
                        let rail = if viewport <= 650 || a.side.get_untracked() {
                            0
                        } else if viewport <= 1060 {
                            198
                        } else {
                            246
                        };
                        let drawer = if viewport > 1060 && a.ai.get_untracked() {
                            355
                        } else {
                            0
                        };
                        viewport - rail - drawer
                    })
            })
            .unwrap_or(960);
        ((shown - 48) as f64 / f64::from(width)).clamp(0.35, 1.0)
    } else {
        f64::from(zoom) / 100.0
    }
}
#[component]
fn Graph(a: App, tree: Tree, parents: std::collections::HashSet<String>) -> impl IntoView {
    let (positions, width, height) = model::graph(&tree.nodes);
    let root_y = positions
        .iter()
        .filter(|p| p.node.parent_id.is_none())
        .map(|p| p.y)
        .collect::<Vec<_>>();
    let root = (root_y.iter().min().unwrap_or(&55) + root_y.iter().max().unwrap_or(&55)) / 2;
    let idpos: std::collections::HashMap<String, (i32, i32, i32)> = positions
        .iter()
        .map(|p| (p.node.id.clone(), (p.x, p.y, p.width)))
        .collect();
    let paths = positions
        .iter()
        .map(|p| {
            let (sx, sy) = p
                .node
                .parent_id
                .as_ref()
                .and_then(|id| idpos.get(id))
                .map(|(x, y, w)| (x + w, *y + 1))
                .unwrap_or((231, root + 1));
            let x = p.x;
            let y = p.y + 1;
            let dx = (x - sx).unsigned_abs().clamp(12, 155) / 2;
            let id = p.node.id.clone();
            (
                id,
                format!(
                    "M {sx} {sy} C {} {sy}, {} {y}, {x} {y}",
                    sx + dx as i32,
                    x - dx as i32
                ),
            )
        })
        .collect::<Vec<_>>();
    let root_title = tree.title;
    let root_tooltip = root_title.clone();
    view! {
        <section class="map-area">
            <div class="map-grid" aria-label=move||a.s(W::Map)>
                <div class="graph-space" style=move||{let scale=zoom_scale(width,a);format!("width:{}px;height:{}px",f64::from(width)*scale, f64::from(height)*scale)}>
                    <div class="graph" style=move||format!("width:{width}px;height:{height}px;transform:scale({})",zoom_scale(width,a))>
                        <svg class="connections" width=width height=height aria-hidden="true">
                            {paths.into_iter().map(|(id,d)|view!{<path d=d class="connection" class:selected=move||a.node.with(|n|*n==id)/>}).collect_view()}
                        </svg>
                        <div class="graph-root" title=root_tooltip style=format!("left:35px;top:{root}px")><span><Icon name="git-branch"/>{move||a.s(W::Tree)}</span><strong>{root_title}</strong></div>
                        {positions.into_iter().map(|p| {
                            let node=p.node;
                            let id=node.id.clone();
                            let affected=id.clone();
                            let select=id.clone();
                            let state=node.status.clone();
                            let nodekind=node.kind.clone();
                            let tip=node.title.clone();
                            let node_id=node.id.clone();
                            let collapse=parents.contains(&node.id);
                            let is_folded=a.folded.with_untracked(|items|items.contains(&node.id));
                            let control_id=format!("fold-{}", node.id);
                            let restore_focus=control_id.clone();
                            view! {
                                <button type="button" class="node" class:selected=move||a.node.with(|n|*n==select)
                                    class:affected=move||a.preview.with(|v|v.as_ref().is_some_and(|c|c.affected_node_ids.iter().any(|x|*x==affected)))
                                    style=format!("left:{}px;top:{}px;width:{}px",p.x,p.y,p.width)
                                    title=tip on:click=move|_|a.choose_node(id.clone())>
                                    <strong><Icon name=if nodekind=="task"{"square-check"}else{"folder"}/><span>{node.title}</span></strong>
                                    <small data-status=node.status>{move||status(a.lang.get(),&state)}</small>
                                </button>
                                {collapse.then(||view!{
                                   <button class="branch-fold" id=control_id style=format!("left:{}px;top:{}px", p.x+p.width-11,p.y-50)
                                       title=move||a.s(if is_folded{W::Unfold}else{W::Fold}) aria-expanded=(!is_folded).to_string()
                                       aria-label=move||a.s(if is_folded{W::Unfold}else{W::Fold})
                                       on:click=move|_| {
                                           a.folded.update(|items| if let Some(index)=items.iter().position(|i|*i==node_id) {items.remove(index);}else{items.push(node_id.clone());});
                                           let id=restore_focus.clone();
                                           if let Some(window)=web_sys::window() {
                                               let on_frame=wasm_bindgen::closure::Closure::once_into_js(move|| {
                                                   if let Some(element)=web_sys::window().and_then(|w|w.document()).and_then(|d|d.get_element_by_id(&id)).and_then(|e|e.dyn_into::<web_sys::HtmlElement>().ok()) {
                                                       let _=element.focus();
                                                   }
                                               });
                                               let _=window.request_animation_frame(on_frame.unchecked_ref());
                                           }
                                       }>
                                      <Icon name=if is_folded{"plus"}else{"minus"}/>
                                   </button>
                                })}

                            }
                        }).collect_view()}
                    </div>
                </div>
            </div>
            <div class="zoom" aria-label=move||a.s(W::Map)><button class="icon-button" title=move||a.s(W::ZoomOut) aria-label=move||a.s(W::ZoomOut) on:click=move|_|{let n=(zoom_scale(width,a)*100.0) as i32;a.zoom.set((n-10).max(35));}><Icon name="minus"/></button>
                <button class="zoom-number" title="100%" on:click=move|_|a.zoom.set(100)>{move||format!("{}%",(zoom_scale(width,a)*100.0).round() as i32)}</button>
                <button class="icon-button" title=move||a.s(W::ZoomIn) aria-label=move||a.s(W::ZoomIn) on:click=move|_|{let n=(zoom_scale(width,a)*100.0) as i32;a.zoom.set((n+10).min(180));}><Icon name="plus"/></button>
                <span></span><button class="icon-button" title=move||a.s(W::Fit) aria-label=move||a.s(W::Fit) on:click=move|_|a.zoom.set(0)><Icon name="locate-fixed"/></button></div>
        </section>
    }
}
#[component]
fn List(a: App, tree: Tree) -> impl IntoView {
    let (mut positions, _, _) = model::graph(&tree.nodes);
    positions.sort_by_key(|p| (p.y, p.x));
    view! {<section class="node-list" aria-label=move||a.s(W::List)>
        {positions.into_iter().map(|p|{
            let id=p.node.id;
            let active=id.clone();
            let changed=id.clone();
            let status_value=p.node.status.clone();
            view!{<button class="list-node" style=format!("--indent:{}px",(p.x-310).clamp(0,1692)/282*19)
                class:selected=move||a.node.with(|s|*s==active)
                class:affected=move||a.preview.with(|v|v.as_ref().is_some_and(|c|c.affected_node_ids.iter().any(|x|*x==changed)))
                on:click=move|_|a.choose_node(id.clone())>
                <Icon name=if p.node.kind=="task"{"square-check"}else{"git-branch"}/><strong>{p.node.title}</strong>
                <small data-status=p.node.status>{move||status(a.lang.get(),&status_value)}</small></button>}
        }).collect_view()}
    </section>}
}
#[component]
fn Inspector(a: App) -> impl IntoView {
    view! { <section class="inspector">
        {move||{
            let chosen=a.node.get();
            let node=a.tree_view().and_then(|t|t.nodes.into_iter().find(|n| n.id==chosen));
            match node {
                Some(node)=> {
                    let kind_code=node.kind;
                    let status_code=node.status; let status_color=status_code.clone();
                    let next=node.next_step;
                    view!{
                        <div class="selected-detail"><small class="quiet">{move||a.s(W::Selected)}</small><h2>{node.title}</h2>
                            <div class="detail-state"><span>{move||kind(a.lang.get(), &kind_code)}</span><small data-status=status_color>{move||status(a.lang.get(),&status_code)}</small></div>
                        </div>
                        <div class="selected-next"><small class="quiet">{move||a.s(W::Next)}</small><p>{move||if next.is_empty(){a.s(W::NoDetails).into()}else{next.clone()}}</p>
                        <span class="inspector-note">{node.notes}</span></div>
                        <button class="secondary" disabled=move||a.preview.get().is_some()||a.busy.get() on:click=move|_|a.open_dialog(Dialog::EditNode)><Icon name="pencil"/>{move||a.s(W::Edit)}</button>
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
            <div class="ai-heading"><Icon name="file-text"/><h2>{move||a.s(W::Ai)}</h2><button class="icon-button" aria-label=move||a.s(W::Close) on:click=move|_|{a.clear_preview();a.ai.set(false);a.zoom.set(100);} disabled=move||a.busy.get()><Icon name="close"/></button></div>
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
                    <label class="field quiet">{move||a.s(W::Paste)}
                        <textarea class="patch-input" spellcheck="false" prop:value=move||a.patch.get()
                            maxlength="192000" disabled=move||a.busy.get() on:input=move|e|{a.clear_preview();a.patch.set(event_target_value(&e));}></textarea>
                    </label>
                    <div class="ai-buttons">
                        <button class="secondary" disabled=move||a.busy.get()||a.patch.with(|s|s.trim().is_empty()) on:click=move|_|a.review(false)>{move||a.s(W::Preview)}</button>
                        <button class="primary" disabled=move||a.busy.get()||a.preview.get().is_none() on:click=move|_|a.review(true)>{move||a.s(W::Apply)}</button>
                    </div>
                    {move||a.preview.get().map(|v|{
                        let changes=match a.lang.get(){
                            Lang::En if !v.changes_en.is_empty()=>v.changes_en,
                            Lang::Uk if !v.changes_uk.is_empty()=>v.changes_uk,
                            _=>v.changes,
                        };
                        view!{<ul class="changes">{changes.into_iter().map(|line|view!{<li>{line}</li>}).collect_view()}</ul>}
                    })}
                }.into_any()
            } else {
                view!{
                    <pre class="exported" tabindex="0">{move||a.exported.get()}</pre>
                    <div class="ai-buttons">
                        <button class="primary" disabled=move||a.exported.with(|s|s.is_empty()) on:click=move|_|a.copy()><Icon name="clipboard-copy"/>{move||a.s(W::Copy)}</button>
                        <button class="secondary" disabled=move||a.exported.with(|s|s.is_empty()) on:click=move|_|a.download()><Icon name="download"/>{move||a.s(W::Download)}</button>
                    </div>
                    <Show when=move||a.tab.get()=="changes"><button class="secondary" disabled=move||a.busy.get() on:click=move|_|a.baseline()>{move||a.s(W::Baseline)}</button></Show>
                }.into_any()
            }}
        </aside>
    }
}
fn dialog_title(dialog: Dialog) -> W {
    match dialog {
        Dialog::Project => W::NewProject,
        Dialog::RenameProject => W::RenameProject,
        Dialog::Tree => W::NewTree,
        Dialog::RenameTree => W::RenameTree,
        Dialog::Node => W::NewNode,
        Dialog::EditNode => W::Edit,
    }
}
fn submit(a: App, dialog: Dialog, event: web_sys::SubmitEvent) {
    event.prevent_default();
    if a.preview.get_untracked().is_some() {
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
    };
    let select = match dialog {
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
        Dialog::RenameProject => {
            let Some(proj) = w.projects.iter_mut().find(|x| x.id == p) else {
                return;
            };
            proj.title = title;
            None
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
        Dialog::Node | Dialog::EditNode => {
            let Some(tr) = w.tree_mut(&p, &t) else { return };
            let parent = get("parent");
            let id = if dialog == Dialog::Node {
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
            };
            match dialog {
                Dialog::EditNode => {
                    let Some(old) = tr.nodes.iter_mut().find(|j| j.id == id) else {
                        return;
                    };
                    *old = node;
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
        let is_node=mode==Dialog::Node || mode==Dialog::EditNode;
        let old=if mode==Dialog::EditNode{original.cloned()}else{None};
        let initial=match mode{
            Dialog::RenameProject=>workspace.projects.iter().find(|v|v.id==p).map(|v|v.title.clone()).unwrap_or_default(),
            Dialog::RenameTree=>current.map(|v|v.title.clone()).unwrap_or_default(),
            Dialog::EditNode=>old.as_ref().map(|n|n.title.clone()).unwrap_or_default(),
            _=>String::new(),
        };
        let parent=match mode{Dialog::Node=>n.clone(),Dialog::EditNode=>old.as_ref().and_then(|v|v.parent_id.clone()).unwrap_or_default(),_=>String::new()};
        let nodes=current.map(|tr|tr.nodes.iter().filter(|row|mode==Dialog::Node||tr.can_parent(&n,&row.id)).cloned().collect::<Vec<_>>()).unwrap_or_default();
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
                                    {["todo","doing","done"].into_iter().map(|v|view!{<option value=v selected=v==status_value>{move||status(a.lang.get(),v)}</option>}).collect_view()}
                                </select></label>
                            </div>
                            <label class="field">{move||a.s(W::Parent)}<select name="parent">
                                <option value="" selected=parent.is_empty()>{move||a.s(W::Root)}</option>
                                {nodes.into_iter().map(|r|{let chosen=r.id==parent;view!{<option value=r.id selected=chosen>{r.title}</option>}}).collect_view()}
                            </select></label>
                            <label class="field">{move||a.s(W::Next)}<input name="next_step" value=next maxlength="1000"/></label>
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
