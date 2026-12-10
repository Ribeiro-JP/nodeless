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
