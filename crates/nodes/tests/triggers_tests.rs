use std::collections::HashMap;

use nodeless_core::{Item, Node, NodeContext, NodeExecutor, Workflow, WorkflowGraph};
use nodeless_nodes::{
    ExecuteWorkflowTriggerNode, ScheduleTriggerNode, WebhookNode, default_registry,
};
use serde_json::json;

fn make_trigger_node(name: &str, node_type: &str, version: f64) -> Node {
    Node {
        id: Some("trig-1".to_string()),
        name: name.to_string(),
        node_type: node_type.to_string(),
        type_version: version,
        position: [0.0, 0.0],
        disabled: false,
        parameters: json!({}),
        credentials: HashMap::new(),
        continue_on_fail: false,
        on_error: None,
    }
}

#[test]
fn default_registry_supports_headless_triggers() {
    let reg = default_registry();
    for v in [1.0, 1.1, 2.0, 2.1] {
        assert!(
            reg.is_supported("n8n-nodes-base.webhook", v),
            "expected webhook v{v} to be supported"
        );
    }
    for v in [1.0, 1.1, 1.2, 1.3] {
        assert!(
            reg.is_supported("n8n-nodes-base.scheduleTrigger", v),
            "expected scheduleTrigger v{v} to be supported"
        );
    }
    for v in [1.0, 1.1] {
        assert!(
            reg.is_supported("n8n-nodes-base.executeWorkflowTrigger", v),
            "expected executeWorkflowTrigger v{v} to be supported"
        );
    }
}

#[tokio::test]
async fn webhook_without_input_emits_empty_webhook_envelope() {
    let node = make_trigger_node("Webhook", "n8n-nodes-base.webhook", 2.0);
    let run_data = HashMap::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };

    let out = WebhookNode.execute(&ctx, vec![]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::new(json!({
            "headers": {},
            "params": {},
            "query": {},
            "body": {}
        }))]]
    );
}

#[tokio::test]
async fn webhook_wraps_plain_input_in_body_and_preserves_full_envelope() {
    let node = make_trigger_node("Webhook", "n8n-nodes-base.webhook", 2.0);
    let run_data = HashMap::new();

    let plain = vec![Item::new(json!({ "user": "Ana" }))];
    let ctx_plain = NodeContext {
        node: &node,
        initial_input: Some(&plain),
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };
    let out_plain = WebhookNode.execute(&ctx_plain, vec![]).await.unwrap();
    assert_eq!(
        out_plain,
        vec![vec![Item::new(json!({
            "headers": {},
            "params": {},
            "query": {},
            "body": { "user": "Ana" }
        }))]]
    );

    let full = vec![Item::new(json!({
        "headers": { "x-req": "1" },
        "body": { "user": "Ana" }
    }))];
    let ctx_full = NodeContext {
        node: &node,
        initial_input: Some(&full),
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };
    let out_full = WebhookNode.execute(&ctx_full, vec![]).await.unwrap();
    assert_eq!(out_full, vec![full]);
}

#[tokio::test]
async fn schedule_trigger_emits_timestamp_or_initial_input() {
    let node = make_trigger_node("Schedule", "n8n-nodes-base.scheduleTrigger", 1.2);
    let run_data = HashMap::new();

    let ctx_default = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };
    let out_default = ScheduleTriggerNode
        .execute(&ctx_default, vec![])
        .await
        .unwrap();
    assert_eq!(out_default[0].len(), 1);
    let ts = out_default[0][0]
        .json
        .get("timestamp")
        .and_then(|v| v.as_str())
        .expect("timestamp string expected");
    assert!(ts.contains('T') && ts.ends_with('Z') && ts.len() >= 20);

    let custom = vec![Item::new(json!({ "tick": 42 }))];
    let ctx_custom = NodeContext {
        node: &node,
        initial_input: Some(&custom),
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };
    let out_custom = ScheduleTriggerNode
        .execute(&ctx_custom, vec![])
        .await
        .unwrap();
    assert_eq!(out_custom, vec![custom]);
}

#[tokio::test]
async fn execute_workflow_trigger_passes_initial_input_or_empty() {
    let node = make_trigger_node("Sub", "n8n-nodes-base.executeWorkflowTrigger", 1.1);
    let run_data = HashMap::new();

    let ctx_none = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };
    assert_eq!(
        ExecuteWorkflowTriggerNode
            .execute(&ctx_none, vec![])
            .await
            .unwrap(),
        vec![vec![Item::empty()]]
    );

    let input = vec![Item::new(json!({ "job": 99 }))];
    let ctx_some = NodeContext {
        node: &node,
        initial_input: Some(&input),
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };
    assert_eq!(
        ExecuteWorkflowTriggerNode
            .execute(&ctx_some, vec![])
            .await
            .unwrap(),
        vec![input]
    );
}

#[test]
fn graph_recognizes_webhook_as_start_node() {
    let raw = r#"{
        "nodes": [
            { "name": "Webhook", "type": "n8n-nodes-base.webhook", "typeVersion": 2, "position": [0, 0] }
        ],
        "connections": {}
    }"#;
    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    assert_eq!(graph.start_nodes, vec![0]);
}
