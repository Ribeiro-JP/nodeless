use std::collections::HashMap;

use nodeless_core::{EvalContext, ExprEvaluator, Item, NodelessError, RunData};
use nodeless_expr::QuickJsEvaluator;
use serde_json::{Value, json};

fn eval_with(
    eval: &QuickJsEvaluator,
    value: Value,
    items: &[Item],
    item_index: usize,
    run_data: &RunData,
    env: Option<&HashMap<String, String>>,
) -> nodeless_core::Result<Value> {
    let ctx = EvalContext {
        items,
        item_index,
        run_data,
        env,
    };
    eval.eval_value(&value, &ctx)
}

#[test]
fn eval_non_string_values_pass_through_unchanged() {
    let eval = QuickJsEvaluator::new();
    let items = vec![Item::empty()];
    let run_data = RunData::new();

    for v in [json!(42), json!(true), json!([1, 2]), json!({"a": 1})] {
        let out = eval_with(&eval, v.clone(), &items, 0, &run_data, None).unwrap();
        assert_eq!(out, v);
    }
}

#[test]
fn eval_json_field_and_nested_access() {
    let eval = QuickJsEvaluator::new();
    let items = vec![Item::new(json!({ "usuario": { "cidade": "Sao Paulo" } }))];
    let run_data = RunData::new();

    let out = eval_with(
        &eval,
        json!("={{ $json.usuario.cidade }}"),
        &items,
        0,
        &run_data,
        None,
    )
    .unwrap();
    assert_eq!(out, json!("Sao Paulo"));
}

#[test]
fn eval_preserves_js_types_for_pure_expression() {
    let eval = QuickJsEvaluator::new();
    let items = vec![Item::new(json!({
        "idade": 28,
        "tags": ["rust", "n8n"]
    }))];
    let run_data = RunData::new();

    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $json.idade + 2 }}"),
            &items,
            0,
            &run_data,
            None
        )
        .unwrap(),
        json!(30)
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $json.idade >= 18 }}"),
            &items,
            0,
            &run_data,
            None
        )
        .unwrap(),
        json!(true)
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $json.tags.map(t => t.toUpperCase()) }}"),
            &items,
            0,
            &run_data,
            None
        )
        .unwrap(),
        json!(["RUST", "N8N"])
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ ({ ok: true, total: $json.idade }) }}"),
            &items,
            0,
            &run_data,
            None
        )
        .unwrap(),
        json!({ "ok": true, "total": 28 })
    );
}

#[test]
fn eval_string_interpolation_concatenates_mixed_types() {
    let eval = QuickJsEvaluator::new();
    let items = vec![Item::new(json!({ "nome": "Joao", "idade": 28 }))];
    let run_data = RunData::new();

    let out = eval_with(
        &eval,
        json!("=Olá {{ $json.nome.toUpperCase() }}, você tem {{ $json.idade }} anos"),
        &items,
        0,
        &run_data,
        None,
    )
    .unwrap();
    assert_eq!(out, json!("Olá JOAO, você tem 28 anos"));
}

#[test]
fn eval_item_index_and_input_helpers() {
    let eval = QuickJsEvaluator::new();
    let items = vec![
        Item::new(json!({ "v": 10 })),
        Item::new(json!({ "v": 20 })),
        Item::new(json!({ "v": 30 })),
    ];
    let run_data = RunData::new();

    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $itemIndex }}"),
            &items,
            1,
            &run_data,
            None
        )
        .unwrap(),
        json!(1)
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $input.item.json.v }}"),
            &items,
            1,
            &run_data,
            None
        )
        .unwrap(),
        json!(20)
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $input.first().json.v }}"),
            &items,
            1,
            &run_data,
            None
        )
        .unwrap(),
        json!(10)
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $input.last().json.v }}"),
            &items,
            1,
            &run_data,
            None
        )
        .unwrap(),
        json!(30)
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $input.all().length }}"),
            &items,
            1,
            &run_data,
            None
        )
        .unwrap(),
        json!(3)
    );
}

#[test]
fn eval_node_reference_item_first_last_all() {
    let eval = QuickJsEvaluator::new();
    let mut run_data = RunData::new();
    run_data.insert(
        "Edit Fields".to_string(),
        vec![vec![
            Item::new(json!({ "nome": "Ana", "p": 10 })),
            Item::new(json!({ "nome": "Bruno", "p": 20 })),
        ]],
    );
    let items = vec![Item::empty(), Item::empty()];

    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $('Edit Fields').item.json.nome }}"),
            &items,
            1,
            &run_data,
            None
        )
        .unwrap(),
        json!("Bruno")
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $('Edit Fields').first().json.nome }}"),
            &items,
            1,
            &run_data,
            None
        )
        .unwrap(),
        json!("Ana")
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $('Edit Fields').last().json.nome }}"),
            &items,
            0,
            &run_data,
            None
        )
        .unwrap(),
        json!("Bruno")
    );
    assert_eq!(
        eval_with(
            &eval,
            json!("={{ $('Edit Fields').all().map(i => i.json.p) }}"),
            &items,
            0,
            &run_data,
            None
        )
        .unwrap(),
        json!([10, 20])
    );
}

#[test]
fn eval_node_reference_uses_paired_item_index() {
    let eval = QuickJsEvaluator::new();
    let mut run_data = RunData::new();
    run_data.insert(
        "Origem".to_string(),
        vec![vec![
            Item::new(json!({ "nome": "Primeiro" })),
            Item::new(json!({ "nome": "Segundo" })),
        ]],
    );
    let items = vec![Item::with_paired_item(json!({ "atual": true }), 1)];

    let out = eval_with(
        &eval,
        json!("={{ $('Origem').item.json.nome }}"),
        &items,
        0,
        &run_data,
        None,
    )
    .unwrap();
    assert_eq!(out, json!("Segundo"));
}

#[test]
fn eval_env_reads_injected_mock_variables() {
    let eval = QuickJsEvaluator::new();
    let items = vec![Item::empty()];
    let run_data = RunData::new();
    let mut env = HashMap::new();
    env.insert("API_HOST".to_string(), "mock.local".to_string());

    let out = eval_with(
        &eval,
        json!("=https://{{ $env.API_HOST }}/v1"),
        &items,
        0,
        &run_data,
        Some(&env),
    )
    .unwrap();
    assert_eq!(out, json!("https://mock.local/v1"));
}

#[test]
fn eval_reuses_runtime_across_multiple_evaluations() {
    let eval = QuickJsEvaluator::new();
    let run_data = RunData::new();

    for i in 0..20 {
        let items = vec![Item::new(json!({ "n": i }))];
        let out = eval_with(
            &eval,
            json!("={{ $json.n * 2 }}"),
            &items,
            0,
            &run_data,
            None,
        )
        .unwrap();
        assert_eq!(out, json!(i * 2));
    }
}

#[test]
fn eval_js_syntax_error_returns_expression_error() {
    let eval = QuickJsEvaluator::new();
    let items = vec![Item::new(json!({ "nome": "Ana" }))];
    let run_data = RunData::new();

    let err = eval_with(
        &eval,
        json!("={{ $json.nome + }}"),
        &items,
        0,
        &run_data,
        None,
    )
    .unwrap_err();
    assert!(matches!(err, NodelessError::ExpressionError { .. }));
}

#[test]
fn eval_js_runtime_error_returns_expression_error() {
    let eval = QuickJsEvaluator::new();
    let items = vec![Item::empty()];
    let run_data = RunData::new();

    let err = eval_with(
        &eval,
        json!("={{ undefinedVar.boom }}"),
        &items,
        0,
        &run_data,
        None,
    )
    .unwrap_err();
    assert!(matches!(err, NodelessError::ExpressionError { .. }));
}

#[test]
fn eval_infinite_loop_aborts_with_expression_error() {
    let eval = QuickJsEvaluator::new().with_max_execution_ms(100);
    let items = vec![Item::empty()];
    let run_data = RunData::new();

    let err = eval_with(
        &eval,
        json!("={{ (function() { while (true) {} })() }}"),
        &items,
        0,
        &run_data,
        None,
    )
    .unwrap_err();
    assert!(matches!(err, NodelessError::ExpressionError { .. }));
}
