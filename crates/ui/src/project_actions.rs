//! Project actions are keyed by the row's stable ID, never by its visible title.
#[path = "project_order.rs"]
mod order;

use crate::{App, Icon, W, Workspace, focus_after_render, trap_tab};
use leptos::prelude::*;
use order::Reorder;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, KeyboardEvent, MouseEvent, SubmitEvent};

const TITLE_LIMIT: usize = 160;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Rename,
    Links,
    Delete,
}

#[derive(Clone)]
pub(super) struct Action {
    id: String,
    title: String,
    mode: Mode,
    from_heading: bool,
    revision: u64,
    trees: usize,
    cards: usize,
    tasks: usize,
}

#[derive(Clone)]
struct Menu {
    id: String,
    x: i32,
    y: i32,
}

fn checked_title(s: &str) -> Option<&str> {
    let s = s.trim();
    (!s.is_empty() && s.chars().count() <= TITLE_LIMIT && !s.chars().any(char::is_control))
        .then_some(s)
}

fn can_open(a: App) -> bool {
    !a.busy.get_untracked()
        && a.preview.get_untracked().is_none()
        && a.dialog.get_untracked().is_none()
        && a.canvas_dialog.get_untracked().is_none()
        && a.project_action.get_untracked().is_none()
}

fn focus_id(id: String) {
    if let Some(w) = web_sys::window() {
        let run = wasm_bindgen::closure::Closure::once_into_js(move || {
            if let Some(el) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id(&id))
                .and_then(|e| e.dyn_into::<HtmlElement>().ok())
            {
                let _ = el.focus();
            }
        });
        let _ = w.request_animation_frame(run.unchecked_ref());
    }
}

fn show_menu(a: App, menu: RwSignal<Option<Menu>>, id: String, x: i32, y: i32) {
    if !can_open(a) {
        return;
    }
    let viewport = web_sys::window().map_or((1280, 800), |w| {
        (
            w.inner_width()
                .ok()
                .and_then(|n| n.as_f64())
                .unwrap_or(1280.) as i32,
            w.inner_height()
                .ok()
                .and_then(|n| n.as_f64())
                .unwrap_or(800.) as i32,
        )
    });
    menu.set(Some(Menu {
        id,
        x: x.clamp(5, (viewport.0 - 222).max(5)),
        y: y.clamp(5, (viewport.1 - 206).max(5)),
    }));
    focus_id("project-menu-0".into());
}

fn dismiss(menu: RwSignal<Option<Menu>>, restore: bool) {
    let old = menu.get_untracked();
    menu.set(None);
    if restore && let Some(menu) = old {
        focus_id(format!("project-row-{}", menu.id));
    }
}

fn menu_keys(menu: RwSignal<Option<Menu>>, event: KeyboardEvent, up: bool, down: bool) {
    let key = event.key();
    if (event.ctrl_key() || event.meta_key()) && key.eq_ignore_ascii_case("k") {
        dismiss(menu, false);
        return;
    }
    if matches!(key.as_str(), "Escape" | "Tab") {
        event.prevent_default();
        event.stop_propagation();
        dismiss(menu, true);
        return;
    }
    let ids: Vec<_> = [
        Some("project-menu-0"),
        Some("project-menu-links"),
        up.then_some("project-menu-up"),
        down.then_some("project-menu-down"),
        Some("project-menu-1"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let current = event
        .target()
        .and_then(|el| el.dyn_into::<Element>().ok())
        .and_then(|el| ids.iter().position(|id| *id == el.id()))
        .unwrap_or(0);
    let item = match key.as_str() {
        "ArrowDown" => (current + 1) % ids.len(),
        "ArrowUp" => (current + ids.len() - 1) % ids.len(),
        "Home" => 0,
        "End" => ids.len() - 1,
        _ => return,
    };
    event.prevent_default();
    focus_id(ids[item].into());
}

#[component]
pub(super) fn Rail(a: App) -> impl IntoView {
    let menu = RwSignal::new(None::<Menu>);
    let reorder = Reorder::new(a);
    let _cancel_drag_on_blur =
        leptos::leptos_dom::helpers::window_event_listener(leptos::ev::blur, move |_| {
            reorder.cancel();
        });
    // Escape works even between opening the layer and its next-frame focus.
    let _menu_shortcuts =
        leptos::leptos_dom::helpers::window_event_listener(leptos::ev::keydown, move |event| {
            if event.key() == "Escape" && reorder.cancel() {
                event.prevent_default();
                return;
            }
            if menu.with_untracked(Option::is_none) {
                return;
            }
            if event.key() == "Escape" {
                event.prevent_default();
                dismiss(menu, true);
            } else if (event.ctrl_key() || event.meta_key())
                && event.key().eq_ignore_ascii_case("k")
            {
                dismiss(menu, false);
            }
        });
    view! {
        <nav class="project-links" class:project-is-reordering=move||reorder.dragging()
            on:pointermove=move|event|reorder.move_pointer(event)
            on:pointerup=move|event|reorder.finish(event)
            on:pointercancel=move|event|reorder.cancel_pointer(event)
            on:lostpointercapture=move|event|reorder.cancel_pointer(event)
            on:scroll=move|event|reorder.update_scroll(event)>
            {move || {
                let active = a.project.get();
                let projects = a.ws.with(|w|w.as_ref().map(|w|w.projects.iter()
                    .map(|p|(p.id.clone(),p.title.clone(),p.trees.len())).collect::<Vec<_>>())).unwrap_or_default();
                let count = projects.len();
                projects.into_iter().enumerate().map(|(index,(id,title,trees))| {
                    let id = StoredValue::new(id);
                    let selected = id.with_value(|p| p == &active);
                    view! {
                        <div class="project-order-row" class:project-has-grip={count>1}
                            class:project-order-origin=move||id.with_value(|id|reorder.is_origin(id))
                            data-order-edge=move||reorder.marker(index,count)>
                        <button type="button" class="project-link" class:active=selected
                            id=id.with_value(|id|format!("project-row-{id}"))
                            aria-current=if selected {"page"} else {"false"}
                            aria-haspopup="menu" aria-keyshortcuts={if count>1 {
                                "Shift+F10 ContextMenu Alt+ArrowUp Alt+ArrowDown"
                            } else {"Shift+F10 ContextMenu"}}
                            aria-expanded=move||menu.with(|open|open.as_ref().is_some_and(|m|id.with_value(|id|*id==m.id))).to_string()
                            on:click=move|_|{ dismiss(menu,false); a.pick_project(id.get_value()); }
                            on:contextmenu:capture=move|event:MouseEvent|{
                                event.prevent_default();
                                reorder.cancel();
                                show_menu(a,menu,id.get_value(),event.client_x(),event.client_y());
                            }
                            on:keydown:capture=move|event:KeyboardEvent|{
                                if event.alt_key() && !event.ctrl_key() && !event.meta_key() && !event.shift_key()
                                    && matches!(event.key().as_str(), "ArrowUp" | "ArrowDown")
                                {
                                    event.prevent_default();
                                    event.stop_propagation();
                                    if !event.repeat() && menu.with_untracked(Option::is_none) {
                                        id.with_value(|id|reorder.nudge(id,event.key()=="ArrowUp"));
                                    }
                                } else if event.key()=="ContextMenu" || (event.shift_key()&&event.key()=="F10") {
                                    event.prevent_default();
                                    event.stop_propagation();
                                    let Some(row)=event.current_target().and_then(|el|el.dyn_into::<Element>().ok()) else{return};
                                    let rect=row.get_bounding_client_rect();
                                    show_menu(a,menu,id.get_value(),(rect.left()+12.0) as i32,rect.bottom() as i32);
                                }
                            }>
                            <Icon name="folder"/><span>{title}</span><small>{trees}</small>
                        </button>
                        {if count>1 {Some(view! {
                            <span class="project-order-grip" aria-hidden="true"
                                id=id.with_value(|id|format!("project-grip-{id}"))
                                class:project-order-blocked=move||!reorder.enabled()
                                title=move||a.s(W::ReorderProjectHint)
                                on:contextmenu=move|event:MouseEvent|{event.prevent_default();}
                                on:pointerdown=move|event|{dismiss(menu,false);reorder.start(id.get_value(),event);}>
                                <Icon name="grip-vertical"/>
                            </span>
                        })} else {None}}
                        </div>
                    }
                }).collect_view()
            }}
        </nav>
        {move || menu.get().map(|open| {
            let (up,down)=a.ws.with(|workspace| workspace.as_ref().and_then(|w| {
                let index=w.projects.iter().position(|p|p.id==open.id)?;
                Some((index>0,index+1<w.projects.len()))
            })).unwrap_or_default();
            let id=StoredValue::new(open.id);
            view! {
                <div class="project-menu-layer" on:pointerdown=move|_|dismiss(menu,true)
                    on:contextmenu=move|e:MouseEvent|{e.prevent_default();dismiss(menu,true);}>
                    <div class="project-menu" role="menu" aria-label=move||a.s(W::ProjectActions)
                        style:left=format!("{}px",open.x) style:top=format!("{}px",open.y)
                        on:pointerdown=move|e|e.stop_propagation()
                        on:contextmenu=move|e:MouseEvent|{e.prevent_default();e.stop_propagation();}
                        on:keydown=move|e|menu_keys(menu,e,up,down)>
                        <button type="button" id="project-menu-0" role="menuitem" tabindex="-1"
                            on:click=move|_|{dismiss(menu,false);open_action(a,id.get_value(),Mode::Rename,false);}>
                            <Icon name="pencil"/>{move||a.s(W::RenameProject)}
                        </button>
                        <button type="button" id="project-menu-links" role="menuitem" tabindex="-1" aria-haspopup="dialog"
                            on:click=move|_|{dismiss(menu,false);open_action(a,id.get_value(),Mode::Links,false);}>
                            <Icon name="git-branch"/>{move||a.s(W::ProjectLinks)}
                        </button>
                        {if up {Some(view!{
                            <button type="button" id="project-menu-up" role="menuitem" tabindex="-1"
                                on:click=move|_|{dismiss(menu,true);id.with_value(|id|reorder.nudge(id,true));}>
                                <Icon name="arrow-up"/>{move||a.s(W::MoveProjectUp)}
                            </button>
                        })}else{None}}
                        {if down {Some(view!{
                            <button type="button" id="project-menu-down" role="menuitem" tabindex="-1"
                                on:click=move|_|{dismiss(menu,true);id.with_value(|id|reorder.nudge(id,false));}>
                                <Icon name="arrow-down"/>{move||a.s(W::MoveProjectDown)}
                            </button>
                        })}else{None}}
                        <button type="button" id="project-menu-1" role="menuitem" tabindex="-1" class="project-menu-danger"
                            on:click=move|_|{dismiss(menu,false);open_action(a,id.get_value(),Mode::Delete,false);}>
                            <Icon name="trash-2"/>{move||a.s(W::DeleteProject)}
                        </button>
                    </div>
                </div>
            }
        })}
    }
}

pub(super) fn open_action(a: App, id: String, mode: Mode, from_heading: bool) {
    if !can_open(a) {
        return;
    }
    let action = a.ws.with_untracked(|w| {
        let w = w.as_ref()?;
        let p = w.projects.iter().find(|p| p.id == id)?;
        let mut cards = 0;
        let mut tasks = 0;
        if mode == Mode::Delete {
            for node in p.trees.iter().flat_map(|tree| &tree.nodes) {
                cards += 1;
                tasks += usize::from(node.kind == "task");
            }
        }
        Some(Action {
            id,
            title: p.title.clone(),
            mode,
            from_heading,
            revision: w.revision,
            trees: p.trees.len(),
            cards,
            tasks,
        })
    });
    if let Some(action) = action {
        a.error.set(String::new());
        a.project_action.set(Some(action));
        focus_after_render(match mode {
            Mode::Rename | Mode::Links => ".project-dialog input",
            Mode::Delete => ".project-dialog .project-cancel",
        });
    }
}

pub(super) fn close_action(a: App) {
    let Some(action) = a.project_action.get_untracked() else {
        return;
    };
    a.project_action.set(None);
    a.error.set(String::new());
    if action.from_heading {
        focus_after_render(".project-heading button");
    } else if a.ws.with_untracked(|w| {
        w.as_ref()
            .is_some_and(|w| w.projects.iter().any(|p| p.id == action.id))
    }) {
        focus_id(format!("project-row-{}", action.id));
    } else {
        let selected = a.project.get_untracked();
        if selected.is_empty() {
            focus_after_render(".empty-new-project");
        } else {
            focus_id(format!("project-row-{selected}"));
        }
    }
}

pub(super) fn reset_scope(a: App) {
    // Drop only transient controls of the deleted active project. Stored layout
    // and selection remain attached to their stable IDs so Undo can reuse them.
    a.clear_preview();
    a.export_seq.update(|seq| *seq = seq.wrapping_add(1));
    a.exported.set(String::new());
    a.checkpoints.set(Vec::new());
    a.checkpoints_loading.set(false);
    if a.project.get_untracked().is_empty() {
        a.ai.set(false);
    }
    a.pick_end();
}

fn fallback(a: App, remaining: &Workspace) -> (String, String, String) {
    let Some(project) = remaining.projects.first() else {
        return Default::default();
    };
    let p = project.id.clone();
    let remembered = a.remembered_tree(&p);
    let t = project
        .trees
        .iter()
        .find(|t| t.id == remembered)
        .or(project.trees.first())
        .map(|t| t.id.clone())
        .unwrap_or_default();
    let n = if t.is_empty() {
        String::new()
    } else {
        a.remembered_node(&p, &t)
    };
    (p, t, n)
}

fn submit(a: App, action: Action, input: &str, invalid: RwSignal<bool>) {
    if a.busy.get_untracked() || a.preview.get_untracked().is_some() {
        return;
    }
    let Some(mut workspace) = a.ws.get_untracked() else {
        return;
    };
    if workspace.revision != action.revision {
        a.error.set(a.label(W::Conflict).into());
        return;
    }
    let Some(p) = workspace.projects.iter().position(|p| p.id == action.id) else {
        return;
    };
    let select = match action.mode {
        Mode::Links => return,
        Mode::Rename => {
            let Some(title) = checked_title(input) else {
                invalid.set(true);
                focus_after_render(".project-dialog input");
                return;
            };
            if title == workspace.projects[p].title {
                close_action(a);
                return;
            }
            workspace.projects[p].title = title.to_owned();
            None
        }
        Mode::Delete => {
            workspace.projects.remove(p);
            (a.project.get_untracked() == action.id).then(|| fallback(a, &workspace))
        }
    };
    a.save(workspace, select);
}

#[component]
pub(super) fn ActionDialog(a: App) -> impl IntoView {
    move || {
        a.project_action.get().map(|action| {
        if action.mode==Mode::Links {
            return view!{<crate::project_links::LinksDialog a id=action.id title=action.title/>}.into_any();
        }
        let rename=action.mode==Mode::Rename;
        let (trees,cards,tasks)=(action.trees,action.cards,action.tasks);
        let input=RwSignal::new(action.title.clone());
        let invalid=RwSignal::new(false);
        let target=action.title.clone();
        let action=StoredValue::new(action);
        view! {
            <div class="modal-backdrop">
                <section class="modal project-dialog" role="dialog" aria-modal="true" aria-labelledby="project-action-title"
                    aria-describedby=if rename {None}else{Some("project-delete-target project-delete-help")}
                    on:keydown=move|e:KeyboardEvent|{
                        if e.key()=="Escape" && !a.busy.get_untracked(){
                            e.prevent_default();e.stop_propagation();close_action(a);
                        } else if e.key()=="Tab" {trap_tab(e);}
                    }>
                    <div class="modal-top"><h2 id="project-action-title">{move||a.s(if rename{W::RenameProject}else{W::DeleteProject})}</h2></div>
                    <form on:submit=move|e:SubmitEvent|{e.prevent_default();submit(a,action.get_value(),&input.get_untracked(),invalid);}>
                        {if rename {
                            view!{<label class="field">{move||a.s(W::Title)}
                                <input name="title" prop:value=move||input.get() maxlength="320"
                                    aria-invalid=move||invalid.get().to_string()
                                    aria-describedby=move||invalid.get().then_some("project-title-error")
                                    on:input=move|e|{invalid.set(false);input.set(event_target_value(&e));}/>
                            </label>}.into_any()
                        } else {
                            view! {
                                <p id="project-delete-target" class="project-action-target">{target}</p>
                                <dl class="project-action-meta">
                                    <div><dt>{move||a.s(W::ProjectTrees)}</dt><dd>{trees}</dd></div>
                                    <div><dt>{move||a.s(W::ProjectCards)}</dt><dd>{cards}</dd></div>
                                    <div><dt>{move||a.s(W::ProjectTasks)}</dt><dd>{tasks}</dd></div>
                                </dl>
                                <p id="project-delete-help" class="project-delete-help">{move||a.s(W::ProjectDeleteHelp)}</p>
                            }.into_any()
                        }}
                        <Show when=move||invalid.get()><p class="project-action-error" role="alert" id="project-title-error">{move||a.s(W::ProjectTitleInvalid)}</p></Show>
                        <Show when=move||!a.error.get().is_empty()><p class="project-action-error">{move||a.error.get()}</p></Show>
                        <div class="modal-actions">
                            <button class="secondary project-cancel" type="button" disabled=move||a.busy.get() on:click=move|_|close_action(a)>{move||a.s(W::Cancel)}</button>
                            <button class="primary" class:project-danger=(!rename) type="submit" disabled=move||a.busy.get()>
                                {move||a.s(if rename{W::Save}else{W::CanvasDeleteConfirm})}
                            </button>
                        </div>
                    </form>
                </section>
            </div>
        }.into_any()
    })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_trim_and_unicode_char_limit() {
        assert_eq!(checked_title("  Мій проєкт  "), Some("Мій проєкт"));
        assert!(checked_title(" \t ").is_none());
        assert!(checked_title("a\nb").is_none());
        assert!(checked_title(&"😺".repeat(160)).is_some());
        assert!(checked_title(&"😺".repeat(161)).is_none());
    }
}
