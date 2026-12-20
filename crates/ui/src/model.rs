use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Workspace {
    pub revision: u64,
    pub projects: Vec<Project>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub trees: Vec<Tree>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Tree {
    pub id: String,
    pub title: String,
    pub nodes: Vec<Node>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<CardLink>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Node {
    pub id: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub kind: String,
    pub status: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub next_step: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<NodeComment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_project_id: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CardLink {
    pub id: String,
    pub source_id: String,
    pub target_id: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct NodeComment {
    pub id: String,
    pub text: String,
}
impl Workspace {
    pub fn tree(&self, project: &str, tree: &str) -> Option<&Tree> {
        self.projects
            .iter()
            .find(|p| p.id == project)?
            .trees
            .iter()
            .find(|t| t.id == tree)
    }
    pub fn tree_mut(&mut self, project: &str, tree: &str) -> Option<&mut Tree> {
        self.projects
            .iter_mut()
            .find(|p| p.id == project)?
            .trees
            .iter_mut()
            .find(|t| t.id == tree)
    }
}
impl Tree {
    pub(crate) fn frozen_ids(&self) -> std::collections::HashSet<&str> {
        goosedesk_core::frozen_branch_ids(self.nodes.iter().map(|node| {
            (
                node.id.as_str(),
                node.parent_id.as_deref(),
                node.status == "frozen",
            )
        }))
    }

    /// Only for disposable presentation copies; never store the resulting statuses.
    pub(crate) fn mark_frozen_for_display(&mut self) {
        let frozen = self
            .frozen_ids()
            .into_iter()
            .map(str::to_owned)
            .collect::<std::collections::HashSet<_>>();
        for node in &mut self.nodes {
            if node.status != "frozen" && frozen.contains(&node.id) {
                node.status = "frozen".into();
            }
        }
    }

    pub(crate) fn remove_link_covered_by_parent(&mut self, parent: &str, child: &str) {
        self.links
            .retain(|l| l.source_id != parent || l.target_id != child);
    }

    pub fn can_parent(&self, id: &str, candidate: &str) -> bool {
        let mut current = Some(candidate);
        for _ in 0..=self.nodes.len() {
            let Some(next) = current else { return true };
            if next == id {
                return false;
            }
            current = self
                .nodes
                .iter()
                .find(|n| n.id == next)
                .and_then(|n| n.parent_id.as_deref());
        }
        false
    }
}
pub fn id() -> String {
    let date = js_sys::Date::now().to_bits();
    let random = (js_sys::Math::random() * (u32::MAX as f64)) as u32;
    format!("n-{date:x}-{random:08x}")
}

#[derive(Clone)]
pub struct Place {
    pub node: Node,
    pub x: i32,
    pub y: i32,
    pub width: i32,
}
pub fn graph(nodes: &[Node]) -> (Vec<Place>, i32, i32) {
    use std::collections::{HashMap, HashSet};
    let mut children = HashMap::<&str, Vec<&Node>>::new();
    let ids: HashSet<_> = nodes.iter().map(|n| n.id.as_str()).collect();
    for n in nodes {
        let parent = n
            .parent_id
            .as_deref()
            .filter(|parent| ids.contains(parent))
            .unwrap_or("");
        children.entry(parent).or_default().push(n);
    }
    let mut seen = HashSet::with_capacity(nodes.len());
    let mut y_values = HashMap::with_capacity(nodes.len());
    let mut result = Vec::with_capacity(nodes.len());
    let mut row = 0i32;
    // Iterative post-order traversal: very deep valid trees do not turn into
    // disconnected roots or overflow the Rust/WASM call stack.
    for root in children
        .get("")
        .into_iter()
        .flatten()
        .copied()
        .chain(nodes.iter())
    {
        if seen.contains(root.id.as_str()) {
            continue;
        }
        let mut stack = vec![(root, 0i32, false)];
        while let Some((node, level, visited)) = stack.pop() {
            let id = node.id.as_str();
            let descendants = children.get(id);
            if !visited {
                if !seen.insert(id) {
                    continue;
                }
                stack.push((node, level, true));
                for &child in descendants.into_iter().flatten().rev() {
                    if !seen.contains(child.id.as_str()) {
                        stack.push((child, level + 1, false));
                    }
                }
                continue;
            }
            let mut coords = descendants
                .into_iter()
                .flatten()
                .filter_map(|child| y_values.get(child.id.as_str()).copied());
            let y = if let Some(first) = coords.next() {
                (first + coords.last().unwrap_or(first)) / 2
            } else {
                let y = 55 + row * 122;
                row += 1;
                y
            };
            y_values.insert(id, y);
            result.push(Place {
                node: node.clone(),
                x: 310 + level * 282,
                y,
                width: if node.kind == "task" { 235 } else { 196 },
            });
        }
    }
    let width = result
        .iter()
        .map(|p| p.x + p.width + 35)
        .max()
        .unwrap_or(0)
        .max(960);
    let height = result.iter().map(|p| p.y + 57).max().unwrap_or(0).max(328);
    (result, width, height)
}

pub fn hide_folded(tree: &mut Tree, folded: &[String]) {
    use std::collections::{HashMap, HashSet};
    if folded.is_empty() {
        return;
    }
    let mut children = HashMap::<&str, Vec<&str>>::new();
    for node in &tree.nodes {
        if let Some(parent) = node.parent_id.as_deref() {
            children.entry(parent).or_default().push(&node.id);
        }
    }
    let mut to_hide = Vec::new();
    for root in folded {
        if let Some(ids) = children.get(root.as_str()) {
            to_hide.extend(ids.iter().copied());
        }
    }
    let mut hidden = HashSet::new();
    while let Some(id) = to_hide.pop() {
        if hidden.insert(id.to_owned()) {
            if let Some(ids) = children.get(id) {
                to_hide.extend(ids.iter().copied());
            }
        }
    }
    tree.nodes.retain(|n| !hidden.contains(&n.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn node(id: &str, parent: Option<&str>) -> Node {
        Node {
            id: id.into(),
            parent_id: parent.map(str::to_owned),
            title: id.into(),
            status: "todo".into(),
            kind: "task".into(),
            notes: String::new(),
            next_step: String::new(),
            comments: Vec::new(),
            linked_project_id: None,
        }
    }
    #[test]
    fn branches_and_cycle_guard() {
        let nodes = vec![
            node("a", None),
            node("b", Some("a")),
            node("c", Some("a")),
            node("d", None),
        ];
        let tree = Tree {
            links: Vec::new(),
            id: "t".into(),
            title: "T".into(),
            nodes,
        };
        assert!(!tree.can_parent("a", "c"));
        assert!(tree.can_parent("b", "d"));
        let (places, _, _) = graph(&tree.nodes);
        assert_eq!(places.len(), 4);
        assert_eq!(places.iter().find(|p| p.node.id == "b").unwrap().x, 592);
    }
}
