//! Explicit captures on the device. Opening the shelf or a preview never changes a tree.
use crate::{App, Icon, Lang, W, api, branch_recipe, focus_after_render, trap_tab};
use gloo_net::http::Request;
use goosedesk_core::branch_recipe::{BranchRecipe, InsertRecipe};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::{JsCast, closure::Closure};
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlElement;

#[derive(Clone)]
pub(super) struct Scope {
    project: String,
    tree: String,
    tree_title: String,
    node: Option<(String, String)>,
    revision: u64,
    capture: bool,
    trigger: String,
}
#[derive(Clone, Deserialize)]
struct Summary {
    id: i64,
    name: String,
    cards: usize,
}
#[derive(Clone, Deserialize)]
struct Detail {
    id: i64,
    name: String,
    recipe: BranchRecipe,
}

#[derive(Clone, Copy)]
enum L {
    Shelf,
    Save,
    Name,
    CaptureHint,
    Pick,
    Empty,
    Destination,
    Root,
    Preview,
    Reset,
    Cards,
    Links,
    Delete,
    DeleteHint,
    Insert,
    Loading,
    Changed,
    Reload,
}
fn word(a: App, l: L) -> &'static str {
    let v = match l {
        L::Shelf => ["Шаблоны веток", "Шаблони гілок", "Branch templates"],
        L::Save => [
            "Сохранить ветку как шаблон",
            "Зберегти гілку як шаблон",
            "Save branch as template",
        ],
        L::Name => ["Название шаблона", "Назва шаблону", "Template name"],
        L::CaptureHint => [
            "Сохранятся названия, заметки, типы карточек и внутренние связи. Без комментариев, статусов и ссылок на проекты. Шаблон останется на этом устройстве.",
            "Буде збережено назви, нотатки, типи карток і внутрішні зв’язки. Без коментарів, статусів і посилань на проєкти. Шаблон залишиться на цьому пристрої.",
            "Titles, notes, card types and internal links are saved on this device. Comments, statuses and project shortcuts are left out.",
        ],
        L::Pick => ["Выбрать шаблон", "Вибрати шаблон", "Choose a template"],
        L::Empty => [
            "Шаблонов пока нет. Нажмите правой кнопкой на карточку и выберите «Сохранить ветку как шаблон».",
            "Шаблонів ще немає. Натисніть правою кнопкою на картку й виберіть «Зберегти гілку як шаблон».",
            "No templates yet. Right-click a card and choose “Save branch as template”.",
        ],
        L::Destination => ["Куда вставить", "Куди вставити", "Insert into"],
        L::Root => ["На верхний уровень", "На верхній рівень", "Top level"],
        L::Preview => ["Предпросмотр", "Попередній перегляд", "Preview"],
        L::Reset => [
            "Новые карточки будут в статусе «В планах». Вставку можно отменить одним действием.",
            "Нові картки матимуть статус «У планах». Вставку можна скасувати однією дією.",
            "All new cards start as Planned. Undo removes the entire insertion.",
        ],
        L::Cards => ["Карточек", "Карток", "Cards"],
        L::Links => ["Доп. связей", "Дод. зв’язків", "Extra links"],
        L::Delete => ["Удалить шаблон", "Видалити шаблон", "Delete template"],
        L::DeleteHint => [
            "Удалить этот шаблон с устройства? Существующие карточки останутся.",
            "Видалити цей шаблон із пристрою? Наявні картки залишаться.",
            "Delete this template from this device? Existing cards will stay.",
        ],
        L::Insert => ["Вставить ветку", "Вставити гілку", "Insert branch"],
        L::Loading => ["Загрузка…", "Завантаження…", "Loading…"],
        L::Reload => ["Обновить карту", "Оновити карту", "Reload map"],
        L::Changed => [
            "Карта изменилась. Обновите её и откройте шаблоны заново.",
            "Карта змінилася. Оновіть її та відкрийте шаблони знову.",
            "The map changed. Reload it and open templates again.",
        ],
    };
    v[match a.lang.get() {
        Lang::Ru => 0,
        Lang::Uk => 1,
        Lang::En => 2,
    }]
}
fn open(a: App, source: Option<String>, capture: bool, trigger: String) {
    if a.busy.get_untracked()
        || a.preview.with_untracked(Option::is_some)
        || a.template_scope.with_untracked(Option::is_some)
    {
        return;
    }
    let (project, tree) = a.ids();
    let scope = a.ws.with_untracked(|w| {
        let w = w.as_ref()?;
        let t = w.tree(&project, &tree)?;
        let node = source
            .as_ref()
            .and_then(|id| t.nodes.iter().find(|n| &n.id == id))
            .map(|n| (n.id.clone(), n.title.clone()));
        if capture && node.is_none() {
            return None;
        }
        Some(Scope {
            project,
            tree,
            tree_title: t.title.clone(),
            node,
            revision: w.revision,
            capture,
            trigger,
        })
    });
    if let Some(s) = scope {
        a.error.set(String::new());
        a.template_scope.set(Some(s));
        focus_after_render(if capture {
            "#template-name"
        } else {
            "#template-close"
        });
    }
}
fn close(a: App, restore: bool) {
    if a.busy.get_untracked() {
        return;
    }
    if let Some(s) = a.template_scope.get_untracked() {
        a.template_scope.set(None);
        if restore {
            crate::node_menu::focus_id(s.trigger);
        }
    }
}
// Wait until the modal has disappeared and the active map/list has rendered
// the new workspace. Focus is navigation only: it does not alter selection.
fn focus_inserted(
    a: App,
    project: String,
    tree: String,
    first_id: Option<String>,
    trigger: String,
) {
    let previous_selection = a.node.get_untracked();
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let run = Closure::once_into_js(move || {
        if a.ids() != (project, tree)
            || a.template_scope.with_untracked(Option::is_some)
            || a.node.get_untracked() != previous_selection
            || document
                .active_element()
                .is_some_and(|el| el.tag_name() != "BODY")
        {
            return;
        }
        let prefix = if a.list.get_untracked() {
            "list-node-"
        } else {
            "canvas-node-"
        };
        let destination = first_id.map(|id| format!("{prefix}{id}"));
        for id in destination.into_iter().chain(std::iter::once(trigger)) {
            if let Some(el) = document
                .get_element_by_id(&id)
                .and_then(|el| el.dyn_into::<HtmlElement>().ok())
                && el.focus().is_ok()
                && document
                    .active_element()
                    .is_some_and(|active| active.id() == id)
            {
                break;
            }
        }
    });
    let _ = window.request_animation_frame(run.unchecked_ref());
}

#[component]
pub(super) fn ShelfButton(a: App) -> impl IntoView {
    view! {<button type="button" id="template-shelf" aria-haspopup="dialog" title=move||word(a,L::Shelf)
    disabled=move||a.tree.get().is_empty()||a.busy.get()||a.preview.with(Option::is_some)
    on:click=move|_|open(a,Some(a.node.get_untracked()),false,"template-shelf".into())><Icon name="copy"/>{move||word(a,L::Shelf)}</button>}
}
#[component]
pub(super) fn SaveMenu(a: App, node_id: String, close_menu: Callback<()>) -> impl IntoView {
    view! {<button type="button" id="node-menu-save-template" role="menuitem" tabindex="-1" aria-haspopup="dialog"
    on:click=move|_|{close_menu.run(());let prefix=if a.list.get_untracked(){"list-node-"}else{"canvas-node-"};open(a,Some(node_id.clone()),true,format!("{prefix}{node_id}"));}>
    <Icon name="copy"/>{move||word(a,L::Save)}</button>}
}
#[component]
pub(super) fn TemplateDialog(a: App) -> impl IntoView {
    let s = a
        .template_scope
        .get_untracked()
        .expect("open template dialog");
    let capture = s.capture;
    let title = RwSignal::new(
        s.node
            .as_ref()
            .map(|(_, v)| v.chars().take(80).collect::<String>())
            .unwrap_or_default(),
    );
    let under = RwSignal::new(s.node.is_some());
    let s = StoredValue::new(s);
    let rows = RwSignal::new(Vec::<Summary>::new());
    let detail = RwSignal::new(None::<Detail>);
    let loading = RwSignal::new(!capture);
    let deleting = RwSignal::new(false);
    let error = RwSignal::new(String::new());
    let stale = RwSignal::new(false);
    let picked = RwSignal::new(None::<i64>);
    if !capture {
        spawn_local(async move {
            let res = async {
                api::decode::<Vec<Summary>>(
                    Request::get("/api/branch-templates")
                        .send()
                        .await
                        .map_err(api::net)?,
                )
                .await
            }
            .await;
            match res {
                Ok(v) => {
                    rows.try_set(v);
                }
                Err(e) => {
                    error.try_set(e.detail);
                }
            }
            loading.try_set(false);
        });
    }
    let select = move |id: Option<i64>| {
        picked.set(id);
        deleting.set(false);
        detail.set(None);
        error.set(String::new());
        let Some(id) = id else {
            return;
        };
        spawn_local(async move {
            let res = async {
                api::decode::<Detail>(
                    Request::get(&format!("/api/branch-templates/{id}"))
                        .send()
                        .await
                        .map_err(api::net)?,
                )
                .await
            }
            .await;
            if picked.try_get_untracked() != Some(Some(id)) {
                return;
            }
            match res {
                Ok(v) if v.id == id => {
                    detail.try_set(Some(v));
                }
                Ok(_) => {
                    error.try_set(word(a, L::Changed).to_owned());
                }
                Err(e) => {
                    error.try_set(e.detail);
                }
            }
        });
    };
    let current = move || {
        s.with_value(|s| {
            a.ids() == (s.project.clone(), s.tree.clone())
                && a.ws
                    .with_untracked(|w| w.as_ref().is_some_and(|w| w.revision == s.revision))
                && a.preview.with_untracked(Option::is_none)
        })
    };
    let save = move || {
        if !current() {
            stale.set(true);
            error.set(word(a, L::Changed).into());
            return;
        }
        let name = title.get_untracked();
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || !a.begin() {
            return;
        }
        let body=s.with_value(|s|serde_json::json!({"base_revision":s.revision,"project_id":s.project,"tree_id":s.tree,"node_id":s.node.as_ref().map(|(id,_)|id),"name":name}));
        spawn_local(async move {
            let res = async {
                api::decode::<Summary>(
                    Request::post("/api/branch-templates")
                        .json(&body)
                        .map_err(api::net)?
                        .send()
                        .await
                        .map_err(api::net)?,
                )
                .await
            }
            .await;
            a.busy.set(false);
            match res {
                Ok(_) => {
                    close(a, true);
                    a.notify(W::Saved);
                }
                Err(e) => error.set(if e.status == Some(409) {
                    stale.set(true);
                    word(a, L::Changed).into()
                } else {
                    e.detail
                }),
            }
        });
    };
    let insert = move || {
        if !current() {
            stale.set(true);
            error.set(word(a, L::Changed).into());
            return;
        }
        let Some(v) = detail.get_untracked() else {
            return;
        };
        if deleting.get_untracked() || !a.begin() {
            return;
        }
        let request = s.with_value(|s| InsertRecipe {
            base_revision: s.revision,
            project_id: s.project.clone(),
            tree_id: s.tree.clone(),
            parent_id: s
                .node
                .as_ref()
                .filter(|_| under.get_untracked())
                .map(|(id, _)| id.clone()),
            recipe: v.recipe,
        });
        let trigger = s.with_value(|s| s.trigger.clone());
        spawn_local(async move {
            let result = branch_recipe::send(&request).await;
            a.busy.set(false);
            match result {
                Ok(inserted) => {
                    let first = inserted.first_inserted().map(str::to_owned);
                    close(a, false);
                    branch_recipe::finish(a, &request, inserted);
                    focus_inserted(a, request.project_id, request.tree_id, first, trigger);
                }
                Err(e) => error.set(if e.status == Some(409) {
                    stale.set(true);
                    word(a, L::Changed).into()
                } else {
                    e.detail
                }),
            }
        });
    };
    let remove = move || {
        let Some(id) = picked.get_untracked() else {
            return;
        };
        if !deleting.get_untracked() || !a.begin() {
            return;
        }
        spawn_local(async move {
            let res = async {
                api::checked(
                    Request::delete(&format!("/api/branch-templates/{id}"))
                        .send()
                        .await
                        .map_err(api::net)?,
                )
                .await
            }
            .await;
            a.busy.set(false);
            match res {
                Ok(_) => {
                    select(None);
                    rows.update(|v| v.retain(|r| r.id != id));
                    focus_after_render("#template-close");
                }
                Err(e) => error.set(e.detail),
            }
        });
    };
    let blocked = move || a.busy.get();
    view! {<div class="modal-backdrop"><section class="modal template-dialog" role="dialog" aria-modal="true" aria-labelledby="template-heading"
        on:keydown=move|e:web_sys::KeyboardEvent|match e.key().as_str(){"Tab"=>trap_tab(e),"Escape"=>{e.prevent_default();e.stop_propagation();close(a,true);},_=>{}}>
        <div class="modal-top"><h2 id="template-heading">{move||word(a,if capture{L::Save}else{L::Shelf})}</h2>
        <button type="button" id="template-close" class="icon-button" disabled=blocked aria-label=move||a.s(W::Close) on:click=move|_|close(a,true)><Icon name="close"/></button></div>
        <Show when=move||!error.get().is_empty()><p class="project-action-error" role="alert">{move||error.get()}</p></Show>
        <Show when=move||stale.get()><button type="button" class="secondary" id="template-reload" disabled=blocked on:click=move|_|{close(a,true);a.load();}>{move||word(a,L::Reload)}</button></Show>
        {if capture{view!{<form on:submit=move|e|{e.prevent_default();save();}>
            <p class="quiet">{move||word(a,L::CaptureHint)}</p>
            <label class="template-label">{move||word(a,L::Name)}<input id="template-name" required maxlength="80" prop:value=move||title.get() on:input=move|e|title.set(event_target_value(&e))/></label>
            <div class="template-actions"><button type="submit" class="primary" id="template-save" disabled=move||blocked()||stale.get()||title.with(|n|n.trim().is_empty())>{move||a.s(W::Save)}</button></div>
        </form>}.into_any()}else{view!{
            <Show when=move||loading.get()><p role="status">{move||word(a,L::Loading)}</p></Show>
            <Show when=move||!loading.get()&&rows.with(Vec::is_empty)&&error.with(String::is_empty)><p class="quiet">{move||word(a,L::Empty)}</p></Show>
            <Show when=move||!rows.with(Vec::is_empty)>
                <label class="template-label">{move||word(a,L::Pick)}
                    <select id="template-picker" disabled=blocked prop:value=move||picked.get().map(|n|n.to_string()).unwrap_or_default() on:change=move|e|select(event_target_value(&e).parse().ok())>
                    <option value="">{move||word(a,L::Pick)}</option>
                    {move||rows.get().into_iter().map(|r|view!{<option value=r.id.to_string()>{format!("{} · {}",r.name,r.cards)}</option>}).collect_view()}</select></label>
                <Show when=move||detail.with(Option::is_some)>
                    <label class="template-label">{move||word(a,L::Destination)}
                    <select id="template-destination" disabled=blocked on:change=move|e|under.set(event_target_value(&e)=="node")>
                    <option value="root" selected=move||!under.get()>{move||s.with_value(|s|format!("{}: {}",word(a,L::Root),s.tree_title))}</option>
                    {s.with_value(|s|s.node.as_ref().map(|(_,name)|view!{<option value="node" selected=move||under.get()>{name.clone()}</option>}))}</select></label>
                    {move||detail.get().map(|v|{
                        let depths=v.recipe.validate().unwrap_or_default();
                        view!{<h3>{format!("{}: {}",word(a,L::Preview),v.name)}</h3>
                            <p class="quiet">{format!("{}: {} · {}: {}",word(a,L::Cards),v.recipe.nodes.len(),word(a,L::Links),v.recipe.links.len())}</p>
                            <ul class="template-preview">{v.recipe.nodes.into_iter().zip(depths).map(|(n,depth)|view!{<li style=format!("margin-inline-start:{}em",depth.min(12))>{n.title}</li>}).collect_view()}</ul>}
                    })}
                    <p class="quiet">{move||word(a,L::Reset)}</p>
                    <Show when=move||deleting.get() fallback=move||view!{<div class="template-row">
                        <button class="secondary template-delete" id="template-delete" disabled=blocked on:click=move|_|{deleting.set(true);focus_after_render("#template-keep");}>{move||word(a,L::Delete)}</button>
                        <button class="primary" id="template-insert" disabled=move||blocked()||stale.get() on:click=move|_|insert()>{move||word(a,L::Insert)}</button></div>}>
                        <p>{move||word(a,L::DeleteHint)}</p><div class="template-actions">
                        <button class="secondary" id="template-keep" disabled=blocked on:click=move|_|{deleting.set(false);focus_after_render("#template-delete");}>{move||a.s(W::Cancel)}</button>
                        <button class="secondary is-danger" id="template-confirm-delete" disabled=blocked on:click=move|_|remove()>{move||word(a,L::Delete)}</button></div>
                    </Show>
                </Show>
            </Show>
        }.into_any()}}
    </section></div>}
}
