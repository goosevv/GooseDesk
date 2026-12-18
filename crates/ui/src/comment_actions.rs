//! Comment controls are part of the inspector, not the draggable map.
use crate::{App, Icon, W, model::NodeComment, node_menu::focus_id};
use leptos::prelude::*;
use web_sys::{KeyboardEvent, MouseEvent, PointerEvent};

#[derive(Clone)]
struct Pending {
    project: String,
    tree: String,
    node: String,
    comment: String,
    revision: u64,
}

fn opened(a: App, node: &str) -> bool {
    a.canvas_comment_focus
        .with(|id| id.as_deref() == Some(node))
}
fn blocked(a: App) -> bool {
    a.busy.get_untracked() || a.preview.get_untracked().is_some()
}
fn remove(a: App, action: &Pending) {
    let (p, t) = a.ids();
    if blocked(a)
        || p != action.project
        || t != action.tree
        || a.node.get_untracked() != action.node
    {
        return;
    }
    let Some(mut workspace) = a.ws.get_untracked() else {
        return;
    };
    if workspace.revision != action.revision {
        a.error.set(a.label(W::Conflict).into());
        return;
    }
    let Some(card) = workspace
        .tree_mut(&p, &t)
        .and_then(|tree| tree.nodes.iter_mut().find(|n| n.id == action.node))
    else {
        return;
    };
    let Some(index) = card.comments.iter().position(|c| c.id == action.comment) else {
        return;
    };
    card.comments.remove(index);
    // Keep focus next to the removed row if possible. The inspector survives
    // deleting the last comment, whereas the disclosure and map badge do not.
    let next = card.comments.get(index).or_else(|| card.comments.last());
    let target = next.map_or_else(
        || "inspector-edit".to_owned(),
        |c| format!("comment-delete-{}", c.id),
    );
    // Server still compares workspace.revision with the current SQLite data.
    // Its normal atomic snapshot preserves exact ordering for the global Undo.
    a.save_with_focus(workspace, Some((p, t, action.node.clone())), Some(target));
}

#[component]
pub(crate) fn Comments(a: App, node_id: String, comments: Vec<NodeComment>) -> impl IntoView {
    let node = StoredValue::new(node_id);
    let confirm = RwSignal::new(None::<Pending>);
    let count = comments.len();
    (count != 0).then(|| view! {
        <details class="canvas-comments" open=move||node.with_value(|id|opened(a,id))>
            <summary on:click:capture=move|event:MouseEvent|{
                // Own the disclosure state so a native toggle cannot race a map-badge click.
                event.prevent_default();
                confirm.set(None);
                let id=node.get_value();
                a.canvas_comment_focus.update(|focused|{
                    *focused=if focused.as_ref()==Some(&id){None}else{Some(id)};
                });
            }>{move||a.s(W::CanvasComments)}" ("{count}")"</summary>
            <ul>{comments.into_iter().enumerate().map(|(index, c)| {
                let id=StoredValue::new(c.id);
                let is_active=move||confirm.with(|pending|pending.as_ref()
                    .is_some_and(|saved|id.with_value(|c|c==&saved.comment)));
                let locked=move||a.busy.get()||a.preview.get().is_some();
                let cancel=move||{
                    confirm.set(None);
                    focus_id(format!("comment-delete-{}",id.get_value()));
                };
                view! {
                    <li class="comment-row" data-comment-id=id.get_value()
                        on:pointerdown=|e:PointerEvent|e.stop_propagation()
                        on:keydown=move|e:KeyboardEvent|{
                            if e.key()=="Escape" && is_active() {
                                e.prevent_default();e.stop_propagation();cancel();
                            }
                        }>
                        <span class="comment-text">{c.text}</span>
                        <Show when=move||!is_active()>
                            <button type="button" class="icon-button comment-delete" id=format!("comment-delete-{}",id.get_value())
                                aria-label=move||format!("{} {}",a.s(W::DeleteComment),index+1)
                                title=move||a.s(W::DeleteComment)
                                disabled=locked on:click=move|event:MouseEvent|{
                                    event.stop_propagation();
                                    if blocked(a) { return; }
                                    let (project,tree)=a.ids();
                                    let node=node.get_value();
                                    if node!=a.node.get_untracked(){return;}
                                    let Some(revision)=a.ws.with_untracked(|ws|ws.as_ref().map(|ws|ws.revision)) else{return;};
                                    confirm.set(Some(Pending{project,tree,node,comment:id.get_value(),revision}));
                                    focus_id(format!("comment-cancel-{}",id.get_value()));
                                }><Icon name="trash-2"/></button>
                        </Show>
                        <Show when=is_active>
                            <div class="comment-confirm" role="group" aria-label=move||a.s(W::ConfirmDeleteComment)>
                                <span>{move||a.s(W::ConfirmDeleteComment)}</span>
                                <button class="secondary" type="button" id=format!("comment-cancel-{}",id.get_value())
                                    disabled=locked on:click=move|e:MouseEvent|{e.stop_propagation();cancel();}>{move||a.s(W::Cancel)}</button>
                                <button class="secondary comment-delete-ok" type="button"
                                    disabled=locked on:click=move|e:MouseEvent|{
                                        e.stop_propagation();
                                        if let Some(pending)=confirm.get_untracked().filter(|p|id.with_value(|id|id==&p.comment)){
                                            confirm.set(None);
                                            remove(a,&pending);
                                        }
                                    }>{move||a.s(W::CanvasDeleteConfirm)}</button>
                            </div>
                        </Show>
                    </li>
                }
            }).collect_view()}</ul>
        </details>
    })
}
