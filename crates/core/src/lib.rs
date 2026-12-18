//! GooseDesk's persisted tree model and its validation rules.
pub mod repository_url;
pub mod transfer;

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

pub const MAX_PROJECTS: usize = 100;
pub const MAX_TREES: usize = 50;
pub const MAX_NODES: usize = 10_000;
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

fn use_id<'a>(ids: &mut HashSet<&'a str>, id: &'a str) -> Result<(), ModelError> {
    if id.is_empty()
        || id.len() > 80
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(invalid("Invalid ID"));
    }
    ids.insert(id)
        .then_some(())
        .ok_or_else(|| invalid("IDs must be unique"))
}

impl Tree {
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
        })
    }

    /// Export only a branch, hiding the attachment parent which is outside its scope.
    pub fn detached_branch(&self, root: &str) -> Result<Self, ModelError> {
        let mut tree = self.attached_branch(root)?;
        if let Some(node) = tree.nodes.iter_mut().find(|n| n.id == root) {
            node.parent_id = None;
        }
        Ok(tree)
    }
}

impl Workspace {
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.projects.len() > MAX_PROJECTS {
            return Err(invalid("Too many projects"));
        }
        let mut ids = HashSet::new();
        let mut count = 0;
        let mut text = 0;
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
            }
        }

        Self {
            revision: 0,
            projects: vec![
                Project {
                    id: "demo-launch".into(),
                    title: "Запуск сайта".into(),
                    trees: vec![Tree {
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
