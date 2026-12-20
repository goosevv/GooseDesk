//! GooseDesk's persisted tree model and its validation rules.
pub mod branch_recipe;
pub mod repository_url;
pub mod transfer;

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

pub const MAX_PROJECTS: usize = 100;
pub const MAX_TREES: usize = 50;
pub const MAX_NODES: usize = 10_000;
pub const MAX_CARD_LINKS: usize = 20_000;
pub const MAX_CARD_LINKS_PER_TREE: usize = 5_000;
pub const MAX_WORKSPACE_TEXT: usize = 1_000_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub revision: u64,
    pub projects: Vec<Project>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub trees: Vec<Tree>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    pub id: String,
    pub title: String,
    pub nodes: Vec<Node>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<CardLink>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub parent_id: Option<String>,
    pub title: String,
    pub kind: Kind,
    pub status: Status,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub next_step: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<NodeComment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_project_id: Option<String>,
}
/// An independent directed relationship. It never changes branch ancestry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CardLink {
    pub id: String,
    pub source_id: String,
    pub target_id: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct NodeComment {
    pub id: String,
    pub text: String,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Idea,
    Milestone,
    #[default]
    Task,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Todo,
    Doing,
    Done,
    Frozen,
}
impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idea => "idea",
            Self::Milestone => "milestone",
            Self::Task => "task",
        }
    }
}
impl Status {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Done => "done",
            Self::Frozen => "frozen",
        }
    }
}

#[derive(Debug, Error)]
pub enum ModelError {
    #[error("{0}")]
    Invalid(String),
    #[error("Project or tree not found")]
    ScopeNotFound,
    #[error("Node not found in the selected tree")]
    NodeNotFound,
}
fn invalid(message: &str) -> ModelError {
    ModelError::Invalid(message.to_owned())
}
fn check_title(title: &str) -> Result<(), ModelError> {
    if title.trim().is_empty() || title.chars().count() > 160 || title.chars().any(char::is_control)
    {
        Err(invalid("A title must be a single line of 1–160 characters"))
    } else {
        Ok(())
    }
}

fn check_id(id: &str) -> Result<(), ModelError> {
    if id.is_empty()
        || id.len() > 80
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(invalid("Invalid ID"));
    }
    Ok(())
}

fn use_id<'a>(ids: &mut HashSet<&'a str>, id: &'a str) -> Result<(), ModelError> {
    check_id(id)?;
    ids.insert(id)
        .then_some(())
        .ok_or_else(|| invalid("IDs must be unique"))
}

/// Status inherited through parent edges, including every explicitly frozen root.
/// Traverse iteratively so the deepest valid branch is safe on native and WASM.
pub fn frozen_branch_ids<'a>(
    nodes: impl IntoIterator<Item = (&'a str, Option<&'a str>, bool)>,
) -> HashSet<&'a str> {
    let mut children = HashMap::<&str, Vec<&str>>::new();
    let mut pending = Vec::new();
    for (id, parent, frozen) in nodes {
        if let Some(parent) = parent {
            children.entry(parent).or_default().push(id);
        }
        if frozen {
            pending.push(id);
        }
    }

    let mut frozen = HashSet::new();
    while let Some(id) = pending.pop() {
        if frozen.insert(id)
            && let Some(descendants) = children.get(id)
        {
            pending.extend(descendants.iter().copied());
        }
    }
    frozen
}

impl Tree {
    pub fn frozen_ids(&self) -> HashSet<&str> {
        frozen_branch_ids(self.nodes.iter().map(|node| {
            (
                node.id.as_str(),
                node.parent_id.as_deref(),
                node.status == Status::Frozen,
            )
        }))
    }

    /// A structural edit can promote a supplemental edge into a parent edge.
    /// Remove only the redundant forward edge after that edit, before commit.
    pub fn prune_redundant_parent_links(&mut self) {
        let parents: HashMap<_, _> = self
            .nodes
            .iter()
            .filter_map(|n| n.parent_id.as_deref().map(|p| (n.id.as_str(), p)))
            .collect();
        self.links
            .retain(|l| parents.get(l.target_id.as_str()).copied() != Some(l.source_id.as_str()));
    }

    /// IDs in an attached subtree, including its root. Traversal is iterative.
    pub fn branch_ids(&self, root: &str) -> Result<HashSet<String>, ModelError> {
        if !self.nodes.iter().any(|node| node.id == root) {
            return Err(ModelError::NodeNotFound);
        }
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        for node in &self.nodes {
            if let Some(parent) = node.parent_id.as_deref() {
                children.entry(parent).or_default().push(&node.id);
            }
        }
        let mut found = HashSet::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            if found.insert(id.to_owned())
                && let Some(kids) = children.get(id)
            {
                stack.extend(kids);
            }
        }
        Ok(found)
    }

    /// Copy a branch without losing its external attachment parent.
    pub fn attached_branch(&self, root: &str) -> Result<Self, ModelError> {
        let ids = self.branch_ids(root)?;
        Ok(Self {
            id: self.id.clone(),
            title: self.title.clone(),
            nodes: self
                .nodes
                .iter()
                .filter(|node| ids.contains(&node.id))
                .cloned()
                .collect(),
            links: self
                .links
                .iter()
                .filter(|link| ids.contains(&link.source_id) && ids.contains(&link.target_id))
                .cloned()
                .collect(),
        })
    }

    /// Export only a branch, hiding the attachment parent which is outside its scope.
    pub fn detached_branch(&self, root: &str) -> Result<Self, ModelError> {
        let mut tree = self.attached_branch(root)?;
        // AI exports get the selected hierarchy and authored content only,
        // not navigation metadata or references to other projects.
        for node in &mut tree.nodes {
            if node.id == root {
                node.parent_id = None;
            }
            node.linked_project_id = None;
        }
        tree.links.clear();
        Ok(tree)
    }
}

#[cfg(test)]
mod frozen_branch_tests {
    use super::*;

    #[test]
    fn inheritance_preserves_explicit_states_and_stops_at_parent_boundaries() {
        let mut ws = Workspace::demo();
        let tree = &mut ws.projects[0].trees[0];
        tree.nodes[0].status = Status::Frozen;
        tree.nodes[2].status = Status::Frozen;
        tree.links.push(CardLink {
            id: "ordinary-link".into(),
            source_id: "demo-landing".into(),
            target_id: "demo-copy".into(),
        });
        let mut unrelated = tree.nodes[3].clone();
        unrelated.id = "outside".into();
        unrelated.parent_id = None;
        tree.links.push(CardLink {
            id: "cross-branch-link".into(),
            source_id: "demo-landing".into(),
            target_id: unrelated.id.clone(),
        });
        tree.nodes.push(unrelated);
        assert_eq!(tree.frozen_ids().len(), 4);
        assert!(!tree.frozen_ids().contains("outside"));
        assert_eq!(tree.nodes[1].status, Status::Doing);
        tree.nodes[1].parent_id = Some("outside".into());
        assert!(!tree.frozen_ids().contains("demo-landing"));
        tree.nodes[0].status = Status::Todo;
        assert_eq!(tree.frozen_ids(), HashSet::from(["demo-copy"]));
        assert_eq!(tree.nodes[1].status, Status::Doing);
    }

    #[test]
    fn inheritance_reaches_a_very_deep_unordered_tree() {
        let ids: Vec<_> = (0..MAX_NODES).map(|i| format!("id-{i}")).collect();
        let nodes = ids.iter().enumerate().rev().map(|(i, id)| {
            (
                id.as_str(),
                i.checked_sub(1).map(|p| ids[p].as_str()),
                i == 0,
            )
        });
        assert_eq!(frozen_branch_ids(nodes).len(), MAX_NODES);
    }
}

impl Workspace {
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.projects.len() > MAX_PROJECTS {
            return Err(invalid("Too many projects"));
        }
        let mut ids = HashSet::new();
        let mut count = 0;
        let mut link_count = 0;
        let mut text = 0;
        let project_ids: HashSet<_> = self.projects.iter().map(|p| p.id.as_str()).collect();
        let mut references = HashSet::new();
        for project in &self.projects {
            use_id(&mut ids, &project.id)?;
            check_title(&project.title)?;
            text += project.title.len();
            if project.trees.len() > MAX_TREES {
                return Err(invalid("Too many trees in a project"));
            }
            for tree in &project.trees {
                use_id(&mut ids, &tree.id)?;
                check_title(&tree.title)?;
                text += tree.title.len();
                count += tree.nodes.len();
                if count > MAX_NODES {
                    return Err(invalid("Too many nodes in the workspace"));
                }
                let mut parents = HashMap::with_capacity(tree.nodes.len());
                for node in &tree.nodes {
                    use_id(&mut ids, &node.id)?;
                    check_title(&node.title)?;
                    if let Some(target) = node.linked_project_id.as_deref() {
                        check_id(target)?;
                        if target == project.id {
                            return Err(invalid("A card cannot link to its own project"));
                        }
                        references.insert(target);
                    }
                    if node.notes.len() > 32_768 || node.next_step.len() > 4_096 {
                        return Err(invalid("Notes or next step exceed their size limits"));
                    }
                    text += node.title.len() + node.notes.len() + node.next_step.len();
                    if node.comments.len() > 256 {
                        return Err(invalid("A node can have at most 256 comments"));
                    }
                    for comment in &node.comments {
                        use_id(&mut ids, &comment.id)?;
                        if comment.text.trim().is_empty() || comment.text.len() > 8192 {
                            return Err(invalid(
                                "Comments must have 1–8192 bytes of nonempty text",
                            ));
                        }
                        text += comment.text.len();
                    }
                    if text > MAX_WORKSPACE_TEXT {
                        return Err(invalid("Workspace text exceeds its size limit"));
                    }
                    parents.insert(node.id.as_str(), node.parent_id.as_deref());
                }
                link_count += tree.links.len();
                if tree.links.len() > MAX_CARD_LINKS_PER_TREE || link_count > MAX_CARD_LINKS {
                    return Err(invalid("Too many supplemental card links"));
                }
                let mut pairs = HashSet::with_capacity(tree.links.len());
                for link in &tree.links {
                    use_id(&mut ids, &link.id)?;
                    let source = link.source_id.as_str();
                    let target = link.target_id.as_str();
                    if source == target {
                        return Err(invalid("A card cannot link to itself"));
                    }
                    if !parents.contains_key(source) || !parents.contains_key(target) {
                        return Err(invalid(
                            "Both cards of a supplemental link must be in the same tree",
                        ));
                    }
                    if parents.get(target).copied().flatten() == Some(source) {
                        return Err(invalid(
                            "A supplemental card link cannot duplicate a direct parent relationship",
                        ));
                    }
                    if !pairs.insert((source, target)) {
                        return Err(invalid("Duplicate supplemental card link"));
                    }
                }
                // Follow each parent chain iteratively, caching the completed paths.
                // This handles deep trees in linear time without recursive stack growth.
                let mut done = HashSet::with_capacity(parents.len());
                let mut path = HashSet::new();
                for first in parents.keys() {
                    let mut cursor = Some(*first);
                    while let Some(id) = cursor {
                        if done.contains(id) {
                            break;
                        }
                        if !path.insert(id) {
                            return Err(invalid("Tree cannot contain a parent cycle"));
                        }
                        cursor = *parents
                            .get(id)
                            .ok_or_else(|| invalid("Parent must be in the same tree"))?;
                    }
                    done.extend(path.drain());
                }
            }
        }
        if text > MAX_WORKSPACE_TEXT {
            return Err(invalid("Workspace text exceeds its size limit"));
        }
        // Missing targets are intentional tombstones after project deletion.
        // Reject an ID that resolves to an existing nonproject object, however.
        if references
            .iter()
            .any(|id| ids.contains(id) && !project_ids.contains(id))
        {
            return Err(invalid("A linked project ID must refer to a project"));
        }
        Ok(())
    }

    pub fn tree(&self, project_id: &str, tree_id: &str) -> Result<(&Project, &Tree), ModelError> {
        let project = self
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .ok_or(ModelError::ScopeNotFound)?;
        let tree = project
            .trees
            .iter()
            .find(|t| t.id == tree_id)
            .ok_or(ModelError::ScopeNotFound)?;
        Ok((project, tree))
    }

    pub fn tree_mut(&mut self, project_id: &str, tree_id: &str) -> Result<&mut Tree, ModelError> {
        self.projects
            .iter_mut()
            .find(|p| p.id == project_id)
            .and_then(|p| p.trees.iter_mut().find(|t| t.id == tree_id))
            .ok_or(ModelError::ScopeNotFound)
    }

    /// Starter content from the release demo, for newly created workspaces only.
    pub fn demo() -> Self {
        fn node(
            id: &str,
            parent_id: Option<&str>,
            title: &str,
            kind: Kind,
            status: Status,
            notes: &str,
            next_step: &str,
        ) -> Node {
            Node {
                id: id.into(),
                parent_id: parent_id.map(str::to_owned),
                title: title.into(),
                kind,
                status,
                notes: notes.into(),
                next_step: next_step.into(),
                comments: Vec::new(),
                linked_project_id: None,
            }
        }

        Self {
            revision: 0,
            projects: vec![
                Project {
                    id: "demo-launch".into(),
                    title: "Запуск сайта".into(),
                    trees: vec![Tree {
                        links: Vec::new(),
                        id: "demo-launch-plan".into(),
                        title: "План запуска".into(),
                        nodes: vec![
                            node(
                                "demo-launch-root",
                                None,
                                "Запуск сайта",
                                Kind::Milestone,
                                Status::Todo,
                                "",
                                "",
                            ),
                            node(
                                "demo-landing",
                                Some("demo-launch-root"),
                                "Собрать лендинг",
                                Kind::Task,
                                Status::Doing,
                                "Черновик первого экрана",
                                "Проверить форму",
                            ),
                            node(
                                "demo-copy",
                                Some("demo-launch-root"),
                                "Подготовить тексты",
                                Kind::Task,
                                Status::Done,
                                "",
                                "",
                            ),
                            node(
                                "demo-photos",
                                Some("demo-launch-root"),
                                "Подобрать изображения",
                                Kind::Task,
                                Status::Todo,
                                "",
                                "",
                            ),
                        ],
                    }],
                },
                Project {
                    id: "demo-book-club".into(),
                    title: "Клуб читателей".into(),
                    trees: vec![Tree {
                        links: Vec::new(),
                        id: "demo-book-meeting".into(),
                        title: "Ближайшая встреча".into(),
                        nodes: vec![node(
                            "demo-book",
                            None,
                            "Выбрать книгу",
                            Kind::Task,
                            Status::Doing,
                            "",
                            "Собрать три предложения",
                        )],
                    }],
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_is_valid() {
        let workspace = Workspace::demo();
        workspace.validate().unwrap();
        assert_eq!(workspace.revision, 0);
        let [launch, club] = workspace.projects.as_slice() else {
            panic!("Expected two starter projects")
        };
        assert_eq!(
            (&*launch.title, &*launch.trees[0].title),
            ("Запуск сайта", "План запуска")
        );
        assert_eq!(
            (&*club.title, &*club.trees[0].title),
            ("Клуб читателей", "Ближайшая встреча")
        );
        let nodes = &launch.trees[0].nodes;
        assert_eq!(nodes.len(), 4);
        assert_eq!(nodes[1].next_step, "Проверить форму");
        assert_eq!(nodes[1].status, Status::Doing);
        assert_eq!(nodes[2].status, Status::Done);
        assert_eq!(club.trees[0].nodes[0].next_step, "Собрать три предложения");
    }
    #[test]
    fn comments_are_compatible_with_old_database_records_and_validated() {
        let mut legacy = serde_json::to_value(Workspace::demo()).unwrap();
        assert!(
            legacy["projects"][0]["trees"][0]["nodes"][0]
                .get("comments")
                .is_none()
        );
        let old = serde_json::from_value::<Workspace>(legacy.clone()).unwrap();
        assert!(old.projects[0].trees[0].nodes[0].comments.is_empty());
        legacy["projects"][0]["trees"][0]["nodes"][0]["comments"] =
            serde_json::json!([{"id":"comment-1","text":"Перевірити ще раз"}]);
        let new = serde_json::from_value::<Workspace>(legacy.clone()).unwrap();
        new.validate().unwrap();
        assert_eq!(
            new.projects[0].trees[0].nodes[0].comments[0].text,
            "Перевірити ще раз"
        );
        legacy["projects"][0]["trees"][0]["nodes"][0]["comments"][0]["text"] = "   ".into();
        assert!(
            serde_json::from_value::<Workspace>(legacy)
                .unwrap()
                .validate()
                .is_err()
        );
    }
    #[test]
    fn cycles_and_external_parents_are_rejected() {
        let mut ws = Workspace::demo();
        let root = &mut ws.projects[0].trees[0].nodes[0];
        root.parent_id = Some("demo-landing".into());
        assert!(ws.validate().is_err());
        ws.projects[0].trees[0].nodes[0].parent_id = Some("other".into());
        assert!(ws.validate().is_err());
    }
    #[test]
    fn ids_are_global_not_just_per_tree() {
        let mut ws = Workspace::demo();
        ws.projects[0].trees[0].nodes[0].id = ws.projects[0].id.clone();
        assert!(ws.validate().is_err());
    }
}

#[cfg(test)]
mod relations_tests {
    use super::*;

    fn edge(id: &str, source: &str, target: &str) -> CardLink {
        CardLink {
            id: id.into(),
            source_id: source.into(),
            target_id: target.into(),
        }
    }

    #[test]
    fn relationships_preserve_one_parent_and_accept_multiple_incoming_and_link_cycles() {
        let mut ws = Workspace::demo();
        let other = ws.projects[1].id.clone();
        let tree = &mut ws.projects[0].trees[0];
        let parent = tree.nodes[1].parent_id.clone();
        tree.nodes[1].linked_project_id = Some(other);
        tree.links = vec![
            edge("link_a", "demo-copy", "demo-landing"),
            edge("link_b", "demo-photos", "demo-landing"),
            edge("link_c", "demo-landing", "demo-copy"),
        ];
        assert_eq!(tree.nodes[1].parent_id, parent);
        assert_eq!(
            tree.branch_ids("demo-landing").unwrap(),
            HashSet::from(["demo-landing".into()])
        );
        let safe = tree.detached_branch("demo-landing").unwrap();
        assert!(safe.links.is_empty() && safe.nodes[0].linked_project_id.is_none());
        assert!(safe.nodes[0].parent_id.is_none());
        ws.validate().unwrap();
        let serialized = serde_json::to_string(&ws).unwrap();
        assert_eq!(serde_json::from_str::<Workspace>(&serialized).unwrap(), ws);
    }

    #[test]
    fn validation_rejects_self_duplicates_foreign_nodes_and_wrong_kind_target() {
        let mut ws = Workspace::demo();
        let pid = ws.projects[0].id.clone();
        ws.projects[0].trees[0].nodes[1].linked_project_id = Some(pid);
        assert!(ws.validate().is_err());
        ws.projects[0].trees[0].nodes[1].linked_project_id = Some("demo-launch-plan".into());
        assert!(ws.validate().is_err());
        // Missing/deleted project references remain inert, so an Undo can
        // relink the card to the same stable ID without guessing by name.
        ws.projects[0].trees[0].nodes[1].linked_project_id = Some("missing-project".into());
        ws.validate().unwrap();
        for bad in [
            vec![edge("x", "demo-landing", "demo-landing")],
            vec![edge("x", "demo-landing", "unknown-node")],
            vec![edge("demo-copy", "demo-landing", "demo-copy")],
            vec![
                edge("x", "demo-landing", "demo-copy"),
                edge("y", "demo-landing", "demo-copy"),
            ],
        ] {
            ws.projects[0].trees[0].links = bad;
            assert!(ws.validate().is_err());
        }
    }

    #[test]
    fn direct_parent_is_not_a_supplemental_edge_but_its_reverse_is_valid() {
        let mut ws = Workspace::demo();
        ws.projects[0].trees[0].links = vec![
            edge("reverse", "demo-landing", "demo-launch-root"),
            edge("unrelated", "demo-copy", "demo-landing"),
        ];
        ws.validate().unwrap();
        ws.projects[0].trees[0]
            .links
            .push(edge("duplicate", "demo-launch-root", "demo-landing"));
        assert!(
            ws.validate()
                .unwrap_err()
                .to_string()
                .contains("direct parent")
        );
        let invalid_bundle = crate::transfer::Bundle {
            format: crate::transfer::FORMAT.into(),
            version: crate::transfer::VERSION,
            projects: ws.projects.clone(),
            positions: vec![],
        };
        assert!(invalid_bundle.into_parts().is_err());
        ws.projects[0].trees[0].prune_redundant_parent_links();
        ws.validate().unwrap();
        assert_eq!(
            ws.projects[0].trees[0]
                .links
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
            ["reverse", "unrelated"]
        );
    }

    #[test]
    fn legacy_workspace_serializes_without_relationship_fields() {
        let legacy = serde_json::to_string(&Workspace::demo()).unwrap();
        assert!(!legacy.contains("linked_project_id") && !legacy.contains("\"links\""));
        let parsed = serde_json::from_str::<Workspace>(&legacy).unwrap();
        assert_eq!(parsed, Workspace::demo());
    }
}
