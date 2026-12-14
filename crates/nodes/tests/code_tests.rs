use std::collections::HashMap;

use nodeless_core::{Item, Node, NodeContext, NodeExecutor, NodelessError, Result, RunData};
use nodeless_expr::QuickJsEvaluator;
use nodeless_nodes::{CodeNode, default_registry};
use serde_json::{Value, json};

fn make_code_node(parameters: Value) -> Node {
    Node {
        id: Some("code-1".to_string()),
        name: "Code".to_string(),
        node_type: "n8n-nodes-base.code".to_string(),
        type_version: 2.0,
        position: [224.0, 0.0],
        disabled: false,
        parameters,
        credentials: HashMap::new(),
        continue_on_fail: false,
        on_error: None,
    }
}

async fn run_code(
    parameters: Value,
    items: Vec<Item>,
    run_data: &RunData,
    eval: &QuickJsEvaluator,
) -> Result<Vec<Vec<Item>>> {
    let node = make_code_node(parameters);
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data,
        evaluator: Some(eval),
        credentials: None,
        node_parents: None,
    };
    CodeNode.execute(&ctx, vec![items]).await
}

#[test]
fn default_registry_supports_code_v2_and_rejects_v1() {
    let reg = default_registry();
    assert!(reg.is_supported("n8n-nodes-base.code", 2.0));
    assert!(!reg.is_supported("n8n-nodes-base.code", 1.0));
    assert!(!reg.is_supported("n8n-nodes-base.code", 3.0));
}

#[tokio::test]
async fn code_all_items_transforms_via_input_all() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();
    let items = vec![
        Item::new(json!({ "preco": 10 })),
        Item::new(json!({ "preco": 25 })),
    ];

    let params = json!({
        "mode": "runOnceForAllItems",
        "language": "javaScript",
        "jsCode": "return $input.all().map(item => ({ json: { total: item.json.preco * 2 } }));"
    });
    let out = run_code(params, items.clone(), &run_data, &eval)
        .await
        .unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::new(json!({ "total": 20 })),
            Item::new(json!({ "total": 50 })),
        ]]
    );

    // Omitting "mode" defaults to runOnceForAllItems
    let params_default_mode = json!({
        "jsCode": "return [{ json: { count: $input.all().length } }];"
    });
    let out_default = run_code(params_default_mode, items, &run_data, &eval)
        .await
        .unwrap();
    assert_eq!(out_default, vec![vec![Item::new(json!({ "count": 2 }))]]);
}

#[tokio::test]
async fn code_all_items_wraps_plain_objects_and_supports_items_alias() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();
    let items = vec![
        Item::new(json!({ "nome": "ana" })),
        Item::new(json!({ "nome": "bruno" })),
    ];

    let params = json!({
        "mode": "runOnceForAllItems",
        "jsCode": "return items.map(i => ({ nome: i.json.nome.toUpperCase() }));"
    });
    let out = run_code(params, items, &run_data, &eval).await.unwrap();

    assert_eq!(
        out,
        vec![vec![
            Item::new(json!({ "nome": "ANA" })),
            Item::new(json!({ "nome": "BRUNO" })),
        ]]
    );
}

#[tokio::test]
async fn code_all_items_preserves_paired_item_number_and_object() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();
    let items = vec![Item::new(json!({ "a": 1 })), Item::new(json!({ "a": 2 }))];

    let params = json!({
        "mode": "runOnceForAllItems",
        "jsCode": "return [{ json: { v: 1 }, pairedItem: 0 }, { json: { v: 2 }, pairedItem: { item: 1 } }];"
    });
    let out = run_code(params, items, &run_data, &eval).await.unwrap();

    assert_eq!(
        out,
        vec![vec![
            Item::with_paired_item(json!({ "v": 1 }), 0),
            Item::with_paired_item(json!({ "v": 2 }), 1),
        ]]
    );
}

#[tokio::test]
async fn code_all_items_empty_array_stops_branch_and_non_array_errors() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();

    let empty_params = json!({
        "mode": "runOnceForAllItems",
        "jsCode": "return [];"
    });
    let out = run_code(empty_params, vec![Item::empty()], &run_data, &eval)
        .await
        .unwrap();
    assert_eq!(out, vec![Vec::<Item>::new()]);

    for bad_code in ["return { a: 1 };", "return 42;", "const x = 1;"] {
        let params = json!({
            "mode": "runOnceForAllItems",
            "jsCode": bad_code
        });
        let err = run_code(params, vec![Item::empty()], &run_data, &eval)
            .await
            .unwrap_err();
        assert!(
            matches!(err, NodelessError::NodeExecution { .. }),
            "expected NodeExecution for '{bad_code}', got: {err:?}"
        );
    }
}

#[tokio::test]
async fn code_each_item_accesses_json_index_input_node_ref_and_env() {
    let mut env = HashMap::new();
    env.insert("PREFIX".to_string(), "ID".to_string());
    let eval = QuickJsEvaluator::new().with_env(env);

    let mut run_data = HashMap::new();
    run_data.insert(
        "Origem".to_string(),
        vec![vec![
            Item::new(json!({ "tag": "A" })),
            Item::new(json!({ "tag": "B" })),
        ]],
    );

    let items = vec![
        Item::with_paired_item(json!({ "id": 10 }), 0),
        Item::with_paired_item(json!({ "id": 20 }), 1),
    ];

    let params = json!({
        "mode": "runOnceForEachItem",
        "jsCode": "return { json: { label: `${$env.PREFIX}-${$json.id}-${$itemIndex}-${$input.item.json.id}-${$('Origem').item.json.tag}` } };"
    });
    let out = run_code(params, items, &run_data, &eval).await.unwrap();

    assert_eq!(
        out,
        vec![vec![
            Item::with_paired_item(json!({ "label": "ID-10-0-10-A" }), 0),
            Item::with_paired_item(json!({ "label": "ID-20-1-20-B" }), 1),
        ]]
    );
}

#[tokio::test]
async fn code_each_item_wraps_plain_object_and_skips_empty_input() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();

    let params = json!({
        "mode": "runOnceForEachItem",
        "jsCode": "return { doubled: $json.n * 2 };"
    });
    let items = vec![Item::new(json!({ "n": 3 })), Item::new(json!({ "n": 7 }))];
    let out = run_code(params, items, &run_data, &eval).await.unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::with_paired_item(json!({ "doubled": 6 }), 0),
            Item::with_paired_item(json!({ "doubled": 14 }), 1),
        ]]
    );

    let empty_guard_params = json!({
        "mode": "runOnceForEachItem",
        "jsCode": "throw new Error('should not run');"
    });
    let out_empty = run_code(empty_guard_params, vec![], &run_data, &eval)
        .await
        .unwrap();
    assert_eq!(out_empty, vec![Vec::<Item>::new()]);
}

#[tokio::test]
async fn code_each_item_rejects_array_null_and_primitive_returns() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();

    for bad_code in [
        "return [1, 2];",
        "return null;",
        "const x = 1;",
        "return 'texto';",
    ] {
        let params = json!({
            "mode": "runOnceForEachItem",
            "jsCode": bad_code
        });
        let err = run_code(params, vec![Item::empty()], &run_data, &eval)
            .await
            .unwrap_err();
        assert!(
            matches!(err, NodelessError::NodeExecution { .. }),
            "expected NodeExecution for '{bad_code}', got: {err:?}"
        );
    }
}

#[tokio::test]
async fn code_console_log_does_not_break_execution() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();

    let params = json!({
        "mode": "runOnceForEachItem",
        "jsCode": "console.log('a', 1); console.warn('b'); console.error('c'); return { ok: true };"
    });
    let out = run_code(params, vec![Item::empty()], &run_data, &eval)
        .await
        .unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(json!({ "ok": true }), 0)]]
    );
}

#[tokio::test]
async fn code_async_await_resolves_pure_promises_and_rejects_unresolved() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();

    let params_ok = json!({
        "mode": "runOnceForEachItem",
        "jsCode": "const v = await Promise.resolve(21); return { v: v * 2 };"
    });
    let out = run_code(params_ok, vec![Item::empty()], &run_data, &eval)
        .await
        .unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(json!({ "v": 42 }), 0)]]
    );

    let params_pending = json!({
        "mode": "runOnceForEachItem",
        "jsCode": "return new Promise(() => {});"
    });
    let err = run_code(params_pending, vec![Item::empty()], &run_data, &eval)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        NodelessError::NodeExecution { .. } | NodelessError::ExpressionError { .. }
    ));
}

#[tokio::test]
async fn code_python_language_returns_explicit_error() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();

    for lang in ["python", "pythonNative"] {
        let params = json!({
            "language": lang,
            "jsCode": "return []"
        });
        let err = run_code(params, vec![Item::empty()], &run_data, &eval)
            .await
            .unwrap_err();
        assert!(
            matches!(err, NodelessError::NodeExecution { .. }),
            "expected NodeExecution for language '{lang}', got: {err:?}"
        );
    }
}

#[tokio::test]
async fn code_require_returns_explicit_error() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();

    let params = json!({
        "mode": "runOnceForEachItem",
        "jsCode": "const fs = require('fs'); return { ok: true };"
    });
    let err = run_code(params, vec![Item::empty()], &run_data, &eval)
        .await
        .unwrap_err();
    assert!(
        err.to_string().to_ascii_lowercase().contains("require"),
        "expected error mentioning require, got: {err}"
    );
}

#[tokio::test]
async fn code_js_syntax_and_runtime_errors_return_error() {
    let eval = QuickJsEvaluator::new();
    let run_data = HashMap::new();

    for bad_code in ["return (;", "throw new Error('boom');"] {
        let params = json!({
            "mode": "runOnceForEachItem",
            "jsCode": bad_code
        });
        let err = run_code(params, vec![Item::empty()], &run_data, &eval)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            NodelessError::ExpressionError { .. } | NodelessError::NodeExecution { .. }
        ));
    }
}

#[tokio::test]
async fn code_infinite_loop_aborts_by_timeout() {
    let eval = QuickJsEvaluator::new().with_max_execution_ms(100);
    let run_data = HashMap::new();

    let params = json!({
        "mode": "runOnceForEachItem",
        "jsCode": "while (true) {}"
    });
    let err = run_code(params, vec![Item::empty()], &run_data, &eval)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        NodelessError::ExpressionError { .. } | NodelessError::NodeExecution { .. }
    ));
}
