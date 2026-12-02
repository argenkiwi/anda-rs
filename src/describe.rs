//! Plain-data description of a graph, with a Mermaid renderer and a validator.

use std::collections::{HashSet, VecDeque};
use std::fmt::Write;

use crate::{Next, NodeId};

/// Layout direction of a rendered diagram.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// Top to bottom.
    #[default]
    TopDown,
    /// Left to right.
    LeftRight,
}

/// Options for [`Description::to_mermaid_with`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MermaidOptions {
    pub direction: Direction,
    /// Rendered as Mermaid `title:` frontmatter when set.
    pub title: Option<String>,
}

/// One outcome of a node and where it leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge<K> {
    /// The outcome's `Debug` form.
    pub outcome: String,
    pub to: Next<K>,
}

/// A node and one edge per outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeInfo<K> {
    pub id: K,
    pub edges: Vec<Edge<K>>,
}

/// The structure of a graph, from [`Graph::describe`](crate::Graph::describe).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description<K> {
    pub entry: K,
    /// Every node, in the order of [`NodeId::ALL`].
    pub nodes: Vec<NodeInfo<K>>,
}

/// A structural problem found by [`Description::validate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem<K> {
    /// No path from the entry node reaches this node.
    Unreachable(K),
    /// No path from this node reaches [`Next::End`].
    NoPathToEnd(K),
}

impl<K: NodeId> Description<K> {
    fn edges_of(&self, id: K) -> &[Edge<K>] {
        self.nodes
            .iter()
            .find(|n| n.id == id)
            .map_or(&[], |n| &n.edges)
    }

    /// Renders a Mermaid flowchart. Nodes get generated ids (`n0`, `n1`, ...)
    /// and are labelled with their `Debug` form, so any name renders safely.
    /// Outcomes that lead from one node to the same target share an arrow, and
    /// `end` stands for [`Next::End`].
    pub fn to_mermaid(&self) -> String {
        self.to_mermaid_with(&MermaidOptions::default())
    }

    /// Like [`to_mermaid`](Self::to_mermaid), with a layout direction and
    /// optional title.
    pub fn to_mermaid_with(&self, options: &MermaidOptions) -> String {
        let id = |k: K| match self.nodes.iter().position(|n| n.id == k) {
            Some(i) => format!("n{i}"),
            None => "unknown".to_string(),
        };
        let label = |text: &str| text.replace('"', "#quot;");
        let mut out = String::new();
        if let Some(title) = &options.title {
            let _ = writeln!(out, "---\ntitle: \"{}\"\n---", label(title));
        }
        let direction = match options.direction {
            Direction::TopDown => "TD",
            Direction::LeftRight => "LR",
        };
        let _ = writeln!(out, "flowchart {direction}");
        let _ = writeln!(out, "    anda_entry(( )) --> {}", id(self.entry));
        for (i, node) in self.nodes.iter().enumerate() {
            let _ = writeln!(out, "    n{i}[\"{}\"]", label(&format!("{:?}", node.id)));
        }
        let mut uses_end = false;
        for node in &self.nodes {
            // Group outcomes by target, in order of first appearance.
            let mut groups: Vec<(Next<K>, Vec<&str>)> = Vec::new();
            for edge in &node.edges {
                match groups.iter_mut().find(|(to, _)| *to == edge.to) {
                    Some((_, labels)) => labels.push(&edge.outcome),
                    None => groups.push((edge.to, vec![&edge.outcome])),
                }
            }
            for (to, labels) in groups {
                let target = match to {
                    Next::To(k) => id(k),
                    Next::End => {
                        uses_end = true;
                        "anda_end".to_string()
                    }
                };
                let _ = writeln!(
                    out,
                    "    {} -->|\"{}\"| {target}",
                    id(node.id),
                    label(&labels.join(" / "))
                );
            }
        }
        if uses_end {
            out.push_str("    anda_end([end])\n");
        }
        out
    }

    /// Reports unreachable nodes and nodes with no path to [`Next::End`].
    /// An empty result means the graph is valid.
    pub fn validate(&self) -> Vec<Problem<K>> {
        // Forward reachability from the entry.
        let mut reachable = HashSet::from([self.entry]);
        let mut queue = VecDeque::from([self.entry]);
        while let Some(id) = queue.pop_front() {
            for edge in self.edges_of(id) {
                if let Next::To(next) = edge.to
                    && reachable.insert(next)
                {
                    queue.push_back(next);
                }
            }
        }

        // Backward reachability from every node that can end the program.
        let mut can_end: HashSet<K> = self
            .nodes
            .iter()
            .filter(|n| n.edges.iter().any(|e| e.to == Next::End))
            .map(|n| n.id)
            .collect();
        loop {
            let before = can_end.len();
            for node in &self.nodes {
                if node
                    .edges
                    .iter()
                    .any(|e| matches!(e.to, Next::To(k) if can_end.contains(&k)))
                {
                    can_end.insert(node.id);
                }
            }
            if can_end.len() == before {
                break;
            }
        }

        let unreachable = self.nodes.iter().filter(|n| !reachable.contains(&n.id));
        let dead_ends = self.nodes.iter().filter(|n| !can_end.contains(&n.id));
        unreachable
            .map(|n| Problem::Unreachable(n.id))
            .chain(dead_ends.map(|n| Problem::NoPathToEnd(n.id)))
            .collect()
    }
}
