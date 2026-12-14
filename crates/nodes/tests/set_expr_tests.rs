use std::collections::HashMap;

use nodeless_core::{Item, Node, NodeContext, NodeExecutor};
use nodeless_expr::QuickJsEvaluator;
use nodeless_nodes::SetNode;
use serde_json::{Value, json};

fn make_set_node(parameters: Value) -> Node {
    Node {
        id: Some("set-expr-1".to_string()),
        name: "Edit Fields Expr".to_string(),
        node_type: "n8n-nodes-base.set".to_string(),
        type_version: 3.5,
        position: [224.0, 0.0],
        disabled: false,
        parameters,
        credentials: HashMap::new(),
        continue_on_fail: false,
        on_error: None,
    }
}

#[tokio::test]
async fn set_manual_mode_evaluates_expressions_per_item() {
    let params = json!({
        "mode": "manual",
        "assignments": {
            "assignments": [
                { "id": "1", "name": "saudacao", "value": "=Olá {{ $json.nome }}", "type": "string" },
                { "id": "2", "name": "dobro", "value": "={{ $json.preco * 2 }}", "type": "number" },
                { "id": "3", "name": "caro", "value": "={{ $json.preco > 15 }}", "type": "boolean" }
            ]
        },
        "options": {}
    });

    let node = make_set_node(params);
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

    let items = vec![
        Item::new(json!({ "nome": "Ana", "preco": 10 })),
        Item::new(json!({ "nome": "Bruno", "preco": 25 })),
    ];

    let out = SetNode.execute(&ctx, vec![items]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::with_paired_item(
                json!({ "saudacao": "Olá Ana", "dobro": 20, "caro": false }),
                0
            ),
            Item::with_paired_item(
                json!({ "saudacao": "Olá Bruno", "dobro": 50, "caro": true }),
                1
            ),
        ]]
    );
}

#[tokio::test]
async fn set_manual_mode_reads_previous_node_via_dollar_fn() {
    let params = json!({
        "mode": "manual",
        "assignments": {
            "assignments": [
                { "id": "1", "name": "codigo", "value": "={{ $('Config').first().json.prefixo }}-{{ $json.id }}", "type": "string" }
            ]
        }
    });

    let node = make_set_node(params);
    let mut run_data = HashMap::new();
    run_data.insert(
        "Config".to_string(),
        vec![vec![Item::new(json!({ "prefixo": "BR" }))]],
    );
    let eval = QuickJsEvaluator::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: Some(&eval),
        credentials: None,
        node_parents: None,
    };

    let items = vec![Item::new(json!({ "id": 7 }))];
    let out = SetNode.execute(&ctx, vec![items]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(json!({ "codigo": "BR-7" }), 0)]]
    );
}

#[tokio::test]
async fn set_raw_mode_evaluates_expression_in_json_output() {
    let params = json!({
        "mode": "raw",
        "jsonOutput": "={{ ({ user: $json.nome, nextAge: $json.idade + 1 }) }}"
    });

    let node = make_set_node(params);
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

    let items = vec![Item::new(json!({ "nome": "Joao", "idade": 28 }))];
    let out = SetNode.execute(&ctx, vec![items]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "user": "Joao", "nextAge": 29 }),
            0
        )]]
    );
}

#[tokio::test]
async fn set_raw_mode_interpolates_string_json_output() {
    let params = json!({
        "mode": "raw",
        "jsonOutput": "={\"msg\": \"Oi {{ $json.nome }}\", \"ok\": true}"
    });

    let node = make_set_node(params);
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

    let items = vec![Item::new(json!({ "nome": "Joao" }))];
    let out = SetNode.execute(&ctx, vec![items]).await.unwrap();
    assert_eq!(
        out,
        vec![vec![Item::with_paired_item(
            json!({ "msg": "Oi Joao", "ok": true }),
            0
        )]]
    );
}
