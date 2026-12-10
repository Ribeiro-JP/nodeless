use std::fs;
use std::path::Path;

use nodeless_core::{Executor, Item, Workflow, WorkflowGraph};
use nodeless_expr::QuickJsEvaluator;
use nodeless_nodes::default_registry;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExpectedConformance {
    execution_order: Vec<String>,
    output: Vec<Item>,
}

async fn run_conformance_case(case_dir: &str) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/conformance")
        .join(case_dir);

    let wf_raw = fs::read_to_string(base.join("workflow.json")).unwrap();
    let expected_raw = fs::read_to_string(base.join("expected.json")).unwrap();

    let wf = Workflow::from_json_str(&wf_raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = default_registry();
    let result = Executor::new(&reg).run(&graph, None).await.unwrap();

    let expected: ExpectedConformance = serde_json::from_str(&expected_raw).unwrap();
    assert_eq!(result.execution_order, expected.execution_order);
    assert_eq!(result.output, expected.output);
}

#[tokio::test]
async fn conformance_01_manual_noop() {
    run_conformance_case("01_manual_noop").await;
}

#[tokio::test]
async fn conformance_02_branching_v1() {
    run_conformance_case("02_branching_v1").await;
}

#[tokio::test]
async fn conformance_03_set_fixed_values() {
    run_conformance_case("03_set_fixed_values").await;
}

#[tokio::test]
async fn conformance_04_expressions_set() {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/conformance/04_expressions_set");
    let wf_raw = fs::read_to_string(base.join("workflow.json")).unwrap();
    let expected_raw = fs::read_to_string(base.join("expected.json")).unwrap();

    let wf = Workflow::from_json_str(&wf_raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let reg = default_registry();
    let evaluator = QuickJsEvaluator::new();
    let result = Executor::new(&reg)
        .with_evaluator(&evaluator)
        .run(&graph, None)
        .await
        .unwrap();

    let expected: ExpectedConformance = serde_json::from_str(&expected_raw).unwrap();
    assert_eq!(result.execution_order, expected.execution_order);
    assert_eq!(result.output, expected.output);
}
