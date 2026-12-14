use std::collections::HashMap;

use nodeless_core::{Item, Node, NodeContext, NodeExecutor, NodelessError, Result};
use nodeless_expr::QuickJsEvaluator;
use nodeless_nodes::{IfNode, default_registry};
use serde_json::{Value, json};

fn make_if_node(parameters: Value) -> Node {
    Node {
        id: Some("if-1".to_string()),
        name: "If".to_string(),
        node_type: "n8n-nodes-base.if".to_string(),
        type_version: 2.2,
        position: [224.0, 0.0],
        disabled: false,
        parameters,
        credentials: HashMap::new(),
        continue_on_fail: false,
        on_error: None,
    }
}

async fn run_if(parameters: Value, items: Vec<Item>) -> Result<Vec<Vec<Item>>> {
    let node = make_if_node(parameters);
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
    IfNode.execute(&ctx, vec![items]).await
}

#[test]
fn default_registry_supports_if_v2_and_rejects_v1() {
    let reg = default_registry();
    for version in [2.0, 2.1, 2.2, 2.3] {
        assert!(
            reg.is_supported("n8n-nodes-base.if", version),
            "expected if v{version} to be supported"
        );
    }
    for version in [1.0, 3.0] {
        assert!(
            !reg.is_supported("n8n-nodes-base.if", version),
            "expected if v{version} to be unsupported"
        );
    }
}

#[tokio::test]
async fn if_splits_multiple_items_into_true_and_false_preserving_paired_item() {
    let params = json!({
        "conditions": {
            "options": { "caseSensitive": true, "typeValidation": "strict" },
            "conditions": [
                {
                    "id": "1",
                    "leftValue": "={{ $json.idade }}",
                    "rightValue": 18,
                    "operator": { "type": "number", "operation": "gte" }
                }
            ],
            "combinator": "and"
        }
    });

    let items = vec![
        Item::new(json!({ "nome": "Ana", "idade": 25 })),
        Item::new(json!({ "nome": "Bia", "idade": 15 })),
        Item::new(json!({ "nome": "Caio", "idade": 30 })),
        Item::new(json!({ "nome": "Duda", "idade": 12 })),
    ];

    let out = run_if(params, items).await.unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(
        out[0],
        vec![
            Item::with_paired_item(json!({ "nome": "Ana", "idade": 25 }), 0),
            Item::with_paired_item(json!({ "nome": "Caio", "idade": 30 }), 2),
        ]
    );
    assert_eq!(
        out[1],
        vec![
            Item::with_paired_item(json!({ "nome": "Bia", "idade": 15 }), 1),
            Item::with_paired_item(json!({ "nome": "Duda", "idade": 12 }), 3),
        ]
    );
}

#[tokio::test]
async fn if_combinator_and_requires_all_conditions() {
    let params = json!({
        "conditions": {
            "options": { "caseSensitive": true, "typeValidation": "strict" },
            "conditions": [
                {
                    "id": "1",
                    "leftValue": "={{ $json.idade }}",
                    "rightValue": 18,
                    "operator": { "type": "number", "operation": "gte" }
                },
                {
                    "id": "2",
                    "leftValue": "={{ $json.ativo }}",
                    "operator": { "type": "boolean", "operation": "true" }
                }
            ],
            "combinator": "and"
        }
    });

    let items = vec![
        Item::new(json!({ "id": 1, "idade": 20, "ativo": true })),
        Item::new(json!({ "id": 2, "idade": 20, "ativo": false })),
        Item::new(json!({ "id": 3, "idade": 16, "ativo": true })),
    ];

    let out = run_if(params, items).await.unwrap();
    assert_eq!(out[0].len(), 1);
    assert_eq!(out[0][0].json["id"], json!(1));
    assert_eq!(out[1].len(), 2);
    assert_eq!(out[1][0].json["id"], json!(2));
    assert_eq!(out[1][1].json["id"], json!(3));
}

#[tokio::test]
async fn if_combinator_or_requires_any_condition() {
    let params = json!({
        "conditions": {
            "options": { "caseSensitive": true, "typeValidation": "strict" },
            "conditions": [
                {
                    "id": "1",
                    "leftValue": "={{ $json.role }}",
                    "rightValue": "admin",
                    "operator": { "type": "string", "operation": "equals" }
                },
                {
                    "id": "2",
                    "leftValue": "={{ $json.vip }}",
                    "operator": { "type": "boolean", "operation": "true" }
                }
            ],
            "combinator": "or"
        }
    });

    let items = vec![
        Item::new(json!({ "id": 1, "role": "admin", "vip": false })),
        Item::new(json!({ "id": 2, "role": "user", "vip": true })),
        Item::new(json!({ "id": 3, "role": "user", "vip": false })),
    ];

    let out = run_if(params, items).await.unwrap();
    assert_eq!(out[0].len(), 2);
    assert_eq!(out[0][0].json["id"], json!(1));
    assert_eq!(out[0][1].json["id"], json!(2));
    assert_eq!(out[1].len(), 1);
    assert_eq!(out[1][0].json["id"], json!(3));
}

#[tokio::test]
async fn if_string_operators_and_case_sensitivity() {
    let cases = [
        ("equals", "abc", "abc", true, true),
        ("equals", "Hello", "hello", true, false),
        ("equals", "Hello", "hello", false, true),
        ("notEquals", "abc", "xyz", true, true),
        ("contains", "rustacean", "rust", true, true),
        ("contains", "Rustacean", "RUST", false, true),
        ("notContains", "rustacean", "java", true, true),
        ("startsWith", "BR-100", "BR-", true, true),
        ("endsWith", "file.json", ".json", true, true),
        ("regex", "BR-1234", "^BR-\\d+$", true, true),
        ("regex", "US-1234", "^BR-\\d+$", true, false),
    ];

    for (op, left, right, case_sensitive, expected) in cases {
        let params = json!({
            "conditions": {
                "options": { "caseSensitive": case_sensitive, "typeValidation": "strict" },
                "conditions": [{
                    "id": "1",
                    "leftValue": "={{ $json.text }}",
                    "rightValue": right,
                    "operator": { "type": "string", "operation": op }
                }],
                "combinator": "and"
            }
        });
        let out = run_if(params, vec![Item::new(json!({ "text": left }))])
            .await
            .unwrap();
        assert_eq!(
            !out[0].is_empty(),
            expected,
            "failed string op={op} left={left} right={right} case={case_sensitive}"
        );
    }
}

#[tokio::test]
async fn if_number_operators() {
    let cases = [
        ("equals", json!(20), json!(20), "strict", true),
        ("equals", json!("20"), json!(20), "loose", true),
        ("notEquals", json!(10), json!(20), "strict", true),
        ("gt", json!(21), json!(20), "strict", true),
        ("gte", json!(20), json!(20), "strict", true),
        ("lt", json!(19), json!(20), "strict", true),
        ("lte", json!(20), json!(20), "strict", true),
        ("gt", json!(20), json!(20), "strict", false),
    ];

    for (op, left, right, validation, expected) in cases {
        let params = json!({
            "conditions": {
                "options": { "typeValidation": validation },
                "conditions": [{
                    "id": "1",
                    "leftValue": "={{ $json.n }}",
                    "rightValue": right,
                    "operator": { "type": "number", "operation": op }
                }],
                "combinator": "and"
            }
        });
        let out = run_if(params, vec![Item::new(json!({ "n": left }))])
            .await
            .unwrap();
        assert_eq!(
            !out[0].is_empty(),
            expected,
            "failed number op={op} left={left} right={right}"
        );
    }
}

#[tokio::test]
async fn if_boolean_operators() {
    let cases = [
        ("true", json!(true), Value::Null, true),
        ("true", json!(false), Value::Null, false),
        ("false", json!(false), Value::Null, true),
        ("equals", json!(true), json!(true), true),
        ("notEquals", json!(true), json!(false), true),
    ];

    for (op, left, right, expected) in cases {
        let params = json!({
            "conditions": {
                "options": { "typeValidation": "strict" },
                "conditions": [{
                    "id": "1",
                    "leftValue": "={{ $json.flag }}",
                    "rightValue": right,
                    "operator": { "type": "boolean", "operation": op }
                }],
                "combinator": "and"
            }
        });
        let out = run_if(params, vec![Item::new(json!({ "flag": left }))])
            .await
            .unwrap();
        assert_eq!(
            !out[0].is_empty(),
            expected,
            "failed boolean op={op} left={left}"
        );
    }
}

#[tokio::test]
async fn if_array_and_object_operators() {
    let array_cases = [
        ("contains", json!(["a", "b"]), json!("b"), true),
        ("notContains", json!(["a", "b"]), json!("c"), true),
        ("lengthEquals", json!([1, 2, 3]), json!(3), true),
        ("lengthGt", json!([1, 2, 3]), json!(2), true),
        ("lengthLt", json!([1]), json!(2), true),
        ("empty", json!([]), Value::Null, true),
        ("notEmpty", json!([1]), Value::Null, true),
    ];

    for (op, left, right, expected) in array_cases {
        let params = json!({
            "conditions": {
                "conditions": [{
                    "id": "1",
                    "leftValue": "={{ $json.arr }}",
                    "rightValue": right,
                    "operator": { "type": "array", "operation": op }
                }],
                "combinator": "and"
            }
        });
        let out = run_if(params, vec![Item::new(json!({ "arr": left }))])
            .await
            .unwrap();
        assert_eq!(!out[0].is_empty(), expected, "failed array op={op}");
    }

    let obj_cases = [
        ("empty", json!({}), true),
        ("notEmpty", json!({ "k": 1 }), true),
        ("exists", json!({ "k": 1 }), true),
        ("notExists", json!(null), true),
    ];

    for (op, left, expected) in obj_cases {
        let params = json!({
            "conditions": {
                "conditions": [{
                    "id": "1",
                    "leftValue": "={{ $json.obj }}",
                    "operator": { "type": "object", "operation": op }
                }],
                "combinator": "and"
            }
        });
        let out = run_if(params, vec![Item::new(json!({ "obj": left }))])
            .await
            .unwrap();
        assert_eq!(!out[0].is_empty(), expected, "failed object op={op}");
    }
}

#[tokio::test]
async fn if_exists_not_exists_empty_not_empty_on_missing_and_null() {
    let cases = [
        ("exists", json!({ "name": "ok" }), true),
        ("exists", json!({ "other": 1 }), false),
        ("exists", json!({ "name": null }), false),
        ("notExists", json!({ "other": 1 }), true),
        ("notExists", json!({ "name": null }), true),
        ("empty", json!({ "name": "" }), true),
        ("empty", json!({ "name": null }), true),
        ("notEmpty", json!({ "name": "ok" }), true),
        ("notEmpty", json!({ "name": "" }), false),
    ];

    for (op, item_json, expected) in cases {
        let params = json!({
            "conditions": {
                "conditions": [{
                    "id": "1",
                    "leftValue": "={{ $json.name }}",
                    "operator": { "type": "string", "operation": op }
                }],
                "combinator": "and"
            }
        });
        let out = run_if(params, vec![Item::new(item_json.clone())])
            .await
            .unwrap();
        assert_eq!(
            !out[0].is_empty(),
            expected,
            "failed op={op} on {item_json}"
        );
    }
}

#[tokio::test]
async fn if_invalid_regex_returns_node_execution_error() {
    let params = json!({
        "conditions": {
            "conditions": [{
                "id": "1",
                "leftValue": "={{ $json.text }}",
                "rightValue": "[invalid(",
                "operator": { "type": "string", "operation": "regex" }
            }],
            "combinator": "and"
        }
    });

    let err = run_if(params, vec![Item::new(json!({ "text": "abc" }))])
        .await
        .unwrap_err();
    assert!(matches!(err, NodelessError::NodeExecution { .. }));
}

#[tokio::test]
async fn if_empty_input_returns_two_empty_outputs() {
    let params = json!({
        "conditions": {
            "conditions": [],
            "combinator": "and"
        }
    });

    let out = run_if(params, vec![]).await.unwrap();
    assert_eq!(out, vec![Vec::<Item>::new(), Vec::<Item>::new()]);
}
