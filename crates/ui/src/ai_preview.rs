//! Display only proposal changes in this tree; never store or export comparison data.
use std::collections::{HashMap, HashSet};

use leptos::prelude::*;

use crate::{
    App, W, focus_after_render,
    locale::Lang,
    model::{Node, Tree},
};

struct FieldChange {
    label: W,
    before: String,
    after: String,
}

struct CardChange {
    id: String,
    title: String,
    can_jump: bool,
    fields: Vec<FieldChange>,
}

fn card_changes(before: &Tree, after: &Tree, affected: &[String], lang: Lang) -> Vec<CardChange> {
    let old: HashMap<_, _> = before.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let allowed: HashSet<_> = affected.iter().map(String::as_str).collect();
    after
        .nodes
        .iter()
        .filter_map(|node| {
            if !allowed.contains(node.id.as_str()) {
                return None;
            }
            let prior = old.get(node.id.as_str()).copied();
            let mut fields: Vec<_> = [
                (
                    W::Notes,
                    prior.map_or("", |n| &n.notes),
                    node.notes.as_str(),
                ),
                (
                    W::Next,
                    prior.map_or("", |n| &n.next_step),
                    node.next_step.as_str(),
                ),
            ]
            .into_iter()
            .filter(|(_, before, after)| before != after)
            .map(|(label, before, after)| FieldChange {
                label,
                before: before.into(),
                after: after.into(),
            })
            .collect();
            // The server highlights descendants which moved with a branch; display
            // rows only for cards whose own fields/edge changed. Never read comments.
            if let Some(prior) = prior {
                // Compare the persistent fields, not translated status text. Parent references
                // stay scoped: do not fetch or display notes or another tree's records.
                for (label, changed, old_value, new_value) in [
                    (
                        W::Title,
                        prior.title != node.title,
                        prior.title.as_str(),
                        node.title.as_str(),
                    ),
                    (
                        W::Status,
                        prior.status != node.status,
                        crate::status(lang, &prior.status),
                        crate::status(lang, &node.status),
                    ),
                    (
                        W::Kind,
                        prior.kind != node.kind,
                        crate::kind(lang, &prior.kind),
                        crate::kind(lang, &node.kind),
                    ),
                    (
                        W::Parent,
                        prior.parent_id != node.parent_id,
                        prior
                            .parent_id
                            .as_deref()
                            .unwrap_or(crate::text(lang, W::Root)),
                        node.parent_id
                            .as_deref()
                            .unwrap_or(crate::text(lang, W::Root)),
                    ),
                ] {
                    if changed {
                        fields.push(FieldChange {
                            label,
                            before: old_value.into(),
                            after: new_value.into(),
                        });
                    }
                }
            }
            if prior.is_some() && fields.is_empty() {
                return None;
            }
            Some(CardChange {
                id: node.id.clone(),
                title: node.title.clone(),
                can_jump: prior.is_some(),
                fields,
            })
        })
        .collect()
}

fn ancestors(tree: &Tree, id: &str) -> Option<HashSet<String>> {
    let parents: HashMap<_, _> = tree
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.parent_id.as_deref()))
        .collect();
    let mut unseen = *parents.get(id)?;
    let mut result = HashSet::new();
    while let Some(next) = unseen {
        if !result.insert(next.to_owned()) {
            break;
        }
        unseen = parents.get(next).copied().flatten();
    }
    Some(result)
}

fn select_changed(a: App, id: &str) {
    if a.busy.get_untracked() {
        return;
    }
    let (project, tree) = a.ids();
    let valid = a.ws.with_untracked(|ws| {
        let current = ws.as_ref()?;
        let saved = current.tree(&project, &tree)?;
        if !saved.nodes.iter().any(|node: &Node| node.id == id) {
            return None;
        }
        a.preview.with_untracked(|preview| {
            let preview = preview.as_ref()?;
            if current.revision != preview.workspace.revision
                || !preview.affected_node_ids.iter().any(|n| n == id)
            {
                return None;
            }
            ancestors(preview.workspace.tree(&project, &tree)?, id)
        })
    });
    let Some(parents) = valid else { return };
    if a.folded
        .with_untracked(|folded| folded.iter().any(|n| parents.contains(n)))
    {
        a.folded
            .update(|folded| folded.retain(|n| !parents.contains(n)));
    }
    // choose_node intentionally neither changes saved selection nor re-exports
    // while a preview is open. The captured patch scope remains unchanged.
    a.choose_node(id.to_owned());
    focus_after_render(".node.selected, .list-node.selected");
}

#[component]
pub(super) fn PreviewChanges(a: App) -> impl IntoView {
    view! {
        {move || {
            let project = a.project.get();
            let tree = a.tree.get();
            let locale = a.lang.get();
            let preview = a.preview.with(|value| {
                let preview = value.as_ref()?;
                let changes = match locale {
                    Lang::En if !preview.changes_en.is_empty() => &preview.changes_en,
                    Lang::Uk if !preview.changes_uk.is_empty() => &preview.changes_uk,
                    _ => &preview.changes,
                }.clone();
                let cards = a.ws.with(|ws| {
                    let saved = ws.as_ref()?;
                    if saved.revision != preview.workspace.revision { return None; }
                    Some(card_changes(
                        saved.tree(&project, &tree)?,
                        preview.workspace.tree(&project, &tree)?,
                        &preview.affected_node_ids,
                        locale,
                    ))
                }).unwrap_or_default();
                Some((changes, cards))
            });
            preview.map(|(changes, cards)| view! {
                <ul class="changes">{changes.into_iter().map(|line| view! { <li>{line}</li> }).collect_view()}</ul>
                {(!cards.is_empty()).then(|| view! {
                    <section class="preview-cards" aria-label=move || a.s(W::PreviewCards)>
                        <h3>{move || a.s(W::PreviewCards)}</h3>
                        {cards.into_iter().map(|card| {
                            let id = card.id;
                            let title = card.title;
                            let button_title = title.clone();
                            view! {
                                <article class="preview-card">
                                    <header class="preview-card-heading">
                                        <h4>{title}</h4>
                                        {card.can_jump.then(|| view! {
                                            <button type="button" class="secondary preview-jump"
                                                aria-label=move || format!("{}: {button_title}", a.s(W::PreviewJump))
                                                disabled=move || a.busy.get()
                                                on:click=move |_| select_changed(a, &id)>
                                                {move || a.s(W::PreviewJump)}
                                            </button>
                                        })}
                                    </header>
                                    {card.fields.into_iter().map(|field| {
                                        let label = field.label;
                                        let is_before_empty = field.before.is_empty();
                                        let is_after_empty = field.after.is_empty();
                                        let before = if is_before_empty { a.s(W::PreviewEmpty).to_owned() } else { field.before };
                                        let after = if is_after_empty { a.s(W::PreviewEmpty).to_owned() } else { field.after };
                                        view! {
                                            <div class="preview-field">
                                                <h5>{move || a.s(label)}</h5>
                                                <dl>
                                                    <dt>{move || a.s(W::PreviewBefore)}</dt>
                                                    <dd class:preview-empty=is_before_empty>{before}</dd>
                                                    <dt>{move || a.s(W::PreviewAfter)}</dt>
                                                    <dd class:preview-empty=is_after_empty>{after}</dd>
                                                </dl>
                                            </div>
                                        }
                                    }).collect_view()}
                                </article>
                            }
                        }).collect_view()}
                    </section>
                })}
            })
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NodeComment;

    fn node(id: &str, notes: &str, next_step: &str) -> Node {
        Node {
            id: id.into(),
            title: id.into(),
            kind: "task".into(),
            status: "todo".into(),
            parent_id: None,
            notes: notes.into(),
            next_step: next_step.into(),
            comments: vec![NodeComment {
                id: "private".into(),
                text: "private comment".into(),
            }],
            linked_project_id: None,
        }
    }
    fn tree(nodes: Vec<Node>) -> Tree {
        Tree {
            links: Vec::new(),
            id: "roadmap".into(),
            title: "Карта".into(),
            nodes,
        }
    }

    #[test]
    fn diff_is_scoped_only_to_changed_fields_and_never_adds_comment_text() {
        let original = tree(vec![
            node("a", "старе", ""),
            node("b", "keep", "also keep"),
            node("outside", "outside", ""),
        ]);
        let edited = tree(vec![
            node("a", "нове", "next"),
            node("outside", "changed outside", ""),
            node("new", "", "start"),
        ]);
        let cards = card_changes(
            &original,
            &edited,
            &["a".into(), "b".into(), "new".into()],
            Lang::Uk,
        );
        assert_eq!(cards.len(), 2);
        assert!(cards[0].can_jump);
        assert_eq!(cards[0].fields[0].before, "старе");
        assert_eq!(cards[0].fields[0].after, "нове");
        assert_eq!(cards[0].fields[1].before, "");
        assert_eq!(cards[0].fields[1].after, "next");
        assert!(!cards[1].can_jump);
        assert_eq!(cards[1].fields[0].after, "start");
        assert!(
            cards
                .iter()
                .flat_map(|card| &card.fields)
                .all(|field| !field.before.contains("private comment")
                    && !field.after.contains("private comment"))
        );
    }

    #[test]
    fn structural_changes_have_readable_pairs_even_with_empty_notes() {
        let a = node("a", "", "");
        let mut edited = a.clone();
        edited.status = "doing".into();
        edited.kind = "milestone".into();
        edited.parent_id = Some("b".into());
        let before = tree(vec![a, node("b", "", "")]);
        let after = tree(vec![edited, node("b", "", "")]);
        for lang in [Lang::Ru, Lang::Uk, Lang::En] {
            let cards = card_changes(&before, &after, &["a".into()], lang);
            assert_eq!(cards.len(), 1);
            let value = |label| cards[0].fields.iter().find(|v| v.label == label).unwrap();
            assert_eq!(value(W::Status).before, crate::status(lang, "todo"));
            assert_eq!(value(W::Status).after, crate::status(lang, "doing"));
            assert_eq!(value(W::Kind).before, crate::kind(lang, "task"));
            assert_eq!(value(W::Parent).before, crate::text(lang, W::Root));
            assert_eq!(value(W::Parent).after, "b");
        }
    }

    #[test]
    fn unchanged_descendants_do_not_fill_card_change_list() {
        let mut parent = node("parent", "notes", "");
        let mut child = node("child", "different notes", "");
        child.parent_id = Some("parent".into());
        let before = tree(vec![parent.clone(), child.clone()]);
        parent.title = "Новое имя".into();
        let after = tree(vec![parent, child]);
        let result = card_changes(
            &before,
            &after,
            &["child".into(), "parent".into()],
            Lang::Ru,
        );
        assert_eq!(result.len(), 1);
        assert!(result[0].can_jump);
        assert_eq!(result[0].fields.len(), 1);
        assert_eq!(result[0].fields[0].label, W::Title);
        assert_eq!(result[0].fields[0].before, "parent");
        assert_eq!(result[0].fields[0].after, "Новое имя");
        assert_eq!(
            ancestors(&after, "child"),
            Some(HashSet::from(["parent".into()]))
        );
    }
}
