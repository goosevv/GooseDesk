//! Cross-project work queue and single-field child-task capture.
use crate::{
    App, Dialog, Icon, W, focus_after_render,
    model::{self, Node, Tree, Workspace},
    next_step::{LinkedSteps, linked_step},
    search::SearchHit,
    trap_tab,
};
use leptos::prelude::*;
use std::collections::{HashMap, HashSet};
use web_sys::{KeyboardEvent, SubmitEvent};

const PAGE_SIZE: usize = 40;
const PATH_DEPTH: usize = 3;

#[derive(Clone)]
struct DailyRow {
    project: String,
    tree: String,
    node: String,
    title: String,
    path: Vec<String>,
    step: Option<DailyStep>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum DailyStep {
    Linked { id: String, title: String },
    Manual(String),
}

fn ancestors<'a>(nodes: &HashMap<&str, &'a Node>, selected: &Node) -> Vec<&'a Node> {
    let mut chain = Vec::new();
    let mut seen = HashSet::from([selected.id.as_str()]);
    let mut parent = selected.parent_id.as_deref();
    while let Some(id) = parent {
        if !seen.insert(id) {
            break;
        }
        let Some(node) = nodes.get(id) else {
            break;
        };
        chain.push(*node);
        parent = node.parent_id.as_deref();
    }
    chain.reverse();
    chain
}

fn lookup(tree: &Tree) -> HashMap<&str, &Node> {
    tree.nodes.iter().map(|n| (n.id.as_str(), n)).collect()
}

fn ranked_rows(workspace: &Workspace, limit: usize) -> (Vec<DailyRow>, usize) {
    // Prefer tasks with a concrete next step; do not scan paths for unrendered rows.
    // Existing project, map, and node order is stable within each bucket.
    let mut buckets: [Vec<_>; 2] = [vec![], vec![]];
    for project in &workspace.projects {
        for tree in &project.trees {
            let frozen = tree.frozen_ids();
            let mut active = tree
                .nodes
                .iter()
                .filter(|node| node.status == "doing" && !frozen.contains(node.id.as_str()))
                .peekable();
            if active.peek().is_none() {
                continue;
            }
            let steps = LinkedSteps::new(tree);
            for node in active {
                let linked = steps.get(&node.id);
                let rank = usize::from(linked.is_none() && node.next_step.trim().is_empty());
                buckets[rank].push((project, tree, node, linked));
            }
        }
    }
    let count = buckets.iter().map(Vec::len).sum();
    let mut indices = HashMap::new();
    let rows = buckets
        .into_iter()
        .flatten()
        .take(limit)
        .map(|(project, tree, node, linked)| {
            let index = indices
                .entry(tree.id.as_str())
                .or_insert_with(|| lookup(tree));
            let chain = ancestors(index, node);
            let abridged = chain.len() > PATH_DEPTH;
            let mut path = vec![project.title.clone(), tree.title.clone()];
            if abridged {
                path.push("…".into());
            }
            path.extend(
                chain
                    .iter()
                    .skip(chain.len().saturating_sub(PATH_DEPTH))
                    .map(|n| n.title.clone()),
            );
            DailyRow {
                project: project.id.clone(),
                tree: tree.id.clone(),
                node: node.id.clone(),
                title: node.title.clone(),
                path,
                step: linked
                    .map(|target| DailyStep::Linked {
                        id: target.id.clone(),
                        title: target.title.clone(),
                    })
                    .or_else(|| {
                        (!node.next_step.trim().is_empty())
                            .then(|| DailyStep::Manual(node.next_step.clone()))
                    }),
            }
        })
        .collect();
    (rows, count)
}

fn child(id: String, parent: String, title: &str) -> Option<Node> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 160 {
        return None;
    }
    Some(Node {
        id,
        parent_id: Some(parent),
        title: title.into(),
        kind: "task".into(),
        status: "todo".into(),
        notes: String::new(),
        next_step: String::new(),
        comments: Vec::new(),
        linked_project_id: None,
    })
}

fn blocked(a: App) -> bool {
    a.busy.get() || a.preview.with(|v| v.is_some()) || a.patch.with(|p| !p.trim().is_empty())
}

fn reveal(a: App, row: &DailyRow, expected_link: Option<&str>) {
    if blocked(a) {
        return;
    }
    let Some(hit) = a.ws.with_untracked(|w| {
        let tree = w.as_ref()?.tree(&row.project, &row.tree)?;
        let source = tree.nodes.iter().find(|n| n.id == row.node)?;
        let node = match expected_link {
            Some(expected) => linked_step(tree, &source.id).filter(|n| n.id == expected)?,
            None => source,
        };
        let chain = ancestors(&lookup(tree), node);
        Some(SearchHit {
            project_id: row.project.clone(),
            tree_id: Some(row.tree.clone()),
            node_id: Some(node.id.clone()),
            title: node.title.clone(),
            breadcrumb: row.path.clone(),
            ancestor_ids: chain.iter().map(|n| n.id.clone()).collect(),
        })
    }) else {
        return;
    };
    // The rail covers the map on narrow windows; leave the destination visible.
    if a.mobile_sidebar() {
        a.side.set(false);
    }
    a.daily_open.set(false);
    a.reveal(hit);
}

#[component]
pub(crate) fn Trigger(a: App) -> impl IntoView {
    view! {
        <button class="daily-trigger" type="button" aria-haspopup="dialog"
            disabled=move|| blocked(a)||a.ws.with(|w|w.is_none())
            title=move||a.s(if a.preview.with(|p|p.is_some())||a.patch.with(|p|!p.trim().is_empty()){W::DailyDraftBlocked}else{W::Doing})
            on:click=move|_|{a.daily_open.set(true);focus_after_render(".daily-dialog .daily-close");}>
            <Icon name="square-check"/><span>{move||a.s(W::Doing)}</span>
        </button>
    }
}

fn close_daily(a: App) {
    a.daily_open.set(false);
    focus_after_render(".daily-trigger");
}

fn row_view(a: App, row: DailyRow) -> impl IntoView {
    let title = row.title.clone();
    let step = row.step.clone();
    let path = row.path.join(" › ");
    let path_title = path.clone();
    let source = row.clone();
    let (summary, jump) = match step {
        Some(DailyStep::Linked { id, title }) => (
            None,
            Some(view! {
                <button type="button" class="daily-next daily-next-link"
                    on:click=move|_|reveal(a,&row,Some(&id))>
                    <span>{move||a.s(W::Next)}": "{title}</span>
                    <Icon name="chevron-right"/>
                </button>
            }),
        ),
        Some(DailyStep::Manual(note)) => (
            Some(view! {<span class="daily-next">{move||a.s(W::Next)}": "{note}</span>}.into_any()),
            None,
        ),
        None => (
            Some(
                view! {<span class="quiet daily-next">{move||a.s(W::DailyNoNext)}</span>}
                    .into_any(),
            ),
            None,
        ),
    };
    view! {
        <div class="daily-row">
            <button type="button" class="daily-source" on:click=move|_|reveal(a,&source,None)>
                <span class="daily-path" title=path_title>{path}</span>
                <strong>{title}</strong>
                {summary}
                <Icon name="chevron-right"/>
            </button>
            {jump}
        </div>
    }
}

#[component]
pub(crate) fn DailyDialog(a: App) -> impl IntoView {
    let limit = RwSignal::new(PAGE_SIZE);
    view! {
        <div class="modal-backdrop daily-backdrop">
            <section class="modal daily-dialog" role="dialog" aria-modal="true" aria-labelledby="daily-heading"
                on:keydown=move|e:KeyboardEvent|match e.key().as_str(){
                    "Escape"=>{e.prevent_default();close_daily(a);},
                    "Tab"=>trap_tab(e),
                    _=>(),
                }>
                <div class="modal-top">
                    <h2 id="daily-heading">{move||a.s(W::Doing)}</h2>
                    <button class="icon-button daily-close" type="button" aria-label=move||a.s(W::Close)
                        on:click=move|_|close_daily(a)><Icon name="close"/></button>
                </div>
                <p class="quiet daily-explain">{move||a.s(W::DailyAllProjects)}</p>
                {move||{
                    let n=limit.get();
                    let (rows,total)=a.ws.with(|w|w.as_ref().map(|w|ranked_rows(w,n)).unwrap_or_default());
                    if rows.is_empty(){return view!{<p class="quiet daily-empty">{move||a.s(W::DailyEmpty)}</p>}.into_any();}
                    view!{
                        <div class="daily-groups">
                            {rows.into_iter().map(|r|row_view(a,r)).collect_view()}
                        </div>
                        {(total>n).then(||view!{
                            <button type="button" class="secondary daily-more" on:click=move|_|limit.update(|n|*n+=PAGE_SIZE)>
                                {move||a.s(W::DailyMore)}
                            </button>
                        })}
                    }.into_any()
                }}
            </section>
        </div>
    }
}

#[component]
pub(crate) fn QuickChild(a: App) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let (project, tree) = a.ids();
    let parent = a.node.get_untracked();
    let heading = if a.dialog.get_untracked() == Some(Dialog::QuickChildFromCard) {
        W::CanvasCreateSubtask
    } else {
        W::QuickChild
    };
    let parent_title = a.ws.with_untracked(|w| {
        w.as_ref()?
            .tree(&project, &tree)?
            .nodes
            .iter()
            .find(|n| n.id == parent)
            .map(|n| n.title.clone())
    })?;
    let parent_context = StoredValue::new((project, tree, parent));
    Some(view! {
        <div class="modal-backdrop">
            <section class="modal quick-child-dialog" role="dialog" aria-modal="true" aria-labelledby="quick-child-heading"
                on:keydown=move|e:KeyboardEvent|match e.key().as_str(){
                    "Escape" if !a.busy.get_untracked()=>{e.prevent_default();a.close_dialog();},
                    "Tab"=>trap_tab(e),
                    _=>(),
                }>
                <h2 id="quick-child-heading">{move||a.s(heading)}</h2>
                <p class="quiet quick-child-parent">{move||a.s(W::Parent)}": "{parent_title}</p>
                <form on:submit=move|e:SubmitEvent|{
                    e.prevent_default();
                    if a.busy.get_untracked()||a.preview.get_untracked().is_some(){return;}
                    let (p,t,parent)=parent_context.get_value();
                    let Some(mut workspace)=a.ws.get_untracked() else{return;};
                    let Some(tree)=workspace.tree_mut(&p,&t) else{return;};
                    if !tree.nodes.iter().any(|n|n.id==parent){return;}
                    let id=model::id();
                    let Some(node)=child(id.clone(),parent,&text.get_untracked()) else{return;};
                    tree.nodes.push(node);
                    a.save(workspace,Some((p,t,id)));
                }>
                    <label class="field">{move||a.s(W::Title)}
                        <input name="title" type="text" maxlength="160" required autocomplete="off"
                            on:input=move|e|text.set(event_target_value(&e)) prop:value=move||text.get()
                            disabled=move||a.busy.get()/>
                    </label>
                    <Show when=move||!a.error.get().is_empty()>
                        <p class="quick-child-error" role="alert">{move||a.error.get()}</p>
                    </Show>
                    <div class="modal-actions">
                        <button class="secondary" type="button" disabled=move||a.busy.get() on:click=move|_|a.close_dialog()>{move||a.s(W::Cancel)}</button>
                        <button class="primary" type="submit" disabled=move||a.busy.get()||text.with(|v|v.trim().is_empty())>{move||a.s(W::QuickChildSubmit)}</button>
                    </div>
                </form>
            </section>
        </div>
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CardLink, Project};

    fn task(id: &str, parent: Option<&str>, status: &str, next: &str) -> Node {
        let mut node = child(id.into(), "placeholder".into(), id).unwrap();
        node.parent_id = parent.map(str::to_owned);
        node.status = status.into();
        node.next_step = next.into();
        node
    }

    #[test]
    fn work_queue_excludes_planned_done_and_frozen_and_prioritizes_next_steps() {
        let w = Workspace {
            revision: 0,
            projects: vec![
                Project {
                    id: "media".into(),
                    title: "GooseTV".into(),
                    trees: vec![Tree {
                        links: Vec::new(),
                        id: "tv".into(),
                        title: "TV".into(),
                        nodes: vec![
                            task("Samsung", None, "doing", ""),
                            task("resume", Some("Samsung"), "doing", "Check manual pause"),
                            task("verified", Some("Samsung"), "done", "Do not show"),
                            task(
                                "frozen",
                                Some("Samsung"),
                                "frozen",
                                "Do not show frozen work",
                            ),
                        ],
                    }],
                },
                Project {
                    id: "other".into(),
                    title: "QA".into(),
                    trees: vec![Tree {
                        links: Vec::new(),
                        id: "tests".into(),
                        title: "Desktop".into(),
                        nodes: vec![
                            task("cross", None, "doing", ""),
                            task("draft", None, "todo", "Draft a fixture"),
                        ],
                    }],
                },
            ],
        };
        let (rows, total) = ranked_rows(&w, 2);
        assert_eq!(total, 3);
        assert_eq!(
            rows.iter().map(|r| r.node.as_str()).collect::<Vec<_>>(),
            ["Samsung", "resume"]
        );
        assert_eq!(
            rows[0].step,
            Some(DailyStep::Linked {
                id: "resume".into(),
                title: "resume".into()
            })
        );
        assert_eq!(rows[1].path, ["GooseTV", "TV", "Samsung"]);
        assert_eq!(
            rows[1].step,
            Some(DailyStep::Manual("Check manual pause".into()))
        );
        let (all, _) = ranked_rows(&w, 4);
        assert_eq!(all.last().unwrap().project, "other");
    }
    #[test]
    fn queue_ranks_direct_outgoing_step_before_no_step_and_keeps_manual_fallback() {
        let link = |id: &str, source: &str, target: &str| CardLink {
            id: id.into(),
            source_id: source.into(),
            target_id: target.into(),
        };
        let tree = Tree {
            id: "tree".into(),
            title: "Tree".into(),
            nodes: vec![
                task("incoming_only", None, "doing", " "),
                task("outgoing", None, "doing", "Must not shadow linked title"),
                task("done_child", Some("outgoing"), "done", ""),
                task("frozen_child", Some("outgoing"), "frozen", ""),
                task("done_target", None, "done", ""),
                task("frozen_target", None, "frozen", ""),
                task("ready", None, "todo", ""),
                task("also_ready", None, "todo", ""),
                task("manual", None, "doing", "A written step"),
            ],
            links: vec![
                link("incoming", "also_ready", "incoming_only"),
                link("out-done", "outgoing", "done_target"),
                link("out-frozen", "outgoing", "frozen_target"),
                link("out-ready", "outgoing", "ready"),
                link("out-also-ready", "outgoing", "also_ready"),
                link("manual-frozen", "manual", "frozen_target"),
            ],
        };
        let workspace = Workspace {
            revision: 0,
            projects: vec![Project {
                id: "project".into(),
                title: "Project".into(),
                trees: vec![tree],
            }],
        };
        let (rows, total) = ranked_rows(&workspace, 3);
        assert_eq!(3, total);
        assert_eq!(
            rows.iter().map(|r| r.node.as_str()).collect::<Vec<_>>(),
            ["outgoing", "manual", "incoming_only"]
        );
        assert_eq!(
            rows[0].step,
            Some(DailyStep::Linked {
                id: "ready".into(),
                title: "ready".into()
            })
        );
        assert_eq!(
            rows[1].step,
            Some(DailyStep::Manual("A written step".into()))
        );
        assert_eq!(rows[2].step, None);
    }

    #[test]
    fn quick_child_validates_title_and_uses_local_task_defaults() {
        assert!(child("n".into(), "p".into(), "  ").is_none());
        assert!(child("n".into(), "p".into(), &"я".repeat(161)).is_none());
        let n = child("n".into(), "p".into(), "  Повторить проверку  ").unwrap();
        assert_eq!(n.title, "Повторить проверку");
        assert_eq!(n.parent_id.as_deref(), Some("p"));
        assert_eq!((n.kind.as_str(), n.status.as_str()), ("task", "todo"));
        assert!(n.notes.is_empty() && n.next_step.is_empty() && n.comments.is_empty());
    }
    #[test]
    fn broken_ancestor_cycle_terminates_without_including_selected_node() {
        let nodes = vec![
            task("a", Some("b"), "doing", ""),
            task("b", Some("a"), "doing", ""),
        ];
        let tree = Tree {
            links: Vec::new(),
            id: "t".into(),
            title: "T".into(),
            nodes,
        };
        let chain = ancestors(&lookup(&tree), &tree.nodes[0]);
        assert_eq!(
            chain.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            ["b"]
        );
    }
}
