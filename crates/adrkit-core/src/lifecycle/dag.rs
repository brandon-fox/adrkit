//! Supersession Directed Acyclic Graph (DAG) builder and cycle detector (`Invariant I2`).
//!
//! Edges point from successor to predecessor (`new_id -> old_id`, meaning
//! "`new_id` supersedes `old_id`"). Merging both `supersedes` and `superseded_by`
//! fields catches asymmetric or partially edited links during cycle checks.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::models::AdrRecord;

/// Directed graph of ADR supersession relationships.
#[derive(Debug, Default)]
pub struct SupersessionGraph {
    nodes: BTreeSet<String>,
    /// Directed edge `successor_id -> predecessor_id`.
    edges: BTreeMap<String, BTreeSet<String>>,
}

impl SupersessionGraph {
    /// Projects all numbered ADRs and their `supersedes` / `superseded_by` links into a graph.
    pub fn from_records(records: &[AdrRecord]) -> Self {
        let mut graph = Self::default();
        for rec in records {
            let Some(ref id) = rec.numeric_id else {
                continue;
            };
            graph.nodes.insert(id.clone());
            for old_id in &rec.frontmatter.supersedes {
                graph.nodes.insert(old_id.clone());
                graph
                    .edges
                    .entry(id.clone())
                    .or_default()
                    .insert(old_id.clone());
            }
            if let Some(ref new_id) = rec.frontmatter.superseded_by {
                graph.nodes.insert(new_id.clone());
                graph
                    .edges
                    .entry(new_id.clone())
                    .or_default()
                    .insert(id.clone());
            }
        }
        graph
    }

    /// Returns `true` if `target` is reachable from `start` via breadth-first search.
    pub fn is_reachable(&self, start: &str, target: &str) -> bool {
        if start == target {
            return true;
        }
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        visited.insert(start.to_string());
        queue.push_back(start.to_string());

        while let Some(cur) = queue.pop_front() {
            if let Some(neighbors) = self.edges.get(&cur) {
                for next in neighbors {
                    if next == target {
                        return true;
                    }
                    if visited.insert(next.clone()) {
                        queue.push_back(next.clone());
                    }
                }
            }
        }
        false
    }

    /// Detects any existing cycles in the graph via 3-color DFS (`0` = unvisited,
    /// `1` = on active recursion stack, `2` = fully explored).
    pub fn find_cycles(&self) -> Vec<String> {
        let mut state: BTreeMap<String, u8> = BTreeMap::new();
        let mut stack = Vec::new();
        let mut cycles = Vec::new();

        for node in &self.nodes {
            if state.get(node).copied().unwrap_or(0) == 0 {
                self.dfs_cycles(node, &mut state, &mut stack, &mut cycles);
            }
        }
        cycles
    }

    fn dfs_cycles(
        &self,
        node: &str,
        state: &mut BTreeMap<String, u8>,
        stack: &mut Vec<String>,
        cycles: &mut Vec<String>,
    ) {
        state.insert(node.to_string(), 1);
        stack.push(node.to_string());

        if let Some(neighbors) = self.edges.get(node) {
            for next in neighbors {
                let st = state.get(next).copied().unwrap_or(0);
                if st == 1 {
                    let pos = stack.iter().position(|n| n == next).unwrap_or(0);
                    let mut path: Vec<String> = stack[pos..].to_vec();
                    path.push(next.clone());
                    cycles.push(path.join(" -> "));
                } else if st == 0 {
                    self.dfs_cycles(next, state, stack, cycles);
                }
            }
        }

        stack.pop();
        state.insert(node.to_string(), 2);
    }

    /// Validates adding directed edge `new_id -> old_id` (`new_id` supersedes `old_id`).
    ///
    /// Rejects self-loops, pre-existing repository cycles, and any edge where `new_id`
    /// is already reachable from `old_id` (which would close a cycle).
    pub fn validate_new_edge(&self, old_id: &str, new_id: &str) -> Result<(), String> {
        if old_id == new_id {
            return Err(format!("ADR '{old_id}' cannot supersede itself."));
        }
        let existing_cycles = self.find_cycles();
        if !existing_cycles.is_empty() {
            return Err(format!(
                "Existing supersession graph already contains a cycle: {}",
                existing_cycles[0]
            ));
        }
        if self.is_reachable(old_id, new_id) {
            return Err(format!(
                "Cyclic supersession rejected: '{new_id}' cannot supersede '{old_id}' because '{old_id}' already supersedes '{new_id}' (directly or transitively)."
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AdrFrontmatter, AdrStatus, FormatVersion};
    use proptest::prelude::*;

    fn stub_record(id: &str, supersedes: Vec<&str>, superseded_by: Option<&str>) -> AdrRecord {
        AdrRecord {
            adr_uid: format!("docs/adr/{id}-item.md"),
            numeric_id: Some(id.to_string()),
            is_draft_xxxx: false,
            slug: "item".to_string(),
            file_path: format!("docs/adr/{id}-item.md"),
            format_version: FormatVersion::V2Frontmatter,
            title: format!("Item {id}"),
            frontmatter: AdrFrontmatter {
                status: AdrStatus::Accepted,
                date: "2026-01-01".to_string(),
                archetype: "default".to_string(),
                owners: Vec::new(),
                deciders: Vec::new(),
                tags: Vec::new(),
                affects: Vec::new(),
                review_after: None,
                supersedes: supersedes.into_iter().map(ToString::to_string).collect(),
                superseded_by: superseded_by.map(ToString::to_string),
                relates_to: Vec::new(),
                deprecation_reason: None,
            },
            sections: Vec::new(),
            links: Vec::new(),
            content_sha256: "0".repeat(64),
        }
    }

    #[test]
    fn detects_direct_and_transitive_cycles() {
        let records = vec![
            stub_record("0001", vec!["0002"], None),
            stub_record("0002", vec![], Some("0001")),
        ];
        let graph = SupersessionGraph::from_records(&records);
        assert!(graph.validate_new_edge("0001", "0002").is_err());
        assert!(graph.validate_new_edge("0001", "0001").is_err());
        assert!(graph.validate_new_edge("0002", "0003").is_ok());
    }

    proptest! {
        #[test]
        fn linear_chain_never_allows_ancestor_supersession(len in 2usize..=7) {
            let mut records = Vec::new();
            for i in 1..=len {
                let id = format!("{i:04}");
                let prev = if i > 1 { vec![format!("{:04}", i - 1)] } else { Vec::new() };
                let prev_refs: Vec<&str> = prev.iter().map(String::as_str).collect();
                records.push(stub_record(&id, prev_refs, None));
            }
            let graph = SupersessionGraph::from_records(&records);
            prop_assert!(graph.find_cycles().is_empty());
            // Highest node len already transitively supersedes 0001, so 0001 cannot supersede len.
            let first = "0001".to_string();
            let last = format!("{len:04}");
            prop_assert!(graph.validate_new_edge(&last, &first).is_err());
            let next = format!("{:04}", len + 1);
            prop_assert!(graph.validate_new_edge(&last, &next).is_ok());
        }
    }
}
