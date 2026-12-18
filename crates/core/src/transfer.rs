//! Versioned, portable workspace data. No native paths, credentials or settings.
use crate::{ModelError, Project, Workspace, invalid};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const FORMAT: &str = "goosedesk-workspace";
pub const VERSION: u32 = 2;
const ORIGINAL_VERSION: u32 = 1;
pub const MAX_BUNDLE_BYTES: usize = 8 * 1024 * 1024;
const MAX_OFFSET: i32 = 32_000;
const MAX_PREVIEW_NAMES: usize = 8;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Offset {
    pub tree_id: String,
    pub node_id: String,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    pub format: String,
    pub version: u32,
    pub projects: Vec<Project>,
    #[serde(default)]
    pub positions: Vec<Offset>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Summary {
    pub projects: usize,
    pub trees: usize,
    pub nodes: usize,
    pub comments: usize,
    pub project_names: Vec<String>,
}

impl Summary {
    pub fn new(workspace: &Workspace) -> Self {
        let trees = workspace.projects.iter().flat_map(|p| &p.trees);
        let nodes = trees.clone().flat_map(|t| &t.nodes);
        Self {
            projects: workspace.projects.len(),
            trees: trees.count(),
            nodes: nodes.clone().count(),
            comments: nodes.map(|n| n.comments.len()).sum(),
            project_names: workspace
                .projects
                .iter()
                .take(MAX_PREVIEW_NAMES)
                .map(|p| p.title.clone())
                .collect(),
        }
    }
}

impl Bundle {
    pub fn new(workspace: Workspace, positions: Vec<Offset>) -> Result<Self, ModelError> {
        workspace.validate()?;
        validate_offsets(&workspace, &positions)?;
        let version = if has_relationships(&workspace) {
            VERSION
        } else {
            ORIGINAL_VERSION
        };
        Ok(Self {
            format: FORMAT.to_owned(),
            version,
            projects: workspace.projects,
            positions,
        })
    }

    pub fn into_parts(self) -> Result<(Workspace, Vec<Offset>), ModelError> {
        if self.format != FORMAT {
            return Err(invalid("Not a GooseDesk workspace bundle"));
        }
        if !matches!(self.version, ORIGINAL_VERSION | VERSION) {
            return Err(invalid("Unsupported GooseDesk workspace bundle version"));
        }
        let workspace = Workspace {
            revision: 0,
            projects: self.projects,
        };
        if self.version == ORIGINAL_VERSION && has_relationships(&workspace) {
            return Err(invalid(
                "Card relationships require GooseDesk workspace bundle version 2",
            ));
        }
        workspace.validate()?;
        validate_offsets(&workspace, &self.positions)?;
        Ok((workspace, self.positions))
    }
}

fn has_relationships(workspace: &Workspace) -> bool {
    workspace
        .projects
        .iter()
        .flat_map(|p| &p.trees)
        .any(|tree| {
            !tree.links.is_empty()
                || tree
                    .nodes
                    .iter()
                    .any(|node| node.linked_project_id.is_some())
        })
}

pub fn validate_offsets(workspace: &Workspace, offsets: &[Offset]) -> Result<(), ModelError> {
    if offsets.is_empty() {
        return Ok(());
    }
    if offsets.len() > crate::MAX_NODES {
        return Err(invalid("Too many map positions in the workspace bundle"));
    }
    let nodes: HashMap<_, _> = workspace
        .projects
        .iter()
        .flat_map(|p| &p.trees)
        .flat_map(|t| t.nodes.iter().map(|n| (n.id.as_str(), t.id.as_str())))
        .collect();
    let mut unique_nodes = HashSet::with_capacity(offsets.len());
    for offset in offsets {
        let id = offset.node_id.as_str();
        if nodes.get(id).copied() != Some(offset.tree_id.as_str()) || !unique_nodes.insert(id) {
            return Err(invalid(
                "Invalid or duplicate card position in the workspace bundle",
            ));
        }
        if !(-MAX_OFFSET..=MAX_OFFSET).contains(&offset.x)
            || !(-MAX_OFFSET..=MAX_OFFSET).contains(&offset.y)
        {
            return Err(invalid("Map position exceeds its coordinate limit"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn relationships_round_trip_in_v2_while_graphless_bundles_keep_v1() {
        let mut workspace = Workspace::demo();
        assert_eq!(Bundle::new(workspace.clone(), vec![]).unwrap().version, 1);
        let target = workspace.projects[1].id.clone();
        let tree = &mut workspace.projects[0].trees[0];
        tree.nodes[1].linked_project_id = Some(target);
        tree.links.push(crate::CardLink {
            id: "portable-link".into(),
            source_id: "demo-copy".into(),
            target_id: "demo-landing".into(),
        });
        let bundle = Bundle::new(workspace.clone(), vec![]).unwrap();
        assert_eq!(bundle.version, 2);
        let encoded = serde_json::to_string(&bundle).unwrap();
        assert!(!encoded.contains("desktop-bindings") && !encoded.contains("codex-local"));
        let (restored, _) = serde_json::from_str::<Bundle>(&encoded)
            .unwrap()
            .into_parts()
            .unwrap();
        assert_eq!(restored, workspace);
        assert!(
            Bundle {
                version: 1,
                ..bundle
            }
            .into_parts()
            .is_err()
        );
    }

    #[test]
    fn versioned_bundle_preserves_active_data_and_checks_offsets() {
        let mut workspace = Workspace::demo();
        let tree = &mut workspace.projects[0].trees[0];
        tree.nodes[0].notes = "Українська · 中文".into();
        tree.nodes[0].comments.push(crate::NodeComment {
            id: "portable-comment".into(),
            text: "Notes and comments remain ordinary text.".into(),
        });
        let offset = Offset {
            node_id: tree.nodes[0].id.clone(),
            tree_id: tree.id.clone(),
            x: -32_000,
            y: 32_000,
        };
        workspace.revision = 150;
        let valid = Bundle::new(workspace.clone(), vec![offset.clone()]).unwrap();
        let json = serde_json::to_value(valid.clone()).unwrap();
        assert!(json.get("revision").is_none());
        let (restored, positions) = valid.clone().into_parts().unwrap();
        assert_eq!(restored.projects, workspace.projects);
        assert_eq!(restored.revision, 0);
        assert_eq!(positions, vec![offset.clone()]);
        assert_eq!(Summary::new(&restored).comments, 1);
        for change in [
            Offset {
                tree_id: "wrong-tree".into(),
                ..offset.clone()
            },
            Offset {
                node_id: "missing".into(),
                ..offset.clone()
            },
            Offset {
                x: 32_001,
                ..offset.clone()
            },
            Offset {
                y: i32::MIN,
                ..offset.clone()
            },
        ] {
            assert!(validate_offsets(&workspace, &[change]).is_err());
        }
        assert!(validate_offsets(&workspace, &[offset.clone(), offset]).is_err());
        let mut invalid = json.clone();
        invalid["version"] = json!(3);
        assert!(
            serde_json::from_value::<Bundle>(invalid)
                .unwrap()
                .into_parts()
                .is_err()
        );
        let mut invalid = json.clone();
        invalid["format"] = json!("sqlite");
        assert!(
            serde_json::from_value::<Bundle>(invalid)
                .unwrap()
                .into_parts()
                .is_err()
        );
        for field in ["repository_url", "credentials", "sibling_order", "path"] {
            let mut unknown = json.clone();
            unknown[field] = json!("ignored by nobody");
            assert!(serde_json::from_value::<Bundle>(unknown).is_err());
        }
        let mut invalid = json.clone();
        invalid["positions"][0]["x"] = json!(0.1);
        assert!(serde_json::from_value::<Bundle>(invalid).is_err());
        let mut invalid = json.clone();
        invalid["positions"][0]["x"] = json!(4_000_000_000_i64);
        assert!(serde_json::from_value::<Bundle>(invalid).is_err());
        let mut invalid = json;
        let id = invalid["projects"][0]["trees"][0]["nodes"][0]["id"].clone();
        invalid["projects"][0]["trees"][0]["nodes"][0]["parent_id"] = id;
        assert!(
            serde_json::from_value::<Bundle>(invalid)
                .unwrap()
                .into_parts()
                .is_err()
        );
    }
}
