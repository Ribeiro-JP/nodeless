use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::credentials::CredentialStore;
use crate::error::{NodelessError, Result};
use crate::expr::{EvalContext, ExprEvaluator};
use crate::graph::WorkflowGraph;
use crate::item::Item;
use crate::model::Node;

pub type RunData = HashMap<String, Vec<Vec<Item>>>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeTrace {
    pub node_name: String,
    pub node_type: String,
    pub duration_ms: f64,
    pub input_items: usize,
    pub output_items: usize,
    pub disabled: bool,
}

#[derive(Debug, Clone)]
pub struct ExecutionResult {
    pub output: Vec<Item>,
    pub run_data: RunData,
    pub execution_order: Vec<String>,
    pub trace: Vec<NodeTrace>,
}

pub struct NodeContext<'a> {
    pub node: &'a Node,
    pub initial_input: Option<&'a [Item]>,
    pub run_data: &'a RunData,
    pub evaluator: Option<&'a dyn ExprEvaluator>,
    pub credentials: Option<&'a CredentialStore>,
    pub node_parents: Option<&'a HashMap<String, String>>,
}

impl<'a> NodeContext<'a> {
    pub fn eval_value(&self, value: &Value, items: &[Item], item_index: usize) -> Result<Value> {
        match self.evaluator {
            Some(eval) => eval.eval_value(
                value,
                &EvalContext {
                    items,
                    item_index,
                    run_data: self.run_data,
                    env: None,
                    current_node: Some(&self.node.name),
                    node_parents: self.node_parents,
                },
            ),
            None => Ok(value.clone()),
        }
    }

    pub fn eval_script(&self, code: &str, items: &[Item], item_index: usize) -> Result<Value> {
        match self.evaluator {
            Some(eval) => eval.eval_script(
                code,
                &EvalContext {
                    items,
                    item_index,
                    run_data: self.run_data,
                    env: None,
                    current_node: Some(&self.node.name),
                    node_parents: self.node_parents,
                },
            ),
            None => Err(NodelessError::NodeExecution {
                node_name: self.node.name.clone(),
                message: "No JavaScript evaluator configured for Code node".to_string(),
            }),
        }
    }

    pub fn credential(&self, cred_type: &str) -> Option<&Value> {
        let store = self.credentials?;
        let cred_ref = self.node.credentials.get(cred_type)?;
        store.resolve(cred_ref)
    }
}

#[async_trait]
pub trait NodeExecutor: Send + Sync {
    fn type_name(&self) -> &'static str;
    fn versions(&self) -> &[f64];
    async fn execute(&self, ctx: &NodeContext<'_>, input: Vec<Vec<Item>>)
    -> Result<Vec<Vec<Item>>>;
}

#[derive(Default)]
pub struct NodeRegistry {
    executors: Vec<Arc<dyn NodeExecutor>>,
}

impl NodeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, executor: Arc<dyn NodeExecutor>) {
        self.executors.push(executor);
    }

    pub fn get(&self, type_name: &str, version: f64) -> Option<&dyn NodeExecutor> {
        self.executors
            .iter()
            .rev()
            .find(|executor| {
                executor.type_name() == type_name
                    && executor
                        .versions()
                        .iter()
                        .any(|v| (*v - version).abs() < 1e-9)
            })
            .map(Arc::as_ref)
    }

    pub fn is_supported(&self, type_name: &str, version: f64) -> bool {
        self.get(type_name, version).is_some()
    }
}

pub struct Executor<'a> {
    registry: &'a NodeRegistry,
    evaluator: Option<&'a dyn ExprEvaluator>,
    credentials: Option<&'a CredentialStore>,
    max_steps: usize,
}

struct StackEntry {
    node_idx: usize,
    input_ports: Vec<Vec<Item>>,
    has_input: bool,
    source_node: Option<usize>,
}

struct WaitingNode {
    slots: HashMap<usize, Vec<Item>>,
    primary_source: Option<usize>,
}

fn assemble_input_ports(slots: HashMap<usize, Vec<Item>>) -> Vec<Vec<Item>> {
    if slots.is_empty() {
        return Vec::new();
    }
    let max_slot = slots.keys().copied().max().unwrap_or(0);
    let mut ports = vec![Vec::new(); max_slot + 1];
    for (slot, items) in slots {
        ports[slot] = items;
    }
    ports
}

impl<'a> Executor<'a> {
    pub fn new(registry: &'a NodeRegistry) -> Self {
        Self {
            registry,
            evaluator: None,
            credentials: None,
            max_steps: 1000,
        }
    }

    pub fn with_evaluator(mut self, evaluator: &'a dyn ExprEvaluator) -> Self {
        self.evaluator = Some(evaluator);
        self
    }

    pub fn with_credentials(mut self, credentials: &'a CredentialStore) -> Self {
        self.credentials = Some(credentials);
        self
    }

    pub fn with_max_steps(mut self, max_steps: usize) -> Self {
        self.max_steps = max_steps;
        self
    }

    pub fn validate(&self, graph: &WorkflowGraph) -> Result<()> {
        for node in &graph.nodes {
            if node.disabled {
                continue;
            }
            if !self
                .registry
                .is_supported(&node.node_type, node.type_version)
            {
                return Err(NodelessError::UnsupportedNode {
                    node_name: node.name.clone(),
                    node_type: node.node_type.clone(),
                    type_version: node.type_version,
                });
            }
        }
        Ok(())
    }

    pub async fn run(
        &self,
        graph: &WorkflowGraph,
        initial_input: Option<Vec<Item>>,
    ) -> Result<ExecutionResult> {
        self.validate(graph)?;

        let mut run_data: RunData = HashMap::new();
        let mut node_parents: HashMap<String, String> = HashMap::new();
        let mut execution_order = Vec::new();
        let mut trace = Vec::new();
        let mut last_output = Vec::new();

        let mut stack: Vec<StackEntry> = graph
            .start_nodes
            .iter()
            .rev()
            .map(|&node_idx| StackEntry {
                node_idx,
                input_ports: Vec::new(),
                has_input: false,
                source_node: None,
            })
            .collect();

        let mut waiting: HashMap<usize, WaitingNode> = HashMap::new();
        let mut waiting_order: Vec<usize> = Vec::new();
        let mut steps = 0usize;

        loop {
            let entry = match stack.pop() {
                Some(entry) => entry,
                None => {
                    let Some(node_idx) = waiting_order.first().copied() else {
                        break;
                    };
                    waiting_order.remove(0);
                    let Some(w) = waiting.remove(&node_idx) else {
                        continue;
                    };
                    let input_ports = assemble_input_ports(w.slots);
                    StackEntry {
                        node_idx,
                        input_ports,
                        has_input: true,
                        source_node: w.primary_source,
                    }
                }
            };

            steps += 1;
            if steps > self.max_steps {
                return Err(NodelessError::StepLimitExceeded(self.max_steps));
            }

            let node = graph.node(entry.node_idx);
            if let Some(src_idx) = entry.source_node {
                node_parents.insert(node.name.clone(), graph.node(src_idx).name.clone());
            }

            let input_items: usize = if entry.has_input {
                entry.input_ports.iter().map(Vec::len).sum()
            } else {
                0
            };

            let started = Instant::now();
            let outputs = if node.disabled {
                if entry.has_input {
                    entry.input_ports
                } else {
                    Vec::new()
                }
            } else {
                let executor = self
                    .registry
                    .get(&node.node_type, node.type_version)
                    .ok_or_else(|| NodelessError::UnsupportedNode {
                        node_name: node.name.clone(),
                        node_type: node.node_type.clone(),
                        type_version: node.type_version,
                    })?;

                let ctx = NodeContext {
                    node,
                    initial_input: initial_input.as_deref(),
                    run_data: &run_data,
                    evaluator: self.evaluator,
                    credentials: self.credentials,
                    node_parents: Some(&node_parents),
                };

                match executor.execute(&ctx, entry.input_ports).await {
                    Ok(out) => out,
                    Err(err) => {
                        if node.on_error.as_deref() == Some("continueErrorOutput") {
                            let err_slot = graph.outgoing[entry.node_idx]
                                .len()
                                .saturating_sub(1)
                                .max(1);
                            let mut err_outputs = vec![Vec::new(); err_slot + 1];
                            err_outputs[err_slot] =
                                vec![Item::new(serde_json::json!({ "error": err.to_string() }))];
                            err_outputs
                        } else if node.continue_on_fail
                            || node.on_error.as_deref() == Some("continueRegularOutput")
                        {
                            vec![vec![Item::new(
                                serde_json::json!({ "error": err.to_string() }),
                            )]]
                        } else {
                            return Err(err);
                        }
                    }
                }
            };
            let duration_ms = started.elapsed().as_secs_f64() * 1000.0;

            let output_items: usize = outputs.iter().map(Vec::len).sum();
            execution_order.push(node.name.clone());
            trace.push(NodeTrace {
                node_name: node.name.clone(),
                node_type: node.node_type.clone(),
                duration_ms,
                input_items,
                output_items,
                disabled: node.disabled,
            });

            last_output = outputs
                .iter()
                .find(|v| !v.is_empty())
                .cloned()
                .unwrap_or_default();
            run_data.insert(node.name.clone(), outputs.clone());

            for (out_idx, out_items) in outputs.into_iter().enumerate().rev() {
                if out_items.is_empty() {
                    continue;
                }
                if let Some(edges) = graph.outgoing[entry.node_idx].get(out_idx) {
                    for edge in edges.iter().rev() {
                        let expected_slots = &graph.incoming_slots[edge.target_node];
                        if expected_slots.len() > 1 {
                            let is_ready = {
                                let w = waiting.entry(edge.target_node).or_insert_with(|| {
                                    WaitingNode {
                                        slots: HashMap::new(),
                                        primary_source: None,
                                    }
                                });
                                w.slots
                                    .entry(edge.target_input)
                                    .or_default()
                                    .extend(out_items.clone());
                                if edge.target_input == 0 || w.primary_source.is_none() {
                                    w.primary_source = Some(entry.node_idx);
                                }
                                if !waiting_order.contains(&edge.target_node) {
                                    waiting_order.push(edge.target_node);
                                }
                                expected_slots.iter().all(|s| w.slots.contains_key(s))
                            };
                            if is_ready {
                                waiting_order.retain(|&id| id != edge.target_node);
                                if let Some(w) = waiting.remove(&edge.target_node) {
                                    stack.push(StackEntry {
                                        node_idx: edge.target_node,
                                        input_ports: assemble_input_ports(w.slots),
                                        has_input: true,
                                        source_node: w.primary_source,
                                    });
                                }
                            }
                        } else {
                            let mut ports = vec![Vec::new(); edge.target_input + 1];
                            ports[edge.target_input] = out_items.clone();
                            stack.push(StackEntry {
                                node_idx: edge.target_node,
                                input_ports: ports,
                                has_input: true,
                                source_node: Some(entry.node_idx),
                            });
                        }
                    }
                }
            }
        }

        Ok(ExecutionResult {
            output: last_output,
            run_data,
            execution_order,
            trace,
        })
    }
}
