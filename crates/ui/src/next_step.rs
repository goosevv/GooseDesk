//! The inspector suggests only direct outgoing links in the current tree.
use crate::{
    App, Icon, W,
    model::{Node, Tree},
    node_menu,
};
use leptos::prelude::*;
use std::collections::{HashMap, HashSet};
use wasm_bindgen::{JsCast, closure::Closure};

/// First open child, then first open outgoing link, in stored order.
pub(super) struct LinkedSteps<'a>(HashMap<&'a str, &'a Node>);

impl<'a> LinkedSteps<'a> {
    pub(super) fn new(tree: &'a Tree) -> Self {
        let frozen = tree.frozen_ids();
        let open = |node: &Node| {
            matches!(node.status.as_str(), "todo" | "doing") && !frozen.contains(node.id.as_str())
        };
        let mut steps = HashMap::new();
        for node in tree.nodes.iter().filter(|n| open(n)) {
            if let Some(parent) = node.parent_id.as_deref().filter(|id| *id != node.id) {
                steps.entry(parent).or_insert(node);
            }
        }
        if !tree.links.is_empty() {
            let by_id: HashMap<_, _> = tree.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
            for link in &tree.links {
                if link.source_id != link.target_id
                    && !frozen.contains(link.source_id.as_str())
                    && let Some(target) = by_id.get(link.target_id.as_str()).filter(|n| open(n))
                {
                    steps.entry(link.source_id.as_str()).or_insert(target);
                }
            }
        }
        Self(steps)
    }

    pub(super) fn get(&self, source: &str) -> Option<&'a Node> {
        self.0.get(source).copied()
    }
}

pub(super) fn linked_step<'a>(tree: &'a Tree, source: &str) -> Option<&'a Node> {
    LinkedSteps::new(tree).get(source)
}

fn ancestors<'a>(tree: &'a Tree, target: &'a Node) -> HashSet<&'a str> {
    let by_id: HashMap<_, _> = tree.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut chain = HashSet::new();
    let mut parent = target.parent_id.as_deref();
    while let Some(id) = parent {
        if id == target.id || !chain.insert(id) {
            break;
        }
        parent = by_id.get(id).and_then(|n| n.parent_id.as_deref());
    }
    chain
}

fn navigate(a: App, source: &str, expected: &str) {
    if a.busy.get_untracked() || a.node.with_untracked(|id| id != source) {
        return;
    }
    let Some(tree) = untrack(|| a.tree_view()) else {
        return;
    };
    let Some(target) = linked_step(&tree, source).filter(|n| n.id == expected) else {
        return;
    };
    let list = a.list.get_untracked();
    let scope = a.ids();
    let id = target.id.clone();
    let prefix = if list { "list-node-" } else { "canvas-node-" };
    let focus = format!("{prefix}{id}");
    let opened_fold = if list {
        false
    } else {
        let chain = ancestors(&tree, target);
        let changed = a
            .folded
            .with_untracked(|folds| folds.iter().any(|n| chain.contains(n.as_str())));
        if changed {
            a.folded
                .update(|folds| folds.retain(|n| !chain.contains(n.as_str())));
        }
        changed
    };
    // Same-tree navigation must not dismiss a pinned AI preview or switch views.
    a.choose_node(id.clone());
    let focus_target = move || {
        node_menu::focus_id_when(focus, move || {
            a.ids() == scope
                && a.list.get_untracked() == list
                && a.node.with_untracked(|selected| *selected == id)
        });
    };
    if opened_fold {
        // Unfold reconstructs the canvas. Let its initial camera restore finish
        // before native focus scrolls to the revealed card.
        if let Some(window) = web_sys::window() {
            let run = Closure::once_into_js(focus_target);
            let _ = window.request_animation_frame(run.unchecked_ref());
        }
    } else {
        focus_target();
    }
}

#[component]
pub(super) fn NextStep(
    a: App,
    source: String,
    target: Option<(String, String)>,
    manual: String,
) -> impl IntoView {
    view! {
        <small class="quiet">{move||a.s(W::Next)}</small>
        {match target {
            Some((id,title))=>{
                let tooltip=title.clone();
                view!{
                    <button type="button" class="next-card-link" title=tooltip
                        disabled=move||a.busy.get() on:click=move|_|navigate(a,&source,&id)>
                        <span>{title}</span><Icon name="chevron-right"/>
                    </button>
                }.into_any()
            },
            None=>view!{
                <p class="quiet">{move||a.s(W::NoLinkedStep)}</p>
                {(!manual.trim().is_empty()).then(||view!{
                    <div class="next-step-note">
                        <small class="quiet">{move||a.s(W::NextNote)}</small>
                        <span class="inspector-note">{manual}</span>
                    </div>
                })}
            }.into_any(),
        }}
    }
}
