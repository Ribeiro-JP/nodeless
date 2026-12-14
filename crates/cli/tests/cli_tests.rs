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

#[test]
fn cli_run_with_env_flag_exposes_env_to_expressions() {
    let wf_path = std::env::temp_dir().join("nodeless_cli_test_env_wf.json");
    fs::write(
        &wf_path,
        r#"{
            "nodes": [
                { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
                {
                    "name": "Set",
                    "type": "n8n-nodes-base.set",
                    "typeVersion": 3.5,
                    "position": [224, 0],
                    "parameters": {
                        "assignments": {
                            "assignments": [
                                { "id": "1", "name": "url", "value": "=https://{{ $env.API_HOST }}", "type": "string" }
                            ]
                        }
                    }
                }
            ],
            "connections": {
                "Start": { "main": [[{ "node": "Set", "type": "main", "index": 0 }]] }
            }
        }"#,
    )
    .unwrap();

    let out = Command::new(bin_path())
        .arg("run")
        .arg(&wf_path)
        .arg("--env")
        .arg("API_HOST=mock.local")
        .output()
        .expect("failed to execute nodeless binary");

    let _ = fs::remove_file(&wf_path);

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("stdout must be valid JSON");
    assert_eq!(
        parsed,
        json!([{ "json": { "url": "https://mock.local" }, "pairedItem": 0 }])
    );
}

#[test]
fn cli_run_with_credentials_file_authenticates_http_request() {
    use std::io::{ErrorKind, Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);

    let handle = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                    let authorized = req.contains("x-api-key: demo-secret");
                    let body = if authorized {
                        r#"{"authorized":true}"#
                    } else {
                        r#"{"authorized":false}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    break;
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => break,
            }
        }
    });

    let wf_path = std::env::temp_dir().join("nodeless_cli_test_creds_wf.json");
    let creds_path = std::env::temp_dir().join("nodeless_cli_test_creds.json");

    let wf_json = json!({
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            {
                "name": "HTTP Request",
                "type": "n8n-nodes-base.httpRequest",
                "typeVersion": 4.2,
                "position": [224, 0],
                "parameters": {
                    "method": "GET",
                    "url": format!("http://{addr}/check")
                },
                "credentials": {
                    "httpHeaderAuth": {
                        "name": "Demo Key"
                    }
                }
            }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "HTTP Request", "type": "main", "index": 0 }]] }
        }
    });
    fs::write(&wf_path, wf_json.to_string()).unwrap();
    fs::write(
        &creds_path,
        r#"{"Demo Key": {"name": "X-API-Key", "value": "demo-secret"}}"#,
    )
    .unwrap();

    let out = Command::new(bin_path())
        .arg("run")
        .arg(&wf_path)
        .arg("--credentials")
        .arg(&creds_path)
        .output()
        .expect("failed to execute nodeless binary");

    stop.store(true, Ordering::Relaxed);
    let _ = fs::remove_file(&wf_path);
    let _ = fs::remove_file(&creds_path);
    let _ = handle.join();

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("stdout must be valid JSON");
    assert_eq!(
        parsed,
        json!([{ "json": { "authorized": true }, "pairedItem": 0 }])
    );
}

#[test]
fn cli_run_all_conformance_workflows_succeed_with_valid_json() {
    let cases = [
        "01_manual_noop",
        "02_branching_v1",
        "03_set_fixed_values",
        "04_expressions_set",
        "05_if_branching",
        "06_switch_routing",
        "07_code_js",
        "08_merge_and_triggers",
    ];

    for case in cases {
        let wf = fixture_path(&format!("tests/conformance/{case}/workflow.json"));
        let out = Command::new(bin_path())
            .arg("run")
            .arg(&wf)
            .output()
            .expect("failed to execute nodeless binary");

        assert!(
            out.status.success(),
            "expected exit 0 for {case}, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let parsed: Value = serde_json::from_slice(&out.stdout).expect("stdout must be valid JSON");
        assert!(
            parsed.as_array().is_some_and(|arr| !arr.is_empty()),
            "expected non-empty JSON array output for {case}, got: {parsed}"
        );
    }
}

#[test]
fn cli_inspect_json_reports_all_mvp_nodes_supported() {
    let wf = fixture_path("tests/conformance/08_merge_and_triggers/workflow.json");
    let out = Command::new(bin_path())
        .arg("inspect")
        .arg("--json")
        .arg(&wf)
        .output()
        .expect("failed to execute nodeless binary");

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let entries: Vec<Value> =
        serde_json::from_slice(&out.stdout).expect("inspect --json must output JSON array");
    assert_eq!(entries.len(), 7);
    assert!(
        entries
            .iter()
            .all(|entry| entry["supported"] == json!(true)),
        "expected all nodes in 08_merge_and_triggers to be supported, got: {entries:?}"
    );
}

#[test]
fn cli_run_benchmark_diamond_merge_workflow_succeeds() {
    let wf = fixture_path("bench/workflows/08_diamond_merge.json");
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
        json!([{ "json": { "id": 2, "resumo": "Bruno: 150" }, "pairedItem": 0 }])
    );
}

#[test]
fn cli_mcp_stdio_roundtrip_lists_and_calls_workflow_tool() {
    use std::io::Write;
    use std::process::Stdio;

    let wf_path = std::env::temp_dir().join("nodeless_cli_test_mcp_wf.json");
    fs::write(
        &wf_path,
        r#"{
            "name": "Greet Tool",
            "nodes": [
                { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
                {
                    "name": "Set",
                    "type": "n8n-nodes-base.set",
                    "typeVersion": 3.5,
                    "position": [224, 0],
                    "parameters": {
                        "assignments": {
                            "assignments": [
                                { "id": "1", "name": "msg", "value": "={{ $env.PREFIX }}: {{ $json.nome }}", "type": "string" }
                            ]
                        }
                    }
                }
            ],
            "connections": {
                "Start": { "main": [[{ "node": "Set", "type": "main", "index": 0 }]] }
            }
        }"#,
    )
    .unwrap();

    let mut child = Command::new(bin_path())
        .args(["mcp"])
        .arg(&wf_path)
        .args(["--env", "PREFIX=OK"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn nodeless mcp");

    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(
                concat!(
                    r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
                    "\n",
                    r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                    "\n",
                    r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
                    "\n",
                    r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"Greet_Tool","arguments":{"nome":"Ana"}}}"#,
                    "\n",
                )
                .as_bytes(),
            )
            .unwrap();
    }

    let out = child.wait_with_output().unwrap();
    let _ = fs::remove_file(&wf_path);

    assert!(
        out.status.success(),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout_str = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout_str.lines().collect();
    assert_eq!(lines.len(), 3, "expected 3 responses, got: {stdout_str}");

    let r1: Value = serde_json::from_str(lines[0]).unwrap();
    let r2: Value = serde_json::from_str(lines[1]).unwrap();
    let r3: Value = serde_json::from_str(lines[2]).unwrap();

    assert_eq!(r1["result"]["serverInfo"]["name"], "nodeless");
    assert_eq!(r2["result"]["tools"][0]["name"], "Greet_Tool");
    assert_eq!(r3["result"]["isError"], false);
    let called_items: Value =
        serde_json::from_str(r3["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        called_items,
        json!([{ "json": { "msg": "OK: Ana" }, "pairedItem": 0 }])
    );
}
