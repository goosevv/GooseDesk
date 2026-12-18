//! Local command-palette search. No browser APIs or persisted search index.

use crate::model::{Node, Project, Tree, Workspace};
use std::collections::{HashMap, HashSet};

const MAX_RESULTS: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub project_id: String,
    pub tree_id: Option<String>,
    pub node_id: Option<String>,
    pub title: String,
    /// Display titles from the project down to the result's parent, excluding the result.
    pub breadcrumb: Vec<String>,
    /// Tree node IDs from the root down to the result's parent, for unfolding its path.
    pub ancestor_ids: Vec<String>,
}

struct Candidate<'a> {
    rank: u8,
    project: &'a Project,
    tree: Option<&'a Tree>,
    node: Option<&'a Node>,
}

struct Query<'a> {
    phrase: &'a str,
    terms: Vec<&'a str>,
    all: u64,
}

impl Query<'_> {
    fn mask(&self, text: &str) -> u64 {
        self.terms.iter().enumerate().fold(0, |mask, (i, word)| {
            mask | (u64::from(text.contains(word)) << i)
        })
    }

    fn title_rank(&self, title: &str, mask: u64) -> Option<u8> {
        if title == self.phrase {
            Some(0)
        } else if title.starts_with(self.phrase) {
            Some(1)
        } else if title.contains(self.phrase) {
            Some(2)
        } else if mask == self.all {
            Some(3)
        } else {
            None
        }
    }
}

fn fold(text: &str) -> String {
    // Unicode casing handles Cyrillic (including Українська) without locale-specific aliases.
    // Accept the common straight, typographic, and modifier apostrophes in Ukrainian names.
    text.to_lowercase().replace(['\u{2019}', '\u{02bc}'], "'")
}

/// Search projects, trees, and nodes across the workspace. Exact/prefix/substring title matches
/// come first, then breadcrumb matches, then notes and next steps. Ties keep workspace order.
/// A blank query lists projects in order. At most 100 hits and 64 query words are supported.
pub fn search(workspace: &Workspace, query: &str, limit: usize) -> Vec<SearchHit> {
    let limit = limit.min(MAX_RESULTS);
    if limit == 0 {
        return Vec::new();
    }
    let folded = fold(query);
    let words: Vec<_> = folded.split_whitespace().take(65).collect();
    if words.is_empty() {
        return workspace
            .projects
            .iter()
            .take(limit)
            .map(project_hit)
            .collect();
    }
    if words.len() > u64::BITS as usize {
        return Vec::new();
    }
    let phrase = words.join(" ");
    let all = u64::MAX >> (u64::BITS as usize - words.len());
    let q = Query {
        phrase: &phrase,
        terms: words,
        all,
    };
    let mut candidates = Vec::new();
    for project in &workspace.projects {
        let title = fold(&project.title);
        let project_mask = q.mask(&title);
        if let Some(rank) = q.title_rank(&title, project_mask) {
            candidates.push(Candidate {
                rank,
                project,
                tree: None,
                node: None,
            });
        }
        for tree in &project.trees {
            let title = fold(&tree.title);
            let tree_mask = q.mask(&title);
            let path_mask = project_mask | tree_mask;
            if let Some(rank) = q
                .title_rank(&title, tree_mask)
                .or((path_mask == all).then_some(4))
            {
                candidates.push(Candidate {
                    rank,
                    project,
                    tree: Some(tree),
                    node: None,
                });
            }

            let titles: Vec<_> = tree.nodes.iter().map(|node| fold(&node.title)).collect();
            let masks: Vec<_> = titles.iter().map(|title| q.mask(title)).collect();
            let inherited = ancestor_masks(tree, &masks);
            for (i, node) in tree.nodes.iter().enumerate() {
                let full_path = path_mask | masks[i] | inherited[i];
                let rank = q.title_rank(&titles[i], masks[i]).or_else(|| {
                    if full_path == all {
                        Some(4)
                    } else if (full_path
                        | q.mask(&fold(&node.notes))
                        | q.mask(&fold(&node.next_step)))
                        == all
                    {
                        Some(5)
                    } else {
                        None
                    }
                });
                if let Some(rank) = rank {
                    candidates.push(Candidate {
                        rank,
                        project,
                        tree: Some(tree),
                        node: Some(node),
                    });
                }
            }
        }
    }
    candidates.sort_by_key(|c| c.rank);
    candidates.into_iter().take(limit).map(result).collect()
}

fn project_hit(project: &Project) -> SearchHit {
    SearchHit {
        project_id: project.id.clone(),
        tree_id: None,
        node_id: None,
        title: project.title.clone(),
        breadcrumb: Vec::new(),
        ancestor_ids: Vec::new(),
    }
}

fn result(c: Candidate<'_>) -> SearchHit {
    let Some(tree) = c.tree else {
        return project_hit(c.project);
    };
    let mut hit = SearchHit {
        project_id: c.project.id.clone(),
        tree_id: Some(tree.id.clone()),
        node_id: c.node.map(|node| node.id.clone()),
        title: c.node.map_or(&tree.title, |node| &node.title).clone(),
        breadcrumb: vec![c.project.title.clone()],
        ancestor_ids: Vec::new(),
    };
    if let Some(node) = c.node {
        hit.breadcrumb.push(tree.title.clone());
        let by_id: HashMap<_, _> = tree.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut chain = Vec::new();
        let mut seen = HashSet::from([node.id.as_str()]);
        let mut parent = node.parent_id.as_deref();
        while let Some(id) = parent {
            if !seen.insert(id) {
                break;
            }
            let Some(n) = by_id.get(id) else {
                break;
            };
            chain.push(*n);
            parent = n.parent_id.as_deref();
        }
        for n in chain.into_iter().rev() {
            hit.breadcrumb.push(n.title.clone());
            hit.ancestor_ids.push(n.id.clone());
        }
    }
    hit
}

/// Compute matching terms inherited via parent titles in linear time, without recursion.
fn ancestor_masks(tree: &Tree, titles: &[u64]) -> Vec<u64> {
    let by_id: HashMap<_, _> = tree
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let parents: Vec<_> = tree
        .nodes
        .iter()
        .map(|n| n.parent_id.as_deref().and_then(|id| by_id.get(id).copied()))
        .collect();
    let mut inherited = vec![None; titles.len()];
    let mut visited = vec![0; titles.len()];
    let mut trail = Vec::new();
    for start in 0..titles.len() {
        let walk = start + 1;
        let mut cursor = Some(start);
        let mut mask = 0;
        while let Some(i) = cursor {
            if let Some(cached) = inherited[i] {
                mask = cached | titles[i];
                break;
            }
            if visited[i] == walk {
                break;
            }
            visited[i] = walk;
            trail.push(i);
            cursor = parents[i];
        }
        for i in trail.drain(..).rev() {
            inherited[i] = Some(mask);
            mask |= titles[i];
        }
    }
    inherited
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, parent: Option<&str>, title: &str, notes: &str, next: &str) -> Node {
        Node {
            id: id.into(),
            parent_id: parent.map(str::to_owned),
            title: title.into(),
            kind: "task".into(),
            status: "todo".into(),
            notes: notes.into(),
            next_step: next.into(),
            comments: Vec::new(),
            linked_project_id: None,
        }
    }

    fn workspace() -> Workspace {
        Workspace {
            revision: 0,
            projects: vec![
                Project {
                    id: "tv".into(),
                    title: "GooseTV".into(),
                    trees: vec![Tree {
                        links: Vec::new(),
                        id: "roadmap".into(),
                        title: "Дорожная карта".into(),
                        // Deliberately not in parent-first order.
                        nodes: vec![
                            node("resume", Some("samsung"), "Повернення", "", "Після Home"),
                            node("samsung", Some("devices"), "Samsung", "", ""),
                            node("devices", None, "ПРИСТРОЇ", "", ""),
                        ],
                    }],
                },
                Project {
                    id: "qa".into(),
                    title: "QA".into(),
                    trees: vec![Tree {
                        links: Vec::new(),
                        id: "checks".into(),
                        title: "П’ятничные проверки".into(),
                        nodes: vec![node("english", None, "Home button", "Дорожная карта", "")],
                    }],
                },
            ],
        }
    }

    #[test]
    fn title_beats_notes_and_ancestry_across_projects() {
        let ws = workspace();
        let results = search(&ws, "HOME", 20);
        assert_eq!(results[0].node_id.as_deref(), Some("english"));
        assert_eq!(results[1].node_id.as_deref(), Some("resume"));
        let results = search(&ws, "ДОРОЖНАЯ", 20);
        assert_eq!(results[0].tree_id.as_deref(), Some("roadmap"));
        assert_eq!(results.last().unwrap().node_id.as_deref(), Some("english"));
        assert_eq!(
            search(&ws, "samsung", 1)[0].node_id.as_deref(),
            Some("samsung")
        );
    }

    #[test]
    fn unicode_case_multiword_and_path_to_nested_task() {
        let ws = workspace();
        let hits = search(&ws, "  пристрої   ПІСЛЯ HOME ", 20);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].node_id.as_deref(), Some("resume"));
        assert_eq!(hits[0].ancestor_ids, ["devices", "samsung"]);
        assert_eq!(
            hits[0].breadcrumb,
            ["GooseTV", "Дорожная карта", "ПРИСТРОЇ", "Samsung"]
        );
        assert_eq!(
            search(&ws, "П'ЯТНИЧНЫЕ", 1)[0].tree_id.as_deref(),
            Some("checks")
        );
    }

    #[test]
    fn blank_caps_and_keeps_project_order() {
        let ws = workspace();
        assert_eq!(search(&ws, " ", 1), vec![project_hit(&ws.projects[0])]);
        assert!(search(&ws, "home", 0).is_empty());
        assert!(search(&ws, &"home ".repeat(65), 1000).is_empty());
        let many = Workspace {
            revision: 0,
            projects: vec![ws.projects[0].clone(); 101],
        };
        assert_eq!(search(&many, "", 1000).len(), MAX_RESULTS);
        assert_eq!(search(&many, "GooseTV", 1000).len(), MAX_RESULTS);
    }

    #[test]
    fn malformed_cycle_and_orphans_do_not_hang_or_repeat_ids() {
        let mut ws = workspace();
        let nodes = &mut ws.projects[0].trees[0].nodes;
        nodes[2].parent_id = Some("resume".into());
        assert_eq!(
            search(&ws, "повернення", 1)[0].ancestor_ids,
            ["devices", "samsung"]
        );
        ws.projects[0].trees[0].nodes[1].parent_id = Some("missing".into());
        assert_eq!(search(&ws, "повернення", 1)[0].ancestor_ids, ["samsung"]);
    }

    #[test]
    fn deepest_hit_has_all_ancestors_and_no_recursion_depth_cutoff() {
        let mut ws = workspace();
        let nodes = &mut ws.projects[0].trees[0].nodes;
        nodes.clear();
        for i in (0..1000).rev() {
            let parent = (i > 0).then(|| format!("n-{}", i - 1));
            let title = match i {
                0 => "First",
                999 => "Last",
                _ => "Branch",
            };
            nodes.push(node(&format!("n-{i}"), parent.as_deref(), title, "", ""));
        }
        let hits = search(&ws, "First Last", 20);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].ancestor_ids.len(), 999);
        assert_eq!(hits[0].ancestor_ids.first().unwrap(), "n-0");
        assert_eq!(hits[0].ancestor_ids.last().unwrap(), "n-998");
    }
}
