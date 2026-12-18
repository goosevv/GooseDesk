//! Card-to-card links and project shortcuts are independent of the parent tree.
use crate::{
    App, Icon, Lang, W, focus_after_render,
    model::{self, CardLink, Tree, Workspace},
    trap_tab,
};
use leptos::prelude::*;

#[derive(Clone)]
pub(super) struct Scope {
    project: String,
    tree: String,
    node: String,
}

#[derive(Clone, Copy)]
enum Label {
    Open,
    Help,
    Project,
    None,
    Missing,
    ChooseProject,
    SaveProject,
    Unlink,
    Visit,
    Cards,
    NoCards,
    Incoming,
    Outgoing,
    Find,
    ChooseCard,
    Add,
    Remove,
}

fn word(lang: Lang, key: Label) -> &'static str {
    use Label::*;
    let labels = match key {
        Open => ["Связи карточки", "Зв’язки картки", "Card links"],
        Help => [
            "Эти связи не меняют родительские ветки.",
            "Ці зв’язки не змінюють батьківські гілки.",
            "These links do not change parent branches.",
        ],
        Project => ["Связанный проект", "Пов’язаний проєкт", "Linked project"],
        None => ["Проект не выбран", "Проєкт не вибрано", "No project linked"],
        Missing => [
            "Связанный проект недоступен",
            "Пов’язаний проєкт недоступний",
            "Linked project is unavailable",
        ],
        ChooseProject => ["Выбрать проект", "Вибрати проєкт", "Choose a project"],
        SaveProject => ["Привязать проект", "Прив’язати проєкт", "Link project"],
        Unlink => ["Убрать привязку", "Прибрати прив’язку", "Unlink project"],
        Visit => ["Открыть проект", "Відкрити проєкт", "Open project"],
        Cards => ["Связи с карточками", "Зв’язки з картками", "Links to cards"],
        NoCards => [
            "Пока нет дополнительных связей",
            "Поки немає додаткових зв’язків",
            "No supplemental links yet",
        ],
        Incoming => ["К этой карточке", "До цієї картки", "To this card"],
        Outgoing => ["От этой карточки", "Від цієї картки", "From this card"],
        Find => [
            "Найти карточку на этой карте",
            "Знайти картку на цій карті",
            "Find a card on this map",
        ],
        ChooseCard => ["Выбрать карточку", "Вибрати картку", "Choose a card"],
        Add => ["Добавить связь", "Додати зв’язок", "Add link"],
        Remove => ["Убрать связь", "Прибрати зв’язок", "Remove link"],
    };
    labels[match lang {
        Lang::Ru => 0,
        Lang::Uk => 1,
        Lang::En => 2,
    }]
}
fn show(a: App, key: Label) -> &'static str {
    word(a.lang.get(), key)
}

fn valid(a: App) -> bool {
    !a.busy.get_untracked()
        && a.preview.get_untracked().is_none()
        && a.dialog.get_untracked().is_none()
        && a.canvas_dialog.get_untracked().is_none()
        && a.project_action.get_untracked().is_none()
}
fn close(a: App, restore_focus: bool) {
    if a.busy.get_untracked() {
        return;
    }
    if let Some(scope) = a.relations.get_untracked() {
        a.relations.set(None);
        if restore_focus {
            let prefix = if a.list.get_untracked() {
                "list-node-"
            } else {
                "canvas-node-"
            };
            crate::node_menu::focus_id(format!("{prefix}{}", scope.node));
        }
    }
}
fn title_of(a: App, id: &str) -> Option<String> {
    a.ws.with(|w| {
        w.as_ref()?
            .projects
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.title.clone())
    })
}
fn linked(a: App, scope: &Scope) -> Option<String> {
    a.ws.with(|w| {
        w.as_ref()?
            .tree(&scope.project, &scope.tree)?
            .nodes
            .iter()
            .find(|n| n.id == scope.node)?
            .linked_project_id
            .clone()
    })
}
fn visit(a: App, id: String) {
    if !valid(a) || title_of(a, &id).is_none() {
        return;
    }
    close(a, false);
    a.pick_project(id.clone());
    crate::node_menu::focus_id(format!("project-row-{id}"));
}

#[component]
pub(super) fn MenuItem(a: App, node_id: String, close_menu: Callback<()>) -> impl IntoView {
    let node = StoredValue::new(node_id);
    view! {
        <button type="button" role="menuitem" tabindex="-1" id="node-menu-relations"
            aria-haspopup="dialog" disabled=move||a.busy.get()||a.preview.with(Option::is_some)
            on:click=move|_|{
                if !valid(a) { return; }
                let (project,tree)=a.ids();
                let node=node.get_value();
                close_menu.run(());
                a.choose_node(node.clone());
                a.relations.set(Some(Scope{project,tree,node}));
                focus_after_render("#relations-close");
            }><Icon name="git-branch"/>{move||show(a,Label::Open)}</button>
    }
}

#[component]
pub(super) fn ProjectBadge(a: App, project_id: Option<String>) -> impl IntoView {
    project_id.map(|id| {
        let id=StoredValue::new(id);
        move || {
            if let Some(title)=id.with_value(|id|title_of(a,id)) {
                view!{
                    <button type="button" class="card-project-shortcut" id="card-open-linked-project"
                        aria-label=move||format!("{}: {}",show(a,Label::Visit),id.with_value(|id|title_of(a,id)).unwrap_or_default())
                        disabled=move||a.busy.get()||a.preview.with(Option::is_some)
                        on:click=move|_|visit(a,id.get_value())>
                        <Icon name="folder"/><span>{title}</span><Icon name="chevron-right"/>
                    </button>
                }.into_any()
            } else {
                view!{<span class="card-project-missing">{move||show(a,Label::Missing)}</span>}.into_any()
            }
        }
    })
}

enum Edit {
    Project(Option<String>),
    Add { other: String, incoming: bool },
    Remove(String),
}

fn edit(a: App, scope: &Scope, change: Edit) {
    if !valid(a) {
        return;
    }
    let Some(mut workspace) = a.ws.get_untracked() else {
        return;
    };
    if change_workspace(&mut workspace, scope, change) {
        a.save(workspace, None);
    }
}

fn change_workspace(workspace: &mut Workspace, scope: &Scope, change: Edit) -> bool {
    if let Edit::Project(Some(ref target)) = change
        && (target == &scope.project || !workspace.projects.iter().any(|p| &p.id == target))
    {
        return false;
    }
    let Some(tree) = workspace.tree_mut(&scope.project, &scope.tree) else {
        return false;
    };
    let Some(i) = tree.nodes.iter().position(|n| n.id == scope.node) else {
        return false;
    };
    match change {
        Edit::Project(target) => {
            if tree.nodes[i].linked_project_id == target {
                return false;
            }
            tree.nodes[i].linked_project_id = target;
            true
        }
        Edit::Add { other, incoming } => {
            if !can_link(tree, &scope.node, &other, incoming) {
                return false;
            }
            let (source_id, target_id) = if incoming {
                (other, scope.node.clone())
            } else {
                (scope.node.clone(), other)
            };
            tree.links.push(CardLink {
                id: model::id(),
                source_id,
                target_id,
            });
            true
        }
        Edit::Remove(id) => {
            let len = tree.links.len();
            tree.links.retain(|link| {
                link.id != id || (link.source_id != scope.node && link.target_id != scope.node)
            });
            tree.links.len() != len
        }
    }
}

fn can_link(tree: &Tree, node: &str, other: &str, incoming: bool) -> bool {
    let (source, target) = if incoming {
        (other, node)
    } else {
        (node, other)
    };
    !other.is_empty()
        && node != other
        && tree.nodes.iter().any(|n| n.id == other)
        && !tree
            .nodes
            .iter()
            .any(|n| n.id == target && n.parent_id.as_deref() == Some(source))
        && !tree
            .links
            .iter()
            .any(|link| link.source_id == source && link.target_id == target)
}

#[component]
pub(super) fn Dialog(a: App) -> impl IntoView {
    let scope = StoredValue::new(a.relations.get_untracked().expect("open card link dialog"));
    // A control can lose focus as the save disables/replaces it. Handle Escape
    // even in that frame, but only while this dialog owns the active overlay.
    let escape =
        leptos::leptos_dom::helpers::window_event_listener(leptos::ev::keydown, move |event| {
            if event.key() != "Escape"
                || !a.relations.try_get_untracked().is_some_and(|s| s.is_some())
                || a.dialog.get_untracked().is_some()
                || a.canvas_dialog.get_untracked().is_some()
                || a.project_action.get_untracked().is_some()
                || a.daily_open.get_untracked()
                || a.transfer_open.get_untracked()
                || a.finder.get_untracked()
                || web_sys::window()
                    .and_then(|w| w.document())
                    .is_some_and(|d| {
                        d.query_selector(".update-dialog,.window-confirm")
                            .ok()
                            .flatten()
                            .is_some()
                    })
            {
                return;
            }
            event.prevent_default();
            close(a, true);
        });
    on_cleanup(move || escape.remove());
    let project_choice = RwSignal::new(String::new());
    let incoming = RwSignal::new(true);
    let search = RwSignal::new(String::new());
    let card_choice = RwSignal::new(String::new());
    let attached = move || scope.with_value(|s| linked(a, s));
    let projects = move || {
        a.ws.with(|w| {
            w.as_ref()
                .map(|w| {
                    scope.with_value(|s| {
                        w.projects
                            .iter()
                            .filter(|p| p.id != s.project)
                            .map(|p| (p.id.clone(), p.title.clone()))
                            .collect::<Vec<_>>()
                    })
                })
                .unwrap_or_default()
        })
    };
    let candidates = move || {
        let search = search.get().trim().to_lowercase();
        let incoming = incoming.get();
        a.ws.with(|w| {
            w.as_ref()
                .and_then(|w| {
                    scope.with_value(|s| {
                        let tree = w.tree(&s.project, &s.tree)?;
                        let existing: std::collections::HashSet<_> = tree
                            .links
                            .iter()
                            .filter_map(|edge| {
                                if incoming && edge.target_id == s.node {
                                    Some(edge.source_id.as_str())
                                } else if !incoming && edge.source_id == s.node {
                                    Some(edge.target_id.as_str())
                                } else {
                                    None
                                }
                            })
                            .collect();
                        let parent = tree
                            .nodes
                            .iter()
                            .find(|n| n.id == s.node)
                            .and_then(|node| node.parent_id.as_deref());
                        Some(
                            tree.nodes
                                .iter()
                                .filter(|n| {
                                    n.id != s.node
                                        && (if incoming {
                                            parent != Some(n.id.as_str())
                                        } else {
                                            n.parent_id.as_deref() != Some(s.node.as_str())
                                        })
                                        && !existing.contains(n.id.as_str())
                                        && (search.is_empty()
                                            || n.title.to_lowercase().contains(&search))
                                })
                                .take(120)
                                .map(|n| (n.id.clone(), n.title.clone()))
                                .collect::<Vec<_>>(),
                        )
                    })
                })
                .unwrap_or_default()
        })
    };
    let relations = move || {
        a.ws.with(|w| {
            w.as_ref()
                .and_then(|w| {
                    scope.with_value(|s| {
                        let tree = w.tree(&s.project, &s.tree)?;
                        let names: std::collections::HashMap<_, _> = tree
                            .nodes
                            .iter()
                            .map(|n| (n.id.as_str(), n.title.as_str()))
                            .collect();
                        Some(
                            tree.links
                                .iter()
                                .filter_map(|l| {
                                    if l.target_id == s.node {
                                        Some((
                                            l.id.clone(),
                                            names.get(l.source_id.as_str())?.to_string(),
                                            true,
                                        ))
                                    } else if l.source_id == s.node {
                                        Some((
                                            l.id.clone(),
                                            names.get(l.target_id.as_str())?.to_string(),
                                            false,
                                        ))
                                    } else {
                                        None
                                    }
                                })
                                .collect::<Vec<_>>(),
                        )
                    })
                })
                .unwrap_or_default()
        })
    };
    let card_title = move || {
        a.ws.with(|w| {
            let Some(workspace) = w.as_ref() else {
                return String::new();
            };
            scope.with_value(|s| {
                workspace
                    .tree(&s.project, &s.tree)
                    .and_then(|t| t.nodes.iter().find(|n| n.id == s.node))
                    .map(|n| n.title.clone())
                    .unwrap_or_default()
            })
        })
    };
    let blocked = move || a.busy.get() || a.preview.with(Option::is_some);
    view! {
        <div class="modal-backdrop">
            <section class="modal card-relations-dialog" role="dialog" aria-modal="true"
                aria-labelledby="relations-title"
                on:keydown=move|e:web_sys::KeyboardEvent| if e.key()=="Tab" { trap_tab(e); }>
                <div class="modal-top"><h2 id="relations-title">{move||show(a,Label::Open)}</h2>
                    <button type="button" id="relations-close" class="icon-button" aria-label=move||a.s(W::Close)
                        disabled=move||a.busy.get()
                        on:click=move|_|close(a,true)><Icon name="close"/></button></div>
                <p class="relation-card-title">{card_title}</p>
                <p class="quiet">{move||show(a,Label::Help)}</p>
                <Show when=move||!a.error.get().is_empty()>
                    <p role="alert" class="project-action-error">{move||a.error.get()}</p>
                </Show>
                <section class="relation-section">
                    <h3>{move||show(a,Label::Project)}</h3>
                    <div class="relation-actions">
                        {move||match attached(){
                            Some(id)=>match title_of(a,&id){
                                Some(title)=>{
                                    let id=StoredValue::new(id);
                                    view!{<button type="button" id="relation-visit-project" class="secondary" disabled=blocked
                                        on:click=move|_|visit(a,id.get_value())>
                                        <Icon name="folder"/>{format!("{}: {title}",show(a,Label::Visit))}
                                    </button>}.into_any()
                                }
                                None=>view!{<p class="quiet" id="relation-project-missing">{show(a,Label::Missing)}</p>}.into_any()
                            },
                            None=>view!{<p class="quiet">{show(a,Label::None)}</p>}.into_any()
                        }}
                        <Show when=move||attached().is_some()>
                            <button type="button" id="relation-unlink-project" class="secondary" disabled=blocked
                                on:click=move|_|scope.with_value(|s|edit(a,s,Edit::Project(None)))>{move||show(a,Label::Unlink)}</button>
                        </Show>
                    </div>
                    <div class="relation-controls">
                        <select id="relation-project-choice" aria-label=move||show(a,Label::ChooseProject) disabled=blocked
                            prop:value=move||project_choice.get() on:change=move|e|project_choice.set(event_target_value(&e))>
                            <option value="">{move||show(a,Label::ChooseProject)}</option>
                            {move||projects().into_iter().map(|(id,title)|view!{<option value=id>{title}</option>}).collect_view()}
                        </select>
                        <button type="button" id="relation-link-project" class="primary"
                            disabled=move||blocked()||project_choice.with(|id|id.is_empty()||attached().as_deref()==Some(id))
                            on:click=move|_|scope.with_value(|s|edit(a,s,Edit::Project(Some(project_choice.get_untracked()))))>
                            {move||show(a,Label::SaveProject)}
                        </button>
                    </div>
                </section>
                <section class="relation-section">
                    <h3>{move||show(a,Label::Cards)}</h3>
                    <div class="relation-controls relation-controls-filter">
                        <select id="relation-direction" disabled=blocked
                            aria-label=move||show(a,Label::Cards)
                            on:change=move|e|{incoming.set(event_target_value(&e)=="in");card_choice.set(String::new());}>
                            <option value="in">{move||show(a,Label::Incoming)}</option>
                            <option value="out">{move||show(a,Label::Outgoing)}</option>
                        </select>
                        <input type="search" id="relation-card-filter" placeholder=move||show(a,Label::Find) aria-label=move||show(a,Label::Find)
                            on:input=move|e|{search.set(event_target_value(&e));card_choice.set(String::new());}/>
                    </div>
                    <div class="relation-controls">
                        <select id="relation-card-choice" aria-label=move||show(a,Label::ChooseCard) disabled=blocked
                            prop:value=move||card_choice.get() on:change=move|e|card_choice.set(event_target_value(&e))>
                            <option value="">{move||show(a,Label::ChooseCard)}</option>
                            {move||candidates().into_iter().map(|(id,title)|view!{<option value=id>{title}</option>}).collect_view()}
                        </select>
                        <button type="button" id="relation-add-card" class="primary" disabled=move||blocked()||card_choice.with(String::is_empty)
                            on:click=move|_|{
                                let other=card_choice.get_untracked();
                                scope.with_value(|s|edit(a,s,Edit::Add{ other,incoming:incoming.get_untracked() }));
                                card_choice.set(String::new());
                            }>{move||show(a,Label::Add)}</button>
                    </div>
                    {move||{
                        let rows=relations();
                        if rows.is_empty(){
                            return view!{<p class="quiet">{show(a,Label::NoCards)}</p>}.into_any();
                        }
                        view!{<ul class="relation-list">{rows.into_iter().map(|(id,title,incoming)|{
                            let id=StoredValue::new(id);
                            view!{<li>
                                <span><small>{move||show(a,if incoming{Label::Incoming}else{Label::Outgoing})}</small>{title}</span>
                                <button type="button" class="secondary relation-remove" disabled=blocked
                                    on:click=move|_|scope.with_value(|s|edit(a,s,Edit::Remove(id.get_value())))>
                                    {move||show(a,Label::Remove)}
                                </button>
                            </li>}
                        }).collect_view()}</ul>}.into_any()
                    }}
                </section>
            </section>
        </div>
    }
}
