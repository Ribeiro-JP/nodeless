use std::collections::HashMap;

use nodeless_core::{Item, Node, NodeContext, NodeExecutor};
use nodeless_nodes::{ManualTriggerNode, NoOpNode, default_registry};
use serde_json::json;

fn make_node(name: &str, node_type: &str) -> Node {
    Node {
        id: Some("1".to_string()),
        name: name.to_string(),
        node_type: node_type.to_string(),
        type_version: 1.0,
        position: [0.0, 0.0],
        disabled: false,
        parameters: json!({}),
        credentials: HashMap::new(),
        continue_on_fail: false,
        on_error: None,
    }
}

#[tokio::test]
async fn manual_trigger_emits_single_empty_item_by_default() {
    let node = make_node("Start", "n8n-nodes-base.manualTrigger");
    let run_data = HashMap::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };

    let out = ManualTriggerNode.execute(&ctx, vec![]).await.unwrap();
    assert_eq!(out, vec![vec![Item::empty()]]);
}

#[tokio::test]
async fn manual_trigger_emits_initial_input_when_provided() {
    let node = make_node("Start", "n8n-nodes-base.manualTrigger");
    let run_data = HashMap::new();
    let input = vec![Item::new(json!({"a": 1})), Item::new(json!({"a": 2}))];
    let ctx = NodeContext {
        node: &node,
        initial_input: Some(&input),
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };

    let out = ManualTriggerNode.execute(&ctx, vec![]).await.unwrap();
    assert_eq!(out, vec![input]);
}

#[tokio::test]
async fn no_op_passes_items_through_unchanged() {
    let node = make_node("NoOp", "n8n-nodes-base.noOp");
    let run_data = HashMap::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };

    let items = vec![
        Item::new(json!({"x": "hello"})),
        Item::new(json!({"x": "world"})),
    ];
    let out = NoOpNode.execute(&ctx, vec![items.clone()]).await.unwrap();
    assert_eq!(out, vec![items]);
}

#[tokio::test]
async fn no_op_returns_empty_when_input_is_empty() {
    let node = make_node("NoOp", "n8n-nodes-base.noOp");
    let run_data = HashMap::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };

    let out = NoOpNode.execute(&ctx, vec![]).await.unwrap();
    assert_eq!(out, vec![vec![]]);
}

#[test]
fn default_registry_contains_manual_trigger_and_noop_v1() {
    let reg = default_registry();
    assert!(reg.is_supported("n8n-nodes-base.manualTrigger", 1.0));
    assert!(reg.is_supported("n8n-nodes-base.noOp", 1.0));
}

#[test]
fn default_registry_rejects_unknown_version() {
    let reg = default_registry();
    assert!(!reg.is_supported("n8n-nodes-base.manualTrigger", 2.0));
    assert!(!reg.is_supported("n8n-nodes-base.noOp", 2.0));
}
