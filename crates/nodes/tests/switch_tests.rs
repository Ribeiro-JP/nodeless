use std::collections::HashMap;

use nodeless_core::{Item, Node, NodeContext, NodeExecutor, NodelessError, Result};
use nodeless_expr::QuickJsEvaluator;
use nodeless_nodes::{SwitchNode, default_registry};
use serde_json::{Value, json};

fn make_switch_node(parameters: Value) -> Node {
    Node {
        id: Some("switch-1".to_string()),
        name: "Switch".to_string(),
        node_type: "n8n-nodes-base.switch".to_string(),
        type_version: 3.2,
        position: [224.0, 0.0],
        disabled: false,
        parameters,
        credentials: HashMap::new(),
        continue_on_fail: false,
        on_error: None,
    }
}

async fn run_switch(parameters: Value, items: Vec<Item>) -> Result<Vec<Vec<Item>>> {
    let node = make_switch_node(parameters);
    let run_data = HashMap::new();
    let eval = QuickJsEvaluator::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: Some(&eval),
        credentials: None,
        node_parents: None,
    };
    SwitchNode.execute(&ctx, vec![items]).await
}

fn eq_rule(field: &str, right: Value) -> Value {
    json!({
        "conditions": {
            "options": { "caseSensitive": true, "typeValidation": "strict" },
            "conditions": [{
                "id": "r",
                "leftValue": format!("={{{{ $json.{field} }}}}"),
                "rightValue": right,
                "operator": { "type": "string", "operation": "equals" }
            }],
            "combinator": "and"
        }
    })
}

fn gte_rule(field: &str, right: i64) -> Value {
    json!({
        "conditions": {
            "options": { "typeValidation": "strict" },
            "conditions": [{
                "id": "r",
                "leftValue": format!("={{{{ $json.{field} }}}}"),
                "rightValue": right,
                "operator": { "type": "number", "operation": "gte" }
            }],
            "combinator": "and"
        }
    })
}

#[test]
fn default_registry_supports_switch_v3_and_rejects_legacy() {
    let reg = default_registry();
    for version in [3.0, 3.1, 3.2, 3.3] {
        assert!(
            reg.is_supported("n8n-nodes-base.switch", version),
            "expected switch v{version} to be supported"
        );
    }
    for version in [1.0, 2.0, 4.0] {
        assert!(
            !reg.is_supported("n8n-nodes-base.switch", version),
            "expected switch v{version} to be unsupported"
        );
    }
}

#[tokio::test]
async fn switch_rules_mode_routes_items_to_matching_outputs_with_paired_item() {
    let params = json!({
        "mode": "rules",
        "rules": {
            "values": [
                eq_rule("status", json!("ok")),
                eq_rule("status", json!("warn")),
                eq_rule("status", json!("err"))
            ]
        }
    });

    let items = vec![
        Item::new(json!({ "status": "err" })),
        Item::new(json!({ "status": "ok" })),
        Item::new(json!({ "status": "warn" })),
    ];

    let out = run_switch(params, items).await.unwrap();
    assert_eq!(out.len(), 3);
    assert_eq!(
        out[0],
        vec![Item::with_paired_item(json!({ "status": "ok" }), 1)]
    );
    assert_eq!(
        out[1],
        vec![Item::with_paired_item(json!({ "status": "warn" }), 2)]
    );
    assert_eq!(
        out[2],
        vec![Item::with_paired_item(json!({ "status": "err" }), 0)]
    );
}

#[tokio::test]
async fn switch_rules_mode_first_match_only_by_default() {
    let params = json!({
        "mode": "rules",
        "rules": {
            "values": [gte_rule("score", 50), gte_rule("score", 80)]
        }
    });

    let out = run_switch(params, vec![Item::new(json!({ "score": 90 }))])
        .await
        .unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].len(), 1);
    assert!(out[1].is_empty());
}

#[tokio::test]
async fn switch_rules_mode_all_matching_outputs_sends_to_every_match() {
    let params = json!({
        "mode": "rules",
        "rules": {
            "values": [gte_rule("score", 50), gte_rule("score", 80)]
        },
        "options": {
            "allMatchingOutputs": true
        }
    });

    let out = run_switch(params, vec![Item::new(json!({ "score": 90 }))])
        .await
        .unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(
        out[0],
        vec![Item::with_paired_item(json!({ "score": 90 }), 0)]
    );
    assert_eq!(
        out[1],
        vec![Item::with_paired_item(json!({ "score": 90 }), 0)]
    );
}

#[tokio::test]
async fn switch_rules_mode_fallback_none_drops_unmatched() {
    let params = json!({
        "mode": "rules",
        "rules": {
            "values": [eq_rule("kind", json!("A")), eq_rule("kind", json!("B"))]
        },
        "options": {
            "fallbackOutput": "none"
        }
    });

    let out = run_switch(params, vec![Item::new(json!({ "kind": "Z" }))])
        .await
        .unwrap();
    assert_eq!(out, vec![Vec::<Item>::new(), Vec::<Item>::new()]);
}

#[tokio::test]
async fn switch_rules_mode_fallback_extra_routes_to_extra_output() {
    let params = json!({
        "mode": "rules",
        "rules": {
            "values": [eq_rule("kind", json!("A")), eq_rule("kind", json!("B"))]
        },
        "options": {
            "fallbackOutput": "extra"
        }
    });

    let out = run_switch(params, vec![Item::new(json!({ "kind": "Z" }))])
        .await
        .unwrap();
    assert_eq!(out.len(), 3);
    assert!(out[0].is_empty());
    assert!(out[1].is_empty());
    assert_eq!(
        out[2],
        vec![Item::with_paired_item(json!({ "kind": "Z" }), 0)]
    );
}

#[tokio::test]
async fn switch_rules_mode_fallback_numeric_index_routes_to_specific_output() {
    let params = json!({
        "mode": "rules",
        "rules": {
            "values": [eq_rule("kind", json!("A")), eq_rule("kind", json!("B"))]
        },
        "options": {
            "fallbackOutput": 1
        }
    });

    let out = run_switch(params, vec![Item::new(json!({ "kind": "Z" }))])
        .await
        .unwrap();
    assert_eq!(out.len(), 2);
    assert!(out[0].is_empty());
    assert_eq!(
        out[1],
        vec![Item::with_paired_item(json!({ "kind": "Z" }), 0)]
    );
}

#[tokio::test]
async fn switch_expression_mode_routes_by_evaluated_index() {
    let params = json!({
        "mode": "expression",
        "numberOutputs": 3,
        "output": "={{ $json.rota }}"
    });

    let items = vec![
        Item::new(json!({ "rota": 2 })),
        Item::new(json!({ "rota": 0 })),
        Item::new(json!({ "rota": 1 })),
    ];

    let out = run_switch(params, items).await.unwrap();
    assert_eq!(out.len(), 3);
    assert_eq!(
        out[0],
        vec![Item::with_paired_item(json!({ "rota": 0 }), 1)]
    );
    assert_eq!(
        out[1],
        vec![Item::with_paired_item(json!({ "rota": 1 }), 2)]
    );
    assert_eq!(
        out[2],
        vec![Item::with_paired_item(json!({ "rota": 2 }), 0)]
    );
}

#[tokio::test]
async fn switch_expression_mode_out_of_range_returns_error() {
    let params = json!({
        "mode": "expression",
        "numberOutputs": 2,
        "output": "={{ $json.rota }}"
    });

    let err = run_switch(params, vec![Item::new(json!({ "rota": 5 }))])
        .await
        .unwrap_err();
    assert!(matches!(err, NodelessError::NodeExecution { .. }));
}
