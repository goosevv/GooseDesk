//! Bounded local recipes, shared by pasted lists and reusable branch templates.
use crate::{CardLink, Kind, ModelError, Node, Status, Workspace, check_title, invalid};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_RECIPE_NODES: usize = 100;
pub const MAX_RECIPE_DEPTH: usize = 12;
const MAX_RECIPE_LINKS: usize = 500;
const MAX_RECIPE_TEXT: usize = 128 * 1024;
const MAX_LIST_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchRecipe {
    pub nodes: Vec<RecipeNode>,
    #[serde(default)]
    pub links: Vec<RecipeLink>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeNode {
    #[serde(deserialize_with = "required_option")]
    pub parent: Option<usize>,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeLink {
    pub source: usize,
    pub target: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsertRecipe {
    pub base_revision: u64,
    pub project_id: String,
    pub tree_id: String,
    #[serde(deserialize_with = "required_option")]
    pub parent_id: Option<String>,
    pub recipe: BranchRecipe,
}

// A caller must explicitly request insertion at a root (null), rather than
// accidentally getting it by omitting the reviewed parent.
fn required_option<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
}

impl BranchRecipe {
    /// Returns each row's indentation depth for an exact structural preview.
    pub fn validate(&self) -> Result<Vec<usize>, ModelError> {
        if !(1..=MAX_RECIPE_NODES).contains(&self.nodes.len())
            || self.links.len() > MAX_RECIPE_LINKS
        {
            return Err(invalid("Branch recipe exceeds its card or link limit"));
        }
        let mut depths = Vec::with_capacity(self.nodes.len());
        let mut text = 0;
        for row in &self.nodes {
            check_title(&row.title)?;
            if row.notes.len() > 32_768 {
                return Err(invalid("Branch recipe notes exceed their size limit"));
            }
            text += row.title.len() + row.notes.len();
            let depth = match row.parent {
                Some(parent) => {
                    1 + depths
                        .get(parent)
                        .copied()
                        .ok_or_else(|| invalid("A recipe parent must precede its child"))?
                }
                None => 0,
            };
            if depth >= MAX_RECIPE_DEPTH || text > MAX_RECIPE_TEXT {
                return Err(invalid("Branch recipe exceeds its depth or text limit"));
            }
            depths.push(depth);
        }
        let mut pairs = HashSet::with_capacity(self.links.len());
        for link in &self.links {
            if link.source >= self.nodes.len()
                || link.target >= self.nodes.len()
                || link.source == link.target
                || self.nodes[link.target].parent == Some(link.source)
                || !pairs.insert((link.source, link.target))
            {
                return Err(invalid("Invalid or duplicate internal recipe link"));
            }
        }
        Ok(depths)
    }
}

/// Call inside the revision-fenced storage transaction. IDs are allocated
/// against the whole current workspace, including missing project references.
pub fn apply_recipe(
    workspace: &mut Workspace,
    request: &InsertRecipe,
) -> Result<Vec<String>, ModelError> {
    let recipe = &request.recipe;
    recipe.validate()?;
    let (_, current) = workspace.tree(&request.project_id, &request.tree_id)?;
    if let Some(ref id) = request.parent_id
        && !current.nodes.iter().any(|n| &n.id == id)
    {
        return Err(ModelError::NodeNotFound);
    }
    let mut taken = HashSet::<String>::new();
    for project in &workspace.projects {
        taken.insert(project.id.clone());
        for tree in &project.trees {
            taken.insert(tree.id.clone());
            for node in &tree.nodes {
                taken.insert(node.id.clone());
                taken.extend(node.linked_project_id.clone());
                taken.extend(node.comments.iter().map(|c| c.id.clone()));
            }
            taken.extend(tree.links.iter().map(|l| l.id.clone()));
        }
    }
    let mut nonce = 0usize;
    let mut fresh = || loop {
        let id = format!("recipe-{:x}-{nonce:x}", request.base_revision);
        nonce += 1;
        if taken.insert(id.clone()) {
            break id;
        }
    };
    let ids: Vec<_> = recipe.nodes.iter().map(|_| fresh()).collect();
    let tree = workspace.tree_mut(&request.project_id, &request.tree_id)?;
    tree.nodes
        .extend(recipe.nodes.iter().zip(&ids).map(|(row, id)| {
            Node {
                id: id.clone(),
                parent_id: row
                    .parent
                    .map(|index| ids[index].clone())
                    .or_else(|| request.parent_id.clone()),
                title: row.title.clone(),
                notes: row.notes.clone(),
                kind: row.kind,
                status: Status::Todo,
                next_step: String::new(),
                comments: Vec::new(),
                linked_project_id: None,
            }
        }));
    tree.links.extend(recipe.links.iter().map(|link| CardLink {
        id: fresh(),
        source_id: ids[link.source].clone(),
        target_id: ids[link.target].clone(),
    }));
    Ok(ids)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListError {
    Empty,
    TooLarge,
    TooMany,
    TooDeep(usize),
    Indentation(usize),
    Title(usize),
}

/// Supports plain rows, common bullet characters, ordered Markdown, and
/// checkboxes. An indentation increase adds one level; a decrease must return
/// to an earlier column. A common leading margin is allowed. Checked boxes
/// import their text only; all new cards start Planned, just like templates.
pub fn parse_list(input: &str) -> Result<BranchRecipe, ListError> {
    if input.len() > MAX_LIST_BYTES {
        return Err(ListError::TooLarge);
    }
    let mut nodes: Vec<RecipeNode> = Vec::new();
    let mut levels: Vec<(usize, usize)> = Vec::new(); // (indentation, latest row at level)
    for (i, raw) in input.lines().enumerate() {
        let line = i + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if nodes.len() == MAX_RECIPE_NODES {
            return Err(ListError::TooMany);
        }
        let indent = raw
            .bytes()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .fold(0, |n, c| if c == b'\t' { (n / 4 + 1) * 4 } else { n + 1 });
        let title = list_title(trimmed);
        check_title(title).map_err(|_| ListError::Title(line))?;
        let top = levels.last().is_none_or(|&(column, _)| indent > column);
        if !top {
            let Some(depth) = levels.iter().position(|&(column, _)| column == indent) else {
                return Err(ListError::Indentation(line));
            };
            levels.truncate(depth);
        }
        if levels.len() >= MAX_RECIPE_DEPTH {
            return Err(ListError::TooDeep(line));
        }
        nodes.push(RecipeNode {
            parent: levels.last().map(|&(_, at)| at),
            title: title.to_owned(),
            notes: String::new(),
            kind: Kind::Task,
        });
        levels.push((indent, nodes.len() - 1));
    }
    if nodes.is_empty() {
        return Err(ListError::Empty);
    }
    Ok(BranchRecipe {
        nodes,
        links: Vec::new(),
    })
}

fn list_title(text: &str) -> &str {
    let mut value = text;
    let first = text.chars().next();
    if let Some(marker) = first.filter(|c| matches!(c, '-' | '+' | '*' | '•' | '–' | '—')) {
        let tail = &text[marker.len_utf8()..];
        if tail.is_empty() || tail.starts_with(char::is_whitespace) {
            value = tail.trim_start();
        }
    } else {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0
            && let Some(tail) = text[digits..].strip_prefix(['.', ')'])
            && (tail.is_empty() || tail.starts_with(char::is_whitespace))
        {
            value = tail.trim_start();
        }
    }
    for marker in ["[ ]", "[x]", "[X]"] {
        if let Some(tail) = value.strip_prefix(marker)
            && (tail.is_empty() || tail.starts_with(char::is_whitespace))
        {
            return tail.trim_start();
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_markdown_and_unicode_at_real_parent_indices() {
        let recipe = parse_list("\r\n  1. Сборка\r\n    - [x] Перевірка 🌿\r\n      + Assert API v1.2\r\n    * [ ] Друга перевірка\r\n  • Publish\r\n").unwrap();
        assert_eq!(recipe.validate().unwrap(), [0, 1, 2, 1, 0]);
        assert_eq!(
            recipe
                .nodes
                .iter()
                .map(|row| (row.title.as_str(), row.parent))
                .collect::<Vec<_>>(),
            [
                ("Сборка", None),
                ("Перевірка 🌿", Some(0)),
                ("Assert API v1.2", Some(1)),
                ("Друга перевірка", Some(0)),
                ("Publish", None)
            ]
        );
        let plain = parse_list("Перше\n\tДруге\nТретє\n-1. Keep this literal").unwrap();
        assert_eq!(plain.nodes[1].parent, Some(0));
        assert_eq!(plain.nodes[3].title, "-1. Keep this literal");
    }

    #[test]
    fn rejects_a_whole_batch_when_a_row_is_invalid() {
        assert_eq!(parse_list("\n\r\n "), Err(ListError::Empty));
        assert_eq!(
            parse_list("Build\n   Test\n  Publish"),
            Err(ListError::Indentation(3))
        );
        assert_eq!(parse_list("Build\n - [ ]"), Err(ListError::Title(2)));
        assert_eq!(parse_list(&"A\n".repeat(101)), Err(ListError::TooMany));
        assert_eq!(parse_list(&"🌿".repeat(16_385)), Err(ListError::TooLarge));
        assert_eq!(parse_list(&"Я".repeat(161)), Err(ListError::Title(1)));
        let deep = (0..13)
            .map(|i| format!("{}A\n", " ".repeat(i)))
            .collect::<String>();
        assert_eq!(parse_list(&deep), Err(ListError::TooDeep(13)));
    }

    #[test]
    fn omitted_parents_do_not_default_to_root() {
        let row = serde_json::json!({"title":"Check"});
        assert!(serde_json::from_value::<RecipeNode>(row.clone()).is_err());
        let mut request = serde_json::json!({"base_revision":0,"project_id":"p","tree_id":"t", "recipe": {"nodes":[{"title":"Check","parent":null}]}});
        assert!(serde_json::from_value::<InsertRecipe>(request.clone()).is_err());
        request["parent_id"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<InsertRecipe>(request).is_ok());
    }

    #[test]
    fn preserves_existing_data_and_copies_only_internal_links() {
        let mut ws = Workspace::demo();
        let source = ws.projects[0].trees[0].clone();
        let mut recipe = parse_list("Test\n  Status\nRelease").unwrap();
        recipe.nodes[0].notes = "retain this note".into();
        recipe.nodes[0].kind = Kind::Milestone;
        recipe.links.push(RecipeLink {
            source: 1,
            target: 2,
        });
        let request = InsertRecipe {
            base_revision: ws.revision,
            project_id: ws.projects[0].id.clone(),
            tree_id: source.id.clone(),
            parent_id: Some(source.nodes[0].id.clone()),
            recipe,
        };
        let ids = apply_recipe(&mut ws, &request).unwrap();
        ws.validate().unwrap();
        let (_, tree) = ws.tree(&request.project_id, &request.tree_id).unwrap();
        assert_eq!(&tree.nodes[..source.nodes.len()], &source.nodes);
        assert_eq!(&tree.links[..source.links.len()], &source.links);
        let new = &tree.nodes[source.nodes.len()..];
        assert!(new.iter().all(|n| n.status == Status::Todo
            && n.comments.is_empty()
            && n.linked_project_id.is_none()));
        assert_eq!(new[0].notes, "retain this note");
        assert_eq!(new[0].kind, Kind::Milestone);
        assert_eq!(new[0].parent_id, request.parent_id);
        assert_eq!(new[1].parent_id.as_ref(), Some(&ids[0]));
        let edge = tree.links.last().unwrap();
        assert_eq!((&edge.source_id, &edge.target_id), (&ids[1], &ids[2]));
    }
}
