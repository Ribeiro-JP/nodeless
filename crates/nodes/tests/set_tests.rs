use std::collections::HashMap;

use nodeless_core::{Item, Node, NodeContext, NodeExecutor, NodelessError, Result};
use nodeless_nodes::{SetNode, default_registry};
use serde_json::{Value, json};

fn make_set_node(parameters: Value) -> Node {
    Node {
        id: Some("set-1".to_string()),
        name: "Edit Fields".to_string(),
        node_type: "n8n-nodes-base.set".to_string(),
        type_version: 3.4,
        position: [224.0, 0.0],
        disabled: false,
        parameters,
        credentials: HashMap::new(),
        continue_on_fail: false,
        on_error: None,
    }
}

async fn run_set(parameters: Value, items: Vec<Item>) -> Result<Vec<Vec<Item>>> {
    let node = make_set_node(parameters);
    let run_data = HashMap::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };
    SetNode.execute(&ctx, vec![items]).await
}

#[test]
fn default_registry_supports_set_v3_and_rejects_legacy_versions() {
    let reg = default_registry();
    for version in [3.0, 3.1, 3.2, 3.3, 3.4, 3.5] {
        assert!(
            reg.is_supported("n8n-nodes-base.set", version),
            "expected set v{version} to be supported"
        );
    }
    for version in [1.0, 2.0, 4.0] {
        assert!(
            !reg.is_supported("n8n-nodes-base.set", version),
            "expected set v{version} to be unsupported"
        );
    }
}

#[tokio::test]
async fn set_manual_mode_all_five_types() {
    let params = json!({
        "mode": "manual",
        "assignments": {
            "assignments": [
                { "id": "1", "name": "name", "value": "Ana", "type": "string" },
                { "id": "2", "name": "age", "value": 28, "type": "number" },
                { "id": "3", "name": "active", "value": true, "type": "boolean" },
                { "id": "4", "name": "tags", "value": ["rust", "n8n"], "type": "array" },
                { "id": "5", "name": "meta", "value": { "role": "dev" }, "type": "object" }
            ]
        },
        "options": {}
    });

    let out = run_set(params, vec![Item::empty()]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({
                "name": "Ana",
                "age": 28,
                "active": true,
                "tags": ["rust", "n8n"],
                "meta": { "role": "dev" }
            }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_manual_mode_discards_previous_fields_by_default() {
    let params = json!({
        "assignments": {
            "assignments": [
                { "id": "1", "name": "fresh", "value": "yes", "type": "string" }
            ]
        }
    });

    let out = run_set(params, vec![Item::new(json!({ "old": 123, "keep": "no" }))])
        .await
        .unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(json!({ "fresh": "yes" }), 0)]]
    );
}

#[tokio::test]
async fn set_manual_mode_include_other_fields_all() {
    let params = json!({
        "includeOtherFields": true,
        "assignments": {
            "assignments": [
                { "id": "1", "name": "name", "value": "after", "type": "string" },
                { "id": "2", "name": "extra", "value": true, "type": "boolean" }
            ]
        }
    });

    let out = run_set(
        params,
        vec![Item::new(json!({ "old": 123, "name": "before" }))],
    )
    .await
    .unwrap();

    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "old": 123, "name": "after", "extra": true }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_manual_mode_include_selected_fields() {
    let params = json!({
        "includeOtherFields": true,
        "include": "selected",
        "includeFields": "a, c",
        "assignments": {
            "assignments": [
                { "id": "1", "name": "d", "value": 4, "type": "number" }
            ]
        }
    });

    let out = run_set(params, vec![Item::new(json!({ "a": 1, "b": 2, "c": 3 }))])
        .await
        .unwrap();

    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "a": 1, "c": 3, "d": 4 }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_manual_mode_include_except_fields() {
    let params = json!({
        "includeOtherFields": true,
        "include": "except",
        "excludeFields": "secret",
        "assignments": {
            "assignments": [
                { "id": "1", "name": "d", "value": 4, "type": "number" }
            ]
        }
    });

    let out = run_set(
        params,
        vec![Item::new(json!({ "a": 1, "secret": "x", "c": 3 }))],
    )
    .await
    .unwrap();

    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "a": 1, "c": 3, "d": 4 }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_manual_mode_dot_notation_enabled_by_default() {
    let params = json!({
        "assignments": {
            "assignments": [
                { "id": "1", "name": "user.profile.name", "value": "Ana", "type": "string" },
                { "id": "2", "name": "user.profile.age", "value": 22, "type": "number" }
            ]
        },
        "options": {}
    });

    let out = run_set(params, vec![Item::empty()]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "user": { "profile": { "name": "Ana", "age": 22 } } }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_manual_mode_dot_notation_disabled_keeps_literal_key() {
    let params = json!({
        "assignments": {
            "assignments": [
                { "id": "1", "name": "user.city", "value": "SP", "type": "string" }
            ]
        },
        "options": {
            "dotNotation": false
        }
    });

    let out = run_set(params, vec![Item::empty()]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "user.city": "SP" }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_manual_mode_coerces_stringified_values() {
    let params = json!({
        "assignments": {
            "assignments": [
                { "id": "1", "name": "int_val", "value": "42", "type": "number" },
                { "id": "2", "name": "float_val", "value": "42.5", "type": "number" },
                { "id": "3", "name": "flag_t", "value": "true", "type": "boolean" },
                { "id": "4", "name": "flag_f", "value": "false", "type": "boolean" },
                { "id": "5", "name": "list", "value": "[1, 2, 3]", "type": "array" },
                { "id": "6", "name": "obj", "value": "{\"k\": \"v\"}", "type": "object" },
                { "id": "7", "name": "text", "value": 123, "type": "string" }
            ]
        }
    });

    let out = run_set(params, vec![Item::empty()]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({
                "int_val": 42,
                "float_val": 42.5,
                "flag_t": true,
                "flag_f": false,
                "list": [1, 2, 3],
                "obj": { "k": "v" },
                "text": "123"
            }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_manual_mode_invalid_conversion_returns_error_by_default() {
    let params = json!({
        "assignments": {
            "assignments": [
                { "id": "1", "name": "age", "value": "not-a-number", "type": "number" }
            ]
        },
        "options": {}
    });

    let err = run_set(params, vec![Item::empty()]).await.unwrap_err();
    assert!(matches!(err, NodelessError::NodeExecution { .. }));
}

#[tokio::test]
async fn set_manual_mode_ignore_conversion_errors_keeps_original_value() {
    let params = json!({
        "assignments": {
            "assignments": [
                { "id": "1", "name": "age", "value": "not-a-number", "type": "number" }
            ]
        },
        "options": {
            "ignoreConversionErrors": true
        }
    });

    let out = run_set(params, vec![Item::empty()]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "age": "not-a-number" }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_raw_json_mode_parses_json_output() {
    let params_replace = json!({
        "mode": "raw",
        "jsonOutput": "{\"status\": \"ok\", \"items\": [1, 2]}",
        "includeOtherFields": false
    });
    let out_replace = run_set(params_replace, vec![Item::new(json!({ "prev": true }))])
        .await
        .unwrap();
    assert_eq!(
        out_replace,
        vec![vec![Item::with_paired_item(
            json!({ "status": "ok", "items": [1, 2] }),
            0
        )]]
    );

    let params_merge = json!({
        "mode": "raw",
        "jsonOutput": "{\"status\": \"ok\", \"items\": [1, 2]}",
        "includeOtherFields": true
    });
    let out_merge = run_set(params_merge, vec![Item::new(json!({ "prev": true }))])
        .await
        .unwrap();
    assert_eq!(
        out_merge,
        vec![vec![Item::with_paired_item(
            json!({ "prev": true, "status": "ok", "items": [1, 2] }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_raw_json_mode_invalid_json_returns_error() {
    let params = json!({
        "mode": "raw",
        "jsonOutput": "{ broken"
    });
    let err = run_set(params, vec![Item::empty()]).await.unwrap_err();
    assert!(matches!(err, NodelessError::NodeExecution { .. }));
}

#[tokio::test]
async fn set_processes_multiple_items_preserving_paired_item_and_handles_empty_input() {
    let params = json!({
        "includeOtherFields": true,
        "assignments": {
            "assignments": [
                { "id": "1", "name": "tag", "value": "ok", "type": "string" }
            ]
        }
    });

    let items = vec![
        Item::new(json!({ "id": 10 })),
        Item::new(json!({ "id": 20 })),
        Item::new(json!({ "id": 30 })),
    ];
    let out = run_set(params.clone(), items).await.unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::with_paired_item(json!({ "id": 10, "tag": "ok" }), 0),
            Item::with_paired_item(json!({ "id": 20, "tag": "ok" }), 1),
            Item::with_paired_item(json!({ "id": 30, "tag": "ok" }), 2),
        ]]
    );

    let empty_out = run_set(params, vec![]).await.unwrap();
    assert_eq!(empty_out, vec![Vec::<Item>::new()]);
}
