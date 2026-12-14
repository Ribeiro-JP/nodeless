use std::sync::Arc;

use async_trait::async_trait;
use nodeless_core::{
    Executor, Item, NodeContext, NodeExecutor, NodeRegistry, NodelessError, Result, Workflow,
    WorkflowGraph,
};
use serde_json::json;

struct MockTrigger;

#[async_trait]
impl NodeExecutor for MockTrigger {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.manualTrigger"
    }
    fn versions(&self) -> &[f64] {
        &[1.0]
    }
    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = match ctx.initial_input {
            Some(input) => input.to_vec(),
            None => vec![Item::empty()],
        };
        Ok(vec![items])
    }
}

struct MockPass;

#[async_trait]
impl NodeExecutor for MockPass {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.noOp"
    }
    fn versions(&self) -> &[f64] {
        &[1.0]
    }
    async fn execute(
        &self,
        _ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        Ok(vec![input.into_iter().next().unwrap_or_default()])
    }
}

struct MockEmpty;

#[async_trait]
impl NodeExecutor for MockEmpty {
    fn type_name(&self) -> &'static str {
        "test.empty"
    }
    fn versions(&self) -> &[f64] {
        &[1.0]
    }
    async fn execute(
        &self,
        _ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        Ok(vec![vec![]])
    }
}

struct MockMerge;

#[async_trait]
impl NodeExecutor for MockMerge {
    fn type_name(&self) -> &'static str {
        "test.merge"
    }
    fn versions(&self) -> &[f64] {
        &[1.0]
    }
    async fn execute(
        &self,
        _ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let mut out = Vec::new();
        for slot in input {
            out.extend(slot);
        }
        Ok(vec![out])
    }
}

struct MockFail;

#[async_trait]
impl NodeExecutor for MockFail {
    fn type_name(&self) -> &'static str {
        "test.fail"
    }
    fn versions(&self) -> &[f64] {
        &[1.0]
    }
    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        Err(NodelessError::NodeExecution {
            node_name: ctx.node.name.clone(),
            message: "mock boom".to_string(),
        })
    }
}

struct MockRecordParents;

#[async_trait]
impl NodeExecutor for MockRecordParents {
    fn type_name(&self) -> &'static str {
        "test.recordParents"
    }
    fn versions(&self) -> &[f64] {
        &[1.0]
    }
    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let parents = match ctx.node_parents {
            Some(map) => serde_json::to_value(map).unwrap(),
            None => serde_json::Value::Null,
        };
        Ok(vec![vec![Item::new(json!({ "parents": parents }))]])
    }
}

fn mock_registry() -> NodeRegistry {
    let mut reg = NodeRegistry::new();
    reg.register(Arc::new(MockTrigger));
    reg.register(Arc::new(MockPass));
    reg.register(Arc::new(MockEmpty));
    reg.register(Arc::new(MockMerge));
    reg.register(Arc::new(MockFail));
    reg.register(Arc::new(MockRecordParents));
    reg
}

#[test]
fn validate_rejects_unsupported_node_type() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Unknown", "type": "n8n-nodes-base.unknown", "typeVersion": 1, "position": [200, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Unknown", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let err = Executor::new(&reg).validate(&graph).unwrap_err();
    assert!(matches!(
        err,
        NodelessError::UnsupportedNode { node_type, .. } if node_type == "n8n-nodes-base.unknown"
    ));
}

#[test]
fn validate_rejects_unsupported_node_version() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 99, "position": [0, 0] }
        ],
        "connections": {}
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let err = Executor::new(&reg).validate(&graph).unwrap_err();
    assert!(matches!(
        err,
        NodelessError::UnsupportedNode { type_version, .. } if (type_version - 99.0).abs() < f64::EPSILON
    ));
}

#[tokio::test]
async fn execute_single_node_populates_run_data_and_trace() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] }
        ],
        "connections": {}
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg).run(&graph, None).await.unwrap();

    assert_eq!(result.execution_order, vec!["Start"]);
    assert_eq!(result.output, vec![Item::empty()]);
    assert!(result.run_data.contains_key("Start"));
    assert_eq!(result.trace.len(), 1);
    assert_eq!(result.trace[0].node_name, "Start");
    assert!(!result.trace[0].disabled);
}

#[tokio::test]
async fn execute_linear_chain_preserves_items() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Step1", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 0] },
            { "name": "Step2", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Step1", "type": "main", "index": 0 }]] },
            "Step1": { "main": [[{ "node": "Step2", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let initial = vec![Item::new(json!({"id": 1})), Item::new(json!({"id": 2}))];
    let result = Executor::new(&reg)
        .run(&graph, Some(initial.clone()))
        .await
        .unwrap();

    assert_eq!(result.execution_order, vec!["Start", "Step1", "Step2"]);
    assert_eq!(result.output, initial);
}

#[tokio::test]
async fn execute_branching_follows_v1_depth_first_top_to_bottom() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 100] },
            { "name": "D", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 200] },
            { "name": "E", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 200] },
            { "name": "B", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 0] },
            { "name": "C", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": {
                "main": [[
                    { "node": "D", "type": "main", "index": 0 },
                    { "node": "B", "type": "main", "index": 0 }
                ]]
            },
            "B": { "main": [[{ "node": "C", "type": "main", "index": 0 }]] },
            "D": { "main": [[{ "node": "E", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg).run(&graph, None).await.unwrap();

    assert_eq!(result.execution_order, vec!["Start", "B", "C", "D", "E"]);
}

#[tokio::test]
async fn execute_disabled_node_acts_as_passthrough() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Skipped", "type": "n8n-nodes-base.unknownButDisabled", "typeVersion": 1, "position": [200, 0], "disabled": true },
            { "name": "End", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Skipped", "type": "main", "index": 0 }]] },
            "Skipped": { "main": [[{ "node": "End", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let initial = vec![Item::new(json!({"ok": true}))];
    let result = Executor::new(&reg)
        .run(&graph, Some(initial.clone()))
        .await
        .unwrap();

    assert_eq!(result.execution_order, vec!["Start", "Skipped", "End"]);
    assert_eq!(result.output, initial);
    assert!(result.trace[1].disabled);
}

#[tokio::test]
async fn execute_empty_output_stops_downstream_branch() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Drop", "type": "test.empty", "typeVersion": 1, "position": [200, 0] },
            { "name": "Downstream", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Drop", "type": "main", "index": 0 }]] },
            "Drop": { "main": [[{ "node": "Downstream", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg).run(&graph, None).await.unwrap();

    assert_eq!(result.execution_order, vec!["Start", "Drop"]);
    assert!(result.output.is_empty());
}

#[tokio::test]
async fn execute_step_limit_prevents_infinite_loop() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "A", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 0] },
            { "name": "B", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "A", "type": "main", "index": 0 }]] },
            "A": { "main": [[{ "node": "B", "type": "main", "index": 0 }]] },
            "B": { "main": [[{ "node": "A", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let err = Executor::new(&reg)
        .with_max_steps(10)
        .run(&graph, None)
        .await
        .unwrap_err();

    assert!(matches!(err, NodelessError::StepLimitExceeded(10)));
}

#[tokio::test]
async fn execute_diamond_waits_for_all_connected_inputs_before_running_merge() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 100] },
            { "name": "BranchA", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 0] },
            { "name": "BranchB", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 200] },
            { "name": "Merge", "type": "test.merge", "typeVersion": 1, "position": [400, 100] }
        ],
        "connections": {
            "Start": {
                "main": [[
                    { "node": "BranchA", "type": "main", "index": 0 },
                    { "node": "BranchB", "type": "main", "index": 0 }
                ]]
            },
            "BranchA": { "main": [[{ "node": "Merge", "type": "main", "index": 0 }]] },
            "BranchB": { "main": [[{ "node": "Merge", "type": "main", "index": 1 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg)
        .run(&graph, Some(vec![Item::new(json!({ "k": 1 }))]))
        .await
        .unwrap();

    assert_eq!(
        result.execution_order,
        vec!["Start", "BranchA", "BranchB", "Merge"]
    );
    assert_eq!(result.output.len(), 2);
}

#[tokio::test]
async fn execute_diamond_flushes_waiting_node_when_conditional_branch_stops_empty() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 100] },
            { "name": "BranchA", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 0] },
            { "name": "EmptyBranch", "type": "test.empty", "typeVersion": 1, "position": [200, 200] },
            { "name": "Merge", "type": "test.merge", "typeVersion": 1, "position": [400, 100] }
        ],
        "connections": {
            "Start": {
                "main": [[
                    { "node": "BranchA", "type": "main", "index": 0 },
                    { "node": "EmptyBranch", "type": "main", "index": 0 }
                ]]
            },
            "BranchA": { "main": [[{ "node": "Merge", "type": "main", "index": 0 }]] },
            "EmptyBranch": { "main": [[{ "node": "Merge", "type": "main", "index": 1 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg)
        .run(&graph, Some(vec![Item::new(json!({ "ok": true }))]))
        .await
        .unwrap();

    assert_eq!(
        result.execution_order,
        vec!["Start", "BranchA", "EmptyBranch", "Merge"]
    );
    assert_eq!(result.output, vec![Item::new(json!({ "ok": true }))]);
}

#[tokio::test]
async fn execute_continue_on_fail_emits_error_item_on_regular_output() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Fail", "type": "test.fail", "typeVersion": 1, "position": [200, 0], "continueOnFail": true },
            { "name": "End", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Fail", "type": "main", "index": 0 }]] },
            "Fail": { "main": [[{ "node": "End", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg).run(&graph, None).await.unwrap();

    assert_eq!(result.execution_order, vec!["Start", "Fail", "End"]);
    assert_eq!(result.output.len(), 1);
    assert!(
        result.output[0].json["error"]
            .as_str()
            .is_some_and(|s| s.contains("mock boom"))
    );
}

#[tokio::test]
async fn execute_on_error_continue_regular_output_emits_error_item() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Fail", "type": "test.fail", "typeVersion": 1, "position": [200, 0], "onError": "continueRegularOutput" },
            { "name": "End", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Fail", "type": "main", "index": 0 }]] },
            "Fail": { "main": [[{ "node": "End", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg).run(&graph, None).await.unwrap();

    assert_eq!(result.execution_order, vec!["Start", "Fail", "End"]);
    assert!(
        result.output[0].json["error"]
            .as_str()
            .is_some_and(|s| s.contains("mock boom"))
    );
}

#[tokio::test]
async fn execute_on_error_continue_error_output_routes_to_error_branch() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Fail", "type": "test.fail", "typeVersion": 1, "position": [200, 0], "onError": "continueErrorOutput" },
            { "name": "Happy", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, -100] },
            { "name": "ErrorHandler", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 100] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Fail", "type": "main", "index": 0 }]] },
            "Fail": {
                "main": [
                    [{ "node": "Happy", "type": "main", "index": 0 }],
                    [{ "node": "ErrorHandler", "type": "main", "index": 0 }]
                ]
            }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg).run(&graph, None).await.unwrap();

    assert_eq!(
        result.execution_order,
        vec!["Start", "Fail", "ErrorHandler"]
    );
    assert!(
        result.output[0].json["error"]
            .as_str()
            .is_some_and(|s| s.contains("mock boom"))
    );
}

#[tokio::test]
async fn execute_records_parent_chain_for_multi_hop_paired_item() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Step1", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 0] },
            { "name": "RecordParents", "type": "test.recordParents", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Step1", "type": "main", "index": 0 }]] },
            "Step1": { "main": [[{ "node": "RecordParents", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = mock_registry();
    let result = Executor::new(&reg).run(&graph, None).await.unwrap();

    assert_eq!(
        result.output[0].json["parents"]["RecordParents"],
        json!("Step1")
    );
    assert_eq!(result.output[0].json["parents"]["Step1"], json!("Start"));
}
