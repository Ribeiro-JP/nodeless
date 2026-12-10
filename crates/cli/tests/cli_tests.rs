use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_nodeless")
}

fn fixture_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

#[test]
fn cli_run_manual_noop_outputs_default_empty_item() {
    let wf = fixture_path("tests/conformance/01_manual_noop/workflow.json");
    let out = Command::new(bin_path())
        .arg("run")
        .arg(&wf)
        .output()
        .expect("failed to execute nodeless binary");

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("stdout must be valid JSON");
    assert_eq!(parsed, json!([{"json": {}}]));
}

#[test]
fn cli_run_with_input_file_passes_items_through() {
    let wf = fixture_path("tests/conformance/01_manual_noop/workflow.json");
    let input_path = std::env::temp_dir().join("nodeless_cli_test_input.json");
    fs::write(&input_path, r#"[{"nome": "Ana"}, {"nome": "Bruno"}]"#).unwrap();

    let out = Command::new(bin_path())
        .arg("run")
        .arg(&wf)
        .arg("--input")
        .arg(&input_path)
        .output()
        .expect("failed to execute nodeless binary");

    let _ = fs::remove_file(&input_path);

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("stdout must be valid JSON");
    assert_eq!(
        parsed,
        json!([{"json": {"nome": "Ana"}}, {"json": {"nome": "Bruno"}}])
    );
}

#[test]
fn cli_run_with_trace_writes_trace_to_stderr_and_json_to_stdout() {
    let wf = fixture_path("tests/conformance/01_manual_noop/workflow.json");
    let out = Command::new(bin_path())
        .arg("run")
        .arg(&wf)
        .arg("--trace")
        .output()
        .expect("failed to execute nodeless binary");

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("stdout must remain pure JSON");
    assert_eq!(parsed, json!([{"json": {}}]));

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("When clicking ‘Execute workflow’"));
    assert!(stderr.contains("No Operation, do nothing"));
}

#[test]
fn cli_inspect_lists_supported_and_unsupported_nodes() {
    let wf_path = std::env::temp_dir().join("nodeless_cli_test_inspect.json");
    fs::write(
        &wf_path,
        r#"{
            "nodes": [
                { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
                { "name": "Future", "type": "n8n-nodes-base.futureNode", "typeVersion": 1, "position": [200, 0] }
            ],
            "connections": {
                "Start": { "main": [[{ "node": "Future", "type": "main", "index": 0 }]] }
            }
        }"#,
    )
    .unwrap();

    let out = Command::new(bin_path())
        .arg("inspect")
        .arg(&wf_path)
        .output()
        .expect("failed to execute nodeless binary");

    let _ = fs::remove_file(&wf_path);

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Start"));
    assert!(stdout.contains("Future"));
    assert!(stdout.to_lowercase().contains("supported"));
    assert!(stdout.to_lowercase().contains("unsupported"));
}

#[test]
fn cli_run_invalid_workflow_exits_nonzero() {
    let bad_path = std::env::temp_dir().join("nodeless_cli_test_invalid.json");
    fs::write(&bad_path, "{ bad json").unwrap();

    let out = Command::new(bin_path())
        .arg("run")
        .arg(&bad_path)
        .output()
        .expect("failed to execute nodeless binary");

    let _ = fs::remove_file(&bad_path);

    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("not yet implemented"),
        "expected real error handling, got todo panic: {stderr}"
    );
    assert!(
        stderr.contains("Invalid workflow JSON") || stderr.contains("JSON"),
        "expected JSON error message in stderr, got: {stderr}"
    );
}

#[test]
fn cli_run_workflow_with_expressions_evaluates_js() {
    let wf = fixture_path("tests/conformance/04_expressions_set/workflow.json");
    let out = Command::new(bin_path())
        .arg("run")
        .arg(&wf)
        .output()
        .expect("failed to execute nodeless binary");

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("stdout must be valid JSON");
    assert_eq!(
        parsed,
        json!([{
            "json": {
                "saudacao": "Olá JOAO",
                "proxima_idade": 29,
                "maior_idade": true,
                "total_tags": 2,
                "origem": "Joao"
            },
            "pairedItem": 0
        }])
    );
}
