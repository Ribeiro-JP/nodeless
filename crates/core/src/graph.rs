use std::cmp::Ordering;
use std::collections::HashMap;

use crate::error::{NodelessError, Result};
use crate::model::{Node, Workflow};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub target_node: usize,
    pub target_input: usize,
}

#[derive(Debug, Clone)]
pub struct WorkflowGraph {
    pub nodes: Vec<Node>,
    pub name_to_index: HashMap<String, usize>,
    pub outgoing: Vec<Vec<Vec<Edge>>>,
    pub incoming_slots: Vec<Vec<usize>>,
    pub start_nodes: Vec<usize>,
}

impl WorkflowGraph {
    pub fn from_workflow(workflow: &Workflow) -> Result<Self> {
        let nodes = workflow.nodes.clone();
        let mut name_to_index = HashMap::with_capacity(nodes.len());

        for (idx, node) in nodes.iter().enumerate() {
            if name_to_index.insert(node.name.clone(), idx).is_some() {
                return Err(NodelessError::DuplicateNodeName(node.name.clone()));
            }
        }

        let mut outgoing = vec![Vec::new(); nodes.len()];
        let mut incoming_slots = vec![Vec::new(); nodes.len()];
        for (source_name, node_conns) in &workflow.connections {
            let Some(&source_idx) = name_to_index.get(source_name) else {
                return Err(NodelessError::UnknownConnectionSource(source_name.clone()));
            };

            let mut outputs = Vec::with_capacity(node_conns.main.len());
            for targets in &node_conns.main {
                let mut edges = Vec::with_capacity(targets.len());
                for target in targets {
                    let Some(&target_idx) = name_to_index.get(&target.node) else {
                        return Err(NodelessError::UnknownConnectionTarget {
                            from: source_name.clone(),
                            to: target.node.clone(),
                        });
                    };
                    incoming_slots[target_idx].push(target.index);
                    edges.push(Edge {
                        target_node: target_idx,
                        target_input: target.index,
                    });
                }
                edges.sort_by(|a, b| {
                    compare_nodes(
                        &nodes[a.target_node],
                        a.target_node,
                        &nodes[b.target_node],
                        b.target_node,
                    )
                });
                outputs.push(edges);
            }
            outgoing[source_idx] = outputs;
        }

        for slots in &mut incoming_slots {
            slots.sort_unstable();
            slots.dedup();
        }

        let mut start_nodes: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| !node.disabled && is_trigger_node(&node.node_type))
            .map(|(idx, _)| idx)
            .collect();

        start_nodes.sort_by(|&a, &b| compare_nodes(&nodes[a], a, &nodes[b], b));

        if start_nodes.is_empty() {
            return Err(NodelessError::NoStartNode);
        }

        Ok(Self {
            nodes,
            name_to_index,
            outgoing,
            incoming_slots,
            start_nodes,
        })
    }

    pub fn node(&self, index: usize) -> &Node {
        &self.nodes[index]
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.name_to_index.get(name).copied()
    }
}

fn is_trigger_node(node_type: &str) -> bool {
    node_type == "n8n-nodes-base.manualTrigger"
        || node_type == "n8n-nodes-base.webhook"
        || node_type.ends_with("Trigger")
        || node_type.ends_with("trigger")
}

fn compare_nodes(a: &Node, a_idx: usize, b: &Node, b_idx: usize) -> Ordering {
    a.position[1]
        .total_cmp(&b.position[1])
        .then_with(|| a.position[0].total_cmp(&b.position[0]))
        .then_with(|| a_idx.cmp(&b_idx))
}
